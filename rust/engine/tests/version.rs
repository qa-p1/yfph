use std::process::Command;

#[test]
fn version_flag_prints_engine_version() {
    let exe = env!("CARGO_BIN_EXE_yfph-engine");
    let out = Command::new(exe)
        .arg("--version")
        .output()
        .expect("run yfph-engine --version");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.trim(), "yfph-engine 1.0.0");
}
