//! Media transport, framing, camera FX, voice DSP chain, voice changer, soundboard, loopback,
//! multi-camera director, and preview encoder (Groups M, A, V).

pub mod cam_out;
pub mod clips;
pub mod codec;
pub mod decode;
pub mod director;
pub mod ear;
pub mod film;
pub mod frame;
pub mod framing;
pub mod fx;
pub mod host;
pub mod loopback;
pub mod mic_out;
pub mod peer;
pub mod preview;
pub mod rtc;
pub mod screen;
pub mod speaker;
pub mod timelapse;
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
    #[error("codec failed: {0}")]
    Codec(String),
    #[error("i/o error: {0}")]
    Io(String),
    #[error("feature not supported: {0}")]
    NotSupported(String),
}
