//! Configuration discovery, parsing and precedence.
//!
//! Precedence (highest first), per `DESIGN.md` section 8.2:
//! 1. explicit command line arguments
//! 2. per-request protocol values
//! 3. configuration file
//! 4. component defaults

use crate::error::{AppError, Code, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const ENV_HOME: &str = "QWEN3_TTS_HOME";
pub const ENV_CACHE: &str = "QWEN3_TTS_CACHE";
pub const ENV_CONFIG: &str = "QWEN3_TTS_CONFIG";
pub const ENV_DEVICE: &str = "QWEN3_TTS_DEVICE";
pub const ENV_LOG_LEVEL: &str = "QWEN3_TTS_LOG_LEVEL";
pub const ENV_HF_TOKEN: &str = "HF_TOKEN";

/// Application directory name used under the platform data directory.
pub const APP_DIR: &str = "Qwen3TTS";

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct FileConfig {
    pub general: GeneralSection,
    pub models: ModelsSection,
    pub inference: InferenceSection,
    pub audio: AudioSection,
    pub generation: GenerationSection,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct GeneralSection {
    pub log_level: String,
    pub log_format: String,
}

impl Default for GeneralSection {
    fn default() -> Self {
        Self {
            log_level: "warn".into(),
            log_format: "text".into(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModelsSection {
    pub cache_dir: String,
    pub default_model: String,
}

impl Default for ModelsSection {
    fn default() -> Self {
        Self {
            cache_dir: String::new(),
            default_model: crate::registry::DEFAULT_MODEL.into(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct InferenceSection {
    pub device: String,
    pub max_queue: u32,
    pub idle_timeout_seconds: u32,
}

impl Default for InferenceSection {
    fn default() -> Self {
        Self {
            device: "auto".into(),
            max_queue: 8,
            idle_timeout_seconds: 0,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct AudioSection {
    pub sample_rate: u32,
    pub channels: u16,
    pub bit_depth: u16,
    pub output_device: String,
    pub playback_enabled: bool,
}

impl Default for AudioSection {
    fn default() -> Self {
        Self {
            sample_rate: 24_000,
            channels: 1,
            bit_depth: 16,
            output_device: "default".into(),
            playback_enabled: true,
        }
    }
}

/// Generation defaults. `None` means "use the pinned backend default" so an
/// upstream change is never silently masked (`DESIGN.md` section 8.1).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct GenerationSection {
    pub temperature: Option<f64>,
    pub top_k: Option<usize>,
    pub top_p: Option<f64>,
    pub repetition_penalty: Option<f64>,
    pub seed: Option<u64>,
    pub max_frames: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub config_path: PathBuf,
    pub home: PathBuf,
    pub models_dir: PathBuf,
    pub temporary_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub file: FileConfig,
    pub config_present: bool,
}

impl Settings {
    pub fn load(config_override: Option<&Path>, cache_override: Option<&Path>) -> Result<Self> {
        let home = home_dir();
        let config_path = config_override
            .map(Path::to_path_buf)
            .or_else(|| std::env::var_os(ENV_CONFIG).map(PathBuf::from))
            .unwrap_or_else(|| home.join("config.toml"));

        let config_present = config_path.is_file();
        let file = if config_present {
            let text = std::fs::read_to_string(&config_path).map_err(|error| {
                AppError::new(
                    Code::ConfigurationError,
                    format!("cannot read configuration {}: {error}", config_path.display()),
                )
            })?;
            toml::from_str::<FileConfig>(&text).map_err(|error| {
                AppError::new(
                    Code::ConfigurationError,
                    format!("invalid configuration {}: {error}", config_path.display()),
                )
            })?
        } else {
            FileConfig::default()
        };

        let models_dir = cache_override
            .map(Path::to_path_buf)
            .or_else(|| std::env::var_os(ENV_CACHE).map(PathBuf::from))
            .or_else(|| {
                (!file.models.cache_dir.trim().is_empty())
                    .then(|| PathBuf::from(file.models.cache_dir.trim()))
            })
            .unwrap_or_else(|| home.join("models"));

        Ok(Self {
            config_path,
            temporary_dir: home.join("temporary"),
            logs_dir: home.join("logs"),
            home,
            models_dir,
            file,
            config_present,
        })
    }

    pub fn model_dir(&self, model_id: &str) -> PathBuf {
        self.models_dir.join(model_id)
    }

    pub fn default_device(&self) -> String {
        std::env::var(ENV_DEVICE)
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| self.file.inference.device.clone())
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        for directory in [&self.home, &self.models_dir, &self.temporary_dir] {
            std::fs::create_dir_all(directory).map_err(|error| {
                AppError::new(
                    Code::FileAccessDenied,
                    format!("cannot create {}: {error}", directory.display()),
                )
            })?;
        }
        Ok(())
    }
}

/// Platform-native application directory (`DESIGN.md` section 8.1).
pub fn home_dir() -> PathBuf {
    if let Some(value) = std::env::var_os(ENV_HOME) {
        let path = PathBuf::from(value);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join(APP_DIR)
}

/// Default configuration template written by `doctor --write-config`.
pub fn template() -> String {
    r#"[general]
log_level = "warn"
log_format = "text"

[models]
cache_dir = ""
default_model = "0.6B-CustomVoice"

[inference]
device = "auto"
max_queue = 8
idle_timeout_seconds = 0

[audio]
sample_rate = 24000
channels = 1
bit_depth = 16
output_device = "default"
playback_enabled = true

[generation]
# Omit an entry to use the pinned backend default.
# temperature = 0.7
# top_k = 50
# top_p = 0.9
# repetition_penalty = 1.05
"#
    .to_string()
}

/// Human readable description of where configuration is read from.
pub fn describe(settings: &Settings) -> serde_json::Value {
    serde_json::json!({
        "path": settings.config_path.display().to_string(),
        "present": settings.config_present,
        "home": settings.home.display().to_string(),
        "models": settings.models_dir.display().to_string(),
        "device": settings.default_device(),
        "log_level": settings.file.general.log_level,
        "log_format": settings.file.general.log_format,
        "default_model": settings.file.models.default_model,
    })
}

pub fn huggingface_token() -> Option<String> {
    std::env::var(ENV_HF_TOKEN)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
