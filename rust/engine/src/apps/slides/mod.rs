//! Slide metadata and presenter notes reader for PowerPoint and Keynote (G3).

use serde::{Deserialize, Serialize};

/// Current slide position and presenter notes shown on the Slides screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlideInfo {
    pub number: u32,
    pub count: u32,
    pub title: String,
    pub notes: String,
}

/// Parses a structured tab/record output (`number\tcount\ttitle\tnotes`) from PowerPoint/Keynote scripts.
pub fn parse_slide_output(raw: &str) -> Option<SlideInfo> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = trimmed.splitn(4, '\t');
    let number: u32 = parts.next()?.trim().parse().ok()?;
    let count: u32 = parts.next()?.trim().parse().ok()?;
    let title = parts.next().unwrap_or_default().trim().to_string();
    let notes = parts.next().unwrap_or_default().trim().to_string();
    if number == 0 || count == 0 {
        return None;
    }
    Some(SlideInfo {
        number,
        count,
        title,
        notes,
    })
}

/// Queries the active presentation app if it is PowerPoint or Keynote.
/// Returns `None` for unknown apps so the Slides page hides its slide-count and notes cards.
pub fn query_slide_info(front_app: &str) -> Option<SlideInfo> {
    let app = front_app.to_ascii_lowercase();
    let is_keynote = app.contains("keynote");
    let is_ppt = app.contains("powerpoint") || app.contains("powerpnt");
    if !is_keynote && !is_ppt {
        return None;
    }

    #[cfg(target_os = "macos")]
    {
        let script = if is_keynote {
            r#"tell application "Keynote"
                if playing is true then
                    tell front document
                        set n to slide number of current slide
                        set c to count of slides
                        set t to object text of default title item of current slide
                        set p to presenter notes of current slide
                        return (n as text) & tab & (c as text) & tab & t & tab & p
                    end tell
                end if
            end tell"#
        } else {
            r#"tell application "Microsoft PowerPoint"
                if exists slide show window 1 then
                    set v to slide show view of slide show window 1
                    set n to current show position of v
                    set c to count of slides of active presentation
                    return (n as text) & tab & (c as text) & tab & "" & tab & ""
                end if
            end tell"#
        };
        let out = std::process::Command::new("osascript")
            .args(["-e", script])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        return parse_slide_output(&String::from_utf8_lossy(&out.stdout));
    }

    #[cfg(target_os = "windows")]
    {
        if !is_ppt {
            return None;
        }
        let ps =
            "$p = [Runtime.InteropServices.Marshal]::GetActiveObject('PowerPoint.Application'); \
            $v = $p.SlideShowWindows.Item(1).View; \
            $n = $v.CurrentShowPosition; \
            $c = $p.ActivePresentation.Slides.Count; \
            $notes = $v.Slide.NotesPage.Shapes.Placeholders.Item(2).TextFrame.TextRange.Text; \
            Write-Output \"$n`t$c`t`t$notes\"";
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", ps])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        return parse_slide_output(&String::from_utf8_lossy(&out.stdout));
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        None
    }
}
