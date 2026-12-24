//! The head as a mouse: turning it moves the pointer, a raised brow clicks, and looking down or up
//! scrolls.
//!
//! The pointer goes faster the further the head is turned, like a joystick, because nobody can turn
//! the head as exactly as a hand moves. Looking straight ahead it rests.

/// Degrees around the middle where nothing moves.
const STILL: f32 = 2.2;
/// How far the head turns for full speed.
const FULL: f32 = 18.0;
/// Points a second at full speed, for 100 percent.
const FASTEST: f32 = 2_600.0;
/// A brow is up when it is this much higher than usual, and long enough to be meant.
const RAISED: f32 = 0.28;
const MEANT: f32 = 0.09;
const LOOKING: f32 = 0.42;
const LOOKED: f32 = 0.45;
/// How far the pointer may drift while it waits for a click.
const NEAR: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wish {
    pub head: bool,
    pub eyes: bool,
    /// 0 to 1.
    pub speed: f32,
    /// Seconds that the pointer rests until it clicks. 0: never.
    pub hold: f32,
}

/// One picture of a face.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Look {
    /// Degrees, to the right and up of the person.
    pub yaw: f32,
    pub pitch: f32,
    /// 0 to 1.
    pub brow: f32,
    pub down: f32,
    pub up: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    Move(f32, f32),
    Click,
    Scroll(f32),
}

#[derive(Default)]
pub struct Head {
    middle: Option<(f32, f32)>,
    /// The first moments, from which the middle is made.
    first: Vec<(f32, f32)>,
    turn: (f32, f32),
    /// The brow as it is most of the time.
    rest: Option<f32>,
    up_for: f32,
    clicked: bool,
    gaze: f32,
    /// How long the pointer rests, and how far it went since.
    still: f32,
    gone: (f32, f32),
    /// It clicked here already.
    spent: bool,
    /// It moved since the start: a pointer that nobody touched yet does not click.
    awake: bool,
}

impl Head {
    /// The person looks straight ahead now.
    pub fn centre(&mut self) {
        *self = Self::default();
    }

    pub fn is_ready(&self) -> bool {
        self.middle.is_some()
    }

    pub fn brow_is_up(&self) -> bool {
        self.clicked
    }

    /// How far the click by waiting is, 0 to 1.
    pub fn waited(&self, w: &Wish) -> f32 {
        if w.hold <= 0.0 || self.spent || !self.awake {
            0.0
        } else {
            (self.still / w.hold).clamp(0.0, 1.0)
        }
    }

    /// `dt`: seconds since the last picture.
    pub fn see(&mut self, l: Look, dt: f32, w: &Wish) -> Vec<Act> {
        let dt = dt.clamp(0.0, 0.2);
        let Some(middle) = self.middle else {
            self.first.push((l.yaw, l.pitch));
            if self.first.len() >= 15 {
                let n = self.first.len() as f32;
                let sum = self
                    .first
                    .iter()
                    .fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
                self.middle = Some((sum.0 / n, sum.1 / n));
                self.rest = Some(l.brow);
            }
            return Vec::new();
        };
        let mut out = Vec::new();
        // Smooth when it is slow, quick when it is meant.
        let to = (l.yaw - middle.0, l.pitch - middle.1);
        let jump = (to.0 - self.turn.0).hypot(to.1 - self.turn.1);
        let k = (dt * (5.0 + jump * 2.2)).clamp(0.0, 1.0);
        self.turn.0 += (to.0 - self.turn.0) * k;
        self.turn.1 += (to.1 - self.turn.1) * k;

        let mut moved = (0.0, 0.0);
        if w.head {
            let far = self.turn.0.hypot(self.turn.1);
            // A brow pulls the points of the face along, so the pointer waits for it.
            if far > STILL && self.up_for == 0.0 {
                let much = ((far - STILL) / (FULL - STILL)).clamp(0.0, 1.0).powf(1.7);
                let v = (much * FASTEST * w.speed.clamp(0.05, 1.0)).max(14.0) * dt;
                moved = (self.turn.0 / far * v, -self.turn.1 / far * v);
                out.push(Act::Move(moved.0, moved.1));
            }
        }
        if w.head && self.brow(l.brow, dt) {
            out.push(Act::Click);
            self.spent = true;
        }
        if w.head && w.hold > 0.0 {
            self.gone.0 += moved.0;
            self.gone.1 += moved.1;
            if self.gone.0.hypot(self.gone.1) > NEAR {
                (self.gone, self.still, self.spent) = ((0.0, 0.0), 0.0, false);
                self.awake = true;
            } else {
                self.still += dt;
            }
            if self.still >= w.hold && !self.spent && self.awake {
                self.spent = true;
                out.push(Act::Click);
            }
        }
        if w.eyes {
            if let Some(s) = self.gaze(l, dt) {
                out.push(Act::Scroll(s));
            }
        }
        out
    }

    /// True once for every time that the brow goes up.
    fn brow(&mut self, now: f32, dt: f32) -> bool {
        let rest = self.rest.unwrap_or(now);
        let up = now - rest > if self.clicked { RAISED * 0.55 } else { RAISED };
        if !up {
            self.rest = Some(rest + (now - rest) * (dt * 0.8).min(1.0));
            (self.up_for, self.clicked) = (0.0, false);
            return false;
        }
        self.up_for += dt;
        if self.up_for >= MEANT && !self.clicked {
            self.clicked = true;
            return true;
        }
        // Somebody whose brow stays up has a new way to look.
        if self.up_for > 4.0 {
            self.rest = Some(now);
        }
        false
    }

    /// Points to scroll. Positive goes down the page.
    fn gaze(&mut self, l: Look, dt: f32) -> Option<f32> {
        let (much, way) = if l.down > l.up {
            (l.down, 1.0)
        } else {
            (l.up, -1.0)
        };
        if much < LOOKING {
            self.gaze = 0.0;
            return None;
        }
        // The same way for a moment: a blink also looks down.
        if self.gaze * way < 0.0 {
            self.gaze = 0.0;
        }
        self.gaze += way * dt;
        let on = self.gaze.abs() - LOOKED;
        (on > 0.0).then(|| way * dt * (180.0 + 260.0 * on.min(2.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: Wish = Wish {
        head: true,
        eyes: false,
        speed: 0.35,
        hold: 0.0,
    };

    fn ready() -> Head {
        let mut h = Head::default();
        let l = Look {
            yaw: 4.0,
            pitch: -7.0,
            brow: 0.1,
            ..Look::default()
        };
        for _ in 0..15 {
            assert!(h.see(l, 0.033, &W).is_empty());
        }
        assert!(h.is_ready());
        h
    }

    fn look(yaw: f32, pitch: f32, brow: f32) -> Look {
        Look {
            yaw: 4.0 + yaw,
            pitch: -7.0 + pitch,
            brow: 0.1 + brow,
            ..Look::default()
        }
    }

    fn run(h: &mut Head, l: Look, secs: f32, w: &Wish) -> ((f32, f32), usize) {
        let (mut at, mut clicks) = ((0.0, 0.0), 0);
        for _ in 0..(secs / 0.033) as usize {
            for a in h.see(l, 0.033, w) {
                match a {
                    Act::Move(x, y) => at = (at.0 + x, at.1 + y),
                    Act::Click => clicks += 1,
                    Act::Scroll(_) => {}
                }
            }
        }
        (at, clicks)
    }

    #[test]
    fn a_head_that_turns_moves_the_pointer_and_rests_in_the_middle() {
        let mut h = ready();
        assert_eq!(run(&mut h, look(1.5, -1.0, 0.0), 2.0, &W).0, (0.0, 0.0));
        let slow = run(&mut h, look(5.0, 0.0, 0.0), 1.0, &W).0;
        let mut h = ready();
        let fast = run(&mut h, look(18.0, 0.0, 0.0), 1.0, &W).0;
        assert!(slow.0 > 10.0 && slow.0 < 120.0, "{slow:?}");
        assert!(fast.0 > 500.0 && fast.1.abs() < 1.0, "{fast:?}");
        // Up of the person is up on the screen.
        let mut h = ready();
        assert!(run(&mut h, look(0.0, 10.0, 0.0), 1.0, &W).0 .1 < -50.0);
    }

    #[test]
    fn a_brow_clicks_once_and_a_twitch_does_not() {
        let mut h = ready();
        assert_eq!(run(&mut h, look(0.0, 0.0, 0.5), 0.05, &W).1, 0);
        assert_eq!(run(&mut h, look(0.0, 0.0, 0.0), 0.5, &W).1, 0);
        assert_eq!(run(&mut h, look(0.0, 0.0, 0.5), 1.0, &W).1, 1);
        run(&mut h, look(0.0, 0.0, 0.0), 0.3, &W);
        assert_eq!(run(&mut h, look(0.0, 0.0, 0.5), 1.0, &W).1, 1);
    }

    #[test]
    fn hold_to_click_at_the_chosen_time() {
        let w = Wish { hold: 0.8, ..W };
        let mut h = ready();
        assert_eq!(
            run(&mut h, look(0.0, 0.0, 0.0), 3.0, &w).1,
            0,
            "nobody moved it yet"
        );
        run(&mut h, look(12.0, 0.0, 0.0), 0.5, &w);
        // The head comes back to the middle, and then it counts.
        let mut t = 0.0;
        let mut at = None;
        for _ in 0..90 {
            t += 0.033;
            let acts = h.see(look(0.0, 0.0, 0.0), 0.033, &w);
            if acts.contains(&Act::Click) {
                assert!(at.is_none(), "only once in one place");
                at = Some(t);
            }
        }
        let at: f32 = at.expect("a click");
        assert!((0.75..1.4).contains(&at), "{at}");
        assert_eq!(h.waited(&w), 0.0);
        run(&mut h, look(12.0, 0.0, 0.0), 0.5, &w);
        assert_eq!(run(&mut h, look(0.0, 0.0, 0.0), 2.0, &w).1, 1);
    }

    #[test]
    fn looking_down_scrolls_and_a_blink_does_not() {
        let w = Wish {
            head: false,
            eyes: true,
            ..W
        };
        let mut h = ready();
        let scroll = |h: &mut Head, down: f32, up: f32, secs: f32| {
            let l = Look {
                down,
                up,
                ..Look::default()
            };
            let mut sum = 0.0;
            for _ in 0..(secs / 0.033) as usize {
                for a in h.see(l, 0.033, &w) {
                    if let Act::Scroll(s) = a {
                        sum += s;
                    }
                }
            }
            sum
        };
        assert_eq!(scroll(&mut h, 0.7, 0.0, 0.25), 0.0);
        assert_eq!(scroll(&mut h, 0.1, 0.0, 0.2), 0.0);
        assert!(scroll(&mut h, 0.7, 0.0, 1.5) > 100.0);
        assert_eq!(scroll(&mut h, 0.0, 0.7, 0.25), 0.0);
        assert!(scroll(&mut h, 0.0, 0.7, 1.5) < -100.0);
    }
}
