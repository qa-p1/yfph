//! Which slide is shown, with its notes, from PowerPoint and Keynote.

use serde::{Deserialize, Serialize};
#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SlideInfo {
    pub number: u32,
    pub count: u32,
    pub title: String,
    pub next: String,
    pub notes: String,
}

/// One line of the script below. None when no slides run.
pub fn parse_line(line: &str) -> Option<SlideInfo> {
    let mut i: SlideInfo = serde_json::from_str(line.trim()).ok()?;
    if i.number == 0 || i.count == 0 {
        return None;
    }
    for s in [&mut i.title, &mut i.next, &mut i.notes] {
        // PowerPoint ends lines with 13 and 11.
        let clean = s.replace(['\r', '\u{b}'], "\n");
        *s = clean.trim().chars().take(4_000).collect();
    }
    Some(i)
}

/// What the script on a Mac gives: the five parts with the "record" sign between them.
pub fn parse_parts(raw: &str) -> Option<SlideInfo> {
    let mut p = raw.trim_end_matches('\n').split('\u{1e}');
    let info = SlideInfo {
        number: p.next()?.trim().parse().ok()?,
        count: p.next()?.trim().parse().ok()?,
        title: p.next().unwrap_or_default().to_owned(),
        next: p.next().unwrap_or_default().to_owned(),
        notes: p.next().unwrap_or_default().to_owned(),
    };
    parse_line(&serde_json::to_string(&info).ok()?)
}

/// Looks again and again while it lives. Asking costs a moment, so it has a thread of its own.
pub struct SlideReader {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    last: Arc<Mutex<Option<SlideInfo>>>,
    #[cfg(target_os = "windows")]
    child: Option<std::process::Child>,
    #[cfg(target_os = "macos")]
    stop: Arc<std::sync::atomic::AtomicBool>,
}

#[cfg(target_os = "windows")]
const SCRIPT: &str = r"$ErrorActionPreference='SilentlyContinue'
[Console]::OutputEncoding=[Text.Encoding]::UTF8
function T($s){ if($s.Shapes.HasTitle){ [string]$s.Shapes.Title.TextFrame.TextRange.Text } else { '' } }
while($true){
  $o=@{number=0;count=0;title='';next='';notes=''}
  if(Get-Process POWERPNT){
    $p=$null
    try{ $p=[Runtime.InteropServices.Marshal]::GetActiveObject('PowerPoint.Application') }catch{}
    if($p -and $p.SlideShowWindows.Count -gt 0){
      $w=$p.SlideShowWindows.Item(1); $all=$w.Presentation.Slides; $s=$w.View.Slide
      if($s){
        $o.number=[int]$s.SlideIndex; $o.count=[int]$all.Count; $o.title=T $s
        if($o.number -lt $o.count){ $o.next=T $all.Item($o.number+1) }
        foreach($h in $s.NotesPage.Shapes){
          if($h.Type -eq 14 -and $h.PlaceholderFormat.Type -eq 2){ $o.notes=[string]$h.TextFrame.TextRange.Text }
        }
      }
    }
    $p=$null; $w=$null; $s=$null; $all=$null; [GC]::Collect()
  }
  [Console]::WriteLine(($o | ConvertTo-Json -Compress))
  Start-Sleep -Milliseconds 700
}";

#[cfg(target_os = "macos")]
const SCRIPT: &str = r#"set s to character id 30
if application "Keynote" is running then
  tell application "Keynote"
    if playing is true then
      tell front document
        set n to slide number of current slide
        set c to count of slides
        set t to ""
        set x to ""
        try
          set t to object text of default title item of current slide
        end try
        try
          if n < c then set x to object text of default title item of slide (n + 1)
        end try
        return (n as text) & s & (c as text) & s & t & s & x & s & (presenter notes of current slide)
      end tell
    end if
  end tell
end if
if application "Microsoft PowerPoint" is running then
  tell application "Microsoft PowerPoint"
    if (count of slide show windows) > 0 then
      set v to slide show view of slide show window 1
      set n to slide index of slide of v
      set c to count of slides of active presentation
      set t to ""
      set x to ""
      set o to ""
      try
        set t to content of text range of text frame of title of slide n of active presentation
      end try
      try
        if n < c then set x to content of text range of text frame of title of slide (n + 1) of active presentation
      end try
      try
        set o to content of text range of text frame of place holder 2 of notes page of slide n of active presentation
      end try
      return (n as text) & s & (c as text) & s & t & s & x & s & o
    end if
  end tell
end if
return """#;

impl SlideReader {
    #[cfg(target_os = "windows")]
    pub fn start() -> Self {
        use std::io::BufRead;
        use std::os::windows::process::CommandExt;
        let last = Arc::<Mutex<Option<SlideInfo>>>::default();
        let mut child = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            // CREATE_NO_WINDOW
            .creation_flags(0x0800_0000)
            .spawn()
            .ok();
        if let Some(out) = child.as_mut().and_then(|c| c.stdout.take()) {
            let last = Arc::clone(&last);
            std::thread::spawn(move || {
                for l in std::io::BufReader::new(out).lines() {
                    let Ok(l) = l else { return };
                    *last.lock().unwrap_or_else(|e| e.into_inner()) = parse_line(&l);
                }
            });
        }
        Self { last, child }
    }

    #[cfg(target_os = "macos")]
    pub fn start() -> Self {
        use std::sync::atomic::{AtomicBool, Ordering};
        let last = Arc::<Mutex<Option<SlideInfo>>>::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (l, s) = (Arc::clone(&last), Arc::clone(&stop));
        std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                let out = std::process::Command::new("osascript")
                    .args(["-e", SCRIPT])
                    .output();
                let got = out
                    .ok()
                    .filter(|o| o.status.success())
                    .and_then(|o| parse_parts(&String::from_utf8_lossy(&o.stdout)));
                *l.lock().unwrap_or_else(|e| e.into_inner()) = got;
                std::thread::sleep(std::time::Duration::from_millis(700));
            }
        });
        Self { last, stop }
    }

    /// No program for slides on Linux tells which slide it shows.
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    pub fn start() -> Self {
        Self {}
    }

    pub fn now(&self) -> Option<SlideInfo> {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            self.last.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        None
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
impl Drop for SlideReader {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        #[cfg(target_os = "macos")]
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ways_of_telling_are_read() {
        let a = parse_line(
            r#"{"number":3,"count":18,"title":"Demo","next":"Prices","notes":"Speak\rslowly\u000b"}"#,
        )
        .expect("slide");
        assert_eq!((a.number, a.count), (3, 18));
        assert_eq!(a.notes, "Speak\nslowly");
        assert!(parse_line(r#"{"number":0,"count":0}"#).is_none());
        assert!(parse_line("nonsense").is_none());

        let b = parse_parts("3\u{1e}18\u{1e}Demo\u{1e}Prices\u{1e}Speak\nslowly\n").expect("slide");
        assert_eq!(a, b);
        assert!(parse_parts("\n").is_none());
    }
}
