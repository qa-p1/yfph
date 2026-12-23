//! Watching a pet, a baby or a home with a phone: what moved, what cried or barked, and films of it.

pub mod clips;
pub mod guard;
pub mod motion;
pub mod night;
pub mod sound;

pub use motion::{Motion, MotionEvent};
pub use sound::{Heard, SoundWatch};
