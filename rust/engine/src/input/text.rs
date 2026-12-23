//! Cross-platform Unicode text injection helpers (C2).
//!
//! Splits text into ASCII layout-friendly runs vs. extended Unicode segments that
//! require UTF-16 `KEYEVENTF_UNICODE` (Windows), `CGEventKeyboardSetUnicodeString` (macOS),
//! or clipboard paste + restore (Linux when the active XKB layout lacks the character).

/// Classification of one character for Linux layout vs. clipboard paste routing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextSegment {
    /// Direct key presses (ASCII printable + newline/tab) mapped cleanly through layout.
    Direct(Vec<(u16, bool)>), // (HID code, needs_shift)
    /// Arbitrary Unicode text (e.g., "é", "☕", "नमस्ते") sent via Unicode injection or paste+restore.
    Unicode(String),
}

/// Converts a single US-layout ASCII character into `(hid_usage, shift)`.
pub fn ascii_to_hid(ch: char) -> Option<(u16, bool)> {
    match ch {
        'a'..='z' => Some((0x04 + (ch as u16 - 'a' as u16), false)),
        'A'..='Z' => Some((0x04 + (ch as u16 - 'A' as u16), true)),
        '1'..='9' => Some((0x1E + (ch as u16 - '1' as u16), false)),
        '0' => Some((0x27, false)),
        '\n' | '\r' => Some((0x28, false)),
        '\t' => Some((0x2B, false)),
        ' ' => Some((0x2C, false)),
        '-' => Some((0x2D, false)),
        '_' => Some((0x2D, true)),
        '=' => Some((0x2E, false)),
        '+' => Some((0x2E, true)),
        '[' => Some((0x2F, false)),
        '{' => Some((0x2F, true)),
        ']' => Some((0x30, false)),
        '}' => Some((0x30, true)),
        '\\' => Some((0x31, false)),
        '|' => Some((0x31, true)),
        ';' => Some((0x33, false)),
        ':' => Some((0x33, true)),
        '\'' => Some((0x34, false)),
        '"' => Some((0x34, true)),
        '`' => Some((0x35, false)),
        '~' => Some((0x35, true)),
        ',' => Some((0x36, false)),
        '<' => Some((0x36, true)),
        '.' => Some((0x37, false)),
        '>' => Some((0x37, true)),
        '/' => Some((0x38, false)),
        '?' => Some((0x38, true)),
        '!' => Some((0x1E, true)),
        '@' => Some((0x1F, true)),
        '#' => Some((0x20, true)),
        '$' => Some((0x21, true)),
        '%' => Some((0x22, true)),
        '^' => Some((0x23, true)),
        '&' => Some((0x24, true)),
        '*' => Some((0x25, true)),
        '(' => Some((0x26, true)),
        ')' => Some((0x27, true)),
        _ => None,
    }
}

/// Segments arbitrary UTF-8 input into direct key runs and Unicode paste runs, preserving exact order.
pub fn segment_text(s: &str) -> Vec<TextSegment> {
    let mut out = Vec::new();
    let mut cur_direct: Vec<(u16, bool)> = Vec::new();
    let mut cur_uni = String::new();

    for ch in s.chars() {
        if let Some(pair) = ascii_to_hid(ch) {
            if !cur_uni.is_empty() {
                out.push(TextSegment::Unicode(std::mem::take(&mut cur_uni)));
            }
            cur_direct.push(pair);
        } else {
            if !cur_direct.is_empty() {
                out.push(TextSegment::Direct(std::mem::take(&mut cur_direct)));
            }
            cur_uni.push(ch);
        }
    }
    if !cur_direct.is_empty() {
        out.push(TextSegment::Direct(cur_direct));
    }
    if !cur_uni.is_empty() {
        out.push(TextSegment::Unicode(cur_uni));
    }
    out
}

/// Applies a `back` deletion count (in Unicode scalar/grapheme units) + `text` insertion to a buffer.
pub fn apply_text_diff(buf: &mut String, back: u32, text: &str) {
    for _ in 0..back {
        buf.pop();
    }
    buf.push_str(text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_mixed_unicode_in_order() {
        let segs = segment_text("Café ☕ नमस्ते");
        assert!(matches!(&segs[0], TextSegment::Direct(_))); // "Caf"
        assert!(matches!(&segs[1], TextSegment::Unicode(u) if u == "é"));
        assert!(matches!(&segs[2], TextSegment::Direct(_))); // " "
        assert!(matches!(&segs[3], TextSegment::Unicode(u) if u == "☕"));
        assert!(matches!(&segs[4], TextSegment::Direct(_))); // " "
        assert!(matches!(&segs[5], TextSegment::Unicode(u) if u == "नमस्ते"));
    }
}
