//! Words that are heard, by whisper.cpp on this computer.

use std::path::Path;

use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
};

use yfph_core::model::{AppFailure, FailureCode};

pub const RATE: usize = 16_000;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Words {
    pub text: String,
    /// Two letters, like `de`.
    pub lang: String,
}

/// Turns sound into words. Tests bring their own.
pub trait Ear: Send {
    /// `lang` is None when it should be found. `english`: in English, whatever is spoken.
    fn hear(&mut self, pcm: &[f32], lang: Option<&str>, english: bool)
        -> Result<Words, AppFailure>;
}

/// Whether this processor has what whisper.cpp is made with, see `.cargo/config.toml`. Without it the
/// engine would end.
pub fn can_hear() -> bool {
    #[cfg(target_arch = "x86_64")]
    let can = is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("fma")
        && is_x86_feature_detected!("f16c")
        && is_x86_feature_detected!("bmi2");
    #[cfg(not(target_arch = "x86_64"))]
    let can = true;
    can
}

fn odd<E: std::fmt::Display>(e: E) -> AppFailure {
    log::warn!("speech: {e}");
    AppFailure {
        message: "The speech model does not work. Remove it and download it again.".to_owned(),
        ..AppFailure::of(FailureCode::Unknown)
    }
}

pub struct Whisper {
    /// Kept from one time to the next: to find the language it listens for as long as the last time, and
    /// for half a minute if there was none.
    st: WhisperState,
}

impl Whisper {
    pub fn open(model: &Path) -> Result<Self, AppFailure> {
        if !can_hear() {
            return Err(AppFailure {
                message: "The processor of this computer is too old to understand speech."
                    .to_owned(),
                ..AppFailure::of(FailureCode::NotSupported)
            });
        }
        whisper_rs::install_logging_hooks();
        let c = WhisperContext::new_with_params(model, WhisperContextParameters::default());
        let st = c.map_err(odd)?.create_state().map_err(odd)?;
        let mut me = Self { st };
        me.hear(&[0.0; RATE], Some("en"), false)?;
        Ok(me)
    }
}

impl Ear for Whisper {
    fn hear(
        &mut self,
        pcm: &[f32],
        lang: Option<&str>,
        english: bool,
    ) -> Result<Words, AppFailure> {
        let st = &mut self.st;
        let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get());
        // The rest of the computer goes on working.
        p.set_n_threads((threads - threads / 4).clamp(1, 8) as i32);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_special(false);
        p.set_print_timestamps(false);
        p.set_no_timestamps(true);
        p.set_no_context(true);
        p.set_suppress_blank(true);
        p.set_suppress_nst(true);
        p.set_translate(english);
        p.set_language(Some(lang.unwrap_or("auto")));
        // It thinks about half a minute, whatever it gets. Told how much there is, it is much quicker.
        let long = pcm.len() as f32 / RATE as f32;
        p.set_audio_ctx(((long * 50.0) as i32 + 128).clamp(512, 1_500));
        // Less than a second is filled up with silence, which it needs.
        let mut all = pcm.to_vec();
        all.resize(all.len().max(RATE + RATE / 10), 0.0);
        st.full(p, &all).map_err(odd)?;
        let mut text = String::new();
        for g in st.as_iter() {
            if g.no_speech_probability() < 0.7 {
                text.push_str(&g.to_str_lossy().map_err(odd)?);
            }
        }
        let lang = whisper_rs::get_lang_str(st.full_lang_id_from_state()).unwrap_or("en");
        Ok(Words {
            text: clean(&text),
            lang: lang.to_owned(),
        })
    }
}

/// `[Music]`, `(applause)`, lone signs and one word again and again are not words.
fn clean(text: &str) -> String {
    let mut out = String::new();
    let mut deep = 0;
    for c in text.chars() {
        match c {
            '[' | '(' => deep += 1,
            ']' | ')' if deep > 0 => deep -= 1,
            '♪' | '*' => {}
            _ if deep == 0 => out.push(c),
            _ => {}
        }
    }
    let words: Vec<&str> = out.split_whitespace().collect();
    if !out.chars().any(char::is_alphanumeric) {
        return String::new();
    }
    let stuck = words.len() >= 8 && words.windows(2).all(|w| w[0] == w[1]);
    if stuck {
        return String::new();
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_no_word_goes() {
        assert_eq!(clean(" [Music] Hello  there. (applause)"), "Hello there.");
        assert_eq!(clean(" ♪ ... ♪"), "");
        assert_eq!(clean(&"you ".repeat(9)), "");
    }
}
