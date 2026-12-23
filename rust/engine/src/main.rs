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
    /// What the installer of Windows adds and removes: the camera and the rule for the firewall. It runs as
    /// administrator, and once more with `show` as the person.
    #[command(hide = true)]
    Parts { what: String },
    /// Open yfph.
    Open,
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

    // As `yfph` it is the command for a terminal, and alone that opens the app.
    let named = env::args_os().next().map(PathBuf::from);
    let named = named.and_then(|p| Some(p.file_stem()?.eq_ignore_ascii_case("yfph")));
    let alone = if named == Some(true) {
        Sub::Open
    } else {
        Sub::Serve
    };
    match cli.command.unwrap_or(alone) {
        Sub::Open => open_app(),
        #[cfg(target_os = "windows")]
        Sub::Parts { what } => match yfph_engine::setup::windows::installer(&what) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{}", e.message);
                ExitCode::FAILURE
            }
        },
        #[cfg(not(target_os = "windows"))]
        Sub::Parts { .. } => ExitCode::from(2),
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
                Sub::Serve
                | Sub::Check
                | Sub::Overlay
                | Sub::Hotkeys
                | Sub::Open
                | Sub::Parts { .. } => unreachable!(),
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

/// Starts the app that lies beside this program.
fn open_app() -> ExitCode {
    let name = if cfg!(windows) { "yfph.exe" } else { "yfph" };
    let app = env::current_exe().ok().map(|e| e.with_file_name(name));
    let Some(app) = app.filter(|a| a.is_file()) else {
        eprintln!("The app is not beside this program.");
        return ExitCode::from(yfph_engine::cli::EXIT_FAILED as u8);
    };
    let quiet = std::process::Stdio::null;
    let begun = std::process::Command::new(app)
        .stdin(quiet())
        .stdout(quiet())
        .stderr(quiet())
        .spawn();
    match begun {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("yfph did not open: {e}");
            ExitCode::from(yfph_engine::cli::EXIT_FAILED as u8)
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
    println!("models: {}", check_models());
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

/// Whether everything that sees and hears came along.
fn check_models() -> String {
    let dir = yfph_engine::parts::models_dir();
    let missing: Vec<&str> = yfph_engine::parts::MODELS
        .iter()
        .copied()
        .filter(|m| !dir.join(m).is_file())
        .collect();
    let sounds = yfph_engine::parts::assets_dir().join("sounds/pads.json");
    if !missing.is_empty() {
        format!("missing ({})", missing.join(", "))
    } else if !sounds.is_file() {
        "missing (sounds)".to_owned()
    } else {
        "ok".to_owned()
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

/// The name of the app for the system.
#[cfg(not(target_os = "windows"))]
const ID: &str = "io.github.qap1.yfph";

/// The same folder as the app's, which `path_provider` gives it (`lib/app/boot.dart`).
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
            return PathBuf::from(appdata).join("io.github.qap1").join("yfph");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = env::var("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join(ID);
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Ok(xdg) = env::var("XDG_DATA_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg).join(ID);
            }
        }
        if let Ok(home) = env::var("HOME") {
            return PathBuf::from(home).join(".local").join("share").join(ID);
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
