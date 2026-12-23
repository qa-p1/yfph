//! Captions: a few words in a dark box, in any script.

use std::sync::Arc;

use cosmic_text::{
    fontdb, Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight,
};

use super::paint::Area;

const FONT: &[u8] = include_bytes!("../../../../packages/yf_kit/fonts/BricolageGrotesque.ttf");
const LINES: usize = 3;

/// A picture as large as the window: red, green, blue, alpha, not multiplied.
pub struct Layer {
    pub px: Vec<u8>,
    pub area: Area,
}

pub struct Setter {
    fonts: FontSystem,
    cache: SwashCache,
}

impl Default for Setter {
    fn default() -> Self {
        let own = fontdb::Source::Binary(Arc::new(FONT));
        Self {
            fonts: FontSystem::new_with_fonts([own]),
            cache: SwashCache::new(),
        }
    }
}

impl Setter {
    /// `now` may still change, so it is paler. None when there is nothing to show.
    pub fn set(&mut self, w: i32, h: i32, old: &str, now: &str) -> Option<Layer> {
        let gap = if old.is_empty() || now.is_empty() {
            ""
        } else {
            " "
        };
        if old.trim().is_empty() && now.trim().is_empty() || w < 40 || h < 20 {
            return None;
        }
        let line = h as f32 / (LINES as f32 + 0.8);
        let size = line / 1.32;
        let wide = (w as f32 * 0.8).min(size * 34.0);
        let mut b = Buffer::new(&mut self.fonts, Metrics::new(size, line));
        b.set_size(Some(wide), None);
        let base = Attrs::new()
            .family(Family::Name("Bricolage Grotesque"))
            .weight(Weight::SEMIBOLD);
        let (white, pale) = (Color::rgb(255, 255, 255), Color::rgb(176, 188, 236));
        b.set_rich_text(
            [
                (old, base.clone().color(white)),
                (gap, base.clone()),
                (now, base.clone().color(pale)),
            ],
            &base,
            Shaping::Advanced,
            Some(Align::Center),
        );
        b.shape_until_scroll(&mut self.fonts, false);
        // The newest lines are the ones to read.
        let runs: Vec<(f32, f32)> = b.layout_runs().map(|r| (r.line_top, r.line_w)).collect();
        let skip = runs.len().saturating_sub(LINES);
        let shown = runs.get(skip..).filter(|s| !s.is_empty())?;
        let top = shown[0].0;
        let long = shown.iter().map(|r| r.1).fold(0.0, f32::max);
        let tall = shown.len() as f32 * line;
        let pad = size * 0.6;
        let left = (w as f32 - wide) / 2.0;
        let up = h as f32 - tall - pad * 0.7;
        let area = Area {
            x0: ((w as f32 - long) / 2.0 - pad).max(0.0) as i32,
            y0: (up - pad * 0.5).max(0.0) as i32,
            x1: (((w as f32 + long) / 2.0 + pad).ceil() as i32).min(w),
            y1: h,
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        dark(&mut px, w, area, size * 0.5);
        b.draw(
            &mut self.fonts,
            &mut self.cache,
            white,
            |x, y, dw, dh, c| {
                for y in y..y + dh as i32 {
                    if (y as f32) < top {
                        continue;
                    }
                    let y = y - top as i32 + up as i32;
                    for x in x..x + dw as i32 {
                        let x = x + left as i32;
                        if (0..w).contains(&x) && (0..h).contains(&y) {
                            let i = ((y * w + x) * 4) as usize;
                            over(&mut px[i..i + 4], c);
                        }
                    }
                }
            },
        );
        Some(Layer { px, area })
    }
}

fn over(to: &mut [u8], c: Color) {
    let a = f32::from(c.a()) / 255.0;
    let was = f32::from(to[3]) / 255.0;
    let sum = a + was * (1.0 - a);
    if sum <= 0.0 {
        return;
    }
    for (t, c) in to.iter_mut().zip([c.r(), c.g(), c.b()]) {
        *t = ((f32::from(c) * a + f32::from(*t) * was * (1.0 - a)) / sum) as u8;
    }
    to[3] = (sum * 255.0) as u8;
}

/// A dark box with round corners.
fn dark(px: &mut [u8], w: i32, a: Area, r: f32) {
    for y in a.y0..a.y1 {
        for x in a.x0..a.x1 {
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            let dx = (a.x0 as f32 + r - cx).max(cx - (a.x1 as f32 - r)).max(0.0);
            let dy = (a.y0 as f32 + r - cy).max(cy - (a.y1 as f32 - r)).max(0.0);
            let in_ = (r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            let i = ((y * w + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[10, 14, 32, (in_ * 214.0) as u8]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_stand_in_a_box_and_only_the_newest_lines() {
        let mut s = Setter::default();
        assert!(s.set(800, 160, " ", "").is_none());
        let one = s.set(800, 160, "Hello.", "").unwrap();
        let a = one.area;
        assert!(a.x0 > 250 && a.x1 < 550 && a.y0 > 90, "{a:?}");
        let white = |l: &Layer| l.px.chunks(4).filter(|p| p[0] > 200 && p[3] > 200).count();
        assert!(white(&one) > 100);
        let long = "All the words that somebody says in a long talk without a pause. ".repeat(9);
        let many = s.set(800, 160, &long, "And these are new.").unwrap();
        assert!(many.area.y0 >= 0 && many.area.x1 - many.area.x0 > 500);
        assert!(white(&many) > white(&one) * 4);
        if let Ok(to) = std::env::var("YFPH_WORDS") {
            let l = s
                .set(1_600, 300, &long, "Und das ist neu. 今日は مرحبا")
                .unwrap();
            image::RgbaImage::from_raw(1_600, 300, l.px)
                .unwrap()
                .save(to)
                .unwrap();
        }
    }
}
