use crate::model::{AppFailure, FailureCode};

/// Core errors produced by identity, trust, pairing, framing, and link operations.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("wrong pairing code")]
    WrongCode,
    #[error("pairing code expired")]
    OldCode,
    #[error("not a yfph pairing link")]
    NotOurs,
    #[error("device not found")]
    NotFound,
    #[error("connection refused")]
    Refused,
    #[error("link lost")]
    LinkLost,
    #[error("permission denied")]
    NoPermission,
    #[error("resource in use")]
    InUse,
    #[error("not supported")]
    NotSupported,
    #[error("setup required")]
    NeedsSetup,
    #[error("protocol error: {0}")]
    Protocol(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("crypto error: {0}")]
    Crypto(String),
}

impl CoreError {
    /// Maps this core error to the user-facing [`FailureCode`].
    pub fn code(&self) -> FailureCode {
        match self {
            Self::WrongCode => FailureCode::WrongCode,
            Self::OldCode => FailureCode::OldCode,
            Self::NotOurs => FailureCode::NotOurs,
            Self::NotFound => FailureCode::NotFound,
            Self::Refused => FailureCode::Refused,
            Self::LinkLost => FailureCode::LinkLost,
            Self::NoPermission => FailureCode::NoPermission,
            Self::InUse => FailureCode::InUse,
            Self::NotSupported => FailureCode::NotSupported,
            Self::NeedsSetup => FailureCode::NeedsSetup,
            Self::Protocol(_) | Self::Io(_) | Self::Json(_) | Self::Crypto(_) => {
                FailureCode::Unknown
            }
        }
    }

    /// Converts this error into a plain-language [`AppFailure`] without leaking internal text.
    pub fn to_failure(&self) -> AppFailure {
        AppFailure::of(self.code())
    }
}

impl From<&CoreError> for AppFailure {
    fn from(err: &CoreError) -> Self {
        err.to_failure()
    }
}

impl From<CoreError> for AppFailure {
    fn from(err: CoreError) -> Self {
        err.to_failure()
    }
}
