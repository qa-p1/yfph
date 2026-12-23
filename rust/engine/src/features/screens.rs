//! Which screens and windows this computer can show: `screens.list`.

use yfph_core::model::JsonMap;

use super::{Feature, Talk, Who};
use crate::media::screen;

pub struct ScreenList(pub Talk);

impl Feature for ScreenList {
    fn topic(&self) -> &'static str {
        "screens"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        if topic != "screens.list" {
            return;
        }
        let (talk, from, topic) = (self.0.clone(), from.clone(), topic.to_owned());
        self.0.rt.spawn_blocking(move || {
            talk.answer(&from, &topic, &v, Ok(screen::list()));
        });
    }
}
