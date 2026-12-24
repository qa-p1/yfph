//! A window without a frame above all others, that clicks go through. Wayland desktops show it too:
//! they run windows of X11 and keep this kind on top.

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    ColormapAlloc, ConfigureWindowAux, ConnectionExt as _, CreateGCAux, CreateWindowAux,
    ImageFormat, StackMode, VisualClass, WindowClass,
};
use x11rb::wrapper::ConnectionExt as _;

use super::paint::Paint;
use super::{follow_all, Spot};

pub fn run(at: Spot, mut paint: Paint, lines: &Receiver<String>) -> Result<(), String> {
    go(at, &mut paint, lines).map_err(|e| e.to_string())
}

fn go(
    at: Spot,
    paint: &mut Paint,
    lines: &Receiver<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    let (c, n) = x11rb::connect(None)?;
    c.prefetch_maximum_request_bytes();
    let screen = &c.setup().roots[n];
    // Without a program that mixes windows, see-through ones are black.
    let mixer = c.intern_atom(false, format!("_NET_WM_CM_S{n}").as_bytes())?;
    let mixer = mixer.reply()?.atom;
    if c.get_selection_owner(mixer)?.reply()?.owner == x11rb::NONE {
        return Err("this desktop does not mix windows".into());
    }
    let visual = screen
        .allowed_depths
        .iter()
        .filter(|d| d.depth == 32)
        .flat_map(|d| &d.visuals)
        .find(|v| v.class == VisualClass::TRUE_COLOR)
        .ok_or("no colours with alpha")?
        .visual_id;
    let map = c.generate_id()?;
    c.create_colormap(ColormapAlloc::NONE, map, screen.root, visual)?;
    let win = c.generate_id()?;
    let (w, h) = (u16::try_from(at.w)?, u16::try_from(at.h)?);
    c.create_window(
        32,
        win,
        screen.root,
        i16::try_from(at.x)?,
        i16::try_from(at.y)?,
        w,
        h,
        0,
        WindowClass::INPUT_OUTPUT,
        visual,
        &CreateWindowAux::new()
            .colormap(map)
            .border_pixel(0)
            .background_pixel(0)
            .override_redirect(1),
    )?;
    c.change_property8(
        x11rb::protocol::xproto::PropMode::REPLACE,
        win,
        x11rb::protocol::xproto::AtomEnum::WM_NAME,
        x11rb::protocol::xproto::AtomEnum::STRING,
        b"yfph pointer",
    )?;
    // No part of it takes clicks.
    c.shape_rectangles(
        shape::SO::SET,
        shape::SK::INPUT,
        x11rb::protocol::xproto::ClipOrdering::UNSORTED,
        win,
        0,
        0,
        &[],
    )?;
    let gc = c.generate_id()?;
    c.create_gc(gc, win, &CreateGCAux::new())?;
    let most = c.maximum_request_bytes().saturating_sub(64);
    let mut shown = false;
    let mut raised = Instant::now();
    let mut part = Vec::new();
    loop {
        if !follow_all(paint, lines, Duration::from_millis(500)) {
            return Ok(());
        }
        // The window is drawn anew only by us, so what a system throws away is sent again.
        while c.poll_for_event()?.is_some() {}
        if paint.is_blank() {
            if shown {
                c.unmap_window(win)?;
                shown = false;
            }
            paint.render();
            c.flush()?;
            continue;
        }
        let area = paint.render();
        let area = if shown {
            area
        } else {
            c.map_window(win)?;
            let (w, h) = paint.size();
            Some(super::paint::Area {
                x0: 0,
                y0: 0,
                x1: w,
                y1: h,
            })
        };
        if !shown || raised.elapsed() > Duration::from_secs(1) {
            // Slides open over it otherwise.
            c.configure_window(win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE))?;
            raised = Instant::now();
        }
        shown = true;
        if let Some(a) = area {
            let row = (a.x1 - a.x0) as usize * 4;
            let rows = (most / row.max(1)).max(1) as i32;
            let wide = paint.size().0 as usize * 4;
            let mut y = a.y0;
            while y < a.y1 {
                let end = (y + rows).min(a.y1);
                part.clear();
                for y in y..end {
                    let from = y as usize * wide + a.x0 as usize * 4;
                    part.extend_from_slice(&paint.px[from..from + row]);
                }
                c.put_image(
                    ImageFormat::Z_PIXMAP,
                    win,
                    gc,
                    (a.x1 - a.x0) as u16,
                    (end - y) as u16,
                    a.x0 as i16,
                    y as i16,
                    0,
                    32,
                    &part,
                )?;
                y = end;
            }
        }
        // Waits until it is on the screen, so that no line of old places builds up.
        c.sync()?;
        std::thread::sleep(Duration::from_millis(6));
    }
}
