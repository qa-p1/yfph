//! Avatars from files. The sample models are downloaded, so these tests are asked for by name:
//! `YFPH_VRM=<folder> cargo test --test avatar -- --ignored --nocapture`

use std::path::PathBuf;
use std::time::Instant;

use yfph_engine::avatar::math::{Quat, X, Y, Z};
use yfph_engine::avatar::rig::{Bone, Pose};
use yfph_engine::avatar::stage::Stage;
use yfph_engine::avatar::vrm;
use yfph_engine::vision::face::MOVES;

#[test]
#[ignore = "needs sample avatars"]
fn samples_are_drawn() {
    let dir = PathBuf::from(std::env::var("YFPH_VRM").expect("YFPH_VRM"));
    let mut seen = 0;
    for f in std::fs::read_dir(&dir).unwrap().flatten() {
        if f.path().extension().is_none_or(|e| e != "vrm") {
            continue;
        }
        let raw = std::fs::read(f.path()).unwrap();
        let t = Instant::now();
        let m = vrm::load(&raw).unwrap();
        println!("{:?} {} loaded in {:?}", f.file_name(), m.name, t.elapsed());
        println!("faces {:?}", m.faces.keys().collect::<Vec<_>>());
        let s = Stage::new(m);
        let mut p = Pose::default();
        p.set(Bone::Head, Quat::around(Y, 0.35) * Quat::around(Z, 0.12));
        p.set(Bone::LeftUpperArm, Quat::around(Z, 0.5));
        p.set(
            Bone::LeftLowerArm,
            Quat::around(Y, -1.4) * Quat::around(X, 0.3),
        );
        for (n, v) in [("jawOpen", 0.6), ("eyeBlinkLeft", 1.0)] {
            p.moves[MOVES.iter().position(|m| *m == n).unwrap()] = v;
        }
        for body in [false, true] {
            p.body = body;
            let t = Instant::now();
            let c = s.draw(&p, 1280, 720);
            println!("drawn in {:?}", t.elapsed());
            let covered = c.dots.iter().filter(|d| d[3] > 127).count() as f32 / c.dots.len() as f32;
            assert!((0.02..0.8).contains(&covered), "{covered}");
            let rgb: Vec<u8> = c
                .dots
                .iter()
                .flat_map(|d| (0..3).map(|k| d[k] + (255 - d[3]) / 3))
                .collect();
            let out = dir.join(format!("{}-{body}.png", f.file_name().to_string_lossy()));
            image::save_buffer(out, &rgb, 1280, 720, image::ColorType::Rgb8).unwrap();
        }
        seen += 1;
    }
    assert!(seen > 0);
}

/// `YFPH_VRM=<folder>` gets the pictures.
#[test]
#[ignore = "writes pictures to look at"]
fn our_own_are_drawn() {
    use yfph_engine::avatar::toon::{draw, stage, Toon};
    let dir = PathBuf::from(std::env::var("YFPH_VRM").expect("YFPH_VRM"));
    std::fs::write(dir.join("small"), small(serde_json::json!({}))).unwrap();
    // The pictures of the app, in `assets/avatars`.
    for (n, who) in [("fox", Toon::Fox), ("robot", Toon::Robot)] {
        let mut m = stage(700, 760, who == Toon::Robot).unwrap();
        draw(&mut m, who, &Pose::default());
        let rgb: Vec<u8> = m
            .data()
            .chunks_exact(4)
            .flat_map(|c| [c[0], c[1], c[2]])
            .collect();
        let out = dir.join(format!("app-{n}.png"));
        image::save_buffer(out, &rgb, 700, 760, image::ColorType::Rgb8).unwrap();
    }
    let mut poses = vec![Pose::default()];
    let mut p = Pose::default();
    p.set(Bone::Head, Quat::around(Y, 0.45) * Quat::around(Z, 0.15));
    p.set(Bone::LeftUpperArm, Quat::around(Z, -0.9));
    p.set(Bone::LeftLowerArm, Quat::around(Z, 2.4));
    let mv = |p: &mut Pose, n: &str, v: f32| {
        p.moves[MOVES.iter().position(|m| *m == n).unwrap()] = v;
    };
    mv(&mut p, "jawOpen", 0.5);
    mv(&mut p, "eyeBlinkLeft", 1.0);
    mv(&mut p, "browInnerUp", 0.8);
    poses.push(p.clone());
    p.set(Bone::Head, Quat::around(Y, -0.5) * Quat::around(X, 0.3));
    p.set(Bone::RightUpperArm, Quat::around(Z, 1.0));
    p.set(Bone::RightLowerArm, Quat::around(Z, -2.4));
    for b in [
        Bone::RightMiddle1,
        Bone::RightMiddle2,
        Bone::RightRing1,
        Bone::RightRing2,
    ] {
        p.set(b, Quat::around(Z, 1.4));
    }
    mv(&mut p, "jawOpen", 0.0);
    mv(&mut p, "eyeBlinkLeft", 0.0);
    mv(&mut p, "browInnerUp", 0.0);
    mv(&mut p, "browDownLeft", 0.8);
    mv(&mut p, "browDownRight", 0.8);
    mv(&mut p, "mouthSmileLeft", 0.8);
    mv(&mut p, "mouthSmileRight", 0.8);
    poses.push(p.clone());
    p.body = true;
    p.set(Bone::LeftUpperLeg, Quat::around(Z, 0.5));
    poses.push(p);
    for (n, who) in [("fox", Toon::Fox), ("robot", Toon::Robot)] {
        for (i, p) in poses.iter().enumerate() {
            let mut m = stage(1280, 720, who == Toon::Robot).unwrap();
            let t = Instant::now();
            draw(&mut m, who, p);
            println!("{n} {i} {:?}", t.elapsed());
            let out = dir.join(format!("own-{n}-{i}.png"));
            image::save_buffer(out, m.data(), 1280, 720, image::ColorType::Rgba8).unwrap();
        }
    }
}

fn picture(name: &str) -> yfph_engine::media::frame::Frame {
    let at = std::path::Path::new("tests/pictures").join(name);
    let (w, h) = image::image_dimensions(&at).expect("size");
    yfph_engine::media::fx::blend::load_background_i420(&at, w, h).expect("picture")
}

#[test]
#[ignore = "writes pictures to look at"]
fn people_become_avatars() {
    use yfph_engine::avatar::eyes::{Eyes, Parts};
    use yfph_engine::avatar::toon::{draw, stage, Toon};
    let dir = PathBuf::from(std::env::var("YFPH_VRM").expect("YFPH_VRM"));
    let file = dir.join("VRM1_Constraint_Twist_Sample.vrm");
    let vrm = Stage::new(vrm::load(&std::fs::read(file).unwrap()).unwrap());
    for name in ["portrait", "victory", "fist", "pose"] {
        for body in [false, true] {
            let f = picture(&format!("{name}.jpg"));
            let mut e = Eyes::new(PathBuf::from("../../assets/models"));
            let want = Parts {
                face: true,
                hands: true,
                body,
            };
            let _ = e.see(&f, want).unwrap();
            let t = Instant::now();
            let Some(p) = e.see(&f, want).unwrap() else {
                println!("{name}: nobody");
                continue;
            };
            println!(
                "{name} {body} seen in {:?} {:?} {:?}",
                t.elapsed(),
                p.hands,
                p.face
            );
            let mut m = stage(1280, 720, false).unwrap();
            draw(&mut m, Toon::Fox, &p);
            let out = dir.join(format!("seen-{name}-{body}-fox.png"));
            image::save_buffer(out, m.data(), 1280, 720, image::ColorType::Rgba8).unwrap();
            let c = vrm.draw(&p, 1280, 720);
            let rgb: Vec<u8> = c
                .dots
                .iter()
                .flat_map(|d| (0..3).map(|k| d[k] + (255 - d[3]) / 3))
                .collect();
            let out = dir.join(format!("seen-{name}-{body}-vrm.png"));
            image::save_buffer(out, &rgb, 1280, 720, image::ColorType::Rgb8).unwrap();
        }
    }
}

/// A small avatar, made here: a body of one triangle.
fn small(extra: serde_json::Value) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    for v in [[-0.2f32, 0.9, 0.0], [0.2, 0.9, 0.0], [0.0, 1.7, 0.0]] {
        bin.extend(v.iter().flat_map(|f| f.to_le_bytes()));
    }
    let bones: Vec<serde_json::Value> = ["hips", "head", "leftUpperArm", "rightUpperArm"]
        .iter()
        .enumerate()
        .map(|(i, b)| serde_json::json!({ "bone": b, "node": i }))
        .collect();
    let mut j = serde_json::json!({
        "extensions": { "VRM": { "meta": { "title": "Small" }, "humanoid": { "humanBones": bones } } },
        "nodes": [
            { "translation": [0, 1, 0], "children": [1, 2, 3] },
            { "translation": [0, 0.6, 0] }, { "translation": [0.2, 0.4, 0] },
            { "translation": [-0.2, 0.4, 0] }, { "mesh": 0 }
        ],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }],
        "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" }],
        "bufferViews": [{ "buffer": 0, "byteLength": 36 }],
        "buffers": [{ "byteLength": 36 }]
    });
    if let (Some(to), Some(more)) = (j.as_object_mut(), extra.as_object()) {
        to.extend(more.clone());
    }
    let mut text = j.to_string().into_bytes();
    while !text.len().is_multiple_of(4) {
        text.push(b' ');
    }
    let mut out = b"glTF".to_vec();
    out.extend(2u32.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    for (kind, part) in [(b"JSON", &text), (b"BIN\0", &bin)] {
        out.extend((part.len() as u32).to_le_bytes());
        out.extend(kind);
        out.extend(part);
    }
    out
}

#[test]
fn a_file_that_is_broken_says_so() {
    let good = small(serde_json::json!({}));
    assert_eq!(
        vrm::load(&good).map(|m| m.name).ok().as_deref(),
        Some("Small")
    );
    let why = |raw: &[u8]| vrm::load(raw).err().expect("no avatar");
    assert_eq!(
        why(b"corrupt"),
        "That file is no avatar. It has to be a VRM file."
    );
    // Every length of a file that was cut off, and odd numbers in it, give a sentence.
    for n in 0..good.len() {
        assert!(!why(&good[..n]).is_empty());
    }
    for odd in [
        serde_json::json!({ "nodes": [{ "children": [1] }, { "children": [0] }] }),
        serde_json::json!({ "nodes": [{ "children": [77] }] }),
        serde_json::json!({ "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 4_000_000_000u64, "type": "VEC3" }] }),
        serde_json::json!({ "accessors": [{ "bufferView": 9, "componentType": 1, "count": 3, "type": "VEC3" }] }),
        serde_json::json!({ "bufferViews": [{ "buffer": 0, "byteOffset": u64::MAX, "byteLength": 36 }] }),
        serde_json::json!({ "extensions": {} }),
        serde_json::json!({ "meshes": [] }),
    ] {
        assert!(!why(&small(odd)).is_empty());
    }
}

#[test]
fn a_small_avatar_is_drawn() {
    let m = vrm::load(&small(serde_json::json!({}))).unwrap();
    let c = Stage::new(m).draw(&Pose::default(), 320, 180);
    // White in the middle, nothing at the edge.
    assert!(c.dots[c.w * 120 + 160][3] > 200);
    assert_eq!(c.dots[c.w * 90 + 2], [0; 4]);
}
