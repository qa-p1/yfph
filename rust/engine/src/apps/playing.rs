//! What is playing on this computer. It is controlled with the media keys.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Playing {
    pub title: String,
    pub artist: String,
    pub app: String,
    pub playing: bool,
}

/// The app that plays, or else one that is paused. Slow: call it from a thread.
pub fn now() -> Option<Playing> {
    let mut all = system::all();
    all.retain(|p| !p.title.is_empty());
    all.sort_by_key(|p| !p.playing);
    all.into_iter().next()
}

#[cfg(target_os = "linux")]
mod system {
    use std::collections::HashMap;

    use zbus::blocking::{fdo, Connection, Proxy};
    use zbus::zvariant::{OwnedValue, Value};

    use super::Playing;

    fn text(m: &HashMap<String, OwnedValue>, key: &str) -> String {
        match m.get(key).map(|v| &**v) {
            Some(Value::Str(s)) => s.to_string(),
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|v| match v {
                    Value::Str(s) => Some(s.to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(", "),
            _ => String::new(),
        }
    }

    pub fn all() -> Vec<Playing> {
        let get = || -> zbus::Result<Vec<Playing>> {
            let c = Connection::session()?;
            let mut out = Vec::new();
            for name in fdo::DBusProxy::new(&c)?.list_names()? {
                if !name.starts_with("org.mpris.MediaPlayer2.") {
                    continue;
                }
                let at = "/org/mpris/MediaPlayer2";
                let p = Proxy::new(&c, name.as_str(), at, "org.mpris.MediaPlayer2.Player")?;
                let Ok(m) = p.get_property::<HashMap<String, OwnedValue>>("Metadata") else {
                    continue;
                };
                let status: String = p.get_property("PlaybackStatus").unwrap_or_default();
                let app = Proxy::new(&c, name.as_str(), at, "org.mpris.MediaPlayer2")
                    .and_then(|p| p.get_property::<String>("Identity"))
                    .unwrap_or_default();
                out.push(Playing {
                    title: text(&m, "xesam:title"),
                    artist: text(&m, "xesam:artist"),
                    app,
                    playing: status == "Playing",
                });
            }
            Ok(out)
        };
        get().unwrap_or_default()
    }
}

#[cfg(target_os = "windows")]
mod system {
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };

    use super::Playing;

    /// `SpotifyAB.SpotifyMusic_zpdn!Spotify` and `chrome.exe` become `Spotify` and `Chrome`.
    fn app(id: &str) -> String {
        let last = id.rsplit(['!', '\\', '.']).find(|p| {
            !p.is_empty() && !p.eq_ignore_ascii_case("exe") && !p.eq_ignore_ascii_case("app")
        });
        crate::apps::privacy::nice(last.unwrap_or(id))
    }

    pub fn all() -> Vec<Playing> {
        let get = || -> windows::core::Result<Vec<Playing>> {
            let all = Manager::RequestAsync()?.join()?.GetSessions()?;
            let mut out = Vec::new();
            for s in all {
                let Ok(m) = s.TryGetMediaPropertiesAsync().and_then(|w| w.join()) else {
                    continue;
                };
                out.push(Playing {
                    title: m.Title()?.to_string_lossy(),
                    artist: m.Artist()?.to_string_lossy(),
                    app: app(&s.SourceAppUserModelId()?.to_string_lossy()),
                    playing: s.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing,
                });
            }
            Ok(out)
        };
        get().unwrap_or_default()
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::Playing;

    /// macOS tells apps nothing about what other apps play, but Music and Spotify answer
    /// themselves. An app that is not running is not started by the question.
    pub fn all() -> Vec<Playing> {
        ["Music", "Spotify"]
            .into_iter()
            .filter_map(|app| {
                let script = format!(
                    "if application \"{app}\" is running then\n\
                     tell application \"{app}\"\n\
                     if player state is stopped then return \"\"\n\
                     return (player state as text) & linefeed & (name of current track) \
                     & linefeed & (artist of current track)\n\
                     end tell\nend if"
                );
                let raw = crate::apps::audio::tool("osascript", &["-e", &script]).ok()?;
                let mut lines = raw.lines();
                let state = lines.next()?.to_owned();
                Some(Playing {
                    title: lines.next()?.to_owned(),
                    artist: lines.next().unwrap_or_default().to_owned(),
                    app: app.to_owned(),
                    playing: state == "playing",
                })
            })
            .collect()
    }
}
