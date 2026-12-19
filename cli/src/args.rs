//! Command line surface (`DESIGN.md` section 7).

use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "qwen3-tts",
    // `--version` is a protocol response ({"protocol":1,"version":...}), not
    // clap's "<name> <version>" text, so the parser's version flag is replaced
    // by the explicit flag below.
    disable_version_flag = true,
    about = "Qwen3-TTS speech synthesis (Qwen3-TTS 4D component worker)",
    long_about = None,
    disable_help_subcommand = true,
    args_override_self = false
)]
pub struct Cli {
    /// Configuration file (default: platform data directory/config.toml)
    #[arg(long, global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,
    /// Model cache directory
    #[arg(long, global = true, value_name = "PATH")]
    pub cache_dir: Option<PathBuf>,
    /// Log level: error, warn, info, debug, trace
    #[arg(long, global = true, value_name = "LEVEL", default_value = "warn")]
    pub log_level: String,
    /// Log format: text or json
    #[arg(long, global = true, value_name = "FORMAT", default_value = "text")]
    pub log_format: String,
    /// Disable colored terminal output
    #[arg(long, global = true)]
    pub no_color: bool,
    /// Suppress non-error human-readable output
    #[arg(long, global = true)]
    pub quiet: bool,
    /// Use JSON for command results
    #[arg(long = "json", global = true)]
    pub json: bool,
    /// Print the protocol version response and exit
    #[arg(long = "version", short = 'V')]
    pub version: bool,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Print the CLI, worker, backend and platform version information
    Version {
        /// Include backend, protocol, compiler and platform details
        #[arg(long)]
        verbose: bool,
    },
    /// Check the installation, configuration, models and devices
    Doctor(DoctorArgs),
    /// Manage installed models
    Models {
        #[command(subcommand)]
        command: ModelsCommand,
    },
    /// List preset speakers and voice-conditioning modes
    Voices {
        #[command(subcommand)]
        command: VoicesCommand,
    },
    /// List inference and audio output devices
    Devices {
        #[command(subcommand)]
        command: DevicesCommand,
    },
    /// Generate speech from text
    Synthesize(SynthesizeArgs),
    /// Run the persistent worker (DESIGN.md section 7.12)
    Serve(ServeArgs),
    /// Report the state of a running worker (DESIGN.md section 7.13)
    Status,
    /// Cancel a job on a running worker (DESIGN.md section 7.14)
    Cancel(CancelArgs),
}

#[derive(Debug, Args)]
pub struct ServeArgs {
    /// Use stdin/stdout JSONL for the control channel
    #[arg(long = "stdio", default_value_t = true, action = clap::ArgAction::Set)]
    pub stdio: bool,
    /// Listen on a local Unix socket path instead of stdin/stdout
    #[arg(long, value_name = "PATH")]
    pub socket: Option<PathBuf>,
    /// Default inference device: auto, cpu, metal
    #[arg(long, value_name = "DEVICE", default_value = "auto")]
    pub device: String,
    /// Preload one model before accepting jobs
    #[arg(long, value_name = "ID")]
    pub model: Option<String>,
    /// Shut down after this many idle seconds (0 disables the limit)
    #[arg(long = "idle-timeout", value_name = "SECONDS", default_value_t = 0.0)]
    pub idle_timeout: f64,
    /// Maximum number of queued jobs
    #[arg(long = "max-queue", value_name = "INTEGER")]
    pub max_queue: Option<usize>,
    /// Disable audio playback in the worker
    #[arg(long = "no-playback")]
    pub no_playback: bool,
}

#[derive(Debug, Args)]
pub struct CancelArgs {
    /// Job identifier reported by a previous `synthesize` request
    #[arg(value_name = "JOB_ID")]
    pub job_id: String,
}

#[derive(Debug, Args)]
pub struct DoctorArgs {
    /// Test a specific model
    #[arg(long, value_name = "ID")]
    pub model: Option<String>,
    /// Test a specific inference device
    #[arg(long, value_name = "DEVICE", default_value = "auto")]
    pub device: String,
    /// Perform extended model and inference checks
    #[arg(long)]
    pub deep: bool,
    /// Write a default configuration file and exit
    #[arg(long)]
    pub write_config: bool,
}

#[derive(Debug, Subcommand)]
pub enum ModelsCommand {
    /// List known and installed models
    List {
        /// Show known downloadable models
        #[arg(long)]
        available: bool,
        /// Show installed models only
        #[arg(long)]
        installed: bool,
    },
    /// Inspect a model without loading its weights
    Inspect {
        /// Model ID or installed model directory
        #[arg(value_name = "ID")]
        model: String,
        /// Recompute and compare file hashes
        #[arg(long)]
        verify: bool,
    },
    /// Download a model from Hugging Face
    Download {
        /// Model ID (default: the configured default model)
        #[arg(value_name = "ID")]
        model: Option<String>,
        /// Specific repository revision
        #[arg(long, value_name = "REVISION")]
        revision: Option<String>,
        /// Reinstall even when the model is already installed
        #[arg(long)]
        force: bool,
        /// Resume a partial download
        #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
        resume: bool,
        /// Verify published checksums while downloading
        #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
        verify: bool,
    },
    /// Remove an installed model
    Remove {
        /// Model ID
        #[arg(value_name = "ID")]
        model: String,
        /// Remove even when the model is in use
        #[arg(long)]
        force: bool,
        /// Report what would be removed without deleting anything
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum VoicesCommand {
    /// List preset speakers
    List,
}

#[derive(Debug, Subcommand)]
pub enum DevicesCommand {
    /// List available devices
    List {
        /// Device kind: inference, audio or all
        #[arg(long, value_name = "KIND", default_value = "all", value_parser = ["inference", "audio", "all"])]
        kind: String,
    },
}

#[derive(Debug, Args)]
// Exactly one text source is required: an argument error must name the missing
// input rather than surfacing the model residency check that runs later.
#[command(group(clap::ArgGroup::new("source").args(["text", "input"]).required(true)))]
pub struct SynthesizeArgs {
    /// Text to synthesize
    #[arg(long, value_name = "TEXT", conflicts_with = "input")]
    pub text: Option<String>,
    /// Read text from a UTF-8 file
    #[arg(long, value_name = "FILE")]
    pub input: Option<PathBuf>,
    /// Model ID or installed model directory
    #[arg(long, value_name = "ID")]
    pub model: Option<String>,
    /// Target language name or ISO code
    #[arg(long, value_name = "NAME")]
    pub language: String,
    /// Mode: custom, design or clone
    #[arg(long, value_name = "MODE", value_parser = ["custom", "design", "clone"])]
    pub mode: Option<String>,
    /// Preset speaker for CustomVoice models
    #[arg(long, value_name = "NAME")]
    pub speaker: Option<String>,
    /// Natural-language voice instruction for VoiceDesign models
    #[arg(long, value_name = "TEXT", conflicts_with = "instruct_file")]
    pub instruct: Option<String>,
    /// Read the voice instruction from a UTF-8 file
    #[arg(long, value_name = "FILE")]
    pub instruct_file: Option<PathBuf>,
    /// Reference recording for Base models
    #[arg(long, value_name = "FILE")]
    pub ref_audio: Option<PathBuf>,
    /// Transcript of the reference recording
    #[arg(long, value_name = "TEXT", conflicts_with = "ref_text_file")]
    pub ref_text: Option<String>,
    /// Read the reference transcript from a UTF-8 file
    #[arg(long, value_name = "FILE")]
    pub ref_text_file: Option<PathBuf>,
    /// Use the speaker embedding without an ICL transcript
    #[arg(long)]
    pub x_vector_only: bool,
    /// Output file (default: a temporary file in the cache directory)
    #[arg(long, value_name = "FILE")]
    pub output: Option<PathBuf>,
    /// Output container: wav
    #[arg(long, value_name = "FORMAT", default_value = "wav", value_parser = ["wav"])]
    pub format: String,
    /// Output sample rate in Hz
    #[arg(long, value_name = "HZ", default_value_t = 24_000)]
    pub sample_rate: u32,
    /// Output channel count (mono only)
    #[arg(long, value_name = "N", default_value_t = 1)]
    pub channels: u16,
    /// Output bit depth: 8, 16, 24 or 32
    #[arg(long, value_name = "BITS", default_value_t = 16)]
    pub bit_depth: u16,
    /// Replace an existing output file
    #[arg(long)]
    pub overwrite: bool,
    /// Play the generated audio through an output device
    #[arg(long)]
    pub play: bool,
    /// Audio output device name
    #[arg(long, value_name = "ID")]
    pub device_id: Option<String>,
    /// Disable peak normalization
    #[arg(long)]
    pub no_normalize: bool,
    /// Inference device: auto, cpu, metal
    #[arg(long, value_name = "DEVICE")]
    pub device: Option<String>,
    /// Sampling temperature
    #[arg(long, value_name = "FLOAT")]
    pub temperature: Option<f64>,
    /// Top-k sampling
    #[arg(long = "top-k", value_name = "INTEGER")]
    pub top_k: Option<usize>,
    /// Nucleus sampling
    #[arg(long = "top-p", value_name = "FLOAT")]
    pub top_p: Option<f64>,
    /// Repetition penalty
    #[arg(long = "repetition-penalty", value_name = "FLOAT")]
    pub repetition_penalty: Option<f64>,
    /// Random seed
    #[arg(long, value_name = "INTEGER")]
    pub seed: Option<u64>,
    /// Maximum generation frames
    #[arg(long, value_name = "INTEGER")]
    pub frames: Option<usize>,
    /// Maximum generation frames (alias of --frames)
    #[arg(long = "max-frames", value_name = "INTEGER", hide = true)]
    pub max_frames: Option<usize>,
    /// Maximum output duration in seconds
    #[arg(long, value_name = "SECONDS")]
    pub duration: Option<f64>,
    /// Streaming chunk size in frames
    #[arg(long = "chunk-frames", value_name = "INTEGER")]
    pub chunk_frames: Option<usize>,
    /// Overall inference timeout in seconds (0 disables the limit)
    #[arg(long, value_name = "SECONDS", default_value_t = 0.0)]
    pub timeout: f64,
}
