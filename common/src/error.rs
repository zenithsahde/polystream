//! PolyStream Unified Error Types

use thiserror::Error;

#[derive(Error, Debug)]
pub enum PolyStreamError {
    #[error("Configuration error: {0}")]
    Config(String),

    #[error("Database error: {0}")]
    Database(String),

    #[error("Network error: {0}")]
    Network(String),

    #[error("API error: {0}")]
    Api(String),

    #[error("Blockchain error: {0}")]
    Blockchain(String),

    #[error("Decode error: {0}")]
    Decode(String),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Storage error: {0}")]
    Storage(String),

    #[error("Collection error: {0}")]
    Collection(String),

    #[error("AI error: {0}")]
    AI(String),

    #[error("Skill error: {0}")]
    Skill(String),

    #[error("Internal error: {0}")]
    Internal(String),

    #[error("{0}")]
    Other(String),
}

impl PolyStreamError {
    /// Check if error is retryable
    pub fn is_retryable(&self) -> bool {
        matches!(self, Self::Network(_) | Self::Api(_) | Self::Database(_))
    }

    /// Check if error is fatal
    pub fn is_fatal(&self) -> bool {
        matches!(
            self,
            Self::Config(_) | Self::Validation(_) | Self::Internal(_)
        )
    }
}

impl From<std::io::Error> for PolyStreamError {
    fn from(e: std::io::Error) -> Self {
        PolyStreamError::Internal(e.to_string())
    }
}

impl From<serde_json::Error> for PolyStreamError {
    fn from(e: serde_json::Error) -> Self {
        PolyStreamError::Config(e.to_string())
    }
}

impl From<toml::de::Error> for PolyStreamError {
    fn from(e: toml::de::Error) -> Self {
        PolyStreamError::Config(e.to_string())
    }
}

impl From<toml::ser::Error> for PolyStreamError {
    fn from(e: toml::ser::Error) -> Self {
        PolyStreamError::Config(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, PolyStreamError>;
