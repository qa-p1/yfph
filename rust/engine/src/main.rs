use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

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
    /// The see-through window for pointing at slides. Started by the engine.
    #[command(hide = true)]
    Overlay,
    /// Hears the hotkeys on a Mac. Started by the engine.
    #[command(hide = true)]
    Hotkeys,
    /// Check local system abilities and print one line per ability.
    Check,
    /// Start a role on the active paired phone.
    Start { role: String },
    /// Stop a role on the active paired phone.
    Stop { role: String },
    /// Run a preset by name (case-insensitive).
    Preset { name: String },
    /// Toggle or set microphone mute.
    Mute {
        #[arg(long)]
        toggle: bool,
        #[arg(long)]
        on: bool,
        #[arg(long)]
        off: bool,
    },
    /// Press a deck button by name (case-insensitive).
    Deck { button: String },
    /// Print current engine status.
    Status {
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    // Without this Windows gives sizes and places of a scaled screen that are not the real ones.
    #[cfg(target_os = "windows")]
    // SAFETY: called once, before any window or screen is used.
    unsafe {
        use windows::Win32::UI::HiDpi::{
            SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) => {
            let code = e.exit_code();
            let _ = e.print();
            return ExitCode::from(code as u8);
        }
    };
    log::debug!("yfph-engine protocol {}", yfph_core::PROTOCOL);

    match cli.command.unwrap_or(Sub::Serve) {
        Sub::Overlay => ExitCode::from(yfph_engine::overlay::run() as u8),
        #[cfg(target_os = "macos")]
        Sub::Hotkeys => ExitCode::from(yfph_engine::hotkeys::macos::run() as u8),
        #[cfg(not(target_os = "macos"))]
        Sub::Hotkeys => ExitCode::from(2),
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
        other => {
            let dir = resolve_data_dir(cli.dir);
            let args: Vec<String> = match other {
                Sub::Start { role } => vec!["start".to_string(), role],
                Sub::Stop { role } => vec!["stop".to_string(), role],
                Sub::Preset { name } => vec!["preset".to_string(), name],
                Sub::Mute { toggle: _, on, off } => {
                    let flag = if on {
                        "--on"
                    } else if off {
                        "--off"
                    } else {
                        "--toggle"
                    };
                    vec!["mute".to_string(), flag.to_string()]
                }
                Sub::Deck { button } => vec!["deck".to_string(), button],
                Sub::Status { json } => {
                    if json {
                        vec!["status".to_string(), "--json".to_string()]
                    } else {
                        vec!["status".to_string()]
                    }
                }
                Sub::Serve | Sub::Check | Sub::Overlay | Sub::Hotkeys => unreachable!(),
            };
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return ExitCode::from(yfph_engine::cli::EXIT_FAILED as u8);
            };
            let out = rt.block_on(yfph_engine::cli::run_cli(&dir, &args));
            if !out.stdout.is_empty() {
                println!("{}", out.stdout);
            }
            if !out.stderr.is_empty() {
                eprintln!("{}", out.stderr);
            }
            ExitCode::from(out.code as u8)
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
    for item in yfph_engine::setup::all_setups() {
        let key = match item.id() {
            "camera" => "vcam",
            "mic" => "vmic",
            other => other,
        };
        let (state, why) = item.look();
        let status = match state {
            yfph_core::model::SetupState::Ok => "ok".to_owned(),
            yfph_core::model::SetupState::Needed => format!("needs setup ({why})"),
            yfph_core::model::SetupState::Broken => format!("broken ({why})"),
        };
        println!("{key}: {status}");
    }
    println!("discovery: {}", check_discovery());
    println!("network: {}", check_network());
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
