//! Music pads: which notes the pads play, their sounds, the decks, MIDI for other programs, and what
//! was played as a file.

pub mod band;
pub mod decks;
pub mod midi;
pub mod speaker;
pub mod synth;
pub mod take;

use serde::{Deserialize, Serialize};

pub const RATE: f32 = 48_000.0;

/// MIDI channels, counted from zero.
pub const PIANO: u8 = 0;
pub const BASS: u8 = 1;
pub const EFFECTS: u8 = 2;
/// Every program and keyboard plays drums on channel ten.
pub const DRUMS: u8 = 9;

pub struct Pad {
    pub name: &'static str,
    pub tone: &'static str,
    pub channel: u8,
    pub note: u8,
}

const fn pad(name: &'static str, tone: &'static str, channel: u8, note: u8) -> Pad {
    Pad {
        name,
        tone,
        channel,
        note,
    }
}

/// The sixteen pads. Drums have the notes that every drum kit uses.
pub const PADS: [Pad; 16] = [
    pad("Kick", "cobalt", DRUMS, 36),
    pad("Snare", "sun", DRUMS, 38),
    pad("Hat", "plum", DRUMS, 42),
    pad("Clap", "accent", DRUMS, 39),
    pad("Tom", "apricot", DRUMS, 45),
    pad("Rim", "cobalt", DRUMS, 37),
    pad("Shaker", "sun", DRUMS, 70),
    pad("Crash", "plum", DRUMS, 49),
    pad("Bass", "pine", BASS, 36),
    pad("Bass", "apricot", BASS, 40),
    pad("Bass", "cobalt", BASS, 43),
    pad("Drop", "sun", EFFECTS, 60),
    pad("Vox 1", "mist", EFFECTS, 62),
    pad("Vox 2", "pine", EFFECTS, 64),
    pad("Riser", "apricot", EFFECTS, 65),
    pad("Loop", "cobalt", EFFECTS, 67),
];

/// The pad that starts and stops the beat.
pub const LOOP: usize = 15;

/// Sixteen steps of the beat: the pads that play on each.
pub const BEAT: [&[usize]; 16] = [
    &[0, 2],
    &[],
    &[2],
    &[6],
    &[1, 2],
    &[],
    &[2],
    &[0],
    &[2],
    &[0],
    &[0, 2],
    &[],
    &[1, 3, 2],
    &[],
    &[2],
    &[6],
];

const NAMES: [&str; 12] = [
    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

pub fn note_name(note: u8) -> &'static str {
    NAMES[usize::from(note % 12)]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scale {
    Major,
    #[default]
    Minor,
    MajorFive,
    MinorFive,
    Blues,
    Dorian,
}

impl Scale {
    pub const ALL: [(Self, &'static str); 6] = [
        (Self::Major, "major"),
        (Self::Minor, "minor"),
        (Self::MajorFive, "major, five notes"),
        (Self::MinorFive, "minor, five notes"),
        (Self::Blues, "blues"),
        (Self::Dorian, "dorian"),
    ];

    pub fn steps(self) -> &'static [u8] {
        match self {
            Self::Major => &[0, 2, 4, 5, 7, 9, 11],
            Self::Minor => &[0, 2, 3, 5, 7, 8, 10],
            Self::MajorFive => &[0, 2, 4, 7, 9],
            Self::MinorFive => &[0, 3, 5, 7, 10],
            Self::Blues => &[0, 3, 5, 6, 7, 10],
            Self::Dorian => &[0, 2, 3, 5, 7, 9, 10],
        }
    }

    pub fn has(self, root: u8, note: u8) -> bool {
        let above = (note + 12 - root % 12) % 12;
        self.steps().contains(&above)
    }

    /// The nearest note of the scale. Between two it takes the lower one.
    pub fn snap(self, root: u8, note: u8) -> u8 {
        (0..=6u8)
            .flat_map(|d| {
                [
                    note.checked_sub(d),
                    note.checked_add(d).filter(|n| *n < 128),
                ]
            })
            .flatten()
            .find(|n| self.has(root, *n))
            .unwrap_or(note)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c_minor_never_gives_an_e() {
        for note in 0..128 {
            let n = Scale::Minor.snap(0, note);
            assert_ne!(n % 12, 4, "from {note}");
            assert!(n.abs_diff(note) <= 1);
        }
        assert_eq!(Scale::Minor.snap(0, 40), 39);
        assert_eq!(note_name(Scale::Minor.snap(0, 40)), "Eb");
        // A minor has the notes of C major.
        assert!((0..128).all(|n| Scale::Minor.has(9, n) == Scale::Major.has(0, n)));
        for (s, _) in Scale::ALL {
            assert!((0..128).all(|n| s.has(7, s.snap(7, n))));
        }
    }
}
