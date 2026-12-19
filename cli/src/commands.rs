//! Subcommand implementations (`DESIGN.md` sections 7 and 14).

use crate::args::{
    Cli, Command, DevicesCommand, DoctorArgs, ModelsCommand, SynthesizeArgs, VoicesCommand,
};
use crate::audio::{self, AudioFormat};
use crate::backend::{self, DeviceSpec, GenerationOptions, LoadedModel, ReferenceAudio, SynthesisRequest};
use crate::config::{self, Settings};
use crate::error::{AppError, Code, Result};
use crate::models::{self, DownloadOptions};
use crate::output::{self, LogLevel, Reporter};
use crate::registry::{self, Mode};
use serde_json::json;
use std::io::Write;
use std::path::{Path, PathBuf};

const FRAMES_PER_SECOND: f64 = 12.5;

#[derive(Debug, Clone, Copy)]
pub struct Ctx {
    pub json: bool,
    pub quiet: bool,
}

pub fn run(cli: Cli) -> i32 {
    let json = cli.json;
    match execute(cli) {
        Ok(code) => code,
        Err(error) => {
            report_error(&error, json);
            error.exit_status()
        }
    }
}

fn report_error(error: &AppError, json: bool) {
    if json {
        output::emit_json_error(&json!({
            "success": false,
            "protocol": output::PROTOCOL,
            "error": error.body(),
        }));
    } else {
        let mut stderr = std::io::stderr();
        let _ = writeln!(stderr, "error [{}]: {}", error.code().as_str(), error.message());
        if let Some(details) = error.details.as_object() {
            if let Some(hint) = details.get("hint").and_then(|value| value.as_str()) {
                let _ = writeln!(stderr, "  hint: {hint}");
            }
        }
    }
}

fn execute(cli: Cli) -> Result<i32> {
    let level = LogLevel::parse(&cli.log_level).ok_or_else(|| {
        AppError::new(
            Code::InvalidArgument,
            format!(
                "unknown log level '{}'; expected error, warn, info, debug or trace",
                cli.log_level
            ),
        )
    })?;
    if !matches!(cli.log_format.as_str(), "text" | "json") {
        return Err(AppError::new(
            Code::InvalidArgument,
            format!(
                "unknown log format '{}'; expected text or json",
                cli.log_format
            ),
        ));
    }
    if cli.version {
        // The version probe is the one command that must work before any
        // configuration, storage or platform check.
        output::emit_json(&json!({
            "protocol": output::PROTOCOL,
            "version": crate::CLI_VERSION,
        }));
        return Ok(0);
    }
    let command = cli
        .command
        .ok_or_else(|| AppError::new(Code::InvalidArgument, "a command is required"))?;
    let reporter = Reporter::new(cli.quiet, cli.json, level);
    let settings = Settings::load(cli.config.as_deref(), cli.cache_dir.as_deref())?;
    let ctx = Ctx {
        json: cli.json,
        quiet: cli.quiet,
    };
    match command {
        Command::Version { verbose } => version(verbose, ctx),
        Command::Doctor(args) => doctor(&settings, &args, &reporter, ctx),
        Command::Models { command } => models_command(&settings, command, &reporter, ctx),
        Command::Voices { command } => voices(command, ctx),
        Command::Devices { command } => devices(&settings, command, ctx),
        Command::Synthesize(args) => synthesize(&settings, &args, &reporter, ctx),
        Command::Serve(args) => crate::worker::serve(&settings, &args, &reporter),
        Command::Status => crate::worker::status(&settings, cli.json),
        Command::Cancel(args) => crate::worker::cancel(&settings, &args.job_id, cli.json),
    }
}

fn host_platform() -> (&'static str, &'static str) {
    let os = if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "unknown"
    };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else {
        "unknown"
    };
    (os, arch)
}

fn version(verbose: bool, ctx: Ctx) -> Result<i32> {
    if !verbose {
        if ctx.json {
            output::emit_json(&json!({
                "protocol": output::PROTOCOL,
                "version": crate::CLI_VERSION,
            }));
        } else {
            println!("{}", crate::CLI_VERSION);
        }
        return Ok(0);
    }
    let (os, arch) = host_platform();
    let features: Vec<&str> = backend::enabled_features();
    let payload = json!({
        "protocol": output::PROTOCOL,
        "name": crate::COMPONENT_NAME,
        "component": crate::COMPONENT_NAME,
        "version": crate::CLI_VERSION,
        "workerVersion": crate::CLI_VERSION,
        "protocolVersion": output::PROTOCOL,
        "backend": {
            "name": backend::BACKEND_NAME,
            "version": backend::BACKEND_VERSION,
            "revision": backend::BACKEND_REVISION,
        },
        "platform": { "os": os, "arch": arch },
        "features": features,
        "rustc": option_env!("RUSTC_VERSION").unwrap_or("unknown"),
    });
    if ctx.json {
        output::emit_json(&payload);
    } else {
        println!("{} {}", crate::COMPONENT_NAME, crate::CLI_VERSION);
        println!("protocol     {}", output::PROTOCOL);
        println!("backend      {} {}", backend::BACKEND_NAME, backend::BACKEND_VERSION);
        println!("revision     {}", backend::BACKEND_REVISION);
        println!("platform     {os}/{arch}");
        println!("features     {}", features.join(", "));
        println!("rustc        {}", option_env!("RUSTC_VERSION").unwrap_or("unknown"));
        println!("config       {}", config::Settings::load(None, None)
            .map(|settings| settings.config_path.display().to_string())
            .unwrap_or_else(|_| "unavailable".to_string()));
    }
    Ok(0)
}

fn check(name: &str, status: &str, message: String, details: Option<serde_json::Value>) -> serde_json::Value {
    let mut value = json!({ "name": name, "status": status, "message": message });
    if let Some(details) = details {
        value["details"] = details;
    }
    value
}

fn doctor(settings: &Settings, args: &DoctorArgs, reporter: &Reporter, ctx: Ctx) -> Result<i32> {
    if args.write_config {
        if settings.config_present {
            return Err(AppError::new(
                Code::ConfigurationError,
                format!("{} already exists; remove it first", settings.config_path.display()),
            ));
        }
        if let Some(parent) = settings.config_path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                AppError::new(
                    Code::FileWriteFailed,
                    format!("cannot create {}: {error}", parent.display()),
                )
            })?;
        }
        std::fs::write(&settings.config_path, config::template()).map_err(|error| {
            AppError::new(
                Code::FileWriteFailed,
                format!("cannot write {}: {error}", settings.config_path.display()),
            )
        })?;
        let payload = json!({
            "success": true,
            "protocol": output::PROTOCOL,
            "command": "doctor",
            "written": settings.config_path.display().to_string(),
        });
        if ctx.json {
            output::emit_json(&payload);
        } else {
            println!("wrote {}", settings.config_path.display());
        }
        return Ok(0);
    }

    let mut checks = Vec::new();
    let mut failed = false;

    match settings.ensure_dirs() {
        Ok(()) => checks.push(check(
            "configuration",
            "ok",
            format!("using {}", settings.config_path.display()),
            Some(json!({
                "present": settings.config_present,
                "models": settings.models_dir.display().to_string(),
            })),
        )),
        Err(error) => {
            failed = true;
            checks.push(check("configuration", "error", error.message().to_string(), None));
        }
    }

    match settings.models_dir.metadata() {
        Ok(_) => {
            let probe = settings.temporary_dir.join(".doctor-write-test");
            match std::fs::write(&probe, b"ok").and_then(|_| std::fs::remove_file(&probe)) {
                Ok(()) => checks.push(check(
                    "storage",
                    "ok",
                    format!("{} is writable", settings.models_dir.display()),
                    None,
                )),
                Err(error) => {
                    failed = true;
                    checks.push(check(
                        "storage",
                        "error",
                        format!("{} is not writable: {error}", settings.models_dir.display()),
                        None,
                    ));
                }
            }
        }
        Err(error) => {
            failed = true;
            checks.push(check(
                "storage",
                "error",
                format!("{} is unavailable: {error}", settings.models_dir.display()),
                None,
            ));
        }
    }

    let device = DeviceSpec::parse(&args.device)
        .or_else(|_| DeviceSpec::parse(&settings.default_device()))?;
    match device.resolve() {
        Ok(resolved) => checks.push(check(
            "device",
            "ok",
            format!("resolved '{}' to {}", args.device, resolved),
            Some(json!({ "device": resolved, "features": backend::enabled_features() })),
        )),
        Err(error) => {
            failed = true;
            checks.push(check("device", "error", error.message().to_string(), None));
        }
    }

    let mut targets: Vec<&registry::ModelSpec> = Vec::new();
    match &args.model {
        Some(reference) => {
            let spec = registry::find_model(reference);
            match spec {
                Some(spec) => targets.push(spec),
                None => {
                    let path = settings.model_dir(reference);
                    if path.is_dir() {
                        checks.push(check(
                            "model",
                            "ok",
                            format!("using installed model at {}", path.display()),
                            None,
                        ));
                    } else {
                        failed = true;
                        checks.push(check(
                            "model",
                            "error",
                            format!("unknown model '{reference}'"),
                            None,
                        ));
                    }
                }
            }
        }
        None => {
            if let Some(spec) = registry::find_model(&settings.file.models.default_model) {
                if models::status(settings, spec).installed {
                    targets.push(spec);
                }
            }
        }
    }
    for spec in targets.iter().copied() {
        let status = models::status(settings, spec);
        if status.installed {
            checks.push(check(
                "model",
                "ok",
                format!("{} is installed", spec.id),
                Some(json!({
                    "model": spec.id,
                    "path": status.path,
                    "bytes": status.size,
                    "missing": status.missing,
                })),
            ));
        } else {
            checks.push(check(
                "model",
                "warn",
                format!(
                    "{} is not installed; run 'qwen3-tts models download {}'",
                    spec.id, spec.id
                ),
                None,
            ));
        }
    }

    match audio::output_devices() {
        Ok(devices) => {
            let default = devices
                .iter()
                .find(|device| device["isDefault"].as_bool().unwrap_or(false))
                .map(|device| device["name"].as_str().unwrap_or("").to_string());
            if devices.is_empty() {
                checks.push(check("audio", "warn", "no audio output device is available".into(), None));
            } else {
                checks.push(check(
                    "audio",
                    "ok",
                    format!(
                        "{} output device(s); default: {}",
                        devices.len(),
                        default.unwrap_or_else(|| "none".into())
                    ),
                    Some(json!({ "devices": devices })),
                ));
            }
        }
        Err(error) => checks.push(check("audio", "warn", error.message().to_string(), None)),
    }

    if args.deep {
        if let Some(spec) = targets.first() {
            let status = models::status(settings, spec);
            if status.installed {
                reporter.info(format!("loading {} for a deep check", spec.id));
                let model_path = status.path.clone().unwrap_or_default();
                match LoadedModel::load(Path::new(&model_path), &device) {
                    Ok(loaded) => {
                        checks.push(check(
                            "backend",
                            "ok",
                            format!("{} loaded on {}", spec.id, loaded.device),
                            None,
                        ));
                        let request = SynthesisRequest {
                            mode: Mode::CustomVoice,
                            text: "The doctor check succeeded.".to_string(),
                            language: "English",
                            speaker: Some("Ryan"),
                            instruct: None,
                            reference: None,
                            generation: GenerationOptions::default(),
                        };
                        match loaded.synthesize(&request) {
                            Ok(buffer) => checks.push(check(
                                "synthesis",
                                "ok",
                                format!(
                                    "generated {} samples at {} Hz",
                                    buffer.samples.len(),
                                    buffer.sample_rate
                                ),
                                None,
                            )),
                            Err(error) => {
                                failed = true;
                                checks.push(check(
                                    "synthesis",
                                    "error",
                                    error.message().to_string(),
                                    None,
                                ));
                            }
                        }
                    }
                    Err(error) => {
                        failed = true;
                        checks.push(check("backend", "error", error.message().to_string(), None));
                    }
                }
            }
        }
    }

    let payload = json!({
        "success": !failed,
        "protocol": output::PROTOCOL,
        "command": "doctor",
        "checks": checks,
        "failed": failed,
    });
    if ctx.json {
        output::emit_json(&payload);
    } else {
        for entry in payload["checks"].as_array().map(|values| values.as_slice()).unwrap_or(&[]) {
            println!(
                "{:<5} {:<14} {}",
                entry["status"].as_str().unwrap_or("?"),
                entry["name"].as_str().unwrap_or("?"),
                entry["message"].as_str().unwrap_or("")
            );
        }
    }
    Ok(if failed { 1 } else { 0 })
}

fn models_command(settings: &Settings, command: ModelsCommand, reporter: &Reporter, ctx: Ctx) -> Result<i32> {
    match command {
        ModelsCommand::List { available, installed } => {
            let statuses = models::all_status(settings);
            let _ = available;
            let entries: Vec<serde_json::Value> = statuses
                .iter()
                .filter(|status| !installed || status.installed)
                .map(|status| {
                    json!({
                        "id": status.id,
                        "variant": status.variant,
                        "repository": status.repository,
                        "installed": status.installed,
                        "complete": status.complete,
                        "path": status.path,
                        "bytes": status.size,
                        "missing": status.missing,
                        "default": status.id == settings.file.models.default_model,
                        "capabilities": status.capabilities,
                    })
                })
                .collect();
            let payload = json!({
                "success": true,
                "protocol": output::PROTOCOL,
                "command": "models list",
                "models": entries,
            });
            if ctx.json {
                output::emit_json(&payload);
            } else {
                for entry in &entries {
                    let marker = if entry["installed"].as_bool().unwrap_or(false) { "*" } else { " " };
                    println!(
                        "{} {:<20} {:<12} {}",
                        marker,
                        entry["id"].as_str().unwrap_or(""),
                        entry["variant"].as_str().unwrap_or(""),
                        entry["path"].as_str().unwrap_or("")
                    );
                }
            }
            Ok(0)
        }
        ModelsCommand::Inspect { model, verify } => {
            let payload = models::inspect(settings, &model, verify)?;
            if ctx.json {
                output::emit_json(&output::with_protocol(payload));
            } else {
                println!("{}", serde_json::to_string_pretty(&payload).unwrap_or_default());
            }
            Ok(0)
        }
        ModelsCommand::Download {
            model,
            revision,
            force,
            resume,
            verify,
        } => {
            let id = model.unwrap_or_else(|| settings.file.models.default_model.clone());
            let spec = registry::find_model(&id)
                .ok_or_else(|| AppError::new(Code::ModelNotFound, format!("unknown model '{id}'")))?;
            let options = DownloadOptions {
                revision,
                force,
                resume,
                verify,
                offline: false,
            };
            let manifest = models::download(settings, spec, &options, reporter)?;
            let payload = json!({
                "success": true,
                "protocol": output::PROTOCOL,
                "command": "models download",
                "model": spec.id,
                "path": settings.model_dir(spec.id).display().to_string(),
                "files": manifest.files.len(),
                "bytes": manifest.files.iter().map(|file| file.size).sum::<u64>(),
            });
            if ctx.json {
                output::emit_json(&payload);
            } else {
                println!(
                    "installed {} at {}",
                    spec.id,
                    settings.model_dir(spec.id).display()
                );
            }
            Ok(0)
        }
        ModelsCommand::Remove {
            model,
            force,
            dry_run,
        } => {
            let spec = registry::find_model(&model)
                .ok_or_else(|| AppError::new(Code::ModelNotFound, format!("unknown model '{model}'")))?;
            let result = models::remove(settings, spec, force, dry_run)?;
            if ctx.json {
                output::emit_json(&output::with_protocol(result));
            } else {
                println!(
                    "{} {}",
                    if dry_run { "would remove" } else { "removed" },
                    result["path"].as_str().unwrap_or("")
                );
            }
            Ok(0)
        }
    }
}

fn voices(command: VoicesCommand, ctx: Ctx) -> Result<i32> {
    match command {
        VoicesCommand::List => {
            let speakers: Vec<serde_json::Value> = registry::SPEAKERS
                .iter()
                .map(|speaker| {
                    json!({
                        "id": speaker.id,
                        "name": speaker.name,
                        "description": speaker.description,
                        "nativeLanguage": speaker.native_language,
                    })
                })
                .collect();
            let payload = json!({
                "success": true,
                "protocol": output::PROTOCOL,
                "command": "voices list",
                "speakers": speakers,
                "languages": registry::language_names(),
                "modes": ["custom", "design", "clone"],
            });
            if ctx.json {
                output::emit_json(&payload);
            } else {
                for speaker in payload["speakers"].as_array().map(|values| values.as_slice()).unwrap_or(&[]) {
                    println!(
                        "{:<12} {}",
                        speaker["id"].as_str().unwrap_or(""),
                        speaker["description"].as_str().unwrap_or("")
                    );
                }
            }
            Ok(0)
        }
    }
}

fn devices(settings: &Settings, command: DevicesCommand, ctx: Ctx) -> Result<i32> {
    match command {
        DevicesCommand::List { kind } => {
            let mut payload = json!({
                "success": true,
                "protocol": output::PROTOCOL,
                "command": "devices list",
            });
            if kind == "inference" || kind == "all" {
                let features = backend::enabled_features();
                let mut inference = vec![json!({ "id": "cpu", "available": true })];
                if features.contains(&"metal") {
                    inference.push(json!({ "id": "metal", "available": cfg!(target_os = "macos") }));
                }
                if features.contains(&"cuda") {
                    inference.push(json!({ "id": "cuda:0", "available": false }));
                }
                payload["inference"] = json!(inference);
                payload["defaultInference"] = json!(settings.default_device());
            }
            if kind == "audio" || kind == "all" {
                payload["audio"] = json!(audio::output_devices()?);
            }
            if ctx.json {
                output::emit_json(&payload);
            } else {
                if let Some(inference) = payload["inference"].as_array() {
                    for device in inference {
                        println!(
                            "inference {:<10} available={}",
                            device["id"].as_str().unwrap_or(""),
                            device["available"].as_bool().unwrap_or(false)
                        );
                    }
                }
                if let Some(devices) = payload["audio"].as_array() {
                    for device in devices {
                        println!(
                            "audio     {:<40} default={}",
                            device["name"].as_str().unwrap_or(""),
                            device["isDefault"].as_bool().unwrap_or(false)
                        );
                    }
                }
            }
            Ok(0)
        }
    }
}

fn read_text_file(path: &Path, label: &str) -> Result<String> {
    let bytes = std::fs::read(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            AppError::new(
                Code::FileNotFound,
                format!("{label} file '{}' does not exist", path.display()),
            )
        } else {
            AppError::new(
                Code::FileAccessDenied,
                format!("cannot read {label} file '{}': {error}", path.display()),
            )
        }
    })?;
    let text = String::from_utf8(bytes).map_err(|_| {
        AppError::new(
            Code::InvalidArgument,
            format!("{label} file '{}' is not valid UTF-8", path.display()),
        )
    })?;
    Ok(text.trim_start_matches('\u{feff}').to_string())
}

fn resolve_text(args: &SynthesizeArgs) -> Result<String> {
    let text = match (&args.text, &args.input) {
        (Some(text), None) => text.clone(),
        (None, Some(path)) => read_text_file(path, "input")?,
        (Some(_), Some(_)) => {
            return Err(AppError::new(
                Code::InvalidArgument,
                "--text and --input are mutually exclusive",
            ))
        }
        (None, None) => {
            return Err(AppError::new(
                Code::InvalidArgument,
                "exactly one of --text or --input is required",
            ))
        }
    };
    if text.trim().is_empty() {
        return Err(AppError::new(
            Code::InvalidArgument,
            "the text to synthesize is empty",
        ));
    }
    if text.contains('\u{0}') {
        return Err(AppError::new(
            Code::InvalidArgument,
            "the text to synthesize contains a NUL character",
        ));
    }
    Ok(text)
}

fn synthesize(settings: &Settings, args: &SynthesizeArgs, reporter: &Reporter, ctx: Ctx) -> Result<i32> {
    if args.duration.is_some() && (args.frames.is_some() || args.max_frames.is_some()) {
        return Err(AppError::new(
            Code::InvalidArgument,
            "--duration and --frames are mutually exclusive",
        ));
    }
    if args.x_vector_only && args.ref_audio.is_none() {
        return Err(AppError::new(
            Code::InvalidArgument,
            "--x-vector-only requires --ref-audio",
        ));
    }
    let format = AudioFormat {
        sample_rate: args.sample_rate,
        channels: args.channels,
        bit_depth: args.bit_depth,
    };
    format.validate()?;

    let reference_id = args
        .model
        .clone()
        .unwrap_or_else(|| settings.file.models.default_model.clone());
    let (directory, spec) = models::resolve_model_path(settings, &reference_id)?;
    let model_id = spec.map(|spec| spec.id.to_string()).unwrap_or_else(|| reference_id.clone());

    let mut mode = match (&args.mode, &spec) {
        (Some(value), _) => Mode::parse(value).ok_or_else(|| {
            AppError::new(Code::InvalidMode, format!("unknown mode '{value}'"))
        })?,
        (None, Some(spec)) => spec.default_mode().ok_or_else(|| {
            AppError::new(
                Code::InvalidMode,
                format!("the mode for {} must be given explicitly with --mode", spec.id),
            )
        })?,
        (None, None) => {
            return Err(AppError::new(
                Code::InvalidMode,
                "the mode must be given explicitly with --mode for a local model directory",
            ))
        }
    };

    if args.x_vector_only {
        mode = match mode {
            Mode::VoiceCloneIcl | Mode::VoiceCloneXVector => Mode::VoiceCloneXVector,
            other => {
                return Err(AppError::new(
                    Code::UnsupportedMode,
                    format!(
                        "--x-vector-only is only available in clone mode; got '{}'",
                        other.as_str()
                    ),
                ))
            }
        };
    }

    let text = resolve_text(args)?;
    let instruct = match (&args.instruct, &args.instruct_file) {
        (Some(value), None) => Some(value.clone()),
        (None, Some(path)) => Some(read_text_file(path, "instruct")?),
        (Some(_), Some(_)) => {
            return Err(AppError::new(
                Code::InvalidArgument,
                "--instruct and --instruct-file are mutually exclusive",
            ))
        }
        (None, None) => None,
    };
    let reference_text = match (&args.ref_text, &args.ref_text_file) {
        (Some(value), None) => Some(value.clone()),
        (None, Some(path)) => Some(read_text_file(path, "reference transcript")?),
        (Some(_), Some(_)) => {
            return Err(AppError::new(
                Code::InvalidArgument,
                "--ref-text and --ref-text-file are mutually exclusive",
            ))
        }
        (None, None) => None,
    };
    let reference = match (&args.ref_audio, args.x_vector_only) {
        (None, _) => None,
        (Some(path), x_vector_only) => {
            if !path.is_file() {
                return Err(AppError::new(
                    Code::FileNotFound,
                    format!("reference audio '{}' does not exist", path.display()),
                ));
            }
            Some(ReferenceAudio {
                path: path.clone(),
                transcript: if x_vector_only { None } else { reference_text },
            })
        }
    };

    let max_frames = args.frames.or(args.max_frames).or_else(|| {
        args.duration
            .map(|duration| (duration * FRAMES_PER_SECOND).round() as usize)
    });
    let generation = GenerationOptions {
        temperature: args.temperature.or(settings.file.generation.temperature),
        top_k: args.top_k.or(settings.file.generation.top_k),
        top_p: args.top_p.or(settings.file.generation.top_p),
        repetition_penalty: args
            .repetition_penalty
            .or(settings.file.generation.repetition_penalty),
        seed: args.seed.or(settings.file.generation.seed),
        max_frames: max_frames.or(settings.file.generation.max_frames),
        chunk_frames: args.chunk_frames,
    };
    generation.validate()?;

    let language = registry::canonical_language(&args.language).ok_or_else(|| {
        AppError::new(
            Code::UnsupportedLanguage,
            format!(
                "unsupported language '{}'; supported: {}",
                args.language,
                registry::language_names().join(", ")
            ),
        )
    })?;
    let speaker = match &args.speaker {
        Some(value) => Some(registry::canonical_speaker(value).ok_or_else(|| {
            AppError::new(
                Code::UnsupportedSpeaker,
                format!(
                    "unsupported speaker '{}'; supported: {}",
                    value,
                    registry::SPEAKERS
                        .iter()
                        .map(|speaker| speaker.id)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
        })?),
        None => None,
    };

    let request = SynthesisRequest {
        mode,
        text,
        language,
        speaker,
        instruct,
        reference,
        generation,
    };
    request.validate(spec)?;

    let output_path = match &args.output {
        Some(path) => path.clone(),
        None => {
            settings.ensure_dirs()?;
            settings
                .temporary_dir
                .join(format!("synthesis-{}.wav", uuid::Uuid::new_v4()))
        }
    };
    if output_path.exists() && !args.overwrite {
        return Err(AppError::new(
            Code::FileAccessDenied,
            format!(
                "output file '{}' already exists; pass --overwrite to replace it",
                output_path.display()
            ),
        ));
    }
    if output_path.is_dir() {
        return Err(AppError::new(
            Code::InvalidArgument,
            format!("output path '{}' is a directory", output_path.display()),
        ));
    }
    let extension = audio::extension_for(&args.format);
    if output_path.extension().and_then(|value| value.to_str()) != Some(extension) {
        reporter.warn(format!(
            "output file '{}' does not use the .{extension} extension required by --format {}",
            output_path.display(),
            args.format
        ));
    }

    let device = DeviceSpec::parse(args.device.as_deref().unwrap_or("auto"))
        .or_else(|_| DeviceSpec::parse(&settings.default_device()))?;
    if args.timeout > 0.0 {
        let timeout = args.timeout;
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs_f64(timeout));
            let error = AppError::new(
                Code::Timeout,
                format!("synthesis did not finish within {timeout} seconds"),
            );
            report_error(&error, ctx.json);
            std::process::exit(error.exit_status());
        });
    }

    let job_id = uuid::Uuid::new_v4().to_string();
    let started = std::time::Instant::now();
    reporter.info(format!("loading {model_id} from {}", directory.display()));
    let loaded = LoadedModel::load(&directory, &device)?;
    reporter.info(format!("synthesizing {} character(s) on {}", request.text.chars().count(), loaded.device));
    let buffer = loaded.synthesize(&request)?;
    let elapsed = started.elapsed();

    let mut samples = buffer.samples;
    let native_rate = buffer.sample_rate;
    if !args.no_normalize {
        audio::peak_normalize(&mut samples);
    }
    let samples = if native_rate == format.sample_rate {
        samples
    } else {
        audio::resample(&samples, native_rate, format.sample_rate)?
    };
    audio::write_wav(&output_path, &samples, format)?;
    let duration = samples.len() as f64 / format.sample_rate as f64;

    let mut played = false;
    if args.play {
        let requested = args
            .device_id
            .clone()
            .unwrap_or_else(|| settings.file.audio.output_device.clone());
        let device_name = if requested.is_empty() {
            None
        } else {
            Some(requested)
        };
        audio::play(&samples, format.sample_rate, device_name.as_deref())?;
        played = true;
    }

    let payload = json!({
        "success": true,
        "protocol": output::PROTOCOL,
        "command": "synthesize",
        "jobID": job_id,
        "model": model_id,
        "mode": request.mode.as_str(),
        "language": request.language,
        "speaker": request.speaker,
        "path": output_path.display().to_string(),
        "duration": duration,
        "samples": samples.len(),
        "sampleRate": format.sample_rate,
        "channels": format.channels,
        "bitDepth": format.bit_depth,
        "nativeSampleRate": native_rate,
        "device": loaded.device,
        "played": played,
        "normalized": !args.no_normalize,
        "elapsedSeconds": elapsed.as_secs_f64(),
        "backendVersion": backend::BACKEND_VERSION,
    });
    if ctx.json {
        output::emit_json(&payload);
    } else if !ctx.quiet {
        println!("{}", output_path.display());
    }
    Ok(0)
}

/// Resolve an output path for the component wrapper used by tests.
pub fn default_output_path(settings: &Settings) -> Result<PathBuf> {
    settings.ensure_dirs()?;
    Ok(settings
        .temporary_dir
        .join(format!("synthesis-{}.wav", uuid::Uuid::new_v4())))
}
