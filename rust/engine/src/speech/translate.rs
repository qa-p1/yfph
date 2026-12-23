//! Translation on this computer: sentence by sentence, through English where there is no direct way.

use super::models::{pair, Models, Pair, PAIRS};
use rten::{Model, NodeId, ValueOrView};
use rten_tensor::prelude::*;
use rten_tensor::NdTensor;
use std::collections::BTreeSet;
use tokenizers::Tokenizer;
use yfph_core::model::{AppFailure, FailureCode};

type Result<T> = std::result::Result<T, AppFailure>;

fn odd<E: std::fmt::Display>(e: E) -> AppFailure {
    log::warn!("translate: {e}");
    AppFailure {
        message: "The translation did not work. Remove its language and download it again."
            .to_owned(),
        ..AppFailure::of(FailureCode::Unknown)
    }
}

/// The steps from one language to another: one, or two through English.
pub fn way(from: &str, to: &str) -> Option<Vec<&'static Pair>> {
    if from == to {
        return None;
    }
    if let Some(p) = pair(from, to) {
        return Some(vec![p]);
    }
    Some(vec![pair(from, "en")?, pair("en", to)?])
}

/// What can be translated into what.
pub fn languages() -> Vec<(&'static str, Vec<&'static str>)> {
    let all: BTreeSet<&str> = PAIRS.iter().flat_map(|p| [p.from, p.to]).collect();
    all.iter()
        .map(|a| {
            (
                *a,
                all.iter()
                    .copied()
                    .filter(|b| way(a, b).is_some())
                    .collect::<Vec<_>>(),
            )
        })
        .filter(|x: &(&str, Vec<&str>)| !x.1.is_empty())
        .collect()
}

struct Step {
    e: Model,
    d: Model,
    t: Tokenizer,
    p: &'static Pair,
}

/// What has to be downloaded for it.
pub fn needs(from: &str, to: &str) -> Vec<String> {
    let all = way(from, to).unwrap_or_default();
    all.iter().map(|p| format!("{}-{}", p.from, p.to)).collect()
}

pub struct Translator {
    steps: Vec<Step>,
}

impl Translator {
    pub fn open(models: &Models, from: &str, to: &str) -> Result<Translator> {
        let mut steps = vec![];
        for p in way(from, to).ok_or_else(|| AppFailure::of(FailureCode::NotSupported))? {
            let f = |n: &str| models.path(&format!("{}-{}-{n}", p.from, p.to));
            // The file has an empty entry that the library refuses.
            let mut t: serde_json::Value =
                serde_json::from_slice(&std::fs::read(f("words.json")).map_err(odd)?)
                    .map_err(odd)?;
            t["normalizer"] = serde_json::Value::Null;
            steps.push(Step {
                e: Model::load_file(f("encoder.onnx")).map_err(odd)?,
                d: Model::load_file(f("decoder.onnx")).map_err(odd)?,
                t: Tokenizer::from_bytes(serde_json::to_vec(&t).map_err(odd)?).map_err(odd)?,
                p,
            });
        }
        Ok(Translator { steps })
    }

    pub fn text(&self, text: &str) -> Result<String> {
        if !text.chars().any(char::is_alphabetic) {
            return Ok(text.to_owned());
        }
        let mut now = sentences(text);
        for s in &self.steps {
            now = now.iter().map(|x| s.one(x)).collect::<Result<_>>()?;
        }
        let gap = match self.steps.last().map(|s| s.p.to) {
            Some("zh" | "ja") => "",
            _ => " ",
        };
        Ok(with_numbers(text, now.join(gap)))
    }
}

/// The model may change a number, and nobody would see it. One that is not in the translation stands behind it as it was.
fn with_numbers(from: &str, to: String) -> String {
    let there = numbers(&to);
    let mut lost: Vec<String> = vec![];
    for (n, as_it_was) in numbers(from) {
        if !there.iter().any(|(x, _)| *x == n) && !lost.contains(&as_it_was) {
            lost.push(as_it_was);
        }
    }
    if lost.is_empty() {
        to
    } else {
        format!("{to} ({})", lost.join(", "))
    }
}

/// The numbers in a text: their digits alone, and as they were written.
fn numbers(s: &str) -> Vec<(String, String)> {
    let c: Vec<(usize, char)> = s.char_indices().collect();
    let digit = |i: usize| c.get(i).and_then(|(_, c)| ours(*c));
    let mut out = vec![];
    let mut i = 0;
    while i < c.len() {
        if digit(i).is_none() {
            i += 1;
            continue;
        }
        let from = i;
        let mut plain = String::new();
        while let Some(d) = digit(i) {
            plain.push(d);
            i += 1;
            // Between thousands, before cents, and between hours and minutes. A gap only where three digits follow.
            let between = c.get(i).is_some_and(|(_, x)| match x {
                '.' | ',' | ':' | '\'' | '’' => digit(i + 1).is_some(),
                ' ' | '\u{a0}' | '\u{202f}' => {
                    (1..=3).all(|n| digit(i + n).is_some()) && digit(i + 4).is_none()
                }
                _ => false,
            });
            i += between as usize;
        }
        let end = c.get(i).map_or(s.len(), |(at, _)| *at);
        out.push((plain, s[c[from].0..end].to_string()));
    }
    out
}

/// A digit of any script that yfph translates.
fn ours(c: char) -> Option<char> {
    let zero = match c {
        '0'..='9' => return Some(c),
        '٠'..='٩' => '٠',
        '۰'..='۹' => '۰',
        '०'..='९' => '०',
        '０'..='９' => '０',
        _ => return None,
    };
    char::from_digit(c as u32 - zero as u32, 10)
}

impl Step {
    fn one(&self, s: &str) -> Result<String> {
        let s = if self.p.first.is_empty() {
            s.to_string()
        } else {
            format!("{} {s}", self.p.first)
        };
        let mut v: Vec<i32> = self
            .t
            .encode(s, true)
            .map_err(odd)?
            .get_ids()
            .iter()
            .map(|x| *x as i32)
            .collect();
        v.truncate(500);
        let n = v.len();
        let (a, m) = (
            NdTensor::from_data([1, n], v),
            NdTensor::from_data([1, n], vec![1i32; n]),
        );
        let id = |x: &Model, k: &str| x.node_id(k).map_err(odd);
        let [h] = self
            .e
            .run_n(
                vec![
                    (id(&self.e, "input_ids")?, a.view().into()),
                    (id(&self.e, "attention_mask")?, m.view().into()),
                ],
                [self.e.output_ids()[0]],
                None,
            )
            .map_err(odd)?;
        let h: NdTensor<f32, 3> = h.try_into().map_err(odd)?;
        let start = self.p.start;
        let mut out = vec![start];
        while out.len() < (n * 3 + 20).min(400) {
            let o = NdTensor::from_data([1, out.len()], out.clone());
            let inp: Vec<(NodeId, ValueOrView)> = vec![
                (id(&self.d, "input_ids")?, o.view().into()),
                (id(&self.d, "encoder_attention_mask")?, m.view().into()),
                (id(&self.d, "encoder_hidden_states")?, h.view().into()),
            ];
            let [l] = self
                .d
                .run_n(inp, [self.d.output_ids()[0]], None)
                .map_err(odd)?;
            let l: NdTensor<f32, 3> = l.try_into().map_err(odd)?;
            let [_, r, k] = l.shape();
            let mut best = (f32::MIN, 0i32);
            for i in 0..k {
                let x = l[[0, r - 1, i]];
                if i as i32 != start && x > best.0 {
                    best = (x, i as i32);
                }
            }
            if best.1 == 0 || stuck(&out, best.1) {
                break;
            }
            out.push(best.1);
        }
        self.t
            .decode(
                &out[1..].iter().map(|x| *x as u32).collect::<Vec<_>>(),
                true,
            )
            .map(|s| s.trim().to_string())
            .map_err(odd)
    }
}

/// The same few words again and again: it lost its way.
fn stuck(v: &[i32], next: i32) -> bool {
    let mut v = v.to_vec();
    v.push(next);
    (1..=6).any(|n| {
        v.len() >= n * 4
            && (1..4).all(|k| v[v.len() - n..] == v[v.len() - n * (k + 1)..v.len() - n * k])
    })
}

/// One sentence at a time: given two at once, the model leaves one out.
pub fn sentences(line: &str) -> Vec<String> {
    const SHORT: &[&str] = &[
        "mr", "mrs", "ms", "dr", "prof", "st", "no", "nr", "ca", "z.b", "e.g", "i.e", "bzw", "vs",
        "etc", "sra", "sr", "p", "tel", "str",
    ];
    let c: Vec<char> = line.chars().collect();
    let mut out = vec![];
    let mut from = 0;
    for i in 0..c.len() {
        let wide = matches!(c[i], '。' | '！' | '？' | '।');
        let end = wide
            || matches!(c[i], '.' | '!' | '?' | '…')
                && c.get(i + 1)
                    .is_none_or(|n| n.is_whitespace() || matches!(n, '"' | '”' | ')' | '»'));
        if !end {
            continue;
        }
        let word: String = c[from..i]
            .iter()
            .rev()
            .take_while(|c| !c.is_whitespace())
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let next = c[i + 1..].iter().find(|c| c.is_alphanumeric());
        // "Dr. Smith", "12. March", "e.g. this".
        if c[i] == '.'
            && (SHORT.contains(&word.to_lowercase().as_str())
                || word.chars().count() == 1
                || word.chars().all(|c| c.is_ascii_digit()) && !word.is_empty()
                || next.is_some_and(|n| n.is_lowercase()))
        {
            continue;
        }
        let mut to = i + 1;
        while c
            .get(to)
            .is_some_and(|n| matches!(n, '"' | '”' | ')' | '»' | '.' | '!' | '?'))
        {
            to += 1;
        }
        let s: String = c[from..to].iter().collect::<String>().trim().to_string();
        if !s.is_empty() && to > from {
            out.push(s);
        }
        from = to;
    }
    let s: String = c
        .get(from..)
        .unwrap_or(&[])
        .iter()
        .collect::<String>()
        .trim()
        .to_string();
    if !s.is_empty() {
        out.push(s);
    }
    // Very long ones are cut at a comma.
    out.into_iter()
        .flat_map(|s| {
            if s.split_whitespace().count() < 90 {
                return vec![s];
            }
            let mut parts: Vec<String> = vec![String::new()];
            for p in s.split_inclusive([',', ';']) {
                if parts
                    .last()
                    .is_some_and(|l| l.split_whitespace().count() > 50)
                {
                    parts.push(String::new());
                }
                if let Some(l) = parts.last_mut() {
                    l.push_str(p);
                }
            }
            parts
                .into_iter()
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_that_got_lost_stands_behind() {
        for (from, to, is) in [
            (
                "Leaves at 14:35 from platform 12.",
                "Fährt um 14.35 Uhr von Gleis 12.",
                "",
            ),
            (
                "The invoice of 1250 dollars",
                "Die Rechnung über 1.250 Dollar",
                "",
            ),
            (
                "The invoice of 1250 dollars",
                "La facture de 1 250 dollars",
                "",
            ),
            ("Bring 45 chairs in 2029", "٤٥ في २०२९", ""),
            ("Maria lives at number 68.", "Maria lives there.", " (68)"),
            (
                "From 14:35 to 15:10, 3 times, 3 times",
                "From 2 to 35",
                " (14:35, 15:10, 3)",
            ),
            ("No number at all.", "Gar keine 7.", ""),
        ] {
            assert_eq!(with_numbers(from, to.into()), format!("{to}{is}"));
        }
    }

    #[test]
    fn one_sentence_at_a_time() {
        assert_eq!(
            sentences("Bring the big pot. Sam has the keys, meet at eight."),
            ["Bring the big pot.", "Sam has the keys, meet at eight."]
        );
        assert_eq!(
            sentences("Dr. Smith comes on 12. March at 3.30 pm! Really? Yes"),
            ["Dr. Smith comes on 12. March at 3.30 pm!", "Really?", "Yes"]
        );
        assert_eq!(sentences("今天很好。明天呢？"), ["今天很好。", "明天呢？"]);
        assert_eq!(sentences("\"Go.\" He went..."), ["\"Go.\"", "He went..."]);
        assert!(sentences("  ").is_empty());
        assert!(sentences(&"word word word word, ".repeat(60)).len() > 2);
        assert!(stuck(&[1, 2, 3, 2, 3, 2, 3, 2], 3) && !stuck(&[1, 2, 3, 4, 5, 6, 7], 8));
    }

    #[test]
    fn ways_and_languages() {
        assert_eq!(way("de", "en").unwrap().len(), 1);
        assert_eq!(way("de", "fr").unwrap().len(), 2);
        assert!(way("en", "ja").is_none(), "a bad pair is not listed");
        assert!(
            way("ja", "de").is_some() && way("xx", "en").is_none() && way("en", "en").is_none()
        );
        let l = languages();
        assert_eq!(l.len(), 10);
        assert!(
            way("en", "hi").is_none() && way("hi", "en").is_none(),
            "its models say other things"
        );
        assert!(l
            .iter()
            .all(|(a, to)| !to.contains(a) && !to.contains(&"ja")));
    }
}
