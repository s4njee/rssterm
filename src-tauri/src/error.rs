//! One error type for the whole backend, serialized to the frontend as a
//! tagged object so the UI can distinguish "feed was unreachable" from a bug.

use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),

    #[error("network error: {0}")]
    Network(String),

    #[error("could not parse feed: {0}")]
    Parse(String),

    /// The URL resolved to a page, but no feed could be discovered on it.
    #[error("no feed found at {0}")]
    NoFeedFound(String),

    #[error("{0} is not a valid URL")]
    InvalidUrl(String),

    #[error("already subscribed to {0}")]
    DuplicateFeed(String),

    #[error("not found")]
    NotFound,

    #[error("{0}")]
    Other(String),
}

impl AppError {
    /// Stable machine-readable discriminant for the frontend.
    fn kind(&self) -> &'static str {
        match self {
            AppError::Db(_) => "db",
            AppError::Network(_) => "network",
            AppError::Parse(_) => "parse",
            AppError::NoFeedFound(_) => "noFeedFound",
            AppError::InvalidUrl(_) => "invalidUrl",
            AppError::DuplicateFeed(_) => "duplicateFeed",
            AppError::NotFound => "notFound",
            AppError::Other(_) => "other",
        }
    }
}

impl From<reqwest::Error> for AppError {
    fn from(e: reqwest::Error) -> Self {
        AppError::Network(e.to_string())
    }
}

impl From<url::ParseError> for AppError {
    fn from(e: url::ParseError) -> Self {
        AppError::InvalidUrl(e.to_string())
    }
}

impl From<tauri::Error> for AppError {
    fn from(e: tauri::Error) -> Self {
        AppError::Other(e.to_string())
    }
}

/// `{ "kind": "network", "message": "..." }`
impl Serialize for AppError {
    // Spelled out because the `Result<T>` alias below shadows std's in this module.
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut s = serializer.serialize_struct("AppError", 2)?;
        s.serialize_field("kind", self.kind())?;
        s.serialize_field("message", &self.to_string())?;
        s.end()
    }
}

pub type Result<T> = std::result::Result<T, AppError>;
