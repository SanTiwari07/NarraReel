use thiserror::Error;

#[derive(Debug, Error)]
pub enum NarraReelError {
    #[error("{0}")]
    Script(String),

    #[error("{0}")]
    Style(String),

    #[error("{0}")]
    Format(String),

    #[error("{0}")]
    Font(String),

    #[error("{0}")]
    VoiceProfile(String),

    #[error("{0}")]
    EngineUnavailable(String),

    #[error("{0}")]
    Engine(String),

    #[error("{0}")]
    FFmpeg(String),

    #[error("Missing dependency: {0}. {1}")]
    DependencyMissing(String, String),

    #[error("{0}")]
    Forbidden(String),

    #[error("Cancelled.")]
    Cancelled,

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

impl NarraReelError {
    pub fn http_status(&self) -> u16 {
        match self {
            Self::Script(_)
            | Self::Style(_)
            | Self::Format(_)
            | Self::Font(_)
            | Self::VoiceProfile(_) => 422,
            Self::EngineUnavailable(_) | Self::DependencyMissing(_, _) => 409,
            Self::Engine(_) | Self::FFmpeg(_) => 502,
            Self::Forbidden(_) => 403,
            Self::Cancelled => 499,
            Self::Io(_) | Self::Json(_) => 500,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Script(_) => "ScriptError",
            Self::Style(_) => "StyleError",
            Self::Format(_) => "FormatError",
            Self::Font(_) => "FontError",
            Self::VoiceProfile(_) => "VoiceProfileError",
            Self::EngineUnavailable(_) => "EngineUnavailable",
            Self::Engine(_) => "EngineError",
            Self::FFmpeg(_) => "FFmpegError",
            Self::DependencyMissing(_, _) => "DependencyMissing",
            Self::Forbidden(_) => "Forbidden",
            Self::Cancelled => "JobCancelled",
            Self::Io(_) => "IoError",
            Self::Json(_) => "JsonError",
        }
    }
}

pub type Result<T> = std::result::Result<T, NarraReelError>;
