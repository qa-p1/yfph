//! Puts text and pictures from a phone on this computer's clipboard, and pastes them if asked.

use std::sync::mpsc;

use serde_json::Value;

use yfph_core::model::{AppFailure, FailureCode, JsonMap};

use super::{failed, files, flag, in_background, text, Feature, Press, Talk, Who};

pub enum Item {
    Text(String),
    Picture {
        width: usize,
        height: usize,
        rgba: Vec<u8>,
    },
}

type Job = (Item, mpsc::Sender<Result<(), String>>);

/// The clipboard. On Linux it only holds something as long as its owner lives, so one thread keeps
/// it for good.
pub struct Clipboard(mpsc::Sender<Job>);

impl Clipboard {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        let made = std::thread::Builder::new().name("clipboard".to_owned());
        let _ = made.spawn(move || {
            let mut board: Option<arboard::Clipboard> = None;
            while let Ok((item, done)) = rx.recv() {
                let put = || {
                    let b = match &mut board {
                        Some(b) => b,
                        None => board.insert(arboard::Clipboard::new()?),
                    };
                    match item {
                        Item::Text(t) => b.set_text(t),
                        Item::Picture {
                            width,
                            height,
                            rgba,
                        } => b.set_image(arboard::ImageData {
                            width,
                            height,
                            bytes: rgba.into(),
                        }),
                    }
                };
                let _ = done.send(put().map_err(|e: arboard::Error| e.to_string()));
            }
        });
        Self(tx)
    }

    pub fn put(&self, item: Item) -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        let gone = |_| "the clipboard is gone".to_owned();
        self.0.send((item, tx)).map_err(|e| e.to_string())?;
        rx.recv().map_err(gone)?
    }
}

impl Default for Clipboard {
    fn default() -> Self {
        Self::new()
    }
}

/// `clip.text {text, paste}` and `clip.picture {file, paste}`.
pub struct Clip {
    talk: Talk,
    board: std::sync::Arc<Clipboard>,
    press: Press,
}

impl Clip {
    pub fn new(talk: &Talk, press: Press) -> Self {
        Self {
            talk: talk.clone(),
            board: std::sync::Arc::new(Clipboard::new()),
            press,
        }
    }
}

/// The keys that paste, as USB codes: Command on a Mac, Control elsewhere, with V.
const PASTE: [u16; 2] = [
    if cfg!(target_os = "macos") {
        0xE3
    } else {
        0xE0
    },
    0x19,
];

fn picture(talk: &Talk, v: &JsonMap) -> Result<Item, AppFailure> {
    let at = files::take(talk, text(v, "file"), &talk.dir.join("clip"), "picture")?;
    let img = image::ImageReader::open(&at)
        .ok()
        .and_then(|r| r.with_guessed_format().ok()?.decode().ok());
    let _ = std::fs::remove_file(&at);
    let img =
        img.ok_or_else(|| failed(FailureCode::NotSupported, "That picture could not be read."))?;
    Ok(Item::Picture {
        width: img.width() as usize,
        height: img.height() as usize,
        rgba: img.into_rgba8().into_raw(),
    })
}

impl Feature for Clip {
    fn topic(&self) -> &'static str {
        "clip"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let is_picture = match topic {
            "clip.picture" => true,
            "clip.text" => false,
            _ => return,
        };
        let (talk, board) = (self.talk.clone(), std::sync::Arc::clone(&self.board));
        let press = std::sync::Arc::clone(&self.press);
        in_background(&self.talk, from, topic, v, move |v| {
            let item = if is_picture {
                picture(&talk, v)?
            } else {
                Item::Text(text(v, "text").to_owned())
            };
            board.put(item).map_err(|e| {
                let why = format!("The clipboard did not take it: {e}");
                failed(FailureCode::NotSupported, why)
            })?;
            if flag(v, "paste") {
                press(&PASTE);
            }
            Ok(Value::Null)
        });
    }
}
