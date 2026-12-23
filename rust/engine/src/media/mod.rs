//! Media transport, framing, camera FX, voice DSP chain, voice changer, soundboard, loopback,
//! multi-camera director, and preview encoder (Groups M, A, V).

pub mod clips;
pub mod director;
pub mod framing;
pub mod fx;
pub mod loopback;
pub mod preview;
pub mod rtc;
pub mod screen;
pub mod screen_sender;
pub mod voice;
pub mod voicefx;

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
