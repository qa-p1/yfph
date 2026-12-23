//! One keyboard and mouse for all devices. The devices stand in a line, and the pointer goes over to
//! the next one when it is pushed past the left or right side of the screen for a moment.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "linux")]
mod x11;

use std::collections::{BTreeSet, HashSet};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use yfph_core::model::MouseButton;

/// How long the pointer has to be pushed, so that nobody leaves a screen by mistake.
pub const PUSH: Duration = Duration::from_millis(200);
/// A push with a longer break in it begins again.
const BREAK: Duration = Duration::from_millis(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// What the mouse and keyboard of this computer do.
#[derive(Debug, Clone, PartialEq)]
pub enum Got {
    /// `out` is there when the pointer is at a side and pushed further: which one, and how far down.
    Move {
        dx: f32,
        dy: f32,
        out: Option<(Side, f32)>,
    },
    Button {
        b: MouseButton,
        down: bool,
    },
    /// In points, up and left are positive.
    Wheel {
        dx: f32,
        dy: f32,
    },
    /// `text` is what the key writes with the layout of this keyboard.
    Key {
        code: u16,
        down: bool,
        text: Option<String>,
    },
}

/// Hears the mouse and keyboard, and keeps them from this computer while another one has them.
pub trait Capture: Send {
    fn grab(&mut self, on: bool);
}

/// The capture of this system, or why there is none.
pub fn system(got: Sender<Got>) -> Result<Box<dyn Capture>, &'static str> {
    #[cfg(target_os = "windows")]
    return Ok(Box::new(windows::Hooks::new(got)));
    #[cfg(target_os = "macos")]
    return match macos::Tap::new(got) {
        Some(t) => Ok(Box::new(t)),
        None => Err("Allow yfph under Accessibility in the settings of this Mac first."),
    };
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()) {
            return Err("Wayland keeps the mouse from apps. Choose X11 when you sign in to lead other devices from here. They can still lead this computer.");
        }
        match x11::Grab::new(got) {
            Some(g) => Ok(Box::new(g)),
            None => Err("There is no desktop that yfph can hear."),
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = got;
        Err("Not on this system.")
    }
}

/// What has to happen next.
#[derive(Debug, Clone, PartialEq)]
pub enum Do {
    /// Keep mouse and keyboard for the others, or give them back.
    Grab(bool),
    /// The pointer appears on this device, at this side.
    Enter {
        to: String,
        side: Side,
        at: f32,
    },
    Leave {
        to: String,
    },
    /// The pointer is on this computer again, at this side.
    Back {
        side: Side,
        at: f32,
    },
    Send {
        to: String,
        got: Got,
    },
}

/// Notices a steady push.
#[derive(Debug, Default)]
pub struct Push {
    now: Option<(Side, Instant, Instant)>,
}

impl Push {
    /// True once, after the pointer was pushed out at one side for long enough.
    pub fn feed(&mut self, out: Option<Side>, now: Instant) -> bool {
        let Some(side) = out else {
            self.now = None;
            return false;
        };
        let since = match self.now {
            Some((s, since, last)) if s == side && now.duration_since(last) < BREAK => since,
            _ => now,
        };
        if now.duration_since(since) >= PUSH {
            self.now = None;
            return true;
        }
        self.now = Some((side, since, now));
        false
    }
}

const CTRL: [u16; 2] = [224, 228];
const ALT: [u16; 2] = [226, 230];
const HOME: u16 = 0x4A;

/// Which device has the mouse and keyboard of this computer.
#[derive(Debug, Default)]
pub struct Line {
    me: String,
    /// From left to right, this computer among them.
    order: Vec<String>,
    up: HashSet<String>,
    /// Where the pointer is. None: here.
    at: Option<String>,
    push: Push,
    keys: BTreeSet<u16>,
    buttons: Vec<MouseButton>,
}

impl Line {
    pub fn new(me: &str) -> Self {
        Self {
            me: me.to_owned(),
            ..Self::default()
        }
    }

    pub fn at(&self) -> Option<&str> {
        self.at.as_deref()
    }

    /// Sets the line and who of it can be reached.
    pub fn set(&mut self, order: Vec<String>, up: HashSet<String>) -> Vec<Do> {
        self.order = order;
        self.up = up;
        match &self.at {
            Some(a) if !self.up.contains(a) || !self.order.contains(a) => self.home(),
            _ => Vec::new(),
        }
    }

    /// The next device at this side that can be reached.
    fn next(&self, side: Side) -> Option<String> {
        let now = self.at.as_ref().unwrap_or(&self.me);
        let i = self.order.iter().position(|o| o == now)?;
        let good = |o: &&String| **o == self.me || self.up.contains(*o);
        match side {
            Side::Left => self.order[..i].iter().rev().find(good),
            Side::Right => self.order[i + 1..].iter().find(good),
        }
        .cloned()
    }

    /// Lets go of everything on the device that has the pointer now.
    fn leave(&mut self) -> Vec<Do> {
        let Some(to) = self.at.take() else {
            return Vec::new();
        };
        let mut all: Vec<Do> = Vec::new();
        for b in std::mem::take(&mut self.buttons) {
            all.push(Do::Send {
                to: to.clone(),
                got: Got::Button { b, down: false },
            });
        }
        for code in std::mem::take(&mut self.keys) {
            all.push(Do::Send {
                to: to.clone(),
                got: Got::Key {
                    code,
                    down: false,
                    text: None,
                },
            });
        }
        all.push(Do::Leave { to });
        all
    }

    fn go(&mut self, side: Side, at: f32) -> Vec<Do> {
        let Some(to) = self.next(side) else {
            return Vec::new();
        };
        let was_here = self.at.is_none();
        let mut all = self.leave();
        self.push = Push::default();
        if to == self.me {
            all.push(Do::Grab(false));
            all.push(Do::Back {
                side: side.other(),
                at,
            });
        } else {
            if was_here {
                all.push(Do::Grab(true));
            }
            all.push(Do::Enter {
                to: to.clone(),
                side: side.other(),
                at,
            });
            self.at = Some(to);
        }
        all
    }

    /// Mouse and keyboard come back to this computer.
    pub fn home(&mut self) -> Vec<Do> {
        let mut all = self.leave();
        if !all.is_empty() {
            all.push(Do::Grab(false));
        }
        self.push = Push::default();
        all
    }

    /// The pointer was pushed past the side of a device.
    pub fn out(&mut self, from: &str, side: Side, at: f32) -> Vec<Do> {
        if self.at.as_deref() == Some(from) && self.keys.is_empty() && self.buttons.is_empty() {
            self.go(side, at)
        } else {
            Vec::new()
        }
    }

    pub fn feed(&mut self, got: Got, now: Instant) -> Vec<Do> {
        match &got {
            Got::Key { code, down, .. } => {
                if *down {
                    self.keys.insert(*code);
                } else {
                    self.keys.remove(code);
                }
                let held = |any: [u16; 2]| any.iter().any(|k| self.keys.contains(k));
                if self.at.is_some() && *down && *code == HOME && held(CTRL) && held(ALT) {
                    self.keys.remove(&HOME);
                    return self.home();
                }
            }
            Got::Button { b, down } => {
                self.buttons.retain(|x| x != b);
                if *down {
                    self.buttons.push(*b);
                }
            }
            Got::Move { out, .. } if self.at.is_none() => {
                // Somebody who drags something wants to stay.
                let free = self.keys.is_empty() && self.buttons.is_empty();
                let side = out.filter(|_| free);
                if self.push.feed(side.map(|o| o.0), now) {
                    if let Some((side, at)) = side {
                        return self.go(side, at);
                    }
                }
            }
            _ => {}
        }
        match &self.at {
            Some(to) => vec![Do::Send {
                to: to.clone(),
                got,
            }],
            None => Vec::new(),
        }
    }
}

/// The pointer of another computer on this one.
#[derive(Debug)]
pub struct Visitor {
    /// The desktop in points.
    size: (f64, f64),
    /// From 0 to 1.
    pub at: (f64, f64),
    push: Push,
}

impl Visitor {
    pub fn enter(size: (f64, f64), side: Side, at: f32) -> Self {
        // Not quite at the side, where menus and bars wait that open when touched.
        let x = if side == Side::Left { 0.004 } else { 0.996 };
        Self {
            size: (size.0.max(1.0), size.1.max(1.0)),
            at: (x, f64::from(at.clamp(0.0, 1.0))),
            push: Push::default(),
        }
    }

    /// Moves it. Gives a side when it was pushed out there for long enough.
    pub fn move_by(&mut self, dx: f32, dy: f32, now: Instant) -> Option<(Side, f32)> {
        let x = self.at.0 + f64::from(dx) / self.size.0;
        let y = self.at.1 + f64::from(dy) / self.size.1;
        self.at = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
        let side = if x < 0.0 {
            Some(Side::Left)
        } else if x > 1.0 {
            Some(Side::Right)
        } else {
            None
        };
        self.push
            .feed(side, now)
            .then_some(side)
            .flatten()
            .map(|s| (s, self.at.1 as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line() -> Line {
        let mut l = Line::new("me");
        l.set(
            ["mac", "me", "phone", "far"].map(str::to_owned).to_vec(),
            HashSet::from(["mac".to_owned(), "far".to_owned()]),
        );
        l
    }

    fn pushed(side: Side) -> Got {
        Got::Move {
            dx: 3.0,
            dy: 0.0,
            out: Some((side, 0.25)),
        }
    }

    /// Pushes as long as it takes.
    fn push(l: &mut Line, side: Side) -> Vec<Do> {
        let t = Instant::now();
        (0..30)
            .map(|i| l.feed(pushed(side), t + Duration::from_millis(i * 10)))
            .find(|d| {
                d.iter()
                    .any(|d| matches!(d, Do::Grab(_) | Do::Enter { .. }))
            })
            .unwrap_or_default()
    }

    fn key(code: u16, down: bool) -> Got {
        Got::Key {
            code,
            down,
            text: None,
        }
    }

    #[test]
    fn a_short_push_and_a_push_with_breaks_do_nothing() {
        let mut l = line();
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        assert!(l.feed(pushed(Side::Left), ms(0)).is_empty());
        assert!(l.feed(pushed(Side::Left), ms(100)).is_empty());
        // It rested for longer than a push may.
        assert!(l.feed(pushed(Side::Left), ms(400)).is_empty());
        assert!(l.feed(pushed(Side::Left), ms(500)).is_empty());
        let back = Got::Move {
            dx: 1.0,
            dy: 0.0,
            out: None,
        };
        assert!(l.feed(back, ms(550)).is_empty());
        assert!(l.feed(pushed(Side::Left), ms(610)).is_empty());
        assert_eq!(l.at(), None);
    }

    #[test]
    fn it_skips_who_is_away_and_comes_back_the_same_way() {
        let mut l = line();
        let d = push(&mut l, Side::Right);
        assert_eq!(
            d,
            [
                Do::Grab(true),
                Do::Enter {
                    to: "far".to_owned(),
                    side: Side::Left,
                    at: 0.25
                }
            ]
        );
        // Only the device that has it may send it away.
        assert!(l.out("mac", Side::Left, 0.5).is_empty());
        let d = l.out("far", Side::Left, 0.5);
        assert_eq!(
            d,
            [
                Do::Leave {
                    to: "far".to_owned()
                },
                Do::Grab(false),
                Do::Back {
                    side: Side::Right,
                    at: 0.5
                }
            ]
        );
        assert_eq!(l.at(), None);
    }

    #[test]
    fn nothing_stays_held_when_it_comes_home() {
        for away in [false, true] {
            let mut l = line();
            push(&mut l, Side::Left);
            assert_eq!(l.at(), Some("mac"));
            let now = Instant::now();
            l.feed(key(224, true), now);
            l.feed(key(226, true), now);
            l.feed(
                Got::Button {
                    b: MouseButton::Left,
                    down: true,
                },
                now,
            );
            let d = if away {
                l.set(line().order, HashSet::new())
            } else {
                l.feed(key(HOME, true), now)
            };
            let ups = d
                .iter()
                .filter(|d| {
                    matches!(
                        d,
                        Do::Send {
                            got: Got::Key { down: false, .. } | Got::Button { down: false, .. },
                            ..
                        }
                    )
                })
                .count();
            assert_eq!(ups, 3);
            assert_eq!(d.last(), Some(&Do::Grab(false)));
            assert_eq!(l.at(), None);
        }
    }

    #[test]
    fn dragging_does_not_leave() {
        let mut l = line();
        l.feed(
            Got::Button {
                b: MouseButton::Left,
                down: true,
            },
            Instant::now(),
        );
        assert!(push(&mut l, Side::Left).is_empty());
    }

    #[test]
    fn a_visitor_moves_and_leaves_where_it_is_pushed() {
        let t = Instant::now();
        let mut v = Visitor::enter((1000.0, 500.0), Side::Left, 0.5);
        assert_eq!(v.move_by(496.0, 50.0, t), None);
        assert!((v.at.0 - 0.5).abs() < 1e-6 && (v.at.1 - 0.6).abs() < 1e-6);
        v.move_by(600.0, 0.0, t);
        let got = (1..40).find_map(|i| v.move_by(4.0, 0.0, t + Duration::from_millis(i * 10)));
        assert_eq!(got.map(|g| g.0), Some(Side::Right));
    }
}
