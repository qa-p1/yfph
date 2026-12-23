use std::env;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, ExitCode};

use clap::{Parser, Subcommand};
use mdns_sd::ServiceDaemon;
use yfph_core::identity::Identity;
use yfph_core::model::{Me, RoleId};
use yfph_core::offer::local_addrs;
use yfph_engine::ipc::{IpcServer, DEFAULT_ORPHAN_TIMEOUT};
use yfph_engine::session::{host_device_kind, Session, SessionConfig};

#[derive(Parser, Debug)]
#[command(
    name = "yfph-engine",
    version = yfph_core::VERSION,
    about = "yfph background engine"
)]
struct Cli {
    /// Override the data directory (also respects YFPH_DIR).
    #[arg(long, global = true)]
    dir: Option<PathBuf>,

    /// Optional link listener TCP port (defaults to 47110 or any free port).
    #[arg(long, global = true)]
    port: Option<u16>,

    #[command(subcommand)]
    command: Option<Sub>,
}

#[derive(Subcommand, Debug)]
enum Sub {
    /// Run the background engine and loopback IPC server (default).
    Serve,
    /// Check local system abilities and print one line per ability.
    Check,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    log::debug!("yfph-engine protocol {}", yfph_core::PROTOCOL);

    match cli.command.unwrap_or(Sub::Serve) {
        Sub::Check => {
            run_check();
            ExitCode::SUCCESS
        }
        Sub::Serve => {
            let dir = resolve_data_dir(cli.dir);
            match run_serve(dir, cli.port) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    log::error!("yfph-engine failed: {err}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}

fn run_serve(dir: PathBuf, port: Option<u16>) -> Result<(), String> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("failed to start runtime: {e}"))?;

    rt.block_on(async move {
        let base_id = Identity::load_or_create(&dir).map_err(|e| e.to_string())?;
        let host_name = host_display_name();
        let me = Me {
            id: base_id.me().id.clone(),
            name: host_name,
            kind: host_device_kind(),
            can: vec![
                RoleId::Camera,
                RoleId::Mic,
                RoleId::Touchpad,
                RoleId::Keyboard,
                RoleId::Media,
                RoleId::Deck,
                RoleId::Slides,
            ],
        };

        let session = Session::start(SessionConfig {
            dir: dir.clone(),
            me,
            key: None,
            port,
            ask: false,
            announce: true,
        })
        .await
        .map_err(|e| e.to_string())?;

        let mut ipc = IpcServer::start(dir, session.clone(), Some(DEFAULT_ORPHAN_TIMEOUT))
            .await
            .map_err(|e| e.to_string())?;

        tokio::select! {
            () = ipc.wait_stopped() => {}
            _ = tokio::signal::ctrl_c() => {
                session.shutdown_gracefully();
            }
        }

        ipc.stop();
        Ok(())
    })
}

fn run_check() {
    println!("input: {}", check_input());
    println!("vcam: {}", check_vcam());
    println!("vmic: {}", check_vmic());
    println!("discovery: {}", check_discovery());
    println!("network: {}", check_network());
}

fn check_input() -> String {
    #[cfg(target_os = "linux")]
    {
        let uinput = Path::new("/dev/uinput");
        if !uinput.exists() {
            return "needs setup (uinput device not present)".to_owned();
        }
        match OpenOptions::new().write(true).open(uinput) {
            Ok(_) => "ok".to_owned(),
            Err(_) => "needs setup (no write permission on /dev/uinput)".to_owned(),
        }
    }
    #[cfg(target_os = "macos")]
    {
        "needs setup (Accessibility permission checked at runtime)".to_owned()
    }
    #[cfg(target_os = "windows")]
    {
        "ok".to_owned()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        "not supported on this platform".to_owned()
    }
}

fn check_vcam() -> String {
    #[cfg(target_os = "linux")]
    {
        if Path::new("/sys/module/v4l2loopback").exists() {
            "ok".to_owned()
        } else {
            "needs setup (v4l2loopback module not loaded)".to_owned()
        }
    }
    #[cfg(target_os = "macos")]
    {
        "needs setup (OBS Virtual Camera extension not detected)".to_owned()
    }
    #[cfg(target_os = "windows")]
    {
        "needs setup (virtual camera driver not registered)".to_owned()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        "not supported on this platform".to_owned()
    }
}

fn check_vmic() -> String {
    #[cfg(target_os = "linux")]
    {
        match ProcessCommand::new("pactl").arg("--version").output() {
            Ok(out) if out.status.success() => "ok".to_owned(),
            _ => "needs setup (pactl not available)".to_owned(),
        }
    }
    #[cfg(target_os = "macos")]
    {
        if Path::new("/Library/Audio/Plug-Ins/HAL/yfph.driver").exists() {
            "ok".to_owned()
        } else {
            "needs setup (yfph audio driver not installed)".to_owned()
        }
    }
    #[cfg(target_os = "windows")]
    {
        "needs setup (VB-Cable not detected)".to_owned()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        "not supported on this platform".to_owned()
    }
}

fn check_discovery() -> String {
    match ServiceDaemon::new() {
        Ok(daemon) => {
            let _ = daemon.shutdown();
            "ok".to_owned()
        }
        Err(err) => format!("unavailable ({err})"),
    }
}

fn check_network() -> String {
    let addrs = local_addrs();
    if addrs.is_empty() {
        "ok (loopback only)".to_owned()
    } else {
        format!("ok ({} address(es))", addrs.len())
    }
}

fn resolve_data_dir(cli_dir: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = cli_dir {
        return dir;
    }
    if let Ok(env_dir) = env::var("YFPH_DIR") {
        if !env_dir.trim().is_empty() {
            return PathBuf::from(env_dir);
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = env::var("APPDATA") {
            return PathBuf::from(appdata).join("yfph");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = env::var("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("yfph");
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Ok(xdg) = env::var("XDG_DATA_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg).join("yfph");
            }
        }
        if let Ok(home) = env::var("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("yfph");
        }
    }
    env::temp_dir().join("yfph")
}

fn host_display_name() -> String {
    for key in ["HOSTNAME", "COMPUTERNAME"] {
        if let Ok(val) = env::var(key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(raw) = std::fs::read_to_string("/etc/hostname") {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
    }
    "My Computer".to_owned()
}
