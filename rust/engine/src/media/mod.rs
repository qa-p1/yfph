//! Media transport, framing, camera FX, voice DSP chain, and preview encoder (Group M).

pub mod framing;
pub mod fx;
pub mod preview;
pub mod rtc;
pub mod voice;

use thiserror::Error;

/// Shared error type for media transport, framing, FX, and audio pipelines.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum MediaError {
    #[error("invalid media configuration: {0}")]
    InvalidConfig(String),
    #[error("stream closed")]
    Closed,
    #[error("codec or SDP negotiation failed: {0}")]
    Negotiation(String),
    #[error("i/o error: {0}")]
    Io(String),
    #[error("feature not supported: {0}")]
    NotSupported(String),
}
