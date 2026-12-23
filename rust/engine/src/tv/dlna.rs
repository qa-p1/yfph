//! Media players by the DLNA standard, which most TVs of the last fifteen years are.

use super::net::{escape, http, tag};
use super::{Did, Media, Player, Trouble, Volume};

const PLAY: &str = "urn:schemas-upnp-org:service:AVTransport:1";
const SOUND: &str = "urn:schemas-upnp-org:service:RenderingControl:1";

/// How a film may be read: from any place, while it plays.
pub const FEATURES: &str =
    "DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000";

pub struct Dlna {
    play: String,
    sound: Option<String>,
}

/// `1:02:03` in seconds.
fn secs(s: &str) -> Option<f64> {
    s.split(':')
        .try_fold(0.0, |n, p| Some(n * 60.0 + p.parse::<f64>().ok()?))
}

fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}:{:02}", s / 3_600, s / 60 % 60, s % 60)
}

impl Dlna {
    pub fn new(play: String, sound: Option<String>) -> Self {
        Self { play, sound }
    }

    fn ask(at: &str, service: &str, what: &str, with: &str) -> Did<String> {
        let body = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
             <s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
             s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body>\
             <u:{what} xmlns:u=\"{service}\"><InstanceID>0</InstanceID>{with}</u:{what}>\
             </s:Body></s:Envelope>"
        );
        let action = format!("\"{service}#{what}\"");
        let headers = [
            ("Content-Type", "text/xml; charset=\"utf-8\""),
            ("SOAPACTION", action.as_str()),
        ];
        let got = http("POST", at, &headers, &body)?;
        if (200..300).contains(&got.status) {
            return Ok(got.body);
        }
        let code = tag(&got.body, "errorCode").unwrap_or_default();
        log::debug!("dlna {what}: {} {code}", got.status);
        Err(Trouble::no(match code.as_str() {
            "714" | "716" => "The TV cannot show this kind of file.",
            "701" | "705" => "The TV is busy with something else.",
            _ => "The TV did not do that.",
        }))
    }

    fn play_ask(&self, what: &str, with: &str) -> Did<String> {
        Self::ask(&self.play, PLAY, what, with)
    }
}

impl Player for Dlna {
    fn show(&mut self, m: &Media) -> Did {
        let class = if m.mime.starts_with("image/") {
            "object.item.imageItem.photo"
        } else {
            "object.item.videoItem.movie"
        };
        let about = format!(
            "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" \
             xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
             xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\">\
             <item id=\"0\" parentID=\"-1\" restricted=\"1\"><dc:title>{}</dc:title>\
             <upnp:class>{class}</upnp:class>\
             <res protocolInfo=\"http-get:*:{}:{FEATURES}\">{}</res></item></DIDL-Lite>",
            escape(&m.title),
            m.mime,
            escape(&m.url),
        );
        // Some TVs take nothing new while the old one plays.
        let _ = self.play_ask("Stop", "");
        self.play_ask(
            "SetAVTransportURI",
            &format!(
                "<CurrentURI>{}</CurrentURI><CurrentURIMetaData>{}</CurrentURIMetaData>",
                escape(&m.url),
                escape(&about)
            ),
        )?;
        self.play(true)
    }

    fn play(&mut self, on: bool) -> Did {
        if on {
            self.play_ask("Play", "<Speed>1</Speed>").map(|_| ())
        } else {
            self.play_ask("Pause", "").map(|_| ())
        }
    }

    fn stop(&mut self) -> Did {
        self.play_ask("Stop", "").map(|_| ())
    }

    fn jump(&mut self, by: f64) -> Did {
        let got = self.play_ask("GetPositionInfo", "")?;
        let now = tag(&got, "RelTime").and_then(|t| secs(&t)).unwrap_or(0.0);
        let to = clock(now + by);
        self.play_ask(
            "Seek",
            &format!("<Unit>REL_TIME</Unit><Target>{to}</Target>"),
        )
        .map(|_| ())
    }

    fn volume(&mut self) -> Option<Volume> {
        let at = self.sound.as_deref()?;
        let ask = |what, name| {
            let got = Self::ask(at, SOUND, what, "<Channel>Master</Channel>").ok()?;
            tag(&got, name)
        };
        let level: f32 = ask("GetVolume", "CurrentVolume")?.parse().ok()?;
        let muted = ask("GetMute", "CurrentMute").is_some_and(|m| m == "1" || m == "true");
        Some(Volume {
            level: level / 100.0,
            muted,
        })
    }

    fn set_volume(&mut self, v: f32) -> Did {
        let Some(at) = &self.sound else {
            return Err(Trouble::no("The TV does not let others change its volume."));
        };
        let to = (v.clamp(0.0, 1.0) * 100.0).round();
        let with = format!("<Channel>Master</Channel><DesiredVolume>{to}</DesiredVolume>");
        Self::ask(at, SOUND, "SetVolume", &with).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_go_both_ways() {
        assert_eq!(secs("0:01:30"), Some(90.0));
        assert_eq!(secs("NOT_IMPLEMENTED"), None);
        assert_eq!(
            (clock(3_725.0), clock(-4.0)),
            ("1:02:05".into(), "0:00:00".into())
        );
    }
}
