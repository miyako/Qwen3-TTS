//! Persistent worker process and its JSONL control protocol.
//!
//! `DESIGN.md` requires the executable to support a long-running worker in
//! addition to one-shot commands (sections 7.12-7.14, 10 and 12). The 4D
//! component in this repository is synchronous and launches the one-shot
//! commands, so the worker is exercised by the CLI contract tests instead of by
//! the component.
//!
//! The control channel carries one JSON object per line. Audio is never
//! base64-encoded into that channel: the worker reports a PCM file path in the
//! completion event, which `DESIGN.md` section 10.11 allows by returning
//! `output_path` while the streaming events of section 11 stay unimplemented.

use crate::args::ServeArgs;
use crate::audio::{self, AudioFormat};
use crate::backend::{
    DeviceSpec, GenerationOptions, LoadedModel, ReferenceAudio, SynthesisRequest, BACKEND_REVISION,
    BACKEND_VERSION, NATIVE_SAMPLE_RATE,
};
use crate::config::Settings;
use crate::error::{AppError, Code, Result};
use crate::models;
use crate::output::{Reporter, PROTOCOL};
use crate::registry::{self, Mode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Fixed protocol identifier from `DESIGN.md` section 10.3.
pub const PROTOCOL_ID: &str = "qwen3-tts";
/// Protocol major version spoken by this worker.
pub const PROTOCOL_VERSION: u32 = 1;
/// Maximum control message size from `DESIGN.md` section 10.2.
pub const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
/// Default bounded queue length from `DESIGN.md` section 12.4.
pub const DEFAULT_MAX_QUEUE: usize = 8;
/// Native generation frame rate of the backend.
const FRAMES_PER_SECOND: f64 = 12.5;
/// Capabilities reported in the handshake. Streaming audio (section 11) is not
/// implemented, so the worker must not advertise it.
const FEATURES: [&str; 3] = ["synthesis", "cancellation", "status"];
/// Client-to-worker message types from `DESIGN.md` section 10.4.
const CLIENT_TYPES: [&str; 14] = [
    "hello",
    "ping",
    "synthesize",
    "cancel",
    "status",
    "load_model",
    "unload_model",
    "list_models",
    "inspect_model",
    "list_voices",
    "list_devices",
    "play",
    "stop_playback",
    "shutdown",
];

fn timestamp() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn message_id(prefix: &str) -> String {
    format!("{prefix}-{}", uuid::Uuid::new_v4())
}

/// One control message (`DESIGN.md` section 10.3).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Envelope {
    pub protocol: String,
    pub protocol_version: u32,
    #[serde(rename = "type")]
    pub kind: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    pub timestamp: String,
    #[serde(default)]
    pub payload: Value,
}

impl Envelope {
    fn new(kind: &str, id: String, reply_to: Option<String>, payload: Value) -> Self {
        Self {
            protocol: PROTOCOL_ID.to_string(),
            protocol_version: PROTOCOL_VERSION,
            kind: kind.to_string(),
            id,
            reply_to,
            timestamp: timestamp(),
            payload,
        }
    }

    /// A client request built by `status`/`cancel` before it is written out.
    fn request(kind: &str, payload: Value) -> Self {
        Self::new(kind, message_id(kind), None, payload)
    }

    /// An unsolicited worker event or a response to `reply_to`.
    fn event(kind: &str, reply_to: Option<String>, payload: Value) -> Self {
        Self::new(kind, message_id(kind), reply_to, payload)
    }

    fn line(&self) -> String {
        let mut line = serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string());
        line.push('\n');
        line
    }
}

/// A framing, version or validation failure (`DESIGN.md` sections 10.2, 10.5).
#[derive(Debug, Clone)]
pub struct Fault {
    /// A fatal fault ends the connection after the error is reported.
    pub fatal: bool,
    pub reply_to: Option<String>,
    pub code: Code,
    pub message: String,
}

impl Fault {
    fn new(fatal: bool, reply_to: Option<String>, code: Code, message: impl Into<String>) -> Self {
        Self {
            fatal,
            reply_to,
            code,
            message: message.into(),
        }
    }

    fn recoverable(message: impl Into<String>) -> Self {
        Self::new(false, None, Code::ProtocolError, message)
    }

    fn protocol(reply_to: Option<String>, message: impl Into<String>) -> Self {
        Self::new(false, reply_to, Code::ProtocolError, message)
    }

    fn reply(&self) -> Envelope {
        Envelope::event(
            "protocol_error",
            self.reply_to.clone(),
            json!({
                "error": {
                    "code": self.code.as_str(),
                    "message": self.message,
                    "details": {},
                    "recoverable": self.code.recoverable(),
                }
            }),
        )
    }
}

fn text_field(object: &serde_json::Map<String, Value>, key: &str) -> Option<String> {
    object
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|value| !value.is_empty())
}

/// Parse one control line, distinguishing recoverable from fatal faults.
fn parse_envelope(line: &str) -> std::result::Result<Envelope, Fault> {
    parse_message(line, true)
}

/// Parse any protocol message. The client half of the protocol also receives
/// worker-only types such as `completed`, so type validation is optional.
fn parse_message(line: &str, require_client_type: bool) -> std::result::Result<Envelope, Fault> {
    if line.len() > MAX_MESSAGE_BYTES {
        return Err(Fault::recoverable(format!(
            "control message exceeds {MAX_MESSAGE_BYTES} bytes"
        )));
    }
    let value: Value = serde_json::from_str(line)
        .map_err(|error| Fault::recoverable(format!("control message is not valid JSON: {error}")))?;
    let object = value
        .as_object()
        .ok_or_else(|| Fault::recoverable("control message must be a JSON object"))?;
    let id = text_field(object, "id");
    match object.get("protocol").and_then(Value::as_str) {
        Some(PROTOCOL_ID) => {}
        Some(other) => {
            return Err(Fault::protocol(
                id,
                format!("unsupported protocol '{other}'; expected '{PROTOCOL_ID}'"),
            ))
        }
        None => {
            return Err(Fault::protocol(
                id,
                format!("control message is missing the 'protocol' field"),
            ))
        }
    }
    let version = match object.get("protocol_version") {
        Some(value) => match value.as_u64() {
            Some(version) => version,
            None => {
                return Err(Fault::protocol(
                    id,
                    "control message has a non-integer 'protocol_version'",
                ))
            }
        },
        None => {
            return Err(Fault::protocol(
                id,
                "control message is missing the 'protocol_version' field",
            ))
        }
    };
    if version != u64::from(PROTOCOL_VERSION) {
        return Err(Fault::new(
            true,
            id,
            Code::ProtocolVersionUnsupported,
            format!(
                "protocol version {version} is not supported; this worker speaks version {PROTOCOL_VERSION}"
            ),
        ));
    }
    let id = id.ok_or_else(|| Fault::recoverable("control message is missing the 'id' field"))?;
    let kind = text_field(object, "type")
        .ok_or_else(|| Fault::protocol(Some(id.clone()), "control message is missing the 'type' field"))?;
    if require_client_type && !CLIENT_TYPES.contains(&kind.as_str()) {
        return Err(Fault::protocol(
            Some(id),
            format!("unknown control message type '{kind}'"),
        ));
    }
    let payload = match object.get("payload") {
        Some(Value::Object(_)) => object.get("payload").cloned().unwrap_or(Value::Null),
        Some(Value::Null) | None => json!({}),
        Some(_) => {
            return Err(Fault::protocol(
                Some(id),
                "control message 'payload' must be a JSON object",
            ))
        }
    };
    let reply_to = object
        .get("reply_to")
        .and_then(Value::as_str)
        .map(str::to_string);
    // A client may omit the timestamp; it is advisory and must never make a
    // well-formed request fail.
    let timestamp = object
        .get("timestamp")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(timestamp);
    Ok(Envelope {
        protocol: PROTOCOL_ID.to_string(),
        protocol_version: PROTOCOL_VERSION,
        kind,
        id,
        reply_to,
        timestamp,
        payload,
    })
}

// --------------------------------------------------------------------- jobs

/// Job states from `DESIGN.md` section 12.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Accepted,
    Queued,
    LoadingModel,
    Preparing,
    Generating,
    Decoding,
    Encoding,
    Playing,
    Completed,
    Cancelling,
    Cancelled,
    Failed,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Accepted => "accepted",
            State::Queued => "queued",
            State::LoadingModel => "loading_model",
            State::Preparing => "preparing",
            State::Generating => "generating",
            State::Decoding => "decoding",
            State::Encoding => "encoding",
            State::Playing => "playing",
            State::Completed => "completed",
            State::Cancelling => "cancelling",
            State::Cancelled => "cancelled",
            State::Failed => "failed",
        }
    }

    /// Terminal states from `DESIGN.md` section 12.1.
    pub fn is_terminal(self) -> bool {
        matches!(self, State::Completed | State::Cancelled | State::Failed)
    }

    /// Progress stage names that are also job states (`DESIGN.md` section 10.9).
    fn progress_stage(self) -> Option<&'static str> {
        match self {
            State::LoadingModel => Some("loading_model"),
            State::Preparing => Some("preparing_input"),
            State::Generating => Some("generating"),
            State::Decoding => Some("decoding"),
            State::Encoding => Some("encoding"),
            State::Playing => Some("playing"),
            _ => None,
        }
    }
}

/// One accepted synthesis request (`DESIGN.md` section 12.3).
#[derive(Debug, Clone)]
pub struct Job {
    pub id: String,
    /// Envelope id of the request that created this job.
    pub request_id: String,
    pub origin: u64,
    pub cancel: Arc<AtomicBool>,
    pub payload: Value,
}

impl Job {
    fn new(request_id: String, origin: u64, payload: Value) -> Self {
        Self {
            id: format!("job-{}", uuid::Uuid::new_v4()),
            request_id,
            origin,
            cancel: Arc::new(AtomicBool::new(false)),
            payload,
        }
    }
}

/// A validated synthesis request ready for the inference thread.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub model_id: String,
    pub directory: PathBuf,
    pub request: SynthesisRequest,
    pub format: AudioFormat,
    pub output: Option<PathBuf>,
    pub playback: bool,
    pub device: Option<DeviceSpec>,
}

fn generation_from(payload: &Value, settings: &Settings) -> Result<GenerationOptions> {
    let generation = payload.get("generation").cloned().unwrap_or(json!({}));
    let object = generation
        .as_object()
        .ok_or_else(|| AppError::new(Code::InvalidArgument, "generation must be a JSON object"))?;
    let number = |key: &str| -> Result<Option<f64>> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => value.as_f64().map(Some).ok_or_else(|| {
                AppError::new(
                    Code::InvalidArgument,
                    format!("generation.{key} must be a number"),
                )
            }),
        }
    };
    let integer = |key: &str| -> Result<Option<u64>> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => value.as_u64().map(Some).ok_or_else(|| {
                AppError::new(
                    Code::InvalidArgument,
                    format!("generation.{key} must be a non-negative integer"),
                )
            }),
        }
    };
    let max_duration = number("max_duration_seconds")?;
    let options = GenerationOptions {
        temperature: number("temperature")?.or(settings.file.generation.temperature),
        top_k: integer("top_k")?.map(|value| value as usize).or(settings.file.generation.top_k),
        top_p: number("top_p")?.or(settings.file.generation.top_p),
        repetition_penalty: number("repetition_penalty")?
            .or(settings.file.generation.repetition_penalty),
        seed: integer("seed")?.or(settings.file.generation.seed),
        max_frames: integer("max_frames")?
            .map(|value| value as usize)
            .or_else(|| {
                max_duration
                    .map(|duration| (duration * FRAMES_PER_SECOND).round() as usize)
            })
            .or(settings.file.generation.max_frames),
        chunk_frames: integer("chunk_frames")?.map(|value| value as usize),
    };
    options.validate()?;
    Ok(options)
}

fn format_from(payload: &Value) -> Result<AudioFormat> {
    let output = payload.get("output").cloned().unwrap_or(json!({}));
    let object = output
        .as_object()
        .ok_or_else(|| AppError::new(Code::InvalidArgument, "output must be a JSON object"))?;
    if let Some(format) = object.get("format").and_then(Value::as_str) {
        if format != "wav" {
            return Err(AppError::new(
                Code::UnsupportedMode,
                format!("output.format '{format}' is not supported; this worker writes 'wav'"),
            ));
        }
    }
    let number = |key: &str, default: u64| -> Result<u64> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(value) => value.as_u64().ok_or_else(|| {
                AppError::new(
                    Code::InvalidArgument,
                    format!("output.{key} must be a non-negative integer"),
                )
            }),
        }
    };
    let format = AudioFormat {
        sample_rate: number("sample_rate", NATIVE_SAMPLE_RATE.into())? as u32,
        channels: number("channels", 1)? as u16,
        bit_depth: number("bit_depth", 16)? as u16,
    };
    format.validate()?;
    Ok(format)
}

fn reference_from(payload: &Value) -> Result<Option<ReferenceAudio>> {
    let reference = match payload.get("reference_audio") {
        None | Some(Value::Null) => return Ok(None),
        Some(value) => value,
    };
    let object = reference.as_object().ok_or_else(|| {
        AppError::new(
            Code::InvalidArgument,
            "reference_audio must be a JSON object with a 'path'",
        )
    })?;
    let path = object
        .get("path")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            AppError::new(
                Code::InvalidArgument,
                "reference_audio.path is required and must be a filesystem path",
            )
        })?;
    let path = PathBuf::from(path);
    if !path.is_file() {
        return Err(AppError::new(
            Code::FileNotFound,
            format!("reference audio '{}' does not exist", path.display()),
        ));
    }
    if let Some(mode) = object.get("mode").and_then(Value::as_str) {
        if !matches!(mode, "icl" | "x_vector") {
            return Err(AppError::new(
                Code::InvalidMode,
                format!("reference_audio.mode '{mode}' must be 'icl' or 'x_vector'"),
            ));
        }
    }
    let x_vector = object.get("mode").and_then(Value::as_str) == Some("x_vector");
    let transcript = object
        .get("transcript")
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|value| !value.is_empty());
    Ok(Some(ReferenceAudio {
        path,
        transcript: if x_vector { None } else { transcript },
    }))
}

/// Validate a `synthesize` payload before the worker accepts the job.
pub fn prepare(settings: &Settings, payload: &Value) -> Result<Prepared> {
    let object = payload
        .as_object()
        .ok_or_else(|| AppError::new(Code::InvalidArgument, "payload must be a JSON object"))?;
    let text = object
        .get("text")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            AppError::new(
                Code::InvalidArgument,
                "payload.text is required and must be a non-empty string",
            )
        })?
        .to_string();
    let language = object
        .get("language")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError::new(Code::InvalidArgument, "payload.language is required"))?;
    let language = registry::canonical_language(language).ok_or_else(|| {
        AppError::new(
            Code::UnsupportedLanguage,
            format!(
                "unsupported language '{language}'; supported: {}",
                registry::language_names().join(", ")
            ),
        )
    })?;
    let speaker = match object.get("speaker").and_then(Value::as_str) {
        Some(value) => Some(registry::canonical_speaker(value).ok_or_else(|| {
            AppError::new(
                Code::UnsupportedSpeaker,
                format!("unsupported speaker '{value}'"),
            )
        })?),
        None => None,
    };
    let reference = reference_from(payload)?;
    let reference_id = object
        .get("model")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| settings.file.models.default_model.clone());
    let (directory, spec) = models::resolve_model_path(settings, &reference_id)?;
    let model_id = spec
        .map(|spec| spec.id.to_string())
        .unwrap_or_else(|| reference_id.clone());
    let mode = match (object.get("mode").and_then(Value::as_str), &spec) {
        (Some(value), _) => Mode::parse(value)
            .ok_or_else(|| AppError::new(Code::InvalidMode, format!("unknown mode '{value}'")))?,
        (None, Some(spec)) => spec.default_mode().ok_or_else(|| {
            AppError::new(
                Code::InvalidMode,
                format!("the mode for {} must be given explicitly", spec.id),
            )
        })?,
        (None, None) => {
            return Err(AppError::new(
                Code::InvalidMode,
                "payload.mode is required for a local model directory",
            ))
        }
    };
    let instruct = object
        .get("instruct")
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|value| !value.is_empty());
    let request = SynthesisRequest {
        mode,
        text,
        language,
        speaker,
        instruct,
        reference,
        generation: generation_from(payload, settings)?,
    };
    request.validate(spec)?;
    let format = format_from(payload)?;
    let output = object
        .get("output")
        .and_then(|output| output.get("path"))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    if let Some(path) = &output {
        if path.is_dir() {
            return Err(AppError::new(
                Code::InvalidArgument,
                format!("output.path '{}' is a directory", path.display()),
            ));
        }
    }
    let playback = object
        .get("playback")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let device = match object.get("device").and_then(Value::as_str) {
        Some(value) => Some(DeviceSpec::parse(value)?),
        None => None,
    };
    Ok(Prepared {
        model_id,
        directory,
        request,
        format,
        output,
        playback,
        device,
    })
}

// ---------------------------------------------------------------- transports

/// Writable half of a control connection.
trait Channel: Send {
    fn write_envelope(&mut self, envelope: &Envelope) -> std::io::Result<()>;
}

struct StdioChannel;

impl Channel for StdioChannel {
    fn write_envelope(&mut self, envelope: &Envelope) -> std::io::Result<()> {
        let mut stdout = std::io::stdout().lock();
        stdout.write_all(envelope.line().as_bytes())?;
        stdout.flush()
    }
}

#[cfg(unix)]
struct UnixChannel(std::os::unix::net::UnixStream);

#[cfg(unix)]
impl Channel for UnixChannel {
    fn write_envelope(&mut self, envelope: &Envelope) -> std::io::Result<()> {
        self.0.write_all(envelope.line().as_bytes())?;
        self.0.flush()
    }
}

/// Everything the worker loop consumes: requests, worker events and lifecycle
/// notifications arrive through one channel so the loop never blocks on two.
enum Incoming {
    Request {
        origin: u64,
        envelope: Envelope,
    },
    Fault {
        origin: u64,
        fault: Fault,
    },
    Eof {
        origin: u64,
    },
    Event {
        origin: u64,
        envelope: Envelope,
    },
    Opened {
        origin: u64,
        writer: Box<dyn Channel>,
    },
    Model(Option<String>),
    Stage {
        job_id: String,
        state: State,
    },
    Finished {
        job: Job,
        state: State,
    },
}

fn pump_reader<R: BufRead>(mut reader: R, origin: u64, tx: Sender<Incoming>) {
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => {
                let _ = tx.send(Incoming::Eof { origin });
                return;
            }
            Ok(_) => {
                let line = line.trim_end_matches(['\r', '\n']);
                if line.is_empty() {
                    continue;
                }
                let event = match parse_envelope(line) {
                    Ok(envelope) => Incoming::Request { origin, envelope },
                    Err(fault) => Incoming::Fault { origin, fault },
                };
                if tx.send(event).is_err() {
                    return;
                }
            }
            Err(error) => {
                let _ = tx.send(Incoming::Fault {
                    origin,
                    fault: Fault::recoverable(format!("cannot read the control channel: {error}")),
                });
                return;
            }
        }
    }
}

// -------------------------------------------------------------- inference

struct JobRun {
    job: Job,
    prepared: Prepared,
}

enum JobCommand {
    Run(Box<JobRun>),
    /// Load a model before the first job without replying to a client.
    Preload {
        model: String,
    },
    Load {
        origin: u64,
        request_id: String,
        model: String,
    },
    Unload {
        origin: u64,
        request_id: String,
    },
}

fn emit(tx: &Sender<Incoming>, origin: u64, envelope: Envelope) {
    let _ = tx.send(Incoming::Event { origin, envelope });
}

fn progress(tx: &Sender<Incoming>, origin: u64, job: &Job, state: State) {
    if let Some(stage) = state.progress_stage() {
        let _ = tx.send(Incoming::Stage {
            job_id: job.id.clone(),
            state,
        });
        emit(
            tx,
            origin,
            Envelope::event(
                "progress",
                Some(job.request_id.clone()),
                json!({ "job_id": job.id, "stage": stage }),
            ),
        );
    }
}

fn failure(code: Code, message: impl Into<String>, details: Value) -> Value {
    json!({
        "code": code.as_str(),
        "message": message.into(),
        "details": details,
        "recoverable": code.recoverable(),
    })
}

fn fail_job(tx: &Sender<Incoming>, origin: u64, job: &Job, error: &AppError) {
    emit(
        tx,
        origin,
        Envelope::event(
            "failed",
            Some(job.request_id.clone()),
            json!({ "job_id": job.id, "error": failure(error.code(), error.message.clone(), error.details.clone()) }),
        ),
    );
}

fn cancel_job_event(tx: &Sender<Incoming>, origin: u64, job: &Job) {
    emit(
        tx,
        origin,
        Envelope::event(
            "cancelled",
            Some(job.request_id.clone()),
            json!({ "job_id": job.id, "state": State::Cancelled.as_str() }),
        ),
    );
}

/// Run one job to a terminal state. The model cache keeps at most one loaded
/// model, matching the single-model policy of `DESIGN.md` section 12.5.
fn run_job(
    run: &JobRun,
    cache: &mut Option<(String, LoadedModel)>,
    settings: &Settings,
    default_device: &DeviceSpec,
    playback_allowed: bool,
    tx: &Sender<Incoming>,
) -> State {
    let job = &run.job;
    let prepared = &run.prepared;
    let origin = job.origin;
    let key = prepared.directory.display().to_string();
    let device = prepared
        .device
        .clone()
        .unwrap_or_else(|| default_device.clone());
    progress(tx, origin, job, State::LoadingModel);
    let loaded = match cache.take() {
        Some((path, loaded)) if path == key => loaded,
        other => {
            if let Some((_, stale)) = other {
                drop(stale);
            }
            match LoadedModel::load(&prepared.directory, &device) {
                Ok(loaded) => loaded,
                Err(error) => {
                    fail_job(tx, origin, job, &error);
                    return State::Failed;
                }
            }
        }
    };
    let _ = tx.send(Incoming::Model(Some(prepared.model_id.clone())));
    if job.cancel.load(Ordering::SeqCst) {
        *cache = Some((key, loaded));
        cancel_job_event(tx, origin, job);
        return State::Cancelled;
    }
    progress(tx, origin, job, State::Preparing);
    progress(tx, origin, job, State::Generating);
    let buffer = loaded.synthesize(&prepared.request);
    if job.cancel.load(Ordering::SeqCst) {
        *cache = Some((key, loaded));
        cancel_job_event(tx, origin, job);
        return State::Cancelled;
    }
    let buffer = match buffer {
        Ok(buffer) => buffer,
        Err(error) => {
            *cache = Some((key, loaded));
            fail_job(tx, origin, job, &error);
            return State::Failed;
        }
    };
    progress(tx, origin, job, State::Decoding);
    let mut samples = buffer.samples;
    let native_rate = buffer.sample_rate;
    audio::peak_normalize(&mut samples);
    let samples = if native_rate == prepared.format.sample_rate {
        samples
    } else {
        match audio::resample(&samples, native_rate, prepared.format.sample_rate) {
            Ok(samples) => samples,
            Err(error) => {
                *cache = Some((key, loaded));
                fail_job(tx, origin, job, &error);
                return State::Failed;
            }
        }
    };
    progress(tx, origin, job, State::Encoding);
    let output = match &prepared.output {
        Some(path) => path.clone(),
        None => {
            if let Err(error) = settings.ensure_dirs() {
                *cache = Some((key, loaded));
                fail_job(tx, origin, job, &error);
                return State::Failed;
            }
            settings
                .temporary_dir
                .join(format!("worker-{}.wav", job.id))
        }
    };
    if let Err(error) = audio::write_wav(&output, &samples, prepared.format) {
        *cache = Some((key, loaded));
        fail_job(tx, origin, job, &error);
        return State::Failed;
    }
    let mut played = false;
    if prepared.playback && playback_allowed {
        progress(tx, origin, job, State::Playing);
        let configured = settings.file.audio.output_device.clone();
        let name = if configured.is_empty() {
            None
        } else {
            Some(configured)
        };
        match audio::play(&samples, prepared.format.sample_rate, name.as_deref()) {
            Ok(()) => played = true,
            Err(error) => {
                *cache = Some((key, loaded));
                fail_job(tx, origin, job, &error);
                return State::Failed;
            }
        }
    }
    *cache = Some((key, loaded));
    let duration = samples.len() as f64 / prepared.format.sample_rate as f64;
    emit(
        tx,
        origin,
        Envelope::event(
            "completed",
            Some(job.request_id.clone()),
            json!({
                "job_id": job.id,
                "duration_seconds": duration,
                "sample_rate": prepared.format.sample_rate,
                "channels": prepared.format.channels,
                "sample_format": "s16le",
                "total_samples": samples.len(),
                "output_path": output.display().to_string(),
                "audio_stream_id": Value::Null,
                "played": played,
            }),
        ),
    );
    State::Completed
}

fn inference_loop(
    rx: Receiver<JobCommand>,
    tx: Sender<Incoming>,
    settings: Settings,
    default_device: DeviceSpec,
    playback_allowed: bool,
) {
    let mut cache: Option<(String, LoadedModel)> = None;
    while let Ok(command) = rx.recv() {
        match command {
            JobCommand::Run(run) => {
                let state = run_job(
                    &run,
                    &mut cache,
                    &settings,
                    &default_device,
                    playback_allowed,
                    &tx,
                );
                let _ = tx.send(Incoming::Finished {
                    job: run.job.clone(),
                    state,
                });
            }
            JobCommand::Preload { model } => match models::resolve_model_path(&settings, &model) {
                Ok((directory, _)) => match LoadedModel::load(&directory, &default_device) {
                    Ok(loaded) => {
                        cache = Some((directory.display().to_string(), loaded));
                        let _ = tx.send(Incoming::Model(Some(model)));
                    }
                    Err(error) => {
                        emit(
                            &tx,
                            0,
                            Envelope::event(
                                "failed",
                                None,
                                json!({ "error": failure(error.code(), error.message.clone(), error.details.clone()) }),
                            ),
                        );
                    }
                },
                Err(error) => {
                    emit(
                        &tx,
                        0,
                        Envelope::event(
                            "failed",
                            None,
                            json!({ "error": failure(error.code(), error.message.clone(), error.details.clone()) }),
                        ),
                    );
                }
            },
            JobCommand::Load {
                origin,
                request_id,
                model,
            } => {
                let reply = match models::resolve_model_path(&settings, &model) {
                    Ok((directory, _)) => match LoadedModel::load(&directory, &default_device) {
                        Ok(loaded) => {
                            cache = Some((directory.display().to_string(), loaded));
                            let _ = tx.send(Incoming::Model(Some(model.clone())));
                            Envelope::event(
                                "model_loaded",
                                Some(request_id),
                                json!({ "model": model }),
                            )
                        }
                        Err(error) => Envelope::event(
                            "failed",
                            Some(request_id),
                            json!({ "error": failure(error.code(), error.message.clone(), error.details.clone()) }),
                        ),
                    },
                    Err(error) => Envelope::event(
                        "failed",
                        Some(request_id),
                        json!({ "error": failure(error.code(), error.message.clone(), error.details.clone()) }),
                    ),
                };
                emit(&tx, origin, reply);
            }
            JobCommand::Unload {
                origin,
                request_id,
            } => {
                cache = None;
                let _ = tx.send(Incoming::Model(None));
                emit(
                    &tx,
                    origin,
                    Envelope::event(
                        "model_loaded",
                        Some(request_id),
                        json!({ "model": Value::Null }),
                    ),
                );
            }
        }
    }
}

// ------------------------------------------------------------------- server

struct Server {
    settings: Settings,
    reporter: Reporter,
    device: DeviceSpec,
    max_queue: usize,
    idle_timeout: Duration,
    worker_id: String,
    writers: HashMap<u64, Box<dyn Channel>>,
    queue: VecDeque<Job>,
    active: Option<(Job, State)>,
    active_model: Option<String>,
    playback_state: &'static str,
    history: VecDeque<(String, State)>,
    job_tx: Sender<JobCommand>,
    last_activity: Instant,
}

impl Server {
    fn write(&mut self, origin: u64, envelope: Envelope) {
        if let Some(writer) = self.writers.get_mut(&origin) {
            let _ = writer.write_envelope(&envelope);
        }
    }

    fn reply(&mut self, origin: u64, kind: &str, reply_to: String, payload: Value) {
        self.write(origin, Envelope::event(kind, Some(reply_to), payload));
    }

    fn remember(&mut self, job_id: &str, state: State) {
        self.history.push_back((job_id.to_string(), state));
        while self.history.len() > 64 {
            self.history.pop_front();
        }
    }

    fn known_state(&self, job_id: &str) -> Option<State> {
        self.history
            .iter()
            .rev()
            .find(|(id, _)| id == job_id)
            .map(|(_, state)| *state)
    }

    fn status_payload(&self) -> Value {
        let (worker_state, active_job) = match &self.active {
            Some((job, state)) => (
                "busy",
                json!({
                    "job_id": job.id,
                    "state": state.as_str(),
                    "terminal": state.is_terminal(),
                }),
            ),
            None => ("ready", Value::Null),
        };
        json!({
            "worker_id": self.worker_id,
            "pid": std::process::id(),
            "worker_name": crate::COMPONENT_NAME,
            "worker_version": crate::CLI_VERSION,
            "protocol_version": PROTOCOL_VERSION,
            "backend_version": BACKEND_VERSION,
            "backend_revision": BACKEND_REVISION,
            "worker_state": worker_state,
            "active_model": self.active_model,
            "device": self.device.as_str(),
            "active_job": active_job,
            "queue_length": self.queue.len(),
            "queue_capacity": self.max_queue,
            "playback_state": self.playback_state,
            "memory_megabytes": Value::Null,
        })
    }

    fn start(&mut self, job: Job, prepared: Prepared) {
        self.active = Some((job.clone(), State::Accepted));
        self.last_activity = Instant::now();
        let run = JobRun {
            job: job.clone(),
            prepared,
        };
        let _ = self.job_tx.send(JobCommand::Run(Box::new(run)));
    }

    fn pump(&mut self) {
        if self.active.is_some() {
            return;
        }
        while let Some(job) = self.queue.pop_front() {
            match prepare(&self.settings, &job.payload) {
                Ok(prepared) => {
                    self.start(job, prepared);
                    return;
                }
                Err(error) => {
                    let payload = json!({
                        "job_id": job.id,
                        "error": failure(error.code(), error.message.clone(), error.details.clone()),
                    });
                    self.reply(job.origin, "failed", job.request_id.clone(), payload);
                    self.remember(&job.id, State::Failed);
                }
            }
        }
    }

    fn handle_synthesize(&mut self, origin: u64, envelope: &Envelope) {
        let prepared = match prepare(&self.settings, &envelope.payload) {
            Ok(prepared) => prepared,
            Err(error) => {
                let payload = json!({
                    "job_id": Value::Null,
                    "error": failure(error.code(), error.message.clone(), error.details.clone()),
                });
                self.reply(origin, "failed", envelope.id.clone(), payload);
                return;
            }
        };
        let job = Job::new(envelope.id.clone(), origin, envelope.payload.clone());
        if self.active.is_some() {
            if self.queue.len() >= self.max_queue {
                let payload = json!({
                    "job_id": job.id,
                    "error": failure(
                        Code::QueueFull,
                        format!("the queue holds {} job(s); retry when one finishes", self.max_queue),
                        json!({ "max_queue": self.max_queue }),
                    ),
                });
                self.reply(origin, "failed", envelope.id.clone(), payload);
                self.remember(&job.id, State::Failed);
                return;
            }
            let position = self.queue.len() + 1;
            self.queue.push_back(job.clone());
            self.reply(
                origin,
                "queued",
                envelope.id.clone(),
                json!({ "job_id": job.id, "state": State::Queued.as_str(), "queue_position": position }),
            );
            self.remember(&job.id, State::Queued);
            return;
        }
        self.start(job.clone(), prepared);
        self.reply(
            origin,
            "accepted",
            envelope.id.clone(),
            json!({ "job_id": job.id, "state": State::Accepted.as_str() }),
        );
        self.remember(&job.id, State::Accepted);
    }

    fn handle_cancel(&mut self, origin: u64, envelope: &Envelope) {
        let job_id = match envelope.payload.get("job_id").and_then(Value::as_str) {
            Some(job_id) if !job_id.is_empty() => job_id.to_string(),
            _ => {
                let payload = json!({
                    "error": failure(Code::InvalidArgument, "payload.job_id is required", json!({})),
                });
                self.reply(origin, "failed", envelope.id.clone(), payload);
                return;
            }
        };
        if let Some((job, state)) = &mut self.active {
            if job.id == job_id {
                job.cancel.store(true, Ordering::SeqCst);
                *state = State::Cancelling;
                self.reply(
                    origin,
                    "cancelled",
                    envelope.id.clone(),
                    json!({ "job_id": job_id, "state": State::Cancelling.as_str(), "cancelled": false }),
                );
                return;
            }
        }
        if let Some(index) = self.queue.iter().position(|job| job.id == job_id) {
            if let Some(job) = self.queue.remove(index) {
                self.reply(
                    origin,
                    "cancelled",
                    envelope.id.clone(),
                    json!({ "job_id": job_id, "state": State::Cancelled.as_str(), "cancelled": true }),
                );
                self.reply(
                    job.origin,
                    "cancelled",
                    job.request_id.clone(),
                    json!({ "job_id": job.id, "state": State::Cancelled.as_str() }),
                );
                self.remember(&job_id, State::Cancelled);
                return;
            }
        }
        // Cancellation is idempotent: an unknown or finished job reports its
        // last known state instead of failing.
        let state = self.known_state(&job_id);
        self.reply(
            origin,
            "cancelled",
            envelope.id.clone(),
            json!({
                "job_id": job_id,
                "state": state.map(State::as_str).unwrap_or("unknown"),
                "cancelled": matches!(state, Some(State::Cancelled)),
            }),
        );
    }

    fn handle_list_devices(&mut self, origin: u64, envelope: &Envelope) {
        let inference: Vec<Value> = ["auto", "cpu", "metal"]
            .iter()
            .map(|name| {
                let available = DeviceSpec::parse(name)
                    .map(|spec| spec.resolve().is_ok())
                    .unwrap_or(false);
                json!({ "name": name, "available": available })
            })
            .collect();
        let audio_devices = audio::output_devices().unwrap_or_default();
        self.reply(
            origin,
            "device_list",
            envelope.id.clone(),
            json!({ "inference": inference, "audio": audio_devices }),
        );
    }

    fn handle_list_voices(&mut self, origin: u64, envelope: &Envelope) {
        let voices: Vec<Value> = registry::SPEAKERS
            .iter()
            .map(|speaker| json!({
                "id": speaker.id,
                "name": speaker.name,
                "language": speaker.native_language,
            }))
            .collect();
        let modes: Vec<Value> = [
            Mode::CustomVoice,
            Mode::VoiceDesign,
            Mode::VoiceCloneIcl,
            Mode::VoiceCloneXVector,
        ]
        .iter()
        .map(|mode| json!({ "id": mode.as_str() }))
        .collect();
        self.reply(
            origin,
            "voice_list",
            envelope.id.clone(),
            json!({ "speakers": voices, "modes": modes, "languages": registry::language_names() }),
        );
    }

    fn handle(&mut self, origin: u64, envelope: Envelope) -> bool {
        self.last_activity = Instant::now();
        match envelope.kind.as_str() {
            "hello" => {
                let compatible = envelope
                    .payload
                    .get("supported_protocol_versions")
                    .and_then(Value::as_array)
                    .map(|versions| {
                        versions
                            .iter()
                            .any(|value| value.as_u64() == Some(u64::from(PROTOCOL_VERSION)))
                    })
                    .unwrap_or(true);
                if !compatible {
                    let fault = Fault::new(
                        true,
                        Some(envelope.id.clone()),
                        Code::ProtocolVersionUnsupported,
                        "no common protocol version",
                    );
                    self.write(origin, fault.reply());
                    return false;
                }
                self.reply(
                    origin,
                    "hello",
                    envelope.id.clone(),
                    json!({
                        "worker_name": crate::COMPONENT_NAME,
                        "worker_version": crate::CLI_VERSION,
                        "backend_version": BACKEND_VERSION,
                        "backend_revision": BACKEND_REVISION,
                        "supported_protocol_versions": [PROTOCOL_VERSION],
                        "selected_protocol_version": PROTOCOL_VERSION,
                        "features": FEATURES,
                    }),
                );
            }
            "ping" => self.reply(origin, "pong", envelope.id.clone(), json!({})),
            "synthesize" => self.handle_synthesize(origin, &envelope),
            "cancel" => self.handle_cancel(origin, &envelope),
            "status" => {
                let payload = self.status_payload();
                self.reply(origin, "status", envelope.id.clone(), payload);
            }
            "load_model" => {
                let model = envelope
                    .payload
                    .get("model")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if model.is_empty() {
                    let payload = json!({
                        "error": failure(Code::InvalidArgument, "payload.model is required", json!({})),
                    });
                    self.reply(origin, "failed", envelope.id.clone(), payload);
                } else {
                    let _ = self.job_tx.send(JobCommand::Load {
                        origin,
                        request_id: envelope.id.clone(),
                        model,
                    });
                }
            }
            "unload_model" => {
                let _ = self.job_tx.send(JobCommand::Unload {
                    origin,
                    request_id: envelope.id.clone(),
                });
            }
            "list_models" => {
                let models = models::all_status(&self.settings);
                self.reply(
                    origin,
                    "model_list",
                    envelope.id.clone(),
                    json!({ "models": models }),
                );
            }
            "inspect_model" => {
                let model = envelope
                    .payload
                    .get("model")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let verify = envelope
                    .payload
                    .get("verify")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                match models::inspect(&self.settings, &model, verify) {
                    Ok(info) => self.reply(origin, "model_info", envelope.id.clone(), info),
                    Err(error) => {
                        let payload = json!({
                            "error": failure(error.code(), error.message.clone(), error.details.clone()),
                        });
                        self.reply(origin, "failed", envelope.id.clone(), payload);
                    }
                }
            }
            "list_voices" => self.handle_list_voices(origin, &envelope),
            "list_devices" => self.handle_list_devices(origin, &envelope),
            "play" | "stop_playback" => {
                let payload = json!({
                    "error": failure(
                        Code::UnsupportedOperation,
                        "playback messages are not supported; set \"playback\": true in a synthesize request",
                        json!({}),
                    ),
                });
                self.reply(origin, "failed", envelope.id.clone(), payload);
            }
            "shutdown" => {
                self.reply(origin, "shutdown_complete", envelope.id.clone(), json!({}));
                return false;
            }
            other => {
                let payload = json!({
                    "error": failure(
                        Code::ProtocolError,
                        format!("unknown message type '{other}'"),
                        json!({}),
                    ),
                });
                self.reply(origin, "protocol_error", envelope.id.clone(), payload);
            }
        }
        true
    }
}

fn run(mut server: Server, rx: Receiver<Incoming>) -> i32 {
    let idle = server.idle_timeout;
    loop {
        let message = if idle.is_zero() {
            match rx.recv() {
                Ok(message) => message,
                Err(_) => break,
            }
        } else {
            let remaining = idle.saturating_sub(server.last_activity.elapsed());
            if remaining.is_zero() {
                server.reporter.info("worker idle timeout reached; shutting down");
                break;
            }
            match rx.recv_timeout(remaining) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => {
                    if server.active.is_none() && server.queue.is_empty() {
                        server.reporter.info("worker idle timeout reached; shutting down");
                        break;
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        };
        match message {
            Incoming::Request { origin, envelope } => {
                if !server.handle(origin, envelope) {
                    break;
                }
            }
            Incoming::Fault { origin, fault } => {
                let fatal = fault.fatal;
                server.write(origin, fault.reply());
                if fatal {
                    break;
                }
            }
            Incoming::Event { origin, envelope } => server.write(origin, envelope),
            Incoming::Opened { origin, writer } => {
                server.writers.insert(origin, writer);
            }
            Incoming::Eof { origin } => {
                server.writers.remove(&origin);
                if let Some((job, _)) = &server.active {
                    if job.origin == origin {
                        job.cancel.store(true, Ordering::SeqCst);
                    }
                }
                if origin == 0 {
                    break;
                }
            }
            Incoming::Model(name) => {
                server.active_model = name;
            }
            Incoming::Stage { job_id, state } => {
                if let Some((job, current)) = &mut server.active {
                    if job.id == job_id {
                        *current = state;
                    }
                }
                server.playback_state = if state == State::Playing {
                    "playing"
                } else {
                    "idle"
                };
            }
            Incoming::Finished { job, state } => {
                server.remember(&job.id, state);
                server.active = None;
                server.playback_state = "idle";
                server.pump();
            }
        }
    }
    0
}

// ------------------------------------------------------------ entry points

/// Removes the control socket when the worker exits.
struct SocketGuard {
    path: PathBuf,
}

impl Drop for SocketGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Records the running worker so `status` and `cancel` can find it.
///
/// One state file per cache directory means the last started worker is the
/// discoverable one, so removal is ownership-checked: a worker that exits must
/// not delete the record of a worker that replaced it.
struct StateFile {
    path: PathBuf,
    worker_id: String,
}

impl StateFile {
    fn write(settings: &Settings, socket: &Path, worker_id: &str) -> Result<Self> {
        let path = settings.home.join("worker.json");
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                AppError::new(
                    Code::FileWriteFailed,
                    format!("cannot create '{}': {error}", parent.display()),
                )
            })?;
        }
        let body = json!({
            "schema": 1,
            "protocol": PROTOCOL_VERSION,
            "worker_name": crate::COMPONENT_NAME,
            "worker_version": crate::CLI_VERSION,
            "backend_version": BACKEND_VERSION,
            "worker_id": worker_id,
            "pid": std::process::id(),
            "transport": "socket",
            "socket": socket.display().to_string(),
            "started_at": timestamp(),
        });
        let text = serde_json::to_string_pretty(&body)
            .map_err(|error| AppError::new(Code::InternalError, error.to_string()))?;
        // Written through a temporary file and renamed so a client never reads
        // a half-written state file.
        let staging = path.with_extension("json.tmp");
        std::fs::write(&staging, format!("{text}\n")).map_err(|error| {
            AppError::new(
                Code::FileWriteFailed,
                format!("cannot write '{}': {error}", path.display()),
            )
        })?;
        restrict_permissions(&staging);
        std::fs::rename(&staging, &path).map_err(|error| {
            let _ = std::fs::remove_file(&staging);
            AppError::new(
                Code::FileWriteFailed,
                format!("cannot publish '{}': {error}", path.display()),
            )
        })?;
        Ok(Self {
            path,
            worker_id: worker_id.to_string(),
        })
    }
}

impl Drop for StateFile {
    fn drop(&mut self) {
        let ours = std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|value| value.get("worker_id").and_then(Value::as_str).map(str::to_string))
            .map(|recorded| recorded == self.worker_id)
            .unwrap_or(false);
        if ours {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) {}

fn worker_device(args: &ServeArgs, settings: &Settings) -> Result<DeviceSpec> {
    match DeviceSpec::parse(&args.device) {
        Ok(device) => Ok(device),
        Err(error) => {
            // `auto` is the documented default; fall back to the configured
            // device only when the caller did not name one explicitly.
            let configured = settings.default_device();
            if args.device.eq_ignore_ascii_case("auto") && !configured.is_empty() {
                DeviceSpec::parse(&configured)
            } else {
                Err(error)
            }
        }
    }
}

fn server_for(
    settings: &Settings,
    reporter: &Reporter,
    device: DeviceSpec,
    max_queue: usize,
    idle_timeout: Duration,
    job_tx: Sender<JobCommand>,
) -> Server {
    Server {
        settings: settings.clone(),
        reporter: Reporter::new(reporter.quiet, reporter.json, reporter.level),
        device,
        max_queue,
        idle_timeout,
        worker_id: message_id("worker"),
        writers: HashMap::new(),
        queue: VecDeque::new(),
        active: None,
        active_model: None,
        playback_state: "idle",
        history: VecDeque::new(),
        job_tx,
        last_activity: Instant::now(),
    }
}

/// Run the worker until it shuts down.
pub fn serve(settings: &Settings, args: &ServeArgs, reporter: &Reporter) -> Result<i32> {
    settings.ensure_dirs()?;
    let playback = !args.no_playback;
    let device = worker_device(args, settings)?;
    let max_queue = args.max_queue.unwrap_or(DEFAULT_MAX_QUEUE);
    if max_queue == 0 {
        return Err(AppError::new(
            Code::InvalidArgument,
            "--max-queue must be at least 1",
        ));
    }
    if !args.idle_timeout.is_finite() || args.idle_timeout < 0.0 {
        return Err(AppError::new(
            Code::InvalidArgument,
            "--idle-timeout must be zero or a positive number of seconds",
        ));
    }
    let idle_timeout = Duration::from_secs_f64(args.idle_timeout);
    let model = args
        .model
        .clone()
        .filter(|model| !model.trim().is_empty());
    // clap rejects `--stdio` together with `--socket`, so a socket path always
    // means the socket transport; `--stdio` only names the default explicitly.
    let socket = match (&args.socket, args.stdio) {
        (Some(path), false) => Some(path.clone()),
        _ => None,
    };
    match &socket {
        None => serve_stdio(settings, reporter, device, playback, max_queue, idle_timeout, model),
        Some(path) => {
            #[cfg(unix)]
            {
                serve_socket(
                    settings,
                    reporter,
                    device,
                    playback,
                    max_queue,
                    idle_timeout,
                    path,
                    model,
                )
            }
            #[cfg(not(unix))]
            {
                let _ = path;
                Err(AppError::new(
                    Code::UnsupportedOperation,
                    "worker control sockets are not available on Windows; run 'serve' with stdin/stdout",
                ))
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn serve_stdio(
    settings: &Settings,
    reporter: &Reporter,
    device: DeviceSpec,
    playback: bool,
    max_queue: usize,
    idle_timeout: Duration,
    model: Option<String>,
) -> Result<i32> {
    let (tx, rx) = mpsc::channel::<Incoming>();
    let (job_tx, job_rx) = mpsc::channel::<JobCommand>();
    let inference = {
        let tx = tx.clone();
        let settings = settings.clone();
        let device = device.clone();
        std::thread::Builder::new()
            .name("qwen3-tts-inference".to_string())
            .spawn(move || inference_loop(job_rx, tx, settings, device, playback))
            .map_err(|error| {
                AppError::new(
                    Code::WorkerCrashed,
                    format!("cannot start the inference thread: {error}"),
                )
            })?
    };
    let reader = {
        let tx = tx.clone();
        std::thread::Builder::new()
            .name("qwen3-tts-control".to_string())
            .spawn(move || pump_reader(BufReader::new(std::io::stdin()), 0, tx))
            .map_err(|error| {
                AppError::new(
                    Code::WorkerCrashed,
                    format!("cannot start the control thread: {error}"),
                )
            })?
    };
    let mut server = server_for(settings, reporter, device, max_queue, idle_timeout, job_tx);
    server.writers.insert(0, Box::new(StdioChannel));
    if let Some(model) = model {
        let _ = server.job_tx.send(JobCommand::Preload { model });
    }
    reporter.info(format!(
        "worker {} ready on stdin/stdout (protocol {PROTOCOL_VERSION}, device {})",
        server.worker_id,
        server.device.as_str()
    ));
    let code = run(server, rx);
    drop(reader);
    drop(inference);
    Ok(code)
}

#[cfg(unix)]
#[allow(clippy::too_many_arguments)]
fn serve_socket(
    settings: &Settings,
    reporter: &Reporter,
    device: DeviceSpec,
    playback: bool,
    max_queue: usize,
    idle_timeout: Duration,
    path: &Path,
    model: Option<String>,
) -> Result<i32> {
    use std::os::unix::fs::FileTypeExt;
    use std::os::unix::net::UnixListener;

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|error| {
                AppError::new(
                    Code::FileWriteFailed,
                    format!("cannot create '{}': {error}", parent.display()),
                )
            })?;
        }
    }
    if path.exists() {
        // A leftover socket from a crashed worker would otherwise make bind
        // fail for the rest of the day.
        let stale = std::fs::metadata(path)
            .map(|metadata| metadata.file_type().is_socket())
            .unwrap_or(false);
        if stale {
            let _ = std::fs::remove_file(path);
        } else {
            return Err(AppError::new(
                Code::FileWriteFailed,
                format!(
                    "'{}' already exists and is not a control socket",
                    path.display()
                ),
            ));
        }
    }
    let (tx, rx) = mpsc::channel::<Incoming>();
    let (job_tx, job_rx) = mpsc::channel::<JobCommand>();
    let _inference = {
        let tx = tx.clone();
        let settings = settings.clone();
        let device = device.clone();
        std::thread::Builder::new()
            .name("qwen3-tts-inference".to_string())
            .spawn(move || inference_loop(job_rx, tx, settings, device, playback))
            .map_err(|error| {
                AppError::new(
                    Code::WorkerCrashed,
                    format!("cannot start the inference thread: {error}"),
                )
            })?
    };
    let server = server_for(
        settings,
        reporter,
        device,
        max_queue,
        idle_timeout,
        job_tx.clone(),
    );
    // Publish the state file before the socket is reachable, so a client that
    // finds the socket always finds the worker it belongs to.
    let state = StateFile::write(settings, path, &server.worker_id)?;
    let listener = UnixListener::bind(path).map_err(|error| {
        AppError::new(
            Code::FileWriteFailed,
            format!("cannot listen on '{}': {error}", path.display()),
        )
    })?;
    let guard = SocketGuard {
        path: path.to_path_buf(),
    };
    if let Some(model) = model {
        let _ = server.job_tx.send(JobCommand::Preload { model });
    }
    let accept = {
        let tx = tx.clone();
        std::thread::Builder::new()
            .name("qwen3-tts-accept".to_string())
            .spawn(move || {
                let mut next = 1u64;
                for stream in listener.incoming() {
                    match stream {
                        Ok(stream) => {
                            let origin = next;
                            next += 1;
                            let writer = match stream.try_clone() {
                                Ok(clone) => UnixChannel(clone),
                                Err(_) => continue,
                            };
                            if tx
                                .send(Incoming::Opened {
                                    origin,
                                    writer: Box::new(writer),
                                })
                                .is_err()
                            {
                                return;
                            }
                            let tx = tx.clone();
                            let _ = std::thread::Builder::new()
                                .name(format!("qwen3-tts-conn-{origin}"))
                                .spawn(move || {
                                    pump_reader(BufReader::new(stream), origin, tx)
                                });
                        }
                        Err(_) => return,
                    }
                }
            })
            .map_err(|error| {
                AppError::new(
                    Code::WorkerCrashed,
                    format!("cannot start the accept thread: {error}"),
                )
            })?
    };
    reporter.info(format!(
        "worker {} listening on {} (protocol {PROTOCOL_VERSION}, device {})",
        server.worker_id,
        path.display(),
        server.device.as_str()
    ));
    let code = run(server, rx);
    drop(guard);
    drop(state);
    drop(accept);
    Ok(code)
}

// ------------------------------------------------------------ control client

fn read_state(settings: &Settings) -> Result<Value> {
    let path = settings.home.join("worker.json");
    let text = std::fs::read_to_string(&path).map_err(|error| {
        let message = if error.kind() == std::io::ErrorKind::NotFound {
            format!(
                "no worker is running: no state file at '{}'; start one with 'qwen3-tts serve --socket PATH'",
                path.display()
            )
        } else {
            format!("cannot read the worker state file '{}': {error}", path.display())
        };
        AppError::new(Code::WorkerNotRunning, message)
    })?;
    serde_json::from_str(&text).map_err(|error| {
        AppError::new(
            Code::WorkerNotRunning,
            format!("the worker state file '{}' is unreadable: {error}", path.display()),
        )
    })
}

#[cfg(unix)]
fn exchange(settings: &Settings, kind: &str, payload: Value) -> Result<(String, Value)> {
    use std::os::unix::net::UnixStream;

    let state = read_state(settings)?;
    let socket = state
        .get("socket")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            AppError::new(
                Code::UnsupportedOperation,
                "the running worker does not listen on a control socket; it was started with --stdio",
            )
        })?
        .to_string();
    let mut stream = UnixStream::connect(&socket).map_err(|error| {
        AppError::new(
            Code::WorkerNotRunning,
            format!("cannot reach the worker at '{socket}': {error}"),
        )
    })?;
    stream
        .set_read_timeout(Some(Duration::from_secs(120)))
        .map_err(|error| AppError::new(Code::WorkerNotRunning, error.to_string()))?;
    let hello = Envelope::request(
        "hello",
        json!({
            "client_name": "qwen3-tts-cli",
            "client_version": crate::CLI_VERSION,
            "supported_protocol_versions": [PROTOCOL_VERSION],
            "features": FEATURES,
        }),
    );
    write_request(&mut stream, &hello)?;
    let reply = await_reply(&mut stream, &hello.id)?;
    if reply.kind == "failed" || reply.kind == "protocol_error" {
        return Err(error_from(&reply.payload));
    }
    let request = Envelope::request(kind, payload);
    write_request(&mut stream, &request)?;
    let reply = await_reply(&mut stream, &request.id)?;
    if reply.kind == "failed" || reply.kind == "protocol_error" {
        return Err(error_from(&reply.payload));
    }
    Ok((reply.kind, reply.payload))
}

#[cfg(unix)]
fn write_request(stream: &mut std::os::unix::net::UnixStream, envelope: &Envelope) -> Result<()> {
    stream
        .write_all(envelope.line().as_bytes())
        .and_then(|_| stream.flush())
        .map_err(|error| {
            AppError::new(
                Code::WorkerNotRunning,
                format!("cannot write to the worker: {error}"),
            )
        })
}

#[cfg(unix)]
fn await_reply(
    stream: &mut std::os::unix::net::UnixStream,
    id: &str,
) -> Result<Envelope> {
    let mut reader = BufReader::new(stream.try_clone().map_err(|error| {
        AppError::new(Code::WorkerNotRunning, error.to_string())
    })?);
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line).map_err(|error| {
            AppError::new(
                Code::WorkerNotRunning,
                format!("cannot read from the worker: {error}"),
            )
        })?;
        if read == 0 {
            return Err(AppError::new(
                Code::WorkerNotRunning,
                "the worker closed the control connection",
            ));
        }
        if line.trim().is_empty() {
            continue;
        }
        let envelope = parse_message(line.trim_end_matches(['\r', '\n']), false).map_err(|fault| {
            AppError::new(fault.code, fault.message)
        })?;
        if envelope.reply_to.as_deref() == Some(id) || envelope.kind == "protocol_error" {
            return Ok(envelope);
        }
    }
}

fn error_from(payload: &Value) -> AppError {
    let error = payload.get("error").cloned().unwrap_or(Value::Null);
    let code = error
        .get("code")
        .and_then(Value::as_str)
        .and_then(Code::parse)
        .unwrap_or(Code::ProtocolError);
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("the worker reported an error")
        .to_string();
    let details = error.get("details").cloned().unwrap_or(json!({}));
    let mut app = AppError::new(code, message);
    app.details = details;
    app
}

/// `qwen3-tts status` (`DESIGN.md` section 7.13).
pub fn status(settings: &Settings, json: bool) -> Result<i32> {
    let (_, payload) = control_status(settings)?;
    if json {
        let mut body = payload.clone();
        if let Some(object) = body.as_object_mut() {
            object.insert("success".to_string(), json!(true));
            object.insert("protocol".to_string(), json!(PROTOCOL));
            object.insert("command".to_string(), json!("status"));
        }
        println!("{}", serde_json::to_string(&body).unwrap_or_default());
        return Ok(0);
    }
    let text = |key: &str| payload.get(key).map(display_value).unwrap_or_default();
    println!("worker: {}", text("worker_id"));
    println!("pid: {}", text("pid"));
    println!("version: {}", text("worker_version"));
    println!("backend: {}", text("backend_version"));
    println!("state: {}", text("worker_state"));
    println!("model: {}", text("active_model"));
    println!("device: {}", text("device"));
    println!("queue: {}", text("queue_length"));
    println!("playback: {}", text("playback_state"));
    if let Some(job) = payload.get("active_job").filter(|job| job.is_object()) {
        println!(
            "job: {} ({})",
            display_value(&job["job_id"]),
            display_value(&job["state"])
        );
    }
    Ok(0)
}

/// `qwen3-tts cancel JOB_ID` (`DESIGN.md` section 7.14).
pub fn cancel(settings: &Settings, job_id: &str, json: bool) -> Result<i32> {
    if job_id.trim().is_empty() {
        return Err(AppError::new(
            Code::InvalidArgument,
            "JOB_ID must not be empty",
        ));
    }
    let (_, payload) = control_cancel(settings, job_id)?;
    if json {
        let mut body = payload.clone();
        if let Some(object) = body.as_object_mut() {
            object.insert("success".to_string(), json!(true));
            object.insert("protocol".to_string(), json!(PROTOCOL));
            object.insert("command".to_string(), json!("cancel"));
        }
        println!("{}", serde_json::to_string(&body).unwrap_or_default());
        return Ok(0);
    }
    println!(
        "{}: {}",
        display_value(&payload["job_id"]),
        display_value(&payload["state"])
    );
    Ok(0)
}

fn display_value(value: &Value) -> String {
    match value {
        Value::Null => "none".to_string(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

#[cfg(unix)]
fn control_status(settings: &Settings) -> Result<(String, Value)> {
    exchange(settings, "status", json!({}))
}

#[cfg(unix)]
fn control_cancel(settings: &Settings, job_id: &str) -> Result<(String, Value)> {
    exchange(settings, "cancel", json!({ "job_id": job_id }))
}

#[cfg(not(unix))]
fn control_status(_settings: &Settings) -> Result<(String, Value)> {
    Err(AppError::new(
        Code::UnsupportedOperation,
        "worker control is not available on Windows; run the worker with stdin/stdout",
    ))
}

#[cfg(not(unix))]
fn control_cancel(_settings: &Settings, _job_id: &str) -> Result<(String, Value)> {
    Err(AppError::new(
        Code::UnsupportedOperation,
        "worker control is not available on Windows; run the worker with stdin/stdout",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_settings() -> (Settings, PathBuf) {
        let root = std::env::temp_dir().join(format!("qwen3-tts-worker-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp root");
        let settings = Settings::load(None, Some(&root)).expect("settings");
        (settings, root)
    }

    fn request(kind: &str, id: &str, payload: Value) -> String {
        json!({
            "protocol": PROTOCOL_ID,
            "protocol_version": PROTOCOL_VERSION,
            "type": kind,
            "id": id,
            "timestamp": "2026-01-01T00:00:00Z",
            "payload": payload,
        })
        .to_string()
    }

    #[test]
    fn parses_a_well_formed_request() {
        let line = request("synthesize", "abc", json!({ "text": "hello" }));
        let envelope = parse_envelope(&line).expect("valid");
        assert_eq!(envelope.kind, "synthesize");
        assert_eq!(envelope.id, "abc");
        assert_eq!(envelope.protocol, PROTOCOL_ID);
        assert_eq!(envelope.protocol_version, PROTOCOL_VERSION);
        assert_eq!(envelope.payload["text"], "hello");
        assert!(envelope.reply_to.is_none());
    }

    #[test]
    fn a_missing_timestamp_is_not_an_error() {
        let line = json!({
            "protocol": PROTOCOL_ID,
            "protocol_version": 1,
            "type": "ping",
            "id": "p",
        })
        .to_string();
        let envelope = parse_envelope(&line).expect("valid");
        assert!(!envelope.timestamp.is_empty());
        assert_eq!(envelope.payload, json!({}));
    }

    #[test]
    fn rejects_a_foreign_protocol_without_ending_the_connection() {
        let line = json!({ "protocol": "other", "protocol_version": 1, "type": "ping", "id": "p" })
            .to_string();
        let fault = parse_envelope(&line).expect_err("unknown protocol");
        assert!(!fault.fatal);
        assert_eq!(fault.code, Code::ProtocolError);
        assert_eq!(fault.reply_to.as_deref(), Some("p"));
    }

    #[test]
    fn an_unsupported_protocol_version_is_fatal() {
        let line = json!({ "protocol": PROTOCOL_ID, "protocol_version": 2, "type": "ping", "id": "p" })
            .to_string();
        let fault = parse_envelope(&line).expect_err("unsupported version");
        assert!(fault.fatal);
        assert_eq!(fault.code, Code::ProtocolVersionUnsupported);
        assert_eq!(fault.reply().kind, "protocol_error");
    }

    #[test]
    fn rejects_unknown_types_and_oversized_messages() {
        let line = request("teleport", "p", json!({}));
        let fault = parse_envelope(&line).expect_err("unknown type");
        assert!(!fault.fatal);
        assert_eq!(fault.code, Code::ProtocolError);

        let huge = format!("{}{}", " ".repeat(MAX_MESSAGE_BYTES), request("ping", "p", json!({})));
        let fault = parse_envelope(&huge).expect_err("oversized");
        assert_eq!(fault.code, Code::ProtocolError);
    }

    #[test]
    fn rejects_malformed_framing_and_payloads() {
        for line in ["", "{", "[]", "null"] {
            assert!(parse_envelope(line).is_err(), "accepted {line:?}");
        }
        let line = json!({
            "protocol": PROTOCOL_ID,
            "protocol_version": 1,
            "type": "ping",
            "payload": [1, 2],
        })
        .to_string();
        assert_eq!(parse_envelope(&line).expect_err("missing id").code, Code::ProtocolError);
        let line = request("ping", "p", json!(null));
        assert_eq!(parse_envelope(&line).expect("null payload").payload, json!({}));
    }

    #[test]
    fn serializes_one_json_object_per_line() {
        let envelope = Envelope::event("completed", Some("req".to_string()), json!({ "ok": true }));
        let line = envelope.line();
        assert!(line.ends_with('\n'));
        assert_eq!(line.matches('\n').count(), 1);
        let parsed: Value = serde_json::from_str(line.trim_end()).expect("json");
        assert_eq!(parsed["type"], "completed");
        assert_eq!(parsed["protocol"], PROTOCOL_ID);
        assert_eq!(parsed["protocol_version"], 1);
        assert_eq!(parsed["reply_to"], "req");
    }

    #[test]
    fn terminal_and_progress_states_match_the_design() {
        assert!(State::Completed.is_terminal());
        assert!(State::Cancelled.is_terminal());
        assert!(State::Failed.is_terminal());
        for state in [
            State::Accepted,
            State::Queued,
            State::LoadingModel,
            State::Preparing,
            State::Generating,
            State::Decoding,
            State::Encoding,
            State::Playing,
            State::Cancelling,
        ] {
            assert!(!state.is_terminal(), "{} must not be terminal", state.as_str());
        }
        assert_eq!(State::Generating.progress_stage(), Some("generating"));
        assert_eq!(State::Preparing.progress_stage(), Some("preparing_input"));
        assert_eq!(State::Completed.progress_stage(), None);
        assert_eq!(State::Queued.as_str(), "queued");
        assert_eq!(State::LoadingModel.as_str(), "loading_model");
    }

    #[test]
    fn every_stable_code_round_trips() {
        for code in crate::error::CODES {
            assert_eq!(Code::parse(code.as_str()), Some(code), "{}", code.as_str());
        }
        assert_eq!(Code::parse("NOT_A_CODE"), None);
        assert_eq!(Code::UnsupportedOperation.exit_status(), 13);
        assert_eq!(Code::ProtocolVersionUnsupported.exit_status(), 9);
        assert_eq!(Code::QueueFull.exit_status(), 9);
    }

    #[test]
    fn rejects_a_synthesis_request_without_text() {
        let (settings, root) = temp_settings();
        for payload in [json!({}), json!({ "text": "" }), json!({ "text": "   " }), json!({ "text": 5 })] {
            let error = prepare(&settings, &payload).expect_err("text is required");
            assert_eq!(error.code(), Code::InvalidArgument, "{payload}");
            assert!(error.message().contains("text"), "{}", error.message());
        }
        let error = prepare(&settings, &json!({ "text": "hi" })).expect_err("language is required");
        assert_eq!(error.code(), Code::InvalidArgument);
        assert!(error.message().contains("language"), "{}", error.message());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn rejects_an_unsupported_language_before_queueing() {
        let (settings, root) = temp_settings();
        let error = prepare(&settings, &json!({ "text": "hi", "language": "Klingon" }))
            .expect_err("unsupported language");
        assert_eq!(error.code(), Code::UnsupportedLanguage);
        assert!(error.message().contains("Klingon"), "{}", error.message());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn output_format_defaults_to_the_native_wav() {
        let format = format_from(&json!({})).expect("defaults");
        assert_eq!(format.sample_rate, NATIVE_SAMPLE_RATE);
        assert_eq!(format.channels, 1);
        assert_eq!(format.bit_depth, 16);
        let format = format_from(&json!({ "output": { "sample_rate": 48000, "bit_depth": 24 } }))
            .expect("explicit format");
        assert_eq!(format.sample_rate, 48000);
        assert_eq!(format.bit_depth, 24);
        let error = format_from(&json!({ "output": { "format": "mp3" } })).expect_err("mp3");
        assert_eq!(error.code(), Code::UnsupportedMode);
    }

    #[test]
    fn generation_options_are_validated() {
        let (settings, root) = temp_settings();
        let options = generation_from(&json!({}), &settings).expect("defaults");
        assert!(options.max_frames.is_none());
        let options = generation_from(
            &json!({ "generation": { "max_duration_seconds": 4.0, "temperature": 0.5 } }),
            &settings,
        )
        .expect("duration");
        assert_eq!(options.max_frames, Some(50));
        assert_eq!(options.temperature, Some(0.5));
        let error =
            generation_from(&json!({ "generation": { "temperature": 0.0 } }), &settings)
                .expect_err("temperature");
        assert_eq!(error.code(), Code::InvalidArgument);
        let error = generation_from(&json!({ "generation": { "top_k": 1.5 } }), &settings)
            .expect_err("top_k type");
        assert_eq!(error.code(), Code::InvalidArgument);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_missing_reference_audio_is_reported_before_queueing() {
        let payload = json!({ "reference_audio": { "path": "/nonexistent/reference.wav" } });
        let error = reference_from(&payload).expect_err("missing reference");
        assert_eq!(error.code(), Code::FileNotFound);
        let error = reference_from(&json!({ "reference_audio": { "mode": "icl" } }))
            .expect_err("missing path");
        assert_eq!(error.code(), Code::InvalidArgument);
        assert!(reference_from(&json!({ "reference_audio": null }))
            .expect("absent")
            .is_none());
    }

    #[test]
    fn an_empty_queue_capacity_is_rejected() {
        let (settings, root) = temp_settings();
        let args = crate::args::ServeArgs {
            stdio: true,
            socket: None,
            device: "cpu".to_string(),
            model: None,
            idle_timeout: 0.0,
            max_queue: Some(0),
            no_playback: true,
        };
        let reporter = Reporter::new(true, false, crate::output::LogLevel::Info);
        let error = serve(&settings, &args, &reporter).expect_err("zero capacity");
        assert_eq!(error.code(), Code::InvalidArgument);
        assert!(error.message().contains("--max-queue"));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn status_requires_a_reachable_worker() {
        let (settings, root) = temp_settings();
        let error = control_status(&settings).expect_err("no worker");
        // Discovery uses the POSIX control socket, so Windows reports the
        // unsupported operation for the same missing worker.
        #[cfg(unix)]
        {
            assert_eq!(error.code(), Code::WorkerNotRunning);
            assert!(error.message().contains("worker.json"), "{}", error.message());
        }
        #[cfg(not(unix))]
        assert_eq!(error.code(), Code::UnsupportedOperation);
        let error = cancel(&settings, "  ", false).expect_err("empty job id");
        assert_eq!(error.code(), Code::InvalidArgument);
        std::fs::remove_dir_all(root).ok();
    }
}
