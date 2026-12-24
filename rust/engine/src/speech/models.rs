//! What speech needs on the disk. It comes from Hugging Face when the person asks for it, at one fixed
//! revision, and is checked by its hash. Nothing else of yfph talks to the internet.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};

use yfph_core::model::{AppFailure, FailureCode};

const HOST: &str = "https://huggingface.co";
const WHISPER: &str = "ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1";

/// A direction of translation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pair {
    pub from: &'static str,
    pub to: &'static str,
    repo: &'static str,
    rev: &'static str,
    /// The word every answer starts with.
    pub start: i32,
    /// Put before each sentence, where one model knows several languages.
    pub first: &'static str,
    encoder: (u64, &'static str),
    decoder: (u64, &'static str),
    words: (u64, &'static str),
}

/// English to Japanese is left out: the only free model was made from the Bible and translates badly.
#[rustfmt::skip]
pub const PAIRS: &[Pair] = &[
    Pair { from: "en", to: "de", repo: "Xenova/opus-mt-en-de", rev: "1ca130c44c4c5441ef16d48aae521a424ab644f7", start: 58100, first: "", encoder: (49366942, "15834b45fabd2dfb8c6c029b3ca3e7289aeefd90ece798ce42bcf548d1bd3b8d"), decoder: (56281702, "75ef79aa9bde9e3dce9ca584c29507be5f464973f6c600c89ff419bc8de29ebc"), words: (5498450, "8e0fcf45621ea87fa680c7f9969c37a7f819c1f4c7658a2e6e0879b866a14b17") },
    Pair { from: "de", to: "en", repo: "Xenova/opus-mt-de-en", rev: "399dfd68706739fffd503f876093e455ae268a06", start: 58100, first: "", encoder: (49366942, "4cedda8f8c89b72a42b3c6cd1e7a27f2de24457093e3bf80cb3e46829641fcd8"), decoder: (56281702, "e44c1c4b50e8f51e49d4d5e54a9af1550dc74763d4023644a38af62611e6efc9"), words: (5498450, "8e0fcf45621ea87fa680c7f9969c37a7f819c1f4c7658a2e6e0879b866a14b17") },
    Pair { from: "en", to: "es", repo: "Xenova/opus-mt-en-es", rev: "4b002a4c7edd54a7ced58877258b87f7efd3f892", start: 65000, first: "", encoder: (52899742, "03434edd1147e6c49e22066e9dc5888235e99cc35a6711d1c4ea5b06455d5da9"), decoder: (59842102, "2b45074cc819f1d901e40510d7bc0781d99327d16c7eca04518c4ee0c3d6ba10"), words: (6262682, "285eb29e7155ee48851a77960797813f86a125f70d2c1a124f613f1fbd2b19c3") },
    Pair { from: "es", to: "en", repo: "Xenova/opus-mt-es-en", rev: "eadfd7c658a9d8929ac3b8e996b68a68e2c7d480", start: 65000, first: "", encoder: (52899742, "c01e70f8455efc350831aa2af7ed187b16829241f0018ba07d1ba643a391bc18"), decoder: (59842102, "d518f1f0041b2831f0aeb5a087cf899742cd9d4b574f6b98ad9f816b8c06925b"), words: (6262682, "285eb29e7155ee48851a77960797813f86a125f70d2c1a124f613f1fbd2b19c3") },
    Pair { from: "en", to: "fr", repo: "Xenova/opus-mt-en-fr", rev: "28726206f80896b90035bd99cccd5cc1e151f916", start: 59513, first: "", encoder: (50090398, "0a81bdba62f53223740a8c6c6f58e716eba8ea1f92dfa569caf27ed5e3b6a0f7"), decoder: (57010810, "bdacc5f38e4d2b805a2fc9f38cf43844cdea56666e735137dbacf2a54a785257"), words: (5637839, "8391785c1a2139e7af4678571ccd8dc654ecbb72e4be186940f65d7c604f0246") },
    Pair { from: "fr", to: "en", repo: "Xenova/opus-mt-fr-en", rev: "6b166a182780e118c997879d0ad5be4b53671644", start: 59513, first: "", encoder: (50090398, "e727cb26ac6bf816394c49671af69c9ae5798868fed1e40849872415dffc1772"), decoder: (57010810, "8c5a0c5d113a1c4c5ae46e014aacf770f3bff2109fe8b74ead6aae5c5f408ffc"), words: (5637839, "8391785c1a2139e7af4678571ccd8dc654ecbb72e4be186940f65d7c604f0246") },
    Pair { from: "en", to: "it", repo: "Xenova/opus-mt-en-it", rev: "075406e3c8c2c30634d4a1bd8f00c21d9e162011", start: 80034, first: "", encoder: (60597150, "b51c5110c7ba356ef01ee400d427afe162e657de1d7a2e9a40deedd811b49e6f"), decoder: (67599646, "d5c77fd7f60eebdf81d3f6f6fecd8e6804529cbcbecc2bb742fd60f225e2cf3e"), words: (7904597, "fb93411d5198eb85753bbd68e9ac24ccb42071003214851b2f37c81f2ea50416") },
    Pair { from: "it", to: "en", repo: "Xenova/opus-mt-it-en", rev: "fd0b89b9c052adc1f2f64152f555aa17353728be", start: 80378, first: "", encoder: (60773278, "a025d2d85c90da23880116b67175e43e71921d8d2bf446b9f1eacdc86015aa4c"), decoder: (67777150, "203bac7b98e438e65e1ddfcbec254ffb6811e6a8f4f71e93517ca9550323bf6e"), words: (7942314, "c19e1dac8287ec5c5d47a0d81be5e0fd11755666b996c764ef4d13bb8117e3a2") },
    Pair { from: "en", to: "pt", repo: "Xenova/opus-mt-en-ROMANCE", rev: "9d2ba69ac80c8e8453c3d9a1e2323a0e7b8ca3cd", start: 65000, first: ">>pt<<", encoder: (52899742, "b4ddfd9338ba3d7c6b9c2d1410ed94fb7e06741226918cef6148031101bbd019"), decoder: (59842102, "ec98bfea479f392987bc0eb5696dbf9b042556144c9da249688b54b462a068bc"), words: (6117691, "31cabbd7e3857f21bcde266b0e84585ef3282133acce42d3765e8f31cb5f4040") },
    Pair { from: "pt", to: "en", repo: "Xenova/opus-mt-ROMANCE-en", rev: "f60feaabe8bb435a5871e7702b25f53a01e770f8", start: 65000, first: "", encoder: (52899741, "13750ba31ee80c88f6bbb28aa03320674c50394efb95f791d5c4f5c8894232bf"), decoder: (59842101, "955cc7be5a942ddef39e9721b7abd888837f41ba65983a86eb428b1bbf23e05c"), words: (6120151, "34979cc78f4dfa92f7b39ad8f0d4068dc7d1be61940f09db5ac77818e013bd99") },
    Pair { from: "en", to: "ru", repo: "Xenova/opus-mt-en-ru", rev: "e050376e960175e8ddc5cff85025dc8436cddd68", start: 62517, first: "", encoder: (51628446, "97f28d8295d231b7da721ded06fa8c034787df2122cd8f85b904abdc4d15bd53"), decoder: (58560874, "7e4e602c31130176b086cd4bf31d6d08d44a6a367617e910870e0ea3e5408574"), words: (7205388, "981cd3d9fef6bb4dda8082afda716b65deb6717cb3ef35ac0b57002c09dec2bb") },
    Pair { from: "ru", to: "en", repo: "Xenova/opus-mt-ru-en", rev: "afe8c6c738ec81b6d033fd8f44f9678a639a7c67", start: 62517, first: "", encoder: (51628446, "c10df0466540534bb70c4402d539c349b8bfa9968184cad89f51408cf13e7eb7"), decoder: (58560874, "d880abf58612013815554ef55c98d0f28b68190b2cb6f65c39d6e834f51dda8c"), words: (7205388, "981cd3d9fef6bb4dda8082afda716b65deb6717cb3ef35ac0b57002c09dec2bb") },
    Pair { from: "en", to: "zh", repo: "Xenova/opus-mt-en-zh", rev: "046f55aec303cdee3e0318604406d4df20f1e8ea", start: 65000, first: ">>cmn_Hans<<", encoder: (52899742, "d3b7912bf6a9bd27e4c074c2df91d4ff3d5b4bc5f7f6c8d7cc9c805c98fbafee"), decoder: (59842102, "2c66a3981099b40edbb3a0d65e015d05964d42fecb9780f8422776eff5939112"), words: (6380952, "d0c7da27056e8f42adce9e76d8e792e5daa64e15f5acd2e7aabf0121877dd4c1") },
    Pair { from: "zh", to: "en", repo: "Xenova/opus-mt-zh-en", rev: "39d480d52a9ea3065a1f117adfe4dbc55de10e6f", start: 65000, first: "", encoder: (52899742, "84d5e171b626bc8b6b220d022ac58696e9528c25deeacca62b5cbf4364547a99"), decoder: (59842102, "debcc3054b9ff9aaed972bd6e251a459abe1e2f1402da1efa63163dc2f46ef73"), words: (6381339, "b306d0301cf280bfd647d7067b5ade2a97b987e6d678df110703c002433643ff") },
    Pair { from: "ja", to: "en", repo: "Xenova/opus-mt-ja-en", rev: "1a906cfaaf7c8f4193f67f5885c082aa6dbd9d16", start: 60715, first: "", encoder: (50705822, "345262b16bcdda1468b0f3380c112b7ce79f731176b4b1d21f6edd5b2ae0d25c"), decoder: (57631042, "ec639efdbb8dd9a5c458ab3aeeaee34402b21200eb9c24a95a32a16f0bb22d66"), words: (5991485, "770ff2855437cf44f1f110550c5a9dca773253a167aeac36076b2073d259aa3b") },
    Pair { from: "en", to: "ar", repo: "Xenova/opus-mt-en-ar", rev: "034a684356c19021a187cda4d7f823298b913921", start: 62801, first: "", encoder: (51773854, "53c354d87ced44b39085fe8a46a25f09ea4578d442dbce9663f3977228f8a04e"), decoder: (58707418, "94e6bdf90866151787d014b7b77be0adb0f036418ee04d235ec01238aa8426b9"), words: (6748848, "109bb62e1c598287f5960616c869e15be54785a3c2906903dafe044241d50b61") },
    Pair { from: "ar", to: "en", repo: "Xenova/opus-mt-ar-en", rev: "09c7556866400dcc53562ba8d7035119e7d9a2c1", start: 62833, first: "", encoder: (51790238, "d9b0d612acff86cf87634b49bda566d1ef39b312837de549786ea18fecefc708"), decoder: (58723930, "66f2be0af1ad3d875315f7e8ad2de4f8248fba75dc7173b1a93bf48023041e80"), words: (6734647, "86c78b55d2428e4479e21ce4c27266f7c5e1d52bcabcadff29bfda77f6ad3200") },
];

pub fn pair(from: &str, to: &str) -> Option<&'static Pair> {
    PAIRS.iter().find(|p| p.from == from && p.to == to)
}

/// One file: its name here, its place there, its size and its hash.
struct Need {
    name: String,
    place: String,
    size: u64,
    hash: &'static str,
}

/// `quick` and `better` hear speech, `de-en` translates.
fn needs(what: &str) -> Vec<Need> {
    let ear = |file: &str, size, hash| {
        vec![Need {
            name: format!("speech-{what}.bin"),
            place: format!("{WHISPER}/{file}"),
            size,
            hash,
        }]
    };
    match what {
        "quick" => ear(
            "ggml-base-q5_1.bin",
            59_707_625,
            "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
        ),
        "better" => ear(
            "ggml-small-q5_1.bin",
            190_085_487,
            "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
        ),
        _ => {
            let Some(p) = what.split_once('-').and_then(|(a, b)| pair(a, b)) else {
                return Vec::new();
            };
            let one = |part: &str, file: &str, (size, hash): (u64, &'static str)| Need {
                name: format!("{what}-{part}"),
                place: format!("{}/resolve/{}/{file}", p.repo, p.rev),
                size,
                hash,
            };
            vec![
                one(
                    "encoder.onnx",
                    "onnx/encoder_model_quantized.onnx",
                    p.encoder,
                ),
                one(
                    "decoder.onnx",
                    "onnx/decoder_model_quantized.onnx",
                    p.decoder,
                ),
                one("words.json", "tokenizer.json", p.words),
            ]
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub all: u64,
    pub here: u64,
}

#[derive(Clone)]
pub struct Models {
    pub dir: PathBuf,
    host: String,
}

fn failed(code: FailureCode, why: &str) -> AppFailure {
    AppFailure {
        message: why.to_owned(),
        ..AppFailure::of(code)
    }
}

fn disk(e: &std::io::Error) -> AppFailure {
    if e.kind() == std::io::ErrorKind::StorageFull {
        failed(FailureCode::Unknown, "The disk of the computer is full.")
    } else {
        log::warn!("speech: {e}");
        failed(FailureCode::Unknown, "The download could not be kept.")
    }
}

impl Models {
    pub fn new(dir: PathBuf) -> Self {
        Self::at(dir, HOST)
    }

    /// Another address in place of Hugging Face, for tests.
    pub fn at(dir: PathBuf, host: &str) -> Self {
        Self {
            dir,
            host: host.to_owned(),
        }
    }

    pub fn path(&self, file: &str) -> PathBuf {
        self.dir.join(file)
    }

    pub fn size(&self, what: &str) -> Size {
        let long = |n: &str| self.path(n).metadata().map_or(0, |m| m.len());
        let mut s = Size::default();
        for n in needs(what) {
            s.all += n.size;
            s.here += long(&n.name).max(long(&format!("{}.part", n.name)));
        }
        s
    }

    pub fn has(&self, what: &str) -> bool {
        let n = needs(what);
        !n.is_empty()
            && n.iter().all(|n| {
                self.path(&n.name)
                    .metadata()
                    .is_ok_and(|m| m.len() == n.size)
            })
    }

    pub fn remove(&self, what: &str) {
        for n in needs(what) {
            for f in [n.name.clone(), format!("{}.part", n.name)] {
                let _ = std::fs::remove_file(self.path(&f));
            }
        }
    }

    /// Downloads what is missing. It goes on where it stopped, and checks each file before it counts.
    pub fn get(&self, what: &str, stop: &AtomicBool) -> Result<(), AppFailure> {
        std::fs::create_dir_all(&self.dir).map_err(|e| disk(&e))?;
        for n in needs(what) {
            let to = self.path(&n.name);
            if to.metadata().is_ok_and(|m| m.len() == n.size) {
                continue;
            }
            self.fetch(&n, &to, stop)?;
        }
        Ok(())
    }

    fn fetch(&self, n: &Need, to: &Path, stop: &AtomicBool) -> Result<(), AppFailure> {
        let link = |e: &dyn std::fmt::Display| {
            log::warn!("speech: {e}");
            failed(
                FailureCode::LinkLost,
                "The download stopped. Is the computer online? It goes on where it was.",
            )
        };
        let part = self.path(&format!("{}.part", n.name));
        for _ in 0..2 {
            let mut have = part.metadata().map_or(0, |m| m.len());
            if have > n.size {
                std::fs::remove_file(&part).map_err(|e| disk(&e))?;
                have = 0;
            }
            if have < n.size {
                let url = format!("{}/{}", self.host, n.place);
                let mut got = agent()
                    .get(&url)
                    .header("range", format!("bytes={have}-"))
                    .call()
                    .map_err(|e| link(&e))?;
                let goes_on = got.status().as_u16() == 206;
                let mut f = std::fs::OpenOptions::new()
                    .create(true)
                    .append(goes_on)
                    .write(true)
                    .truncate(!goes_on)
                    .open(&part)
                    .map_err(|e| disk(&e))?;
                have = if goes_on { have } else { 0 };
                let mut from = got.body_mut().as_reader();
                let mut buf = vec![0; 256 * 1024];
                while have <= n.size {
                    if stop.load(Ordering::Relaxed) {
                        return Err(AppFailure::of(FailureCode::Refused));
                    }
                    match from.read(&mut buf).map_err(|e| link(&e))? {
                        0 => break,
                        k => {
                            f.write_all(&buf[..k]).map_err(|e| disk(&e))?;
                            have += k as u64;
                        }
                    }
                }
                f.sync_all().map_err(|e| disk(&e))?;
            }
            if have < n.size {
                return Err(link(&"cut off"));
            }
            if have == n.size && hash(&part).map_err(|e| disk(&e))? == n.hash {
                return std::fs::rename(&part, to).map_err(|e| disk(&e));
            }
            // Broken on the way: once more from the start.
            std::fs::remove_file(&part).map_err(|e| disk(&e))?;
        }
        Err(failed(
            FailureCode::Unknown,
            "The download arrived broken twice. Try again later.",
        ))
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .build()
        .into()
}

fn hash(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0; 1 << 20];
    loop {
        match f.read(&mut buf)? {
            0 => return Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect()),
            n => h.update(&buf[..n]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tv::tests::Web;

    #[test]
    fn every_file_has_a_size_and_a_hash() {
        for w in ["quick", "better", "de-en", "en-pt"] {
            let n = needs(w);
            assert!(!n.is_empty() && n.iter().all(|n| n.size > 1_000 && n.hash.len() == 64));
        }
        assert!(needs("en-ja").is_empty() && needs("x").is_empty());
    }

    #[test]
    fn a_download_that_is_wrong_never_counts() {
        let web = Web::start(|_, _| (200, "not a model".to_owned()));
        let dir = std::env::temp_dir().join(format!("yfph_models_{}", std::process::id()));
        let m = Models::at(dir.clone(), &format!("http://127.0.0.1:{}", web.port));
        let stop = AtomicBool::new(false);
        let e = m.get("quick", &stop).unwrap_err();
        assert!(e.message.contains("goes on where it was"), "{}", e.message);
        assert!(!m.has("quick"));
        assert_eq!(m.size("quick").here, 11);
        stop.store(true, Ordering::Relaxed);
        assert_eq!(
            m.get("quick", &stop).unwrap_err().code,
            FailureCode::Refused
        );
        m.remove("quick");
        assert_eq!(m.size("quick").here, 0);
        let _ = std::fs::remove_dir_all(dir);
    }
}
