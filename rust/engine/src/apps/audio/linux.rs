//! PulseAudio and PipeWire, through `pactl`.

use serde_json::Value;

use super::{tool, AppVolume, Got, Output};

/// Devices of yfph itself are never offered.
const OWN: &str = "yfph";

fn list(what: &str) -> Got<Vec<Value>> {
    let raw = tool("pactl", &["-f", "json", "list", what])?;
    serde_json::from_str(&raw).map_err(|_| "The sound system gave no list.".to_owned())
}

fn default_name(what: &str) -> Got<String> {
    tool("pactl", &[what]).map(|s| s.trim().to_owned())
}

/// The loudest channel, 1 is 100%.
fn loudness(v: &Value) -> f32 {
    v.get("volume")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(|c| c.get("value").and_then(Value::as_f64))
        .fold(0.0, f64::max) as f32
        / 65536.0
}

fn muted(v: &Value) -> bool {
    v.get("mute").and_then(Value::as_bool).unwrap_or(false)
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn prop<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get("properties").map_or("", |p| text(p, key))
}

fn percent(v: f32) -> String {
    format!("{}%", (v * 100.0).round() as u32)
}

fn yes(v: bool) -> &'static str {
    if v {
        "1"
    } else {
        "0"
    }
}

pub fn volume() -> Got<(f32, bool)> {
    let name = default_name("get-default-sink")?;
    list("sinks")?
        .iter()
        .find(|s| text(s, "name") == name)
        .map(|s| (loudness(s).min(1.0), muted(s)))
        .ok_or_else(|| "This computer has no speakers.".to_owned())
}

pub fn set_volume(v: f32) -> Got<()> {
    tool("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &percent(v)])?;
    if v > 0.0 {
        set_muted(false)?;
    }
    Ok(())
}

pub fn set_muted(m: bool) -> Got<()> {
    tool("pactl", &["set-sink-mute", "@DEFAULT_SINK@", yes(m)]).map(|_| ())
}

pub fn outputs() -> Got<Vec<Output>> {
    let now = default_name("get-default-sink").unwrap_or_default();
    Ok(list("sinks")?
        .iter()
        .filter(|s| !text(s, "name").starts_with(OWN))
        .map(|s| Output {
            id: text(s, "name").to_owned(),
            name: text(s, "description").to_owned(),
            on: text(s, "name") == now,
        })
        .collect())
}

pub fn use_output(id: &str) -> Got<()> {
    if !outputs()?.iter().any(|o| o.id == id) {
        return Err("Those speakers are gone.".to_owned());
    }
    tool("pactl", &["set-default-sink", id])?;
    // Older PulseAudio leaves apps that already play where they are.
    for s in list("sink-inputs").unwrap_or_default() {
        if let Some(i) = s.get("index").and_then(Value::as_u64) {
            let _ = tool("pactl", &["move-sink-input", &i.to_string(), id]);
        }
    }
    Ok(())
}

/// The microphone of the computer, even while yfph's own one is the default.
fn own_mic() -> Got<Option<Value>> {
    let now = default_name("get-default-source").unwrap_or_default();
    let all: Vec<Value> = list("sources")?
        .into_iter()
        .filter(|s| {
            let n = text(s, "name");
            !n.ends_with(".monitor") && !n.starts_with(OWN) && prop(s, "device.class") != "monitor"
        })
        .collect();
    let at = all
        .iter()
        .position(|s| text(s, "name") == now)
        .unwrap_or_default();
    Ok(all.into_iter().nth(at))
}

pub fn mic_muted() -> Got<Option<bool>> {
    Ok(own_mic()?.map(|m| muted(&m)))
}

pub fn set_mic_muted(m: bool) -> Got<()> {
    let mic = own_mic()?.ok_or("This computer has no microphone of its own.")?;
    tool("pactl", &["set-source-mute", text(&mic, "name"), yes(m)]).map(|_| ())
}

/// The app's file name says best which app it is; several streams of one app become one line.
fn app_id(s: &Value) -> String {
    [
        "application.process.binary",
        "application.name",
        "node.name",
    ]
    .iter()
    .map(|k| prop(s, k))
    .find(|v| !v.is_empty())
    .unwrap_or_default()
    .to_lowercase()
}

fn group(streams: &[Value]) -> Vec<AppVolume> {
    let mut out: Vec<AppVolume> = Vec::new();
    for s in streams {
        let id = app_id(s);
        if id.is_empty() || id.starts_with(OWN) || id == "pacat" || id == "parec" {
            continue;
        }
        let v = loudness(s).min(1.0);
        let m = muted(s);
        match out.iter_mut().find(|a| a.id == id) {
            Some(a) => {
                a.volume = a.volume.max(v);
                a.muted &= m;
            }
            None => {
                let name = prop(s, "application.name");
                out.push(AppVolume {
                    name: crate::apps::privacy::nice(if name.is_empty() { &id } else { name }),
                    id,
                    volume: v,
                    muted: m,
                });
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn apps() -> Got<Vec<AppVolume>> {
    Ok(group(&list("sink-inputs")?))
}

pub fn set_app(id: &str, v: f32, m: bool) -> Got<()> {
    let mut any = false;
    for s in list("sink-inputs")? {
        if app_id(&s) != id {
            continue;
        }
        let Some(i) = s.get("index").and_then(Value::as_u64) else {
            continue;
        };
        let i = i.to_string();
        tool("pactl", &["set-sink-input-volume", &i, &percent(v)])?;
        tool("pactl", &["set-sink-input-mute", &i, yes(m)])?;
        any = true;
    }
    any.then_some(())
        .ok_or_else(|| "That app stopped playing.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn several_streams_of_one_app_are_one_line_and_yfph_is_not_listed() {
        let stream = |bin: &str, name: &str, v: u32, mute: bool| {
            json!({
                "index": 3, "mute": mute,
                "volume": {"front-left": {"value": v}, "front-right": {"value": v / 2}},
                "properties": {"application.process.binary": bin, "application.name": name},
            })
        };
        let got = group(&[
            stream("firefox", "Firefox", 32768, true),
            stream("firefox", "Firefox", 65536, false),
            stream("yfph-engine", "yfph", 65536, false),
            stream("Discord", "WEBRTC VoiceEngine", 16384, false),
        ]);
        assert_eq!(got.len(), 2);
        let ff = got.iter().find(|a| a.id == "firefox").unwrap();
        assert_eq!((ff.volume, ff.muted), (1.0, false));
        assert!(got.iter().any(|a| a.id == "discord" && a.volume == 0.25));
    }
}
