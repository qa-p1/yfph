//! Televisions, streaming sticks and projectors in the network: a remote for them, and pictures,
//! films and screens on them.
//!
//! Every kind has its own way to be talked to. [`Remote`] presses keys, [`Player`] shows things. One
//! TV can have both, from two different makers of software.

pub mod android;
pub mod cast;
pub mod dlna;
pub mod find;
pub mod lg;
pub mod live;
pub mod net;
pub mod proto;
pub mod roku;
pub mod samsung;
pub mod serve;
pub mod ws;

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
    Home,
    Play,
    Rewind,
    Forward,
    Previous,
    Next,
    VolumeUp,
    VolumeDown,
    Mute,
    Power,
    Erase,
    Enter,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct App {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Trouble {
    /// It does not answer.
    Off,
    /// It shows a code that has to be typed on the phone.
    Code,
    /// It asks on its screen whether yfph may.
    Allow,
    No(String),
}

impl Trouble {
    pub fn no(why: impl Into<String>) -> Self {
        Self::No(why.into())
    }
}

pub type Did<T = ()> = Result<T, Trouble>;

/// What a TV knows about its sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volume {
    pub level: f32,
    pub muted: bool,
}

pub trait Remote: Send {
    fn key(&mut self, k: Key) -> Did;
    /// Types into the field that is chosen on the TV.
    fn text(&mut self, s: &str) -> Did;
    /// Apps that can be opened. Empty when the TV does not tell.
    fn apps(&mut self) -> Vec<App> {
        Vec::new()
    }
    fn launch(&mut self, id: &str) -> Did;
    fn volume(&mut self) -> Option<Volume> {
        None
    }
    /// `None` when only louder and quieter can be pressed.
    fn set_volume(&mut self, _: f32) -> Option<Did> {
        None
    }
    /// The code that the TV shows.
    fn code(&mut self, _: &str) -> Did {
        Ok(())
    }
    /// Called several times a second. Fails when the connection is gone.
    fn tick(&mut self) -> Did {
        Ok(())
    }
    /// What must be kept so that the TV knows this computer again.
    fn secret(&self) -> Option<String> {
        None
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Media {
    pub url: String,
    pub mime: String,
    pub title: String,
    /// It has no end.
    pub live: bool,
}

pub trait Player: Send {
    fn show(&mut self, m: &Media) -> Did;
    fn play(&mut self, on: bool) -> Did;
    fn stop(&mut self) -> Did;
    /// Goes on or back by that many seconds.
    fn jump(&mut self, secs: f64) -> Did;
    fn volume(&mut self) -> Option<Volume>;
    fn set_volume(&mut self, v: f32) -> Did;
    /// The kinds of live pictures it takes: a list of parts instead of one long stream.
    fn wants_parts(&self) -> bool {
        false
    }
    fn tick(&mut self) -> Did {
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteKind {
    Roku,
    Android,
    Samsung,
    Lg,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerKind {
    Roku,
    Cast {
        port: u16,
    },
    /// The addresses for playing and for the volume.
    Dlna {
        play: String,
        sound: Option<String>,
    },
}

/// A TV that was found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TvInfo {
    /// Stays the same when the router gives it another address.
    pub id: String,
    pub name: String,
    pub ip: IpAddr,
    #[serde(default)]
    pub remote: Option<RemoteKind>,
    #[serde(default)]
    pub player: Option<PlayerKind>,
}

/// A name that says what it is, for the row of TVs.
pub fn kind_name(t: &TvInfo) -> &'static str {
    match (&t.remote, &t.player) {
        (Some(RemoteKind::Roku), _) => "Roku",
        (Some(RemoteKind::Android), _) => "Android TV",
        (Some(RemoteKind::Samsung), _) => "Samsung",
        (Some(RemoteKind::Lg), _) => "LG",
        (None, Some(PlayerKind::Cast { .. })) => "Chromecast",
        (None, _) => "Media player",
    }
}

#[cfg(test)]
pub mod tests;
