//! The models that come with the app really see what is in a picture.
//! The pictures are MediaPipe's own test pictures (Apache 2.0).

use std::path::Path;
use std::time::Instant;

use yfph_engine::media::frame::Frame;
use yfph_engine::media::fx::blend::load_background_i420;
use yfph_engine::media::fx::{CameraLook, Fx};
use yfph_engine::vision::{body, face, gesture, hand, person};

const MODELS: &str = "../../assets/models";

fn picture(name: &str) -> Frame {
    let at = Path::new("tests/pictures").join(name);
    let (w, h) = image::image_dimensions(&at).expect("size");
    load_background_i420(&at, w, h).expect("picture")
}

#[test]
fn a_person_is_cut_out_of_the_room() {
    let f = picture("portrait.jpg");
    let p = person::People::open(Path::new(MODELS), false).expect("model");
    let (w, h) = p.size();
    let t = Instant::now();
    let m = p.find(&f).expect("answer");
    println!("person {:?}", t.elapsed());
    let at = |x: f32, y: f32| m[(y * h as f32) as usize * w + (x * w as f32) as usize];
    assert!(at(0.5, 0.35) > 0.9, "the face is the person");
    assert!(
        at(0.03, 0.05) < 0.1 && at(0.97, 0.05) < 0.1,
        "the corners are the room"
    );
}

#[test]
fn a_face_with_its_points_and_moves() {
    let f = picture("portrait.jpg");
    let mut r = face::Reader::open(Path::new(MODELS)).expect("models");
    let a = r.read(&f).expect("a face");
    let t = Instant::now();
    let b = r.read(&f).expect("still there");
    println!("face {:?} turn {:?}", t.elapsed(), b.turn());
    assert_eq!(b.points.len(), 478);
    let far = |i: usize| (a.points[i][0] - b.points[i][0]).hypot(a.points[i][1] - b.points[i][1]);
    assert!(far(1) < 12.0 && far(152) < 12.0, "it stays on the face");
    let turn = b.turn();
    assert!(turn.yaw.abs() < 25.0 && turn.pitch.abs() < 30.0 && turn.roll.abs() < 15.0);
    let m = r.moves(&b).expect("moves");
    let of = |n: &str| m[face::MOVES.iter().position(|x| *x == n).expect("name")];
    println!(
        "smile {} blink {} jaw {}",
        of("mouthSmileLeft"),
        of("eyeBlinkLeft"),
        of("jawOpen")
    );
    assert!(
        of("mouthSmileLeft") > 0.4 && of("mouthSmileRight") > 0.4,
        "a smile"
    );
    assert!(of("eyeBlinkLeft") < 0.4, "open eyes");
    let empty = Frame::new_blank(640, 480, 0);
    assert!(face::Reader::open(Path::new(MODELS))
        .expect("models")
        .read(&empty)
        .is_none());
}

#[test]
fn two_fingers_and_a_fist() {
    let mut h = hand::Hands::open(Path::new(MODELS)).expect("models");
    for (name, want) in [
        ("victory.jpg", gesture::Gesture::Two),
        ("fist.jpg", gesture::Gesture::Fist),
    ] {
        let f = picture(name);
        let t = Instant::now();
        let got = h.read(&f, 2);
        println!("{name} {:?} {}", t.elapsed(), got.len());
        assert_eq!(got.len(), 1, "{name}");
        assert_eq!(gesture::shown(&got[0]), Some(want), "{name}");
        assert_eq!(
            gesture::shown(&h.read(&f, 2)[0]),
            Some(want),
            "{name} again"
        );
        assert!(h.read(&Frame::new_blank(320, 240, 0), 2).is_empty());
    }
}

#[test]
fn a_whole_body() {
    let f = picture("pose.jpg");
    let mut b = body::Bodies::open(Path::new(MODELS)).expect("model");
    let first = b.read(&f).expect("a body");
    let t = Instant::now();
    let got = b.read(&f).expect("still there");
    println!(
        "body {:?} {:?} {:?}",
        t.elapsed(),
        first.points[0],
        got.points
    );
    let y = |i: usize| got.points[i].0[1];
    assert!(
        y(0) < y(11) && y(11) < y(23) && y(23) < y(25),
        "nose, shoulder, hip, knee"
    );
}

/// A look on a real portrait, a few pictures long so that everything has settled.
fn dressed(name: &str, look: CameraLook, times: u32) -> (Frame, Frame) {
    let before = picture(name);
    let mut fx = Fx::new(Path::new(MODELS), &["../../assets/backgrounds".into()]).expect("fx");
    let mut f = before.clone();
    let mut last = Instant::now();
    for _ in 0..times {
        f = before.clone();
        last = Instant::now();
        fx.apply(&mut f, &look);
    }
    println!("{look:?} {:?}", last.elapsed());
    if let Some(dir) = std::env::var_os("YFPH_SHOTS") {
        let p = yfph_engine::media::preview::i420_to_preview_rgba(&"x".into(), &f);
        let img = image::RgbaImage::from_raw(p.width.into(), p.height.into(), p.rgba).expect("img");
        let id = format!(
            "{}-{}-{}{}{}.png",
            name, look.background, look.filter, look.follow, look.eye_contact
        );
        img.save(Path::new(&dir).join(id)).expect("save");
    }
    (before, f)
}

fn change(a: &Frame, b: &Frame, (x, y): (f32, f32), r: usize) -> f32 {
    let w = a.width as usize;
    let (cx, cy) = (
        (x * a.width as f32) as usize,
        (y * a.height as f32) as usize,
    );
    let mut sum = 0.0;
    for y in cy - r..cy + r {
        for x in cx - r..cx + r {
            sum += (f32::from(a.y[y * w + x]) - f32::from(b.y[y * w + x])).abs();
        }
    }
    sum / (4 * r * r) as f32
}

#[test]
fn nothing_on_leaves_every_byte() {
    let (a, b) = dressed("portrait.jpg", CameraLook::default(), 1);
    assert_eq!((a.y, a.u, a.v), (b.y, b.u, b.v));
}

#[test]
fn backgrounds_change_the_room_and_not_the_person() {
    for bg in ["blur", "studio_warm", "green", "a-photo-that-is-gone"] {
        let look = CameraLook {
            background: bg.to_owned(),
            blur: 0.8,
            ..CameraLook::default()
        };
        let (a, b) = dressed("portrait.jpg", look, 2);
        assert!(
            change(&a, &b, (0.5, 0.35), 40) < 1.0,
            "{bg}: the face stays"
        );
        if bg != "blur" {
            assert!(
                change(&a, &b, (0.05, 0.05), 20) > 8.0,
                "{bg}: the room is gone"
            );
        }
    }
}

#[test]
fn light_and_smooth_skin_stay_on_the_face() {
    let look = CameraLook {
        face_light: 1.0,
        skin_smooth: 1.0,
        ..CameraLook::default()
    };
    let (a, b) = dressed("portrait.jpg", look, 2);
    assert!(change(&a, &b, (0.5, 0.35), 40) > 5.0);
    assert!(change(&a, &b, (0.05, 0.9), 20) < 0.01);
}

#[test]
fn following_the_eyes_and_two_fingers() {
    let follow = CameraLook {
        follow: true,
        ..CameraLook::default()
    };
    let (a, b) = dressed("pose.jpg", follow, 60);
    assert!(change(&a, &b, (0.5, 0.5), 60) > 5.0, "it came closer");
    let eyes = CameraLook {
        eye_contact: true,
        ..CameraLook::default()
    };
    let (a, b) = dressed("portrait.jpg", eyes, 8);
    assert!(change(&a, &b, (0.05, 0.9), 20) < 0.01, "only the eyes move");
    let zoom = CameraLook {
        gesture_zoom: true,
        ..CameraLook::default()
    };
    let (a, b) = dressed("victory.jpg", zoom, 40);
    assert!(change(&a, &b, (0.5, 0.5), 80) > 5.0, "two fingers zoom in");
}
