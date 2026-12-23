//! Text over the clipboard, which gets back what was on it.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use arboard::Clipboard;

/// How long a program may take to fetch the text, before the clipboard gets back what it had.
const BACK: Duration = Duration::from_millis(500);

enum Kept {
    Text(String),
    Picture(arboard::ImageData<'static>),
    Nothing,
}

type Job = (String, mpsc::Sender<Result<(), String>>);

/// One thread holds the clipboard, because on Linux it only has something as long as its owner lives.
#[derive(Default)]
pub struct Paste(Option<mpsc::Sender<Job>>);

impl Paste {
    pub fn put(&mut self, s: &str) -> Result<(), String> {
        let to = self.0.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel();
            let made = std::thread::Builder::new().name("paste".to_owned());
            let _ = made.spawn(move || hold(&rx));
            tx
        });
        let (tx, rx) = mpsc::channel();
        let gone = || "the clipboard is gone".to_owned();
        to.send((s.to_owned(), tx)).map_err(|_| gone())?;
        rx.recv().map_err(|_| gone())?
    }
}

fn hold(jobs: &mpsc::Receiver<Job>) {
    let mut board: Option<Clipboard> = None;
    let mut kept: Option<(Kept, Instant)> = None;
    loop {
        let wait = kept
            .as_ref()
            .map(|k| k.1.saturating_duration_since(Instant::now()));
        let got = match wait {
            Some(w) => jobs.recv_timeout(w),
            None => jobs.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match got {
            Ok((text, done)) => {
                let mut put = || {
                    let b = match &mut board {
                        Some(b) => b,
                        None => board.insert(Clipboard::new()?),
                    };
                    let old = match kept.take() {
                        // Between two pastes it is our own text that is on it.
                        Some((old, _)) => old,
                        None => what_is_on(b),
                    };
                    kept = Some((old, Instant::now() + BACK));
                    b.set_text(text.as_str())
                };
                let _ = done.send(put().map_err(|e: arboard::Error| e.to_string()));
            }
            Err(end) => {
                if let (Some(b), Some((old, _))) = (&mut board, kept.take()) {
                    let back = match old {
                        Kept::Text(t) => b.set_text(t),
                        Kept::Picture(p) => b.set_image(p),
                        Kept::Nothing => b.clear(),
                    };
                    if let Err(e) = back {
                        log::warn!("clipboard: {e}");
                    }
                }
                if end == RecvTimeoutError::Disconnected {
                    return;
                }
            }
        }
    }
}

fn what_is_on(b: &mut Clipboard) -> Kept {
    if let Ok(t) = b.get_text() {
        return Kept::Text(t);
    }
    match b.get_image() {
        Ok(p) => Kept::Picture(p.to_owned_img()),
        Err(_) => Kept::Nothing,
    }
}
