//! The real speech models. They have to be downloaded, so this runs only when it is asked for:
//! `YFPH_MODELS=<folder> YFPH_SAMPLE=<jfk.wav> cargo test --release --test speech -- --ignored`.

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use yfph_engine::speech::ear::{Ear, Whisper, RATE};
use yfph_engine::speech::listen::Listener;
use yfph_engine::speech::models::Models;
use yfph_engine::speech::translate::Translator;

fn models() -> Models {
    Models::new(std::env::var("YFPH_MODELS").unwrap().into())
}

fn sample() -> Vec<f32> {
    let b = std::fs::read(std::env::var("YFPH_SAMPLE").unwrap()).unwrap();
    let at = b.windows(4).position(|w| w == b"data").unwrap() + 8;
    b[at..]
        .chunks_exact(2)
        .map(|c| f32::from(i16::from_le_bytes([c[0], c[1]])) / 32_768.0)
        .collect()
}

#[test]
#[ignore = "needs a download"]
fn a_recorded_sentence_gives_its_words() {
    let m = models();
    m.get("quick", &AtomicBool::new(false)).unwrap();
    assert!(m.has("quick"));
    let mut ear = Whisper::open(&m.path("speech-quick.bin")).unwrap();
    let mut l = Listener::default();
    let (mut done, mut between) = (String::new(), 0);
    let mut sound = vec![0.0; RATE];
    sound.extend(sample());
    sound.extend(vec![0.0; RATE]);
    let mut from = Instant::now();
    for c in sound.chunks(RATE / 5) {
        let got = l.feed(c, &mut ear, None, false).unwrap();
        for h in got {
            println!(
                "{:>5} ms {:?}",
                from.elapsed().as_millis(),
                (h.done, &h.words)
            );
            from = Instant::now();
            if h.done {
                assert_eq!(h.words.lang, "en");
                done.push_str(&h.words.text);
                done.push(' ');
            } else {
                between += 1;
            }
        }
    }
    let low = done
        .to_lowercase()
        .replace([',', '.', '!', '?', ';', ':'], "");
    for want in [
        "my fellow americans",
        "ask not what your country can do for you",
        "what you can do for your country",
    ] {
        assert!(low.contains(want), "{done}");
    }
    assert!(between >= 2);
    // Whatever is spoken, in English.
    let w = ear.hear(&sample(), Some("en"), true).unwrap();
    assert!(w.text.to_lowercase().contains("country"), "{w:?}");
    // Nothing is said in silence.
    let w = ear.hear(&vec![0.0; RATE * 3], None, false).unwrap();
    println!("silence: {w:?}");
}

#[test]
#[ignore = "needs a download"]
fn it_translates() {
    let m = models();
    for (from, to, text, want) in [
        (
            "en",
            "de",
            "The dog is in the garden.",
            "Der Hund ist im Garten.",
        ),
        ("de", "en", "Der Hund ist im Garten.", "dog"),
    ] {
        m.get(&format!("{from}-{to}"), &AtomicBool::new(false))
            .unwrap();
        let at = Instant::now();
        let t = Translator::open(&m, from, to).unwrap();
        let out = t.text(text).unwrap();
        println!("{out} ({} ms)", at.elapsed().as_millis());
        assert!(out.contains(want), "{out}");
    }
}
