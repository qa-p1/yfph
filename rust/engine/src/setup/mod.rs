//! One-time system setup tasks (`input`, `camera`, `mic`) (C4).

pub mod input;
pub mod vcam;
pub mod vmic;

use yfph_core::error::CoreError;
use yfph_core::model::{SetupItem, SetupState};

/// Setup step interface from `docs/architecture.md`.
pub trait Setup: Send + Sync {
    fn id(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn why(&self) -> String;
    fn state(&self) -> SetupState;
    fn run(&self) -> Result<(), CoreError>;
    fn undo(&self) -> Result<(), CoreError>;
    fn test(&self) -> Result<(), CoreError>;

    fn to_item(&self) -> SetupItem {
        SetupItem {
            id: self.id().to_owned(),
            state: self.state(),
            title: self.title().to_owned(),
            why: self.why(),
        }
    }
}

/// Returns the default set of setup checks (`input`, `camera`, `mic`).
pub fn all_setups() -> Vec<Box<dyn Setup>> {
    vec![
        Box::new(input::InputSetup::system()),
        Box::new(vcam::VCamSetup::system()),
        Box::new(vmic::VMicSetup::system()),
    ]
}
