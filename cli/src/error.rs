//! Stable public error codes and their process exit status.
//!
//! The codes are part of the CLI contract: they are emitted verbatim in JSON
//! error envelopes and returned by the 4D component, so they must not change
//! meaning between compatible releases.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Stable error codes documented in `DESIGN.md` section 14.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    InvalidArgument,
    InvalidMode,
    UnsupportedMode,
    UnsupportedLanguage,
    UnsupportedSpeaker,
    ModelNotFound,
    ModelNotInstalled,
    ModelIncomplete,
    ModelCorrupt,
    ModelIncompatible,
    ModelLoadFailed,
    DeviceUnavailable,
    BackendError,
    SynthesisFailed,
    Cancelled,
    Timeout,
    QueueFull,
    WorkerCrashed,
    WorkerNotRunning,
    ProtocolError,
    ProtocolVersionUnsupported,
    AudioInvalid,
    AudioDeviceLost,
    AudioBackpressure,
    AudioEncodingFailed,
    FileNotFound,
    FileAccessDenied,
    FileWriteFailed,
    DownloadFailed,
    ChecksumMismatch,
    ConfigurationError,
    UnsupportedOperation,
    InternalError,
}

/// Every stable code, in the order of `DESIGN.md` section 14.1.
pub const CODES: [Code; 33] = [
    Code::InvalidArgument,
    Code::InvalidMode,
    Code::UnsupportedMode,
    Code::UnsupportedLanguage,
    Code::UnsupportedSpeaker,
    Code::ModelNotFound,
    Code::ModelNotInstalled,
    Code::ModelIncomplete,
    Code::ModelCorrupt,
    Code::ModelIncompatible,
    Code::ModelLoadFailed,
    Code::DeviceUnavailable,
    Code::BackendError,
    Code::SynthesisFailed,
    Code::Cancelled,
    Code::Timeout,
    Code::QueueFull,
    Code::WorkerCrashed,
    Code::WorkerNotRunning,
    Code::ProtocolError,
    Code::ProtocolVersionUnsupported,
    Code::AudioInvalid,
    Code::AudioDeviceLost,
    Code::AudioBackpressure,
    Code::AudioEncodingFailed,
    Code::FileNotFound,
    Code::FileAccessDenied,
    Code::FileWriteFailed,
    Code::DownloadFailed,
    Code::ChecksumMismatch,
    Code::ConfigurationError,
    Code::UnsupportedOperation,
    Code::InternalError,
];

impl Code {
    pub fn as_str(self) -> &'static str {
        match self {
            Code::InvalidArgument => "INVALID_ARGUMENT",
            Code::InvalidMode => "INVALID_MODE",
            Code::UnsupportedMode => "UNSUPPORTED_MODE",
            Code::UnsupportedLanguage => "UNSUPPORTED_LANGUAGE",
            Code::UnsupportedSpeaker => "UNSUPPORTED_SPEAKER",
            Code::ModelNotFound => "MODEL_NOT_FOUND",
            Code::ModelNotInstalled => "MODEL_NOT_INSTALLED",
            Code::ModelIncomplete => "MODEL_INCOMPLETE",
            Code::ModelCorrupt => "MODEL_CORRUPT",
            Code::ModelIncompatible => "MODEL_INCOMPATIBLE",
            Code::ModelLoadFailed => "MODEL_LOAD_FAILED",
            Code::DeviceUnavailable => "DEVICE_UNAVAILABLE",
            Code::BackendError => "BACKEND_ERROR",
            Code::SynthesisFailed => "SYNTHESIS_FAILED",
            Code::Cancelled => "CANCELLED",
            Code::Timeout => "TIMEOUT",
            Code::QueueFull => "QUEUE_FULL",
            Code::WorkerCrashed => "WORKER_CRASHED",
            Code::WorkerNotRunning => "WORKER_NOT_RUNNING",
            Code::ProtocolError => "PROTOCOL_ERROR",
            Code::ProtocolVersionUnsupported => "PROTOCOL_VERSION_UNSUPPORTED",
            Code::AudioInvalid => "AUDIO_INVALID",
            Code::AudioDeviceLost => "AUDIO_DEVICE_LOST",
            Code::AudioBackpressure => "AUDIO_BACKPRESSURE",
            Code::AudioEncodingFailed => "AUDIO_ENCODING_FAILED",
            Code::FileNotFound => "FILE_NOT_FOUND",
            Code::FileAccessDenied => "FILE_ACCESS_DENIED",
            Code::FileWriteFailed => "FILE_WRITE_FAILED",
            Code::DownloadFailed => "DOWNLOAD_FAILED",
            Code::ChecksumMismatch => "CHECKSUM_MISMATCH",
            Code::ConfigurationError => "CONFIGURATION_ERROR",
            Code::UnsupportedOperation => "UNSUPPORTED_OPERATION",
            Code::InternalError => "INTERNAL_ERROR",
        }
    }

    /// Process exit status documented in `DESIGN.md` section 7.15.
    pub fn exit_status(self) -> i32 {
        match self {
            Code::InvalidArgument
            | Code::InvalidMode
            | Code::UnsupportedMode
            | Code::UnsupportedLanguage
            | Code::UnsupportedSpeaker => 2,
            Code::ConfigurationError => 3,
            Code::ModelNotFound | Code::ModelNotInstalled | Code::ModelIncomplete => 4,
            Code::ModelCorrupt | Code::ModelIncompatible => 5,
            Code::ModelLoadFailed | Code::BackendError | Code::DeviceUnavailable => 6,
            Code::SynthesisFailed => 7,
            Code::AudioInvalid
            | Code::AudioDeviceLost
            | Code::AudioBackpressure
            | Code::AudioEncodingFailed => 8,
            Code::WorkerCrashed
            | Code::WorkerNotRunning
            | Code::ProtocolError
            | Code::ProtocolVersionUnsupported
            | Code::QueueFull => 9,
            Code::Cancelled => 10,
            Code::DownloadFailed | Code::ChecksumMismatch => 11,
            Code::FileNotFound | Code::FileAccessDenied | Code::FileWriteFailed => 12,
            Code::UnsupportedOperation => 13,
            Code::Timeout => 14,
            Code::InternalError => 1,
        }
    }

    /// Parse a stable code from a JSON error envelope.
    pub fn parse(value: &str) -> Option<Code> {
        CODES
            .iter()
            .copied()
            .find(|code| code.as_str() == value)
    }

    pub fn recoverable(self) -> bool {
        !matches!(
            self,
            Code::ModelCorrupt | Code::ModelIncompatible | Code::InternalError
        )
    }
}

/// The public error structure from `DESIGN.md` section 14.2.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub details: Value,
    pub recoverable: bool,
}

#[derive(Debug, Clone)]
pub struct AppError {
    pub code: Code,
    pub message: String,
    pub details: Value,
    pub recoverable: bool,
}

impl AppError {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: Value::Object(Default::default()),
            recoverable: code.recoverable(),
        }
    }

    pub fn with_details(mut self, details: Value) -> Self {
        self.details = details;
        self
    }

    pub fn detail(mut self, key: &str, value: impl Into<Value>) -> Self {
        if !self.details.is_object() {
            self.details = Value::Object(Default::default());
        }
        if let Value::Object(map) = &mut self.details {
            map.insert(key.to_string(), value.into());
        }
        self
    }

    pub fn code(&self) -> Code {
        self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn body(&self) -> ErrorBody {
        ErrorBody {
            code: self.code.as_str().to_string(),
            message: self.message.clone(),
            details: self.details.clone(),
            recoverable: self.recoverable,
        }
    }

    pub fn exit_status(&self) -> i32 {
        self.code.exit_status()
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for AppError {}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        let code = match error.kind() {
            std::io::ErrorKind::NotFound => Code::FileNotFound,
            std::io::ErrorKind::PermissionDenied => Code::FileAccessDenied,
            _ => Code::InternalError,
        };
        AppError::new(code, error.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(error: serde_json::Error) -> Self {
        AppError::new(Code::InternalError, format!("JSON error: {error}"))
    }
}

impl From<anyhow::Error> for AppError {
    fn from(error: anyhow::Error) -> Self {
        AppError::new(Code::InternalError, format!("{error:#}"))
    }
}

pub type Result<T> = std::result::Result<T, AppError>;

pub fn invalid_argument(message: impl Into<String>) -> AppError {
    AppError::new(Code::InvalidArgument, message)
}
