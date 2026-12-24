//! What a hand shows.

use super::hand::Hand;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    /// All fingers closed.
    Fist,
    /// Forefinger and middle finger up.
    Two,
    /// All fingers up.
    Open,
}

fn far(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Null when the hand shows nothing that is meant.
pub fn shown(h: &Hand) -> Option<Gesture> {
    let p = &h.real;
    if p.len() != 21 {
        return None;
    }
    // A straight finger ends further from the wrist than its middle joint.
    let up = |tip: usize| {
        let (a, b) = (far(p[tip], p[0]), far(p[tip - 2], p[0]));
        if a > b * 1.15 {
            Some(true)
        } else if a < b * 1.02 {
            Some(false)
        } else {
            None
        }
    };
    let fingers = [up(8)?, up(12)?, up(16)?, up(20)?];
    match fingers {
        [false, false, false, false] => {
            // A thumb that points away is a thumbs up, not a fist.
            let thumb = far(p[4], p[9]) < far(p[2], p[9]) * 1.15;
            thumb.then_some(Gesture::Fist)
        }
        [true, true, false, false] => {
            // Two fingers apart, so that pointing with both is not taken for it.
            (far(p[8], p[12]) > far(p[5], p[9]) * 1.2).then_some(Gesture::Two)
        }
        [true, true, true, true] => Some(Gesture::Open),
        _ => None,
    }
}

/// Says a gesture once it has been held for some pictures in a row, and once for each time.
#[derive(Default)]
pub struct Held {
    now: Option<Gesture>,
    count: u32,
}

const HOLD: u32 = 4;

impl Held {
    pub fn feed(&mut self, g: Option<Gesture>) -> Option<Gesture> {
        if g == self.now {
            self.count = self.count.saturating_add(1);
        } else {
            self.now = g;
            self.count = 1;
        }
        (self.count == HOLD).then_some(g).flatten()
    }
}
