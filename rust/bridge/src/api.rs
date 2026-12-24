use std::sync::{Arc, Mutex, OnceLock};

use crate::frb_generated::StreamSink;
use crate::session::BridgeSession;
use crate::sink::FrbSink;

static ACTIVE_SESSION: OnceLock<Mutex<Option<BridgeSession>>> = OnceLock::new();

fn session_slot() -> &'static Mutex<Option<BridgeSession>> {
    ACTIVE_SESSION.get_or_init(|| Mutex::new(None))
}

/// Returns the bridge version and protocol number.
#[flutter_rust_bridge::frb(sync)]
pub fn version() -> String {
    format!(
        "yfph-bridge {} (protocol {})",
        yfph_core::VERSION,
        yfph_core::PROTOCOL
    )
}

/// Starts the phone core loop. `config` is JSON `{dir, key?, name, kind, can, port?, ask?}`.
/// Pushes `{"state": ...}`, `{"event": ...}`, `{"levels": ...}` strings into `sink`.
pub fn start(config: String, sink: StreamSink<String>) -> Result<(), String> {
    let prev = {
        let mut guard = session_slot().lock().unwrap_or_else(|e| e.into_inner());
        guard.take()
    };
    if let Some(old) = prev {
        old.stop();
    }

    let session = BridgeSession::start(&config, Arc::new(FrbSink(sink)))?;
    let mut guard = session_slot().lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(session);
    Ok(())
}

/// Sends a JSON-encoded command (or input/rtc/role_result envelope) to the phone core.
pub fn send(message: String) -> Result<(), String> {
    let guard = session_slot().lock().unwrap_or_else(|e| e.into_inner());
    let Some(session) = guard.as_ref() else {
        return Err(
            r#"{"code":"engine_down","message":"The yfph engine stopped. Try starting it again."}"#
                .to_owned(),
        );
    };
    session.send(&message)
}

/// Stops the phone core loop and drops the active sink.
pub fn stop() {
    let prev = {
        let mut guard = session_slot().lock().unwrap_or_else(|e| e.into_inner());
        guard.take()
    };
    if let Some(session) = prev {
        session.stop();
    }
}

/// Turns this phone into one of several speakers that play together, or back.
pub fn speaker_turn(on: bool) -> Result<(), String> {
    let s = {
        let guard = session_slot().lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().map(BridgeSession::speaker)
    };
    crate::speaker::set_here(s.filter(|_| on));
    #[cfg(target_os = "ios")]
    if on {
        crate::speaker::system::start()?;
    } else {
        crate::speaker::system::stop();
    }
    Ok(())
}

static EYE: Mutex<yfph_core::page::PageEye> = Mutex::new(yfph_core::page::PageEye::new());

fn corners(q: yfph_core::page::Quad) -> Vec<f32> {
    q.iter().flat_map(|p| [p.0, p.1]).collect()
}

/// Looks for a sheet of paper in a small grey picture. Eight numbers from 0 to 1, x and y of the
/// corners from the top left with the clock, or none. Remembers the last picture.
pub fn page_look(grey: Vec<u8>, width: u32, height: u32) -> Vec<f32> {
    let g = yfph_core::page::Grey {
        px: &grey,
        w: width as usize,
        h: height as usize,
    };
    let mut eye = EYE.lock().unwrap_or_else(|e| e.into_inner());
    eye.look(g).map(corners).unwrap_or_default()
}

/// Forgets the page that was seen last.
pub fn page_forget() {
    EYE.lock().unwrap_or_else(|e| e.into_inner()).forget();
}

/// One finished page.
pub struct PagePicture {
    pub jpg: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Makes a flat page of a photo. `at` has the corners as [page_look] gives them, or nothing.
/// `white` cleans the paper.
pub fn page_make(photo: Vec<u8>, at: Vec<f32>, white: bool) -> Option<PagePicture> {
    let q = (at.len() == 8).then(|| {
        let p = |i: usize| (at[i * 2], at[i * 2 + 1]);
        [p(0), p(1), p(2), p(3)]
    });
    let (jpg, w, h) = yfph_core::page::make(&photo, q, white)?;
    Some(PagePicture {
        jpg,
        width: w as u32,
        height: h as u32,
    })
}

/// All pages as one PDF.
pub fn page_pdf(pages: Vec<PagePicture>) -> Vec<u8> {
    let all: Vec<(Vec<u8>, usize, usize)> = pages
        .into_iter()
        .map(|p| (p.jpg, p.width as usize, p.height as usize))
        .collect();
    yfph_core::page::pdf(&all)
}
