//! VMC OSC protocol sender (`127.0.0.1:39539`), built-in Fox/Robot avatars, and VRM/GLB validation (V4).

use std::net::{SocketAddr, UdpSocket};
use std::path::Path;

use crate::track::{Pose, BLENDSHAPE_NAMES};

pub const DEFAULT_VMC_ADDR: &str = "127.0.0.1:39539";

/// Encodes one OSC 1.0 message (`address` + `,typetags` + big-endian arguments, 4-byte padded).
pub fn encode_osc_message(address: &str, args: &[OscArg<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    push_osc_string(&mut out, address);

    let mut tags = String::with_capacity(args.len() + 1);
    tags.push(',');
    for a in args {
        tags.push(match a {
            OscArg::Str(_) => 's',
            OscArg::Float(_) => 'f',
            OscArg::Int(_) => 'i',
        });
    }
    push_osc_string(&mut out, &tags);

    for a in args {
        match a {
            OscArg::Str(s) => push_osc_string(&mut out, s),
            OscArg::Float(f) => out.extend_from_slice(&f.to_be_bytes()),
            OscArg::Int(i) => out.extend_from_slice(&i.to_be_bytes()),
        }
    }
    out
}

fn push_osc_string(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(s.as_bytes());
    out.push(0);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

#[derive(Debug, Clone, Copy)]
pub enum OscArg<'a> {
    Str(&'a str),
    Float(f32),
    Int(i32),
}

/// Builds official VMC protocol OSC packets for head bone pose and facial blendshapes:
/// - `/VMC/Ext/Bone/Pos` (`sfffffff`: bone, px, py, pz, qx, qy, qz, qw)
/// - `/VMC/Ext/Blend/Val` (`sf`: name, value)
/// - `/VMC/Ext/Blend/Apply` (no args)
pub fn build_vmc_packets(pose: &Pose) -> Vec<Vec<u8>> {
    let mut pkts = Vec::new();
    let (qx, qy, qz, qw) = euler_to_quat(pose.head.pitch, pose.head.yaw, pose.head.roll);
    pkts.push(encode_osc_message(
        "/VMC/Ext/Bone/Pos",
        &[
            OscArg::Str("Head"),
            OscArg::Float(pose.head.x),
            OscArg::Float(pose.head.y),
            OscArg::Float(pose.head.z),
            OscArg::Float(qx),
            OscArg::Float(qy),
            OscArg::Float(qz),
            OscArg::Float(qw),
        ],
    ));

    if let Some(face) = &pose.face {
        for (idx, &val) in face.iter().enumerate() {
            if val > 0.005 {
                pkts.push(encode_osc_message(
                    "/VMC/Ext/Blend/Val",
                    &[OscArg::Str(BLENDSHAPE_NAMES[idx]), OscArg::Float(val)],
                ));
            }
        }
        pkts.push(encode_osc_message("/VMC/Ext/Blend/Apply", &[]));
    }
    pkts
}

fn euler_to_quat(pitch: f32, yaw: f32, roll: f32) -> (f32, f32, f32, f32) {
    let (sp, cp) = (pitch * 0.5).sin_cos();
    let (sy, cy) = (yaw * 0.5).sin_cos();
    let (sr, cr) = (roll * 0.5).sin_cos();
    (
        sr * cp * cy - cr * sp * sy,
        cr * sp * cy + sr * cp * sy,
        cr * cp * sy - sr * sp * cy,
        cr * cp * cy + sr * sp * sy,
    )
}

/// Sends VMC OSC tracking packets over UDP (defaults to `127.0.0.1:39539`).
pub struct VmcSender {
    sock: UdpSocket,
    dest: SocketAddr,
}

impl VmcSender {
    pub fn bind(dest: SocketAddr) -> Result<Self, String> {
        let sock = UdpSocket::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        Ok(Self { sock, dest })
    }

    pub fn send_pose(&self, pose: &Pose) -> Result<usize, String> {
        let pkts = build_vmc_packets(pose);
        for p in &pkts {
            self.sock.send_to(p, self.dest).map_err(|e| e.to_string())?;
        }
        Ok(pkts.len())
    }
}

/// Validated metadata for an imported `.vrm` (glTF 2.0 binary) avatar file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VrmAvatarInfo {
    pub name: String,
    pub vrm_version: String,
    pub bytes: usize,
}

/// Validates a VRM file (`.vrm` / glTF 2.0 GLB binary header + JSON chunk with VRM metadata).
/// Returns a clear plain-language error on broken or non-VRM files.
pub fn validate_vrm_bytes(raw: &[u8]) -> Result<VrmAvatarInfo, String> {
    if raw.len() < 20 || &raw[0..4] != b"glTF" {
        return Err("That file is not a valid VRM avatar.".to_owned());
    }
    let version = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
    if version != 2 {
        return Err("Only glTF 2.0 VRM avatars are supported.".to_owned());
    }
    let json_len = u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]) as usize;
    let chunk_type = &raw[16..20];
    if chunk_type != b"JSON" || raw.len() < 20 + json_len {
        return Err("That VRM file is damaged or incomplete.".to_owned());
    }
    let json_val: serde_json::Value = serde_json::from_slice(&raw[20..20 + json_len])
        .map_err(|_| "That VRM file has unreadable metadata.".to_owned())?;

    let exts = json_val.get("extensions");
    let (vrm_version, name) = if let Some(v1) = exts.and_then(|e| e.get("VRMC_vrm")) {
        let title = v1
            .get("meta")
            .and_then(|m| m.get("name"))
            .and_then(|s| s.as_str())
            .unwrap_or("Imported avatar");
        ("1.0".to_owned(), title.to_owned())
    } else if let Some(v0) = exts.and_then(|e| e.get("VRM")) {
        let title = v0
            .get("meta")
            .and_then(|m| m.get("title"))
            .and_then(|s| s.as_str())
            .unwrap_or("Imported avatar");
        ("0.x".to_owned(), title.to_owned())
    } else {
        return Err("That file is a glTF model, not a VRM avatar.".to_owned());
    };

    Ok(VrmAvatarInfo {
        name,
        vrm_version,
        bytes: raw.len(),
    })
}

pub fn load_vrm_file(path: &Path) -> Result<VrmAvatarInfo, String> {
    let raw = std::fs::read(path).map_err(|_| "Could not open that VRM file.".to_owned())?;
    validate_vrm_bytes(&raw)
}
