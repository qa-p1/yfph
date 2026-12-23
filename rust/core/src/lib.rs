pub mod clock;
pub mod error;
pub mod handshake;
pub mod hub;
pub mod identity;
pub mod link;
pub mod message;
pub mod model;
pub mod offer;
pub mod page;
pub mod reconnect;
pub mod roles;
pub mod trust;
pub mod wire;

pub const PROTOCOL: u32 = 1;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
