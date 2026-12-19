//! Backend adapter.
//!
//! Everything the CLI knows about the pinned inference crate lives here
//! (`DESIGN.md` sections 4.3 and 6.3). No upstream type leaks into the CLI
//! contract, the JSON envelope or the 4D API.

use crate::error::{AppError, Code, Result};
use crate::registry::{self, Mode};
use std::path::Path;

pub const BACKEND_NAME: &str = "qwen3-tts-rs";
pub const BACKEND_VERSION: &str = "0.3.0";
pub const BACKEND_REVISION: &str = "711ceee07cad92673f86de8997bdf54c30caa49f";
pub const NATIVE_SAMPLE_RATE: u32 = 24_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceSpec {
    Auto,
    Cpu,
    Metal,
    Cuda(usize),
}

impl DeviceSpec {
    pub fn parse(value: &str) -> Result<Self> {
        let normalized = value.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "" | "auto" => Ok(DeviceSpec::Auto),
            "cpu" => Ok(DeviceSpec::Cpu),
            "metal" | "gpu" => Ok(DeviceSpec::Metal),
            "cuda" => Ok(DeviceSpec::Cuda(0)),
            other => match other.strip_prefix("cuda:") {
                Some(index) => index
                    .parse::<usize>()
                    .map(DeviceSpec::Cuda)
                    .map_err(|_| {
                        AppError::new(
                            Code::DeviceUnavailable,
                            format!("invalid CUDA device index '{}'", &other[5..]),
                        )
                    }),
                None => Err(AppError::new(
                    Code::DeviceUnavailable,
                    format!("unknown device '{value}'; supported: auto, cpu, metal, cuda, cuda:N"),
                )),
            },
        }
    }

    /// Resolve a specification to the device that will actually be used.
    pub fn resolve(&self) -> Result<String> {
        let resolved = match self {
            DeviceSpec::Auto => {
                let features = enabled_features();
                if features.contains(&"cuda") {
                    "cuda:0"
                } else if features.contains(&"metal") {
                    "metal"
                } else {
                    "cpu"
                }
            }
            DeviceSpec::Cpu => "cpu",
            DeviceSpec::Metal => {
                if !enabled_features().contains(&"metal") {
                    return Err(AppError::new(
                        Code::DeviceUnavailable,
                        "this build has no Metal support",
                    ));
                }
                "metal"
            }
            DeviceSpec::Cuda(index) => {
                if !enabled_features().contains(&"cuda") {
                    return Err(AppError::new(
                        Code::DeviceUnavailable,
                        "this build has no CUDA support",
                    ));
                }
                return Ok(format!("cuda:{index}"));
            }
        };
        Ok(resolved.to_string())
    }

    pub fn as_str(&self) -> String {
        match self {
            DeviceSpec::Auto => "auto".into(),
            DeviceSpec::Cpu => "cpu".into(),
            DeviceSpec::Metal => "metal".into(),
            DeviceSpec::Cuda(index) => format!("cuda:{index}"),
        }
    }
}

/// Compiled-in acceleration features, for `version --verbose` and `doctor`.
pub fn enabled_features() -> Vec<&'static str> {
    let mut features = vec!["cpu"];
    if cfg!(feature = "metal") {
        features.push("metal");
    }
    if cfg!(feature = "accelerate") {
        features.push("accelerate");
    }
    features
}

fn resolve_device(spec: &DeviceSpec) -> Result<(candle_core::Device, String)> {
    match spec {
        DeviceSpec::Cpu => Ok((candle_core::Device::Cpu, "cpu".into())),
        DeviceSpec::Metal => {
            if cfg!(feature = "metal") {
                let device = candle_core::Device::new_metal(0).map_err(|error| {
                    AppError::new(
                        Code::DeviceUnavailable,
                        format!("cannot initialize the Metal device: {error}"),
                    )
                })?;
                Ok((device, "metal".into()))
            } else {
                Err(AppError::new(
                    Code::DeviceUnavailable,
                    "this build has no Metal support; rebuild with --features metal",
                ))
            }
        }
        DeviceSpec::Cuda(index) => {
            Err(AppError::new(
                Code::DeviceUnavailable,
                format!(
                    "this build has no CUDA support; requested cuda:{index}"
                ),
            ))
        }
        DeviceSpec::Auto => match resolve_device(&DeviceSpec::Metal) {
            Ok(found) => Ok(found),
            Err(_) => Ok((candle_core::Device::Cpu, "cpu".into())),
        },
    }
}

pub struct LoadedModel {
    pub model: qwen3_tts::Qwen3TTS,
    pub device: String,
    pub variant: Option<registry::Variant>,
}

#[derive(Debug, Clone, Default)]
pub struct GenerationOptions {
    pub temperature: Option<f64>,
    pub top_k: Option<usize>,
    pub top_p: Option<f64>,
    pub repetition_penalty: Option<f64>,
    pub seed: Option<u64>,
    pub max_frames: Option<usize>,
    pub chunk_frames: Option<usize>,
}

impl GenerationOptions {
    fn to_backend(&self) -> qwen3_tts::SynthesisOptions {
        // Start from the pinned backend defaults and override only what the
        // caller asked for (`DESIGN.md` section 8.1).
        let mut options = qwen3_tts::SynthesisOptions::default();
        if let Some(value) = self.temperature {
            options.temperature = value;
        }
        if let Some(value) = self.top_k {
            options.top_k = value;
        }
        if let Some(value) = self.top_p {
            options.top_p = value;
        }
        if let Some(value) = self.repetition_penalty {
            options.repetition_penalty = value;
        }
        if let Some(value) = self.seed {
            options.seed = Some(value);
        }
        if let Some(value) = self.max_frames {
            options.max_length = value;
        }
        if let Some(value) = self.chunk_frames {
            options.chunk_frames = value;
        }
        options
    }

    pub fn validate(&self) -> Result<()> {
        if let Some(value) = self.temperature {
            if !value.is_finite() || value <= 0.0 || value > 10.0 {
                return Err(AppError::new(
                    Code::InvalidArgument,
                    format!("temperature must be a finite value in (0, 10]; got {value}"),
                ));
            }
        }
        if let Some(value) = self.top_p {
            if !value.is_finite() || value <= 0.0 || value > 1.0 {
                return Err(AppError::new(
                    Code::InvalidArgument,
                    format!("top-p must be a finite value in (0, 1]; got {value}"),
                ));
            }
        }
        if let Some(value) = self.repetition_penalty {
            if !value.is_finite() || value <= 0.0 {
                return Err(AppError::new(
                    Code::InvalidArgument,
                    format!("repetition penalty must be a finite positive value; got {value}"),
                ));
            }
        }
        if let Some(value) = self.top_k {
            if value == 0 {
                return Err(AppError::new(
                    Code::InvalidArgument,
                    "top-k must be a positive integer",
                ));
            }
        }
        if let Some(value) = self.max_frames {
            if value == 0 {
                return Err(AppError::new(
                    Code::InvalidArgument,
                    "max frames must be a positive integer",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct ReferenceAudio {
    pub path: std::path::PathBuf,
    pub transcript: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SynthesisRequest {
    pub mode: Mode,
    pub text: String,
    pub language: &'static str,
    pub speaker: Option<&'static str>,
    pub instruct: Option<String>,
    pub reference: Option<ReferenceAudio>,
    pub generation: GenerationOptions,
}

impl SynthesisRequest {
    /// Validate the model/mode combination before any inference starts
    /// (`DESIGN.md` section 5.6). Returns an `INVALID_ARGUMENT` error for a
    /// contradictory request and `UNSUPPORTED_*` for a valid request the model
    /// cannot serve.
    pub fn validate(&self, spec: Option<&registry::ModelSpec>) -> Result<()> {
        if self.text.trim().is_empty() {
            return Err(AppError::new(
                Code::InvalidArgument,
                "text must not be empty",
            ));
        }
        self.generation.validate()?;
        if let Some(reference) = &self.reference {
            if !reference.path.is_file() {
                return Err(AppError::new(
                    Code::FileNotFound,
                    format!(
                        "reference audio not found: {}",
                        reference.path.display()
                    ),
                ));
            }
        }
        match self.mode {
            Mode::CustomVoice => {
                if self.speaker.is_none() {
                    return Err(AppError::new(
                        Code::InvalidArgument,
                        "mode custom requires --speaker",
                    ));
                }
                if self.reference.is_some() {
                    return Err(AppError::new(
                        Code::InvalidArgument,
                        "--speaker and --ref-audio cannot be combined",
                    ));
                }
                if let Some(spec) = spec {
                    if spec.variant != registry::Variant::CustomVoice {
                        return Err(AppError::new(
                            Code::UnsupportedMode,
                            format!(
                                "model {} does not support preset speakers; use a CustomVoice model",
                                spec.id
                            ),
                        ));
                    }
                }
            }
            Mode::VoiceDesign => {
                if self.reference.is_some() {
                    return Err(AppError::new(
                        Code::InvalidArgument,
                        "--instruct mode cannot be combined with --ref-audio",
                    ));
                }
                if self.instruct.as_deref().unwrap_or("").trim().is_empty() {
                    return Err(AppError::new(
                        Code::InvalidArgument,
                        "mode design requires --instruct describing the voice",
                    ));
                }
                if let Some(spec) = spec {
                    if spec.variant != registry::Variant::VoiceDesign {
                        return Err(AppError::new(
                            Code::UnsupportedMode,
                            format!(
                                "model {} does not support voice design; use a VoiceDesign model",
                                spec.id
                            ),
                        ));
                    }
                }
            }
            Mode::VoiceCloneIcl | Mode::VoiceCloneXVector => {
                if self.reference.is_none() {
                    return Err(AppError::new(
                        Code::InvalidArgument,
                        "voice cloning requires --ref-audio",
                    ));
                }
                if self.speaker.is_some() {
                    return Err(AppError::new(
                        Code::InvalidArgument,
                        "--speaker cannot be combined with --ref-audio",
                    ));
                }
                if self.mode == Mode::VoiceCloneIcl
                    && self
                        .reference
                        .as_ref()
                        .and_then(|reference| reference.transcript.as_ref())
                        .map(|text| text.trim().is_empty())
                        .unwrap_or(true)
                {
                    return Err(AppError::new(
                        Code::InvalidArgument,
                        "clone mode requires --ref-text (or use --x-vector-only)",
                    ));
                }
                if self.mode == Mode::VoiceCloneXVector
                    && self
                        .reference
                        .as_ref()
                        .and_then(|reference| reference.transcript.as_ref())
                        .is_some()
                {
                    return Err(AppError::new(
                        Code::InvalidArgument,
                        "--x-vector-only cannot be combined with --ref-text",
                    ));
                }
                if let Some(spec) = spec {
                    if spec.variant != registry::Variant::Base {
                        return Err(AppError::new(
                            Code::UnsupportedMode,
                            format!(
                                "model {} does not support voice cloning; use a Base model",
                                spec.id
                            ),
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

impl LoadedModel {
    pub fn load(directory: &Path, device: &DeviceSpec) -> Result<Self> {
        let (candle_device, label) = resolve_device(device)?;
        let path = directory.to_string_lossy().to_string();
        let model = qwen3_tts::Qwen3TTS::from_pretrained(&path, candle_device).map_err(|error| {
            AppError::new(
                Code::ModelLoadFailed,
                format!("cannot load model from {}: {error}", directory.display()),
            )
            .detail("path", path.clone())
        })?;
        let variant = registry::find_model(&path).map(|spec| spec.variant);
        Ok(Self {
            model,
            device: label,
            variant,
        })
    }

    pub fn synthesize(&self, request: &SynthesisRequest) -> Result<qwen3_tts::AudioBuffer> {
        let language = request
            .language
            .parse::<qwen3_tts::Language>()
            .map_err(|error| {
                AppError::new(Code::UnsupportedLanguage, format!("{error}"))
                    .detail("language", request.language)
            })?;
        let options = request.generation.to_backend();
        let audio = match request.mode {
            Mode::CustomVoice => {
                let speaker_id = request.speaker.ok_or_else(|| {
                    AppError::new(Code::InvalidArgument, "mode custom requires a speaker")
                })?;
                let speaker = speaker_id
                    .replace('_', "")
                    .parse::<qwen3_tts::Speaker>()
                    .map_err(|error| {
                        AppError::new(
                            Code::UnsupportedSpeaker,
                            format!("{error}"),
                        )
                        .detail("speaker", speaker_id)
                    })?;
                self.model
                    .synthesize_with_voice(&request.text, speaker, language, Some(options))
            }
            Mode::VoiceDesign => {
                let instruct = request.instruct.clone().unwrap_or_default();
                self.model.synthesize_voice_design(
                    &request.text,
                    &instruct,
                    language,
                    Some(options),
                )
            }
            Mode::VoiceCloneIcl | Mode::VoiceCloneXVector => {
                let reference = request.reference.as_ref().ok_or_else(|| {
                    AppError::new(Code::InvalidArgument, "voice cloning requires reference audio")
                })?;
                let buffer = qwen3_tts::AudioBuffer::load(&reference.path).map_err(|error| {
                    AppError::new(
                        Code::AudioInvalid,
                        format!(
                            "cannot decode reference audio {}: {error}; supply a PCM WAV file",
                            reference.path.display()
                        ),
                    )
                })?;
                if buffer.samples.is_empty() {
                    return Err(AppError::new(
                        Code::AudioInvalid,
                        format!("reference audio is empty: {}", reference.path.display()),
                    ));
                }
                if !buffer.samples.iter().all(|sample| sample.is_finite()) {
                    return Err(AppError::new(
                        Code::AudioInvalid,
                        "reference audio contains non-finite samples",
                    ));
                }
                let transcript = match request.mode {
                    Mode::VoiceCloneIcl => reference.transcript.as_deref(),
                    _ => None,
                };
                let prompt = self
                    .model
                    .create_voice_clone_prompt(&buffer, transcript)
                    .map_err(|error| {
                        AppError::new(
                            Code::ModelIncompatible,
                            format!("cannot build a voice clone prompt: {error}"),
                        )
                    })?;
                self.model
                    .synthesize_voice_clone(&request.text, &prompt, language, Some(options))
            }
        };
        audio.map_err(|error| {
            AppError::new(
                Code::SynthesisFailed,
                format!("speech generation failed: {error}"),
            )
        })
    }
}
