//! Deck macro execution, OBS WebSocket v5 sync, window placement, and Slides shortcuts (C5).

pub mod obs;
pub mod run;
pub mod window;

pub use obs::{ObsAction, ObsClient, ObsState};
pub use run::{
    dispatch_slide_action, DeckActionHost, DeckRunOutcome, DeckRunner, DeckStepFailure,
    SystemDeckHost,
};
pub use window::{place_front_window, WindowPlace};
