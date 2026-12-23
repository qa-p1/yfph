//! Android ADB reverse TCP tunnel helper for USB debugging cable connections (K1).

/// Plans the `adb reverse` commands needed for control + WebRTC TCP media tunnel.
pub fn adb_reverse_args(
    serial: Option<&str>,
    control_port: u16,
    media_port: u16,
) -> Vec<Vec<String>> {
    let mut prefix: Vec<String> = Vec::new();
    if let Some(s) = serial {
        prefix.push("-s".to_string());
        prefix.push(s.to_string());
    }
    let mut ctrl = prefix.clone();
    ctrl.extend([
        "reverse".to_string(),
        format!("tcp:{control_port}"),
        format!("tcp:{control_port}"),
    ]);
    let mut media = prefix;
    media.extend([
        "reverse".to_string(),
        format!("tcp:{media_port}"),
        format!("tcp:{media_port}"),
    ]);
    vec![ctrl, media]
}

/// Parses `adb devices` stdout into connected authorized device serials.
pub fn parse_adb_devices(output: &str) -> Vec<String> {
    let mut serials = Vec::new();
    for line in output.lines().skip(1) {
        let mut cols = line.split_whitespace();
        let Some(serial) = cols.next() else { continue };
        let Some(state) = cols.next() else { continue };
        if state == "device" {
            serials.push(serial.to_string());
        }
    }
    serials
}
