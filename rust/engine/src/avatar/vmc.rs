//! Sends the pose to VTuber apps like VSeeFace, Warudo and VNyan: the VMC protocol, small OSC
//! messages to a port of this computer.

use std::net::{SocketAddr, UdpSocket};
use std::time::Instant;

use super::math::{Quat, V3};
use super::rig::{Bone, Pose};
use crate::vision::face::MOVES;

/// Where VMC apps listen when nobody changed it.
pub const PORT: u16 = 39_539;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Arg<'a> {
    Text(&'a str),
    Float(f32),
    Int(i32),
}

fn pad(out: &mut Vec<u8>, s: &[u8]) {
    out.extend(s);
    out.push(0);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

/// One OSC message.
pub fn message(address: &str, args: &[Arg]) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    pad(&mut out, address.as_bytes());
    let mut kinds = vec![b','];
    kinds.extend(args.iter().map(|a| match a {
        Arg::Text(_) => b's',
        Arg::Float(_) => b'f',
        Arg::Int(_) => b'i',
    }));
    pad(&mut out, &kinds);
    for a in args {
        match a {
            Arg::Text(s) => pad(&mut out, s.as_bytes()),
            Arg::Float(f) => out.extend(f.to_be_bytes()),
            Arg::Int(i) => out.extend(i.to_be_bytes()),
        }
    }
    out
}

/// Several messages that belong to one moment.
fn bundle(all: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"#bundle\0".to_vec();
    out.extend(1u64.to_be_bytes());
    for m in all {
        out.extend((m.len() as u32).to_be_bytes());
        out.extend(m);
    }
    out
}

/// Unity's name of a bone: `leftUpperArm` is `LeftUpperArm`, and thumbs have other names there.
fn unity(b: Bone) -> String {
    let n = b.name();
    let n = n
        .replace("ThumbProximal", "ThumbIntermediate")
        .replace("ThumbMetacarpal", "ThumbProximal");
    let mut c = n.chars();
    c.next()
        .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// Unity's space is a mirrored one: x goes the other way.
fn mirrored(q: Quat) -> [f32; 4] {
    [q.0, -q.1, -q.2, q.3]
}

/// The movements under the names that avatars know: the simple ones of VRM, and the 52 of "perfect
/// sync".
pub(super) fn faces(p: &Pose) -> Vec<(String, f32)> {
    let m = |n: &str| p.move_of(n);
    let wide = (m("mouthStretchLeft") + m("mouthStretchRight")) / 2.0;
    let smile = (m("mouthSmileLeft") + m("mouthSmileRight")) / 2.0;
    let round = m("mouthFunnel").max(m("mouthPucker"));
    let open = m("jawOpen");
    let mut all: Vec<(String, f32)> = [
        ("Blink_L", m("eyeBlinkLeft")),
        ("Blink_R", m("eyeBlinkRight")),
        ("A", open * (1.0 - round)),
        ("I", wide * (1.0 - open)),
        ("U", m("mouthPucker") * (1.0 - open)),
        ("E", smile * open),
        ("O", round * open),
        // Most avatars close their eyes for it, so only a part.
        ("Joy", (smile - 0.4).max(0.0) * 0.5),
    ]
    .into_iter()
    .map(|(n, v)| (n.to_owned(), v.clamp(0.0, 1.0)))
    .collect();
    for (n, v) in MOVES.iter().zip(p.moves).skip(1) {
        let mut c = n.chars();
        let name: String = c
            .next()
            .map_or(String::new(), |f| f.to_uppercase().chain(c).collect());
        all.push((name, v));
    }
    all
}

/// Everything about one moment, in packets that fit into a network.
pub fn packets(p: &Pose, secs: f32) -> Vec<Vec<u8>> {
    use Arg::{Float, Int, Text};
    let mut all = vec![message("/VMC/Ext/OK", &[Int(1)])];
    let put = |address: &str, name: &str, at: [f32; 3], q: [f32; 4]| {
        let mut a = vec![Text(name)];
        a.extend(at.into_iter().chain(q).map(Float));
        message(address, &a)
    };
    let none = mirrored(Quat::NONE);
    all.push(put("/VMC/Ext/Root/Pos", "root", [0.0; 3], none));
    for b in Bone::ALL {
        let q = mirrored(p.turn(*b));
        let V3(x, y, z) = b.offset();
        let at = [-x, y, z];
        all.push(put("/VMC/Ext/Bone/Pos", &unity(*b), at, q));
    }
    for (n, v) in faces(p) {
        all.push(message("/VMC/Ext/Blend/Val", &[Text(&n), Float(v)]));
    }
    all.push(message("/VMC/Ext/Blend/Apply", &[]));
    all.push(message("/VMC/Ext/T", &[Float(secs)]));
    all.chunks(14).map(bundle).collect()
}

pub struct Sender {
    to: SocketAddr,
    socket: UdpSocket,
    since: Instant,
}

impl Sender {
    pub fn new(port: u16) -> std::io::Result<Self> {
        Ok(Self {
            to: SocketAddr::from(([127, 0, 0, 1], port)),
            socket: UdpSocket::bind(("127.0.0.1", 0))?,
            since: Instant::now(),
        })
    }

    pub fn send(&self, p: &Pose) {
        for b in packets(p, self.since.elapsed().as_secs_f32()) {
            // Nobody listens: that is fine.
            let _ = self.socket.send_to(&b, self.to);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::math::Y;
    use super::*;

    #[test]
    fn a_message_looks_like_the_protocols_own_example() {
        // From the OSC 1.0 specification.
        let m = message(
            "/foo",
            &[
                Arg::Int(1000),
                Arg::Int(-1),
                Arg::Text("hello"),
                Arg::Float(1.234),
                Arg::Float(5.678),
            ],
        );
        let mut want = b"/foo\0\0\0\0,iisff\0\0".to_vec();
        want.extend([0, 0, 3, 0xE8, 0xFF, 0xFF, 0xFF, 0xFF]);
        want.extend(b"hello\0\0\0");
        want.extend([0x3F, 0x9D, 0xF3, 0xB6, 0x40, 0xB5, 0xB2, 0x2D]);
        assert_eq!(m, want);
    }

    #[test]
    fn a_pose_arrives_in_unitys_space() {
        let mut p = Pose::default();
        p.set(Bone::Head, Quat::around(Y, 1.0));
        p.moves[MOVES.iter().position(|m| *m == "jawOpen").unwrap()] = 0.5;
        let ear = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
        let s = Sender::new(ear.local_addr().unwrap().port()).unwrap();
        s.send(&p);
        let n = packets(&p, 0.0).len();
        let mut all = Vec::new();
        let mut b = [0u8; 4096];
        for _ in 0..n {
            let len = ear.recv(&mut b).unwrap();
            assert!(len < 1_400, "{len} fits into one packet");
            assert_eq!(&b[..8], b"#bundle\0");
            all.extend_from_slice(&b[..len]);
        }
        let find = |what: &[u8]| all.windows(what.len()).position(|w| w == what);
        let head = find(b",sfffffff\0\0\0Head\0\0\0\0").expect("the head") + 20;
        let f =
            |i: usize| f32::from_be_bytes(all[head + i * 4..head + i * 4 + 4].try_into().unwrap());
        // Turned to its left, which is the other way around in Unity.
        assert!((f(4) + 0.5f32.sin()).abs() < 1e-4 && (f(6) - 0.5f32.cos()).abs() < 1e-4);
        for name in [
            "LeftThumbProximal",
            "LeftThumbIntermediate",
            "LeftThumbDistal",
            "JawOpen",
            "Blink_L",
        ] {
            assert!(find(name.as_bytes()).is_some(), "{name}");
        }
        let jaw = find(b"JawOpen\0").unwrap() + 8;
        assert_eq!(
            f32::from_be_bytes(all[jaw..jaw + 4].try_into().unwrap()),
            0.5
        );
    }
}
