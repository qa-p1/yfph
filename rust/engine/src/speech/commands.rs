//! What is said to yfph and not to be written: "new line", "delete that", "open Chrome", "mute me".

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Say {
    Write(String),
    Line,
    Paragraph,
    Delete,
    Open(String),
    Mute,
    Stop,
}

/// The words in the languages that translate, too. Each stands alone as a sentence.
const LINE: &[&str] = &[
    "new line",
    "newline",
    "next line",
    "neue zeile",
    "nueva línea",
    "nouvelle ligne",
    "à la ligne",
    "nuova riga",
    "nova linha",
    "новая строка",
    "新しい行",
    "改行",
    "换行",
];
const PARAGRAPH: &[&str] = &[
    "new paragraph",
    "neuer absatz",
    "nuevo párrafo",
    "nouveau paragraphe",
    "nuovo paragrafo",
    "novo parágrafo",
    "новый абзац",
];
const DELETE: &[&str] = &[
    "delete that",
    "scratch that",
    "delete this",
    "lösch das",
    "lösche das",
    "borra eso",
    "efface ça",
    "cancella questo",
    "apaga isso",
    "удали это",
];
const MUTE: &[&str] = &[
    "mute me",
    "mute my mic",
    "mute my microphone",
    "schalte mich stumm",
    "stummschalten",
    "siléncame",
    "coupe mon micro",
    "silenziami",
    "me silencie",
    "выключи микрофон",
];
const STOP: &[&str] = &[
    "stop listening",
    "stop dictation",
    "stop dictating",
    "hör auf zu hören",
    "diktat beenden",
    "deja de escuchar",
    "arrête d'écouter",
    "smetti di ascoltare",
    "pare de ouvir",
];
const OPEN: &[&str] = &["open ", "öffne ", "abre ", "ouvre ", "apri ", "открой "];

fn bare(s: &str) -> String {
    s.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
        .replace('’', "'")
}

/// The parts of what was said, in their order. `knows` says whether there is such a program: "open the
/// window" is otherwise a sentence.
pub fn read(text: &str, knows: &dyn Fn(&str) -> bool) -> Vec<Say> {
    let mut out: Vec<Say> = Vec::new();
    for part in pieces(text) {
        let b = bare(&part);
        let is = |all: &[&str]| all.contains(&b.as_str());
        let program = OPEN
            .iter()
            .find_map(|o| b.strip_prefix(o))
            .filter(|p| p.split(' ').count() <= 4 && knows(p));
        let say = if is(LINE) {
            Say::Line
        } else if is(PARAGRAPH) {
            Say::Paragraph
        } else if is(DELETE) {
            Say::Delete
        } else if is(MUTE) {
            Say::Mute
        } else if is(STOP) {
            Say::Stop
        } else if let Some(p) = program {
            Say::Open(p.to_owned())
        } else {
            Say::Write(part)
        };
        match (out.last_mut(), say) {
            (Some(Say::Write(a)), Say::Write(b)) => {
                a.push(' ');
                a.push_str(&b);
            }
            (_, s) => out.push(s),
        }
    }
    out
}

/// Sentences, and commands that stand at the start or the end of one: "..., new line, ...".
fn pieces(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for s in super::translate::sentences(text) {
        let mut rest = s.as_str();
        let mut tail: Vec<String> = Vec::new();
        loop {
            let low = rest.to_lowercase();
            // Small and capital letters are not always as long as each other.
            if low.len() != rest.len() {
                break;
            }
            let is_gap = |c: Option<char>| c.is_some_and(|c| matches!(c, ',' | ';' | ':' | '.'));
            let all = || LINE.iter().chain(PARAGRAPH);
            let trim = |s: &str| s.trim_end_matches(['.', ',', '!', '?', ' ']).len();
            if let Some(c) = all().find(|c| {
                low.starts_with(**c)
                    && low.len() > c.len() + 2
                    && is_gap(low[c.len()..].chars().next())
            }) {
                out.push(rest[..c.len()].to_owned());
                rest = rest[c.len()..].trim_start_matches([',', ';', ':', '.', ' ']);
                continue;
            }
            let end = trim(&low);
            if let Some(c) = all().find(|c| {
                low[..end].ends_with(**c) && {
                    let before = low[..end - c.len()].trim_end();
                    is_gap(before.chars().last())
                }
            }) {
                let at = end - c.len();
                tail.insert(0, rest[at..end].to_owned());
                rest = rest[..at].trim_end_matches([',', ';', ':', ' ']);
                continue;
            }
            break;
        }
        if rest.chars().any(char::is_alphanumeric) {
            out.push(rest.to_owned());
        }
        out.extend(tail);
    }
    out
}

/// What was written, so that "delete that" takes away exactly the last of it.
#[derive(Default)]
pub struct Page {
    /// How many signs each part has.
    parts: Vec<u32>,
    /// Nothing stands before the next word.
    fresh: bool,
}

impl Page {
    pub fn new() -> Self {
        Self {
            parts: Vec::new(),
            fresh: true,
        }
    }

    /// The text as it has to be typed: with a gap before it, when something stands there.
    pub fn write(&mut self, s: &str) -> Vec<String> {
        let mut out = Vec::new();
        for s in super::translate::sentences(s) {
            let s = if std::mem::take(&mut self.fresh) || wide(&s) {
                s
            } else {
                format!(" {s}")
            };
            self.parts.push(signs(&s));
            out.push(s);
        }
        out
    }

    pub fn line(&mut self) {
        self.parts.push(1);
        self.fresh = true;
    }

    /// How many signs to take back.
    pub fn delete(&mut self) -> u32 {
        let n = self.parts.pop().unwrap_or(0);
        self.fresh = self.parts.last().is_none_or(|n| *n == 1);
        n
    }

    /// The cursor is somewhere else now.
    pub fn forget(&mut self) {
        *self = Self::new();
    }
}

/// These languages have no gaps between sentences.
fn wide(s: &str) -> bool {
    s.chars()
        .next()
        .is_some_and(|c| ('\u{3040}'..='\u{9fff}').contains(&c))
}

/// One press of Backspace takes one of these away. Signs on top of letters belong to the letter.
fn signs(s: &str) -> u32 {
    s.chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c) && *c != '\u{200d}')
        .count() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(s: &str) -> Vec<Say> {
        read(s, &|p| p == "chrome" || p == "visual studio code")
    }

    #[test]
    fn commands_are_not_written() {
        let w = |s: &str| Say::Write(s.to_owned());
        assert_eq!(
            all("Hey team, the new build is ready. New line. Please test the camera first."),
            [
                w("Hey team, the new build is ready."),
                Say::Line,
                w("Please test the camera first."),
            ]
        );
        assert_eq!(
            all("Dear Ann, new line, thank you for the cake."),
            [w("Dear Ann, new line, thank you for the cake.")],
            "in the middle it is not sure"
        );
        assert_eq!(all("Thank you, new line."), [w("Thank you"), Say::Line]);
        assert_eq!(
            all("New line, see you soon."),
            [Say::Line, w("see you soon.")]
        );
        assert_eq!(all("Delete that."), [Say::Delete]);
        assert_eq!(all("Open Chrome."), [Say::Open("chrome".into())]);
        assert_eq!(all("Open the window."), [w("Open the window.")]);
        assert_eq!(all("Mute me!"), [Say::Mute]);
        assert_eq!(
            all("Please do not delete that file."),
            [w("Please do not delete that file.")]
        );
        assert_eq!(all("Neue Zeile."), [Say::Line]);
        assert_eq!(all("Stop listening."), [Say::Stop]);
    }

    #[test]
    fn delete_that_takes_exactly_the_last_sentence() {
        let mut p = Page::new();
        let mut typed = String::new();
        for s in p.write("Hello Ann. How are you?") {
            typed.push_str(&s);
        }
        assert_eq!(typed, "Hello Ann. How are you?");
        let back = |typed: &mut String, n: u32| {
            for _ in 0..n {
                typed.pop();
            }
        };
        back(&mut typed, p.delete());
        assert_eq!(typed, "Hello Ann.");
        p.line();
        typed.push('\n');
        typed.push_str(&p.write("Née Müller.").concat());
        assert_eq!(typed, "Hello Ann.\nNée Müller.");
        back(&mut typed, p.delete());
        back(&mut typed, p.delete());
        assert_eq!(typed, "Hello Ann.");
        back(&mut typed, p.delete());
        assert_eq!((typed.as_str(), p.delete()), ("", 0));
    }
}
