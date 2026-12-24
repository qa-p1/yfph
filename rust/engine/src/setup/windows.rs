//! What Windows wants once. Windows asks the person before anything is installed.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use yfph_core::model::SetupState;

use super::{failed, not_yet, open, ready, Done, Step};
use crate::vcam::windows as vcam;

pub(super) const STEPS: &[Step] = &[
    Step {
        id: "input",
        title: "Pointer and keys",
        look: || ready("Phones can move the pointer and type."),
        run: || Ok(()),
        undo: || Ok(()),
    },
    Step {
        id: "camera",
        title: "yfph Camera",
        look: look_camera,
        run: camera_on,
        undo: camera_off,
    },
    Step {
        id: "mic",
        title: "yfph Mic",
        look: look_mic,
        run: mic_on,
        undo: || open("ms-settings:appsfeatures"),
    },
    Step {
        id: "pad",
        title: "Game controller",
        look: look_pad,
        run: || {
            winget(
                "install",
                PAD,
                "https://github.com/nefarius/ViGEmBus/releases/latest",
            )
        },
        undo: || winget("uninstall", PAD, "ms-settings:appsfeatures"),
    },
    Step {
        id: "screens",
        title: "Extra screens",
        look: look_screens,
        run: || winget("install", SCREENS, SCREENS_PAGE),
        undo: || winget("uninstall", SCREENS, "ms-settings:appsfeatures"),
    },
];

const PAD: &str = "ViGEm.ViGEmBus";
const SCREENS: &str = "VirtualDrivers.Virtual-Display-Driver";
const SCREENS_PAGE: &str =
    "https://github.com/VirtualDrivers/Virtual-Display-Driver/releases/latest";
/// No black window.
const QUIET: u32 = 0x0800_0000;

fn powershell(script: &str) -> std::io::Result<std::process::Output> {
    Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .creation_flags(QUIET)
        .output()
}

/// Runs a program as administrator and waits. Windows asks the person first.
fn as_admin(file: &str, args: &str) -> Done {
    let quote = |s: &str| s.replace('\'', "''");
    let script = format!(
        "try {{ $p = Start-Process -FilePath '{}' -ArgumentList '{}' -Verb RunAs -WindowStyle Hidden \
         -Wait -PassThru -ErrorAction Stop; exit $p.ExitCode }} catch {{ exit 1223 }}",
        quote(file),
        quote(args)
    );
    let out = powershell(&script).map_err(|e| failed(e.to_string()))?;
    match out.status.code() {
        // 3010: done, and Windows wants to be started again.
        Some(0 | 3010) => Ok(()),
        Some(1223) => Err(failed("Windows did not get your yes. Try again.")),
        code => Err(failed(format!("Windows could not do it ({code:?})."))),
    }
}

fn winget(what: &str, id: &str, page: &str) -> Done {
    let mut args = vec![
        what,
        "--id",
        id,
        "-e",
        "--silent",
        "--accept-source-agreements",
    ];
    if what == "install" {
        args.push("--accept-package-agreements");
    }
    let out = Command::new("winget")
        .args(args)
        .creation_flags(QUIET)
        .output();
    match out {
        Ok(o) if o.status.success() => Ok(()),
        // It is there already.
        Ok(o) if o.status.code() == Some(0x8A15_002Bu32 as i32) => Ok(()),
        Ok(o) => {
            log::warn!("winget {id}: {}", String::from_utf8_lossy(&o.stdout));
            open(page)?;
            Err(failed(
                "Windows could not fetch it. Its page is open now: run the installer there.",
            ))
        }
        // Old systems have no winget.
        Err(_) => {
            open(page)?;
            Err(failed("Its page is open now: run the installer there."))
        }
    }
}

/// A part of the camera beside this program. Old apps need the one with 32 bits.
fn camera_part(name: &str) -> Option<PathBuf> {
    let at = std::env::current_exe().ok()?.with_file_name(name);
    at.is_file().then_some(at)
}

const MISSING: &str = "A part of yfph is missing: yfph_vcam.dll. Install yfph again.";

fn look_camera() -> (SetupState, String) {
    let there = [vcam::CLASS, vcam::CLASS_10]
        .iter()
        .find_map(|c| vcam::part_of(c));
    let ours = camera_part("yfph_vcam.dll");
    match (there, ours) {
        (Some(a), Some(b)) if std::fs::read(&a).ok() != std::fs::read(&b).ok() => {
            let why = "yfph was updated. Set the camera up again, so that it fits.";
            (SetupState::Broken, why.to_owned())
        }
        (Some(_), _) => ready("Choose yfph Camera in Zoom, Discord, OBS or your browser."),
        (None, None) => (SetupState::Broken, MISSING.to_owned()),
        (None, Some(_)) => not_yet("Adds a camera called yfph Camera that every app can choose."),
    }
}

/// Runs a script of PowerShell as administrator.
fn script_as_admin(script: &str) -> Done {
    use base64::Engine as _;
    let wide: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let packed = base64::engine::general_purpose::STANDARD.encode(wide);
    as_admin(
        "powershell.exe",
        &format!("-NoProfile -ExecutionPolicy Bypass -EncodedCommand {packed}"),
    )
}

/// Windows' camera service may not read the folders of a person, so the camera gets a place of its
/// own. A file that an app still uses can be renamed, but not replaced.
const CAMERA_ON: &str = r#"$ErrorActionPreference = 'Stop'
$to = Join-Path $env:ProgramFiles 'yfph Camera'
New-Item -ItemType Directory -Force $to | Out-Null
Stop-Service FrameServerMonitor, FrameServer -Force -ErrorAction SilentlyContinue
Get-ChildItem $to -Filter '*.old' | Remove-Item -Force -ErrorAction SilentlyContinue
foreach ($n in 'yfph_vcam.dll', 'yfph_vcam32.dll') {
  $from = Join-Path $here $n
  if (-not (Test-Path $from)) { continue }
  $file = Join-Path $to $n
  if (Test-Path $file) { Rename-Item $file "$n.$([DateTime]::Now.Ticks).old" }
  Copy-Item $from $file
  Unblock-File $file
  $reg = if ($n -match '32') { 'SysWOW64' } else { 'System32' }
  $p = Start-Process "$env:SystemRoot\$reg\regsvr32.exe" "/s `"$file`"" -Wait -PassThru
  if ($p.ExitCode -ne 0) { exit $p.ExitCode }
}
"#;
const CAMERA_OFF: &str = r#"$to = Join-Path $env:ProgramFiles 'yfph Camera'
Stop-Service FrameServerMonitor, FrameServer -Force -ErrorAction SilentlyContinue
foreach ($n in 'yfph_vcam.dll', 'yfph_vcam32.dll') {
  $file = Join-Path $to $n
  if (-not (Test-Path $file)) { continue }
  $reg = if ($n -match '32') { 'SysWOW64' } else { 'System32' }
  Start-Process "$env:SystemRoot\$reg\regsvr32.exe" "/u /s `"$file`"" -Wait
}
Remove-Item $to -Recurse -Force -ErrorAction SilentlyContinue
exit 0
"#;

/// The rule that lets phones in. Only devices that were paired get further than the first word.
const FIREWALL_ON: &str = r#"$exe = Join-Path $here 'yfph-engine.exe'
Get-NetFirewallRule -DisplayName 'yfph' -ErrorAction SilentlyContinue | Remove-NetFirewallRule
New-NetFirewallRule -DisplayName 'yfph' -Direction Inbound -Action Allow -Program $exe -Profile Any | Out-Null
"#;
const FIREWALL_OFF: &str =
    "Get-NetFirewallRule -DisplayName 'yfph' -ErrorAction SilentlyContinue | \
     Remove-NetFirewallRule\n";

/// Called by the installer, which has the rights already. `show` runs as the person whose list of cameras it is.
pub fn installer(what: &str) -> Done {
    let run = |script: String| {
        let out = powershell(&script).map_err(|e| failed(e.to_string()))?;
        if out.status.success() {
            return Ok(());
        }
        Err(failed(String::from_utf8_lossy(&out.stderr).into_owned()))
    };
    let exe = std::env::current_exe().map_err(|e| failed(e.to_string()))?;
    let here = exe.parent().unwrap_or(&exe).to_string_lossy();
    let here = format!("$here = '{}'\n", here.replace('\'', "''"));
    match what {
        // The rule first: the camera's script ends the program when something of it fails.
        "on" => run(format!("{here}{FIREWALL_ON}{CAMERA_ON}")),
        "off" => run(format!("{FIREWALL_OFF}{CAMERA_OFF}")),
        // Whether there is anything that needs an administrator to take away.
        "there" => run(
            "if ((Test-Path (Join-Path $env:ProgramFiles 'yfph Camera')) -or \
             (Get-NetFirewallRule -DisplayName 'yfph' -ErrorAction SilentlyContinue)) { exit 0 }\nexit 1"
                .to_owned(),
        ),
        "show" => vcam::show_camera(true).map_err(|e| failed(e.to_string())),
        "hide" => vcam::show_camera(false).map_err(|e| failed(e.to_string())),
        _ => Err(failed("on, off, there, show or hide")),
    }
}

fn camera_on() -> Done {
    let part = camera_part("yfph_vcam.dll").ok_or_else(|| failed(MISSING))?;
    let here = part.parent().unwrap_or(&part).to_string_lossy();
    let here = here.replace('\'', "''");
    script_as_admin(&format!("$here = '{here}'\n{CAMERA_ON}"))?;
    vcam::show_camera(true).map_err(|e| failed(e.to_string()))
}

fn camera_off() -> Done {
    if let Err(e) = vcam::show_camera(false) {
        log::warn!("{e}");
    }
    script_as_admin(CAMERA_OFF)
}

fn look_mic() -> (SetupState, String) {
    if crate::vmic::windows::WindowsVMic::open().is_ok() {
        ready("Choose CABLE Output as the microphone in your apps.")
    } else {
        not_yet("Apps can hear your phone through VB-CABLE, a free sound cable by VB-Audio.")
    }
}

const CABLE: &str = "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack45.zip";
const CABLE_PAGE: &str = "https://vb-audio.com/Cable/";

/// Fetches VB-CABLE from its maker and runs its installer.
fn mic_on() -> Done {
    let by_hand = |e: String| {
        log::warn!("VB-CABLE: {e}");
        let _ = open(CABLE_PAGE);
        failed("VB-CABLE could not be fetched. Its page is open now: run the installer there.")
    };
    let dir = std::env::temp_dir().join("yfph-cable");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| by_hand(e.to_string()))?;
    let zip = dir.join("cable.zip");
    let mut got = ureq::get(CABLE)
        .call()
        .map_err(|e| by_hand(e.to_string()))?;
    let bytes = got
        .body_mut()
        .read_to_vec()
        .map_err(|e| by_hand(e.to_string()))?;
    std::fs::write(&zip, bytes).map_err(|e| by_hand(e.to_string()))?;
    // Only what VB-Audio signed is run as administrator.
    let setup = dir.join("VBCABLE_Setup_x64.exe");
    let script = format!(
        "$ErrorActionPreference='Stop'; Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force; \
         $s = Get-AuthenticodeSignature '{}'; \
         if ($s.Status -ne 'Valid' -or $s.SignerCertificate.Subject -notmatch 'BUREL|VB-AUDIO') {{ exit 9 }}",
        zip.display(),
        dir.display(),
        setup.display()
    );
    let out = powershell(&script).map_err(|e| by_hand(e.to_string()))?;
    if !out.status.success() {
        return Err(by_hand(String::from_utf8_lossy(&out.stderr).into_owned()));
    }
    let done = as_admin(&setup.to_string_lossy(), "-i -h");
    let _ = std::fs::remove_dir_all(&dir);
    done
}

fn look_pad() -> (SetupState, String) {
    if crate::gamepad::windows::WindowsPad::open().is_ok() {
        ready("Games see your phone as a controller.")
    } else {
        not_yet("Games see your phone as a controller through ViGEmBus, a free driver.")
    }
}

fn look_screens() -> (SetupState, String) {
    if crate::media::screen::extra::driver_ready() {
        ready("Phones and tablets can be one more monitor.")
    } else {
        not_yet("Makes a phone one more monitor, with the free Virtual Display Driver.")
    }
}
