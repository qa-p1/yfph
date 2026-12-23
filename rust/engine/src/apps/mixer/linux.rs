//! Linux PulseAudio/PipeWire per-app sink-input mixer (`pactl`) (A4).

use crate::apps::mixer::AppVolume;

/// Parses `pactl list sink-inputs` output into structured [`AppVolume`] items.
pub fn parse_pactl_sink_inputs(raw: &str) -> Vec<AppVolume> {
    let mut out = Vec::new();
    let mut cur_id: Option<String> = None;
    let mut cur_name: Option<String> = None;
    let mut cur_vol: f32 = 1.0;
    let mut cur_muted = false;

    let flush = |out: &mut Vec<AppVolume>,
                 id: &mut Option<String>,
                 name: &mut Option<String>,
                 vol: &mut f32,
                 muted: &mut bool| {
        if let Some(id_val) = id.take() {
            let label = name.take().unwrap_or_else(|| format!("App #{id_val}"));
            out.push(AppVolume {
                id: id_val,
                name: label,
                icon: "speakerHigh".to_owned(),
                volume: (*vol).clamp(0.0, 1.0),
                muted: *muted,
            });
        }
        *vol = 1.0;
        *muted = false;
    };

    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Sink Input #") {
            flush(
                &mut out,
                &mut cur_id,
                &mut cur_name,
                &mut cur_vol,
                &mut cur_muted,
            );
            cur_id = Some(rest.trim().to_owned());
        } else if let Some(rest) = trimmed.strip_prefix("Mute:") {
            cur_muted = rest.trim().eq_ignore_ascii_case("yes");
        } else if trimmed.starts_with("Volume:") {
            if let Some(pct_str) = trimmed
                .split('%')
                .next()
                .and_then(|head| head.rsplit('/').next())
            {
                if let Ok(pct) = pct_str.trim().parse::<f32>() {
                    cur_vol = (pct / 100.0).clamp(0.0, 1.0);
                }
            }
        } else if let Some(rest) = trimmed.strip_prefix("application.name = ") {
            cur_name = Some(rest.trim().trim_matches('"').to_owned());
        }
    }
    flush(
        &mut out,
        &mut cur_id,
        &mut cur_name,
        &mut cur_vol,
        &mut cur_muted,
    );
    out
}

#[cfg(target_os = "linux")]
pub fn list_streams() -> Vec<AppVolume> {
    let Ok(out) = std::process::Command::new("pactl")
        .args(["list", "sink-inputs"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_pactl_sink_inputs(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(target_os = "linux")]
pub fn set_stream(id: &str, volume: f32, muted: bool) -> Result<(), String> {
    let pct = format!("{}%", (volume.clamp(0.0, 1.0) * 100.0).round() as u32);
    let _ = std::process::Command::new("pactl")
        .args(["set-sink-input-volume", id, &pct])
        .status()
        .map_err(|e| e.to_string())?;
    let _ = std::process::Command::new("pactl")
        .args(["set-sink-input-mute", id, if muted { "1" } else { "0" }])
        .status()
        .map_err(|e| e.to_string())?;
    Ok(())
}
