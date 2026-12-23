//! Reads avatars in the VRM format, 0.x and 1.0. That is glTF in one file, with names for the bones
//! and the faces it can make.
//!
//! The file comes from anywhere, so every number in it is checked before it is used.

use std::collections::HashMap;

use serde_json::Value;

use super::math::{Place, Quat, V3};
use super::rig::Bone;

const TOO_OLD: &str = "That file is no avatar. It has to be a VRM file.";
const BROKEN: &str = "That avatar is damaged, or not all of it arrived.";
/// Larger pictures are made this small. More cannot be seen.
const PICTURE: u32 = 1_024;
const MOST_POINTS: usize = 1_500_000;

pub struct Node {
    pub parent: Option<usize>,
    pub at: V3,
    pub turn: Quat,
    pub size: V3,
}

/// Points that a face moves: which one, and how far.
pub type Morph = Vec<(u32, V3)>;

pub struct Part {
    pub node: usize,
    pub mesh: usize,
    pub skin: Option<usize>,
    pub at: Vec<V3>,
    pub normal: Vec<V3>,
    pub uv: Vec<[f32; 2]>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub index: Vec<u32>,
    pub morphs: Vec<Morph>,
    pub look: usize,
}

pub struct Skin {
    pub joints: Vec<usize>,
    pub back: Vec<Place>,
}

pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub dots: Vec<[u8; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Clear {
    /// Everything is there.
    Not,
    /// Below this it is not there at all.
    Cut(f32),
    Blend,
}

pub struct Look {
    pub color: [f32; 4],
    pub shade: [f32; 3],
    pub picture: Option<usize>,
    pub clear: Clear,
    pub both_sides: bool,
    /// Later ones are painted over earlier ones.
    pub order: i64,
}

/// One movement of a face: the mesh, the morph in it, and how much of it.
pub type Bind = (usize, usize, f32);

/// A node that follows another one: sleeves, twisted arms, things on the back.
pub struct Follow {
    pub node: usize,
    pub source: usize,
    pub how: How,
    pub weight: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum How {
    /// Turns the same way.
    Turn,
    /// Only the part of the turn around this axis.
    Roll(V3),
    /// This axis points at the source.
    Aim(V3),
}

pub struct Model {
    pub name: String,
    /// VRM 0.x, which looks the other way.
    pub old: bool,
    pub nodes: Vec<Node>,
    /// Parents before their children.
    pub order: Vec<usize>,
    pub bones: HashMap<Bone, usize>,
    pub skins: Vec<Skin>,
    pub parts: Vec<Part>,
    pub looks: Vec<Look>,
    pub pictures: Vec<Picture>,
    /// By name in small letters.
    pub faces: HashMap<String, Vec<Bind>>,
    pub follows: Vec<Follow>,
}

struct Doc<'a> {
    j: Value,
    bin: &'a [u8],
}

fn n(v: &Value) -> Option<usize> {
    v.as_u64().and_then(|n| usize::try_from(n).ok())
}

fn f(v: &Value, or: f32) -> f32 {
    v.as_f64()
        .map(|x| x as f32)
        .filter(|x| x.is_finite())
        .unwrap_or(or)
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn vec3(v: &Value, or: V3) -> V3 {
    match list(v) {
        [a, b, c] => V3(f(a, or.0), f(b, or.1), f(c, or.2)),
        _ => or,
    }
}

fn floats<const N: usize>(v: &Value, or: [f32; N]) -> [f32; N] {
    let l = list(v);
    std::array::from_fn(|i| l.get(i).map_or(or[i], |x| f(x, or[i])))
}

impl<'a> Doc<'a> {
    fn of(raw: &'a [u8]) -> Result<Self, String> {
        let word = |at: usize| {
            raw.get(at..at + 4)
                .and_then(|b| b.try_into().ok())
                .map(u32::from_le_bytes)
        };
        if raw.get(..4) != Some(b"glTF") || word(4) != Some(2) {
            return Err(TOO_OLD.to_owned());
        }
        let (mut at, mut j, mut bin) = (12usize, None, &raw[..0]);
        while let (Some(len), Some(kind)) = (word(at), word(at + 4)) {
            let end = at + 8 + len as usize;
            let part = raw.get(at + 8..end).ok_or(BROKEN)?;
            match &kind.to_le_bytes() {
                b"JSON" => j = Some(serde_json::from_slice(part).map_err(|_| BROKEN)?),
                b"BIN\0" => bin = part,
                _ => {}
            }
            at = end;
        }
        let j = j.ok_or(BROKEN)?;
        Ok(Self { j, bin })
    }

    /// The bytes of a view, and how far apart its entries are.
    fn view(&self, i: usize) -> Option<(&'a [u8], Option<usize>)> {
        let v = self.j["bufferViews"].get(i)?;
        if n(&v["buffer"])? != 0 {
            return None;
        }
        let from = n(&v["byteOffset"]).unwrap_or(0);
        let part = self
            .bin
            .get(from..from.checked_add(n(&v["byteLength"])?)?)?;
        Some((part, n(&v["byteStride"])))
    }

    fn raw(
        &self,
        view: usize,
        from: usize,
        kind: u64,
        wide: usize,
        count: usize,
        unit: bool,
    ) -> Option<Vec<f32>> {
        let (b, stride) = self.view(view)?;
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return None,
        };
        let step = stride.unwrap_or(size * wide).max(1);
        if count == 0 {
            return Some(Vec::new());
        }
        let last = from
            .checked_add(step.checked_mul(count - 1)?)?
            .checked_add(size * wide)?;
        if last > b.len() || count > MOST_POINTS * 6 {
            return None;
        }
        let mut out = Vec::with_capacity(count * wide);
        for i in 0..count {
            let e = &b[from + i * step..];
            for c in 0..wide {
                let p = &e[c * size..];
                let (v, full) = match kind {
                    5120 => (f32::from(p[0] as i8), 127.0),
                    5121 => (f32::from(p[0]), 255.0),
                    5122 => (f32::from(i16::from_le_bytes([p[0], p[1]])), 32_767.0),
                    5123 => (f32::from(u16::from_le_bytes([p[0], p[1]])), 65_535.0),
                    // Up to 16 million this is exact, and there are never as many points.
                    5125 => (u32::from_le_bytes([p[0], p[1], p[2], p[3]]) as f32, 1.0),
                    _ => (f32::from_le_bytes([p[0], p[1], p[2], p[3]]), 1.0),
                };
                let v = if unit { (v / full).max(-1.0) } else { v };
                out.push(if v.is_finite() { v } else { 0.0 });
            }
        }
        Some(out)
    }

    /// The numbers of an accessor, `wide` for each entry.
    fn numbers(&self, i: usize, wide: usize) -> Option<Vec<f32>> {
        let a = self.j["accessors"].get(i)?;
        let has = match a["type"].as_str()? {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT4" => 16,
            _ => return None,
        };
        if has != wide {
            return None;
        }
        let count = n(&a["count"])?;
        let kind = a["componentType"].as_u64()?;
        let unit = a["normalized"] == Value::Bool(true);
        let from = n(&a["byteOffset"]).unwrap_or(0);
        let mut out = match n(&a["bufferView"]) {
            Some(v) => self.raw(v, from, kind, wide, count, unit)?,
            None if count <= MOST_POINTS => vec![0.0; count * wide],
            None => return None,
        };
        // Only some of the entries are written down, which is usual for faces.
        let s = &a["sparse"];
        if let Some(few) = n(&s["count"]) {
            let (i, v) = (&s["indices"], &s["values"]);
            let start = |x: &Value| n(&x["byteOffset"]).unwrap_or(0);
            let which = self.raw(
                n(&i["bufferView"])?,
                start(i),
                i["componentType"].as_u64()?,
                1,
                few,
                false,
            )?;
            let what = self.raw(n(&v["bufferView"])?, start(v), kind, wide, few, unit)?;
            for (k, w) in which.iter().enumerate() {
                let to = *w as usize * wide;
                out.get_mut(to..to + wide)?
                    .copy_from_slice(&what[k * wide..(k + 1) * wide]);
            }
        }
        Some(out)
    }

    fn points(&self, v: &Value) -> Option<Vec<V3>> {
        let all = self.numbers(n(v)?, 3)?;
        Some(all.chunks_exact(3).map(|c| V3(c[0], c[1], c[2])).collect())
    }
}

/// The name that an avatar gives itself.
fn title(j: &Value) -> Option<(bool, String)> {
    let x = &j["extensions"];
    let (old, name) = if x["VRMC_vrm"].is_object() {
        (false, &x["VRMC_vrm"]["meta"]["name"])
    } else if x["VRM"].is_object() {
        (true, &x["VRM"]["meta"]["title"])
    } else {
        return None;
    };
    let name: String = name
        .as_str()
        .unwrap_or("")
        .trim()
        .chars()
        .take(40)
        .collect();
    Some((old, name))
}

/// Looks only at the name, which is quick. Fails for everything that is not a VRM file.
pub fn name_of(raw: &[u8]) -> Result<String, String> {
    let d = Doc::of(raw)?;
    title(&d.j).map(|t| t.1).ok_or_else(|| TOO_OLD.to_owned())
}

fn nodes(j: &Value) -> Result<(Vec<Node>, Vec<usize>), String> {
    let all = list(&j["nodes"]);
    if all.is_empty() || all.len() > 20_000 {
        return Err(BROKEN.to_owned());
    }
    let mut out: Vec<Node> = all
        .iter()
        .map(|v| {
            if v["matrix"].is_array() {
                let mut one = [0.0; 16];
                (one[0], one[5], one[10], one[15]) = (1.0, 1.0, 1.0, 1.0);
                let p = Place::columns(&floats(&v["matrix"], one));
                let long = |c: usize| V3(p.0[0][c], p.0[1][c], p.0[2][c]).len();
                return Node {
                    parent: None,
                    at: p.at(),
                    turn: p.rotation(),
                    size: V3(long(0), long(1), long(2)),
                };
            }
            let [x, y, z, w] = floats(&v["rotation"], [0.0, 0.0, 0.0, 1.0]);
            Node {
                parent: None,
                at: vec3(&v["translation"], V3::default()),
                turn: Quat(x, y, z, w).unit(),
                size: vec3(&v["scale"], V3(1.0, 1.0, 1.0)),
            }
        })
        .collect();
    for (i, v) in all.iter().enumerate() {
        for c in list(&v["children"]) {
            let c = n(c).filter(|c| *c < out.len() && *c != i).ok_or(BROKEN)?;
            out[c].parent = Some(i);
        }
    }
    // Parents first. Nodes in a circle would never come.
    let mut order = Vec::with_capacity(out.len());
    let mut done = vec![false; out.len()];
    let mut stack: Vec<usize> = (0..out.len())
        .filter(|i| out[*i].parent.is_none())
        .collect();
    while let Some(i) = stack.pop() {
        if std::mem::replace(&mut done[i], true) {
            continue;
        }
        order.push(i);
        stack.extend(list(&all[i]["children"]).iter().filter_map(n));
    }
    if order.len() != out.len() {
        return Err(BROKEN.to_owned());
    }
    Ok((out, order))
}

fn bones(j: &Value, old: bool, most: usize) -> HashMap<Bone, usize> {
    let mut out = HashMap::new();
    let x = &j["extensions"];
    let mut put = |name: &str, node: &Value| {
        let b = Bone::ALL.iter().find(|b| b.name() == name);
        if let (Some(b), Some(i)) = (b, n(node).filter(|i| *i < most)) {
            out.insert(*b, i);
        }
    };
    if old {
        for b in list(&x["VRM"]["humanoid"]["humanBones"]) {
            let name = b["bone"].as_str().unwrap_or("");
            // The parts of the thumb moved by one between the versions.
            let name = match name {
                "leftThumbProximal" => "leftThumbMetacarpal",
                "leftThumbIntermediate" => "leftThumbProximal",
                "rightThumbProximal" => "rightThumbMetacarpal",
                "rightThumbIntermediate" => "rightThumbProximal",
                o => o,
            };
            put(name, &b["node"]);
        }
    } else if let Some(m) = x["VRMC_vrm"]["humanoid"]["humanBones"].as_object() {
        for (name, b) in m {
            put(name, &b["node"]);
        }
    }
    out
}

fn follows(j: &Value, most: usize) -> Vec<Follow> {
    let axis = |s: &str| match s {
        "PositiveX" | "X" => V3(1.0, 0.0, 0.0),
        "NegativeX" => V3(-1.0, 0.0, 0.0),
        "PositiveY" | "Y" => V3(0.0, 1.0, 0.0),
        "NegativeY" => V3(0.0, -1.0, 0.0),
        "NegativeZ" => V3(0.0, 0.0, -1.0),
        _ => V3(0.0, 0.0, 1.0),
    };
    let one = |(node, v): (usize, &Value)| {
        let c = &v["extensions"]["VRMC_node_constraint"]["constraint"];
        let (k, how) = if c["roll"].is_object() {
            let a = c["roll"]["rollAxis"].as_str().unwrap_or("X");
            (&c["roll"], How::Roll(axis(a)))
        } else if c["aim"].is_object() {
            let a = c["aim"]["aimAxis"].as_str().unwrap_or("PositiveZ");
            (&c["aim"], How::Aim(axis(a)))
        } else {
            (&c["rotation"], How::Turn)
        };
        Some(Follow {
            node,
            source: n(&k["source"]).filter(|s| *s < most && *s != node)?,
            how,
            weight: f(&k["weight"], 1.0).clamp(0.0, 1.0),
        })
    };
    list(&j["nodes"])
        .iter()
        .enumerate()
        .filter_map(one)
        .collect()
}

fn faces(j: &Value, old: bool) -> HashMap<String, Vec<Bind>> {
    let mut out: HashMap<String, Vec<Bind>> = HashMap::new();
    let x = &j["extensions"];
    if old {
        for g in list(&x["VRM"]["blendShapeMaster"]["blendShapeGroups"]) {
            let binds: Vec<Bind> = list(&g["binds"])
                .iter()
                .filter_map(|b| {
                    Some((
                        n(&b["mesh"])?,
                        n(&b["index"])?,
                        f(&b["weight"], 0.0) / 100.0,
                    ))
                })
                .collect();
            for name in [&g["presetName"], &g["name"]] {
                if let Some(s) = name.as_str().filter(|s| !s.is_empty() && *s != "unknown") {
                    out.entry(s.to_lowercase()).or_insert_with(|| binds.clone());
                }
            }
        }
        return out;
    }
    for kind in ["preset", "custom"] {
        let Some(m) = x["VRMC_vrm"]["expressions"][kind].as_object() else {
            continue;
        };
        for (name, e) in m {
            let binds = list(&e["morphTargetBinds"])
                .iter()
                .filter_map(|b| {
                    let mesh = n(&j["nodes"].get(n(&b["node"])?)?["mesh"])?;
                    Some((mesh, n(&b["index"])?, f(&b["weight"], 0.0)))
                })
                .collect();
            out.insert(name.to_lowercase(), binds);
        }
    }
    out
}

fn gamma(v: f32) -> f32 {
    v.clamp(0.0, 1.0).powf(1.0 / 2.2)
}

fn looks(j: &Value, old: bool, pictures: usize) -> Vec<Look> {
    let all = list(&j["materials"]);
    let mut out: Vec<Look> = all
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let base = &m["pbrMetallicRoughness"];
            let c = floats(&base["baseColorFactor"], [1.0; 4]);
            let picture =
                |v: &Value| n(&j["textures"].get(n(v)?)?["source"]).filter(|p| *p < pictures);
            let mut clear = match m["alphaMode"].as_str() {
                Some("MASK") => Clear::Cut(f(&m["alphaCutoff"], 0.5)),
                Some("BLEND") => Clear::Blend,
                _ => Clear::Not,
            };
            let mut l = Look {
                color: [gamma(c[0]), gamma(c[1]), gamma(c[2]), c[3].clamp(0.0, 1.0)],
                shade: [0.82, 0.78, 0.84],
                picture: picture(&base["baseColorTexture"]["index"]),
                clear,
                both_sides: m["doubleSided"] == Value::Bool(true),
                order: i64::from(clear == Clear::Blend) * 1_000,
            };
            if old {
                let p = &j["extensions"]["VRM"]["materialProperties"][i];
                let (num, col) = (&p["floatProperties"], &p["vectorProperties"]);
                if col["_Color"].is_array() {
                    l.color = floats(&col["_Color"], l.color);
                }
                if p["shader"].as_str().is_some_and(|s| s.contains("MToon")) {
                    l.shade = floats(&col["_ShadeColor"], [0.85, 0.8, 0.85, 1.0])[..3]
                        .try_into()
                        .unwrap_or(l.shade);
                    clear = match f(&num["_BlendMode"], 0.0) as i32 {
                        1 => Clear::Cut(f(&num["_Cutoff"], 0.5)),
                        2 | 3 => Clear::Blend,
                        _ => Clear::Not,
                    };
                    l.clear = clear;
                    l.both_sides = f(&num["_CullMode"], 2.0) < 1.0;
                }
                l.order = p["renderQueue"].as_i64().unwrap_or(l.order);
            } else {
                let t = &m["extensions"]["VRMC_materials_mtoon"];
                if t.is_object() {
                    let s = floats(&t["shadeColorFactor"], [0.6; 3]);
                    l.shade = s.map(gamma);
                    l.order += t["renderQueueOffsetNumber"].as_i64().unwrap_or(0);
                    if t["transparentWithZWrite"] == Value::Bool(true) {
                        l.order -= 500;
                    }
                }
            }
            l
        })
        .collect();
    if out.is_empty() {
        out.push(Look {
            color: [1.0; 4],
            shade: [0.8; 3],
            picture: None,
            clear: Clear::Not,
            both_sides: true,
            order: 0,
        });
    }
    out
}

fn pictures(d: &Doc) -> Vec<Picture> {
    let none = || Picture {
        w: 1,
        h: 1,
        dots: vec![[255; 4]],
    };
    let one = |v: &Value| -> Option<Picture> {
        let (bytes, _) = d.view(n(&v["bufferView"])?)?;
        let mut r = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        let mut most = image::Limits::default();
        (most.max_image_width, most.max_image_height) = (Some(8_192), Some(8_192));
        r.limits(most);
        let mut i = r.decode().ok()?;
        if i.width().max(i.height()) > PICTURE {
            i = i.resize(PICTURE, PICTURE, image::imageops::FilterType::Triangle);
        }
        let i = i.into_rgba8();
        Some(Picture {
            w: i.width() as usize,
            h: i.height() as usize,
            dots: i.pixels().map(|p| p.0).collect(),
        })
    };
    let all = list(&d.j["images"]);
    let all = &all[..all.len().min(128)];
    // Large pictures take a moment, so all processors help.
    std::thread::scope(|s| {
        let jobs: Vec<_> = all.iter().map(|v| s.spawn(move || one(v))).collect();
        jobs.into_iter()
            .map(|j| j.join().ok().flatten().unwrap_or_else(none))
            .collect()
    })
}

fn part(
    d: &Doc,
    p: &Value,
    node: usize,
    mesh: usize,
    skin: Option<usize>,
    looks: usize,
) -> Option<Part> {
    if p["mode"].as_u64().unwrap_or(4) != 4 {
        return None;
    }
    let a = &p["attributes"];
    let at = d.points(&a["POSITION"])?;
    let count = at.len();
    let same = |v: Option<Vec<f32>>, wide: usize| v.filter(|v| v.len() == count * wide);
    let index: Vec<u32> = match n(&p["indices"]) {
        Some(i) => d.numbers(i, 1)?.into_iter().map(|v| v as u32).collect(),
        None => (0..count as u32).collect(),
    };
    if index.iter().any(|i| *i as usize >= count) {
        return None;
    }
    let normal = d
        .points(&a["NORMAL"])
        .filter(|v| v.len() == count)
        .unwrap_or_else(|| vec![V3(0.0, 0.0, 1.0); count]);
    let uv = same(n(&a["TEXCOORD_0"]).and_then(|i| d.numbers(i, 2)), 2).map_or_else(
        || vec![[0.0; 2]; count],
        |v| v.chunks_exact(2).map(|c| [c[0], c[1]]).collect(),
    );
    let four = |k: &str| same(n(&a[k]).and_then(|i| d.numbers(i, 4)), 4);
    let (joints, weights) = match (four("JOINTS_0"), four("WEIGHTS_0")) {
        (Some(j), Some(w)) => (
            j.chunks_exact(4)
                .map(|c| std::array::from_fn(|i| c[i] as u16))
                .collect(),
            w.chunks_exact(4)
                .map(|c| {
                    let sum: f32 = c.iter().map(|v| v.max(0.0)).sum();
                    let sum = if sum > 1e-6 { sum } else { 1.0 };
                    std::array::from_fn(|i| c[i].max(0.0) / sum)
                })
                .collect(),
        ),
        _ => (Vec::new(), Vec::new()),
    };
    let morphs = list(&p["targets"])
        .iter()
        .take(512)
        .map(|t| {
            let all = d.points(&t["POSITION"]).filter(|v| v.len() == count);
            let moved = all.unwrap_or_default().into_iter().enumerate();
            moved
                .filter(|(_, v)| v.len() > 1e-6)
                .map(|(i, v)| (i as u32, v))
                .collect()
        })
        .collect();
    Some(Part {
        node,
        mesh,
        skin: skin.filter(|_| !joints.is_empty()),
        at,
        normal,
        uv,
        joints,
        weights,
        index,
        morphs,
        look: n(&p["material"]).filter(|m| *m < looks).unwrap_or(0),
    })
}

/// Reads a whole avatar. The message of an error is for the person.
pub fn load(raw: &[u8]) -> Result<Model, String> {
    let d = Doc::of(raw)?;
    let j = &d.j;
    let (old, name) = title(j).ok_or(TOO_OLD)?;
    let (nodes, order) = nodes(j)?;
    let bones = bones(j, old, nodes.len());
    for needed in [
        Bone::Hips,
        Bone::Head,
        Bone::LeftUpperArm,
        Bone::RightUpperArm,
    ] {
        if !bones.contains_key(&needed) {
            return Err("That avatar has no bones that yfph can move.".to_owned());
        }
    }
    let pictures = pictures(&d);
    let looks = looks(j, old, pictures.len());
    let skins: Vec<Skin> = list(&j["skins"])
        .iter()
        .map(|s| {
            let joints: Vec<usize> = list(&s["joints"])
                .iter()
                .map(|v| n(v).filter(|i| *i < nodes.len()).unwrap_or(0))
                .collect();
            let back = n(&s["inverseBindMatrices"])
                .and_then(|i| d.numbers(i, 16))
                .unwrap_or_default();
            let mut back: Vec<Place> = back
                .chunks_exact(16)
                .filter_map(|c| c.try_into().ok().map(Place::columns))
                .collect();
            back.resize(joints.len(), Place::default());
            Skin { joints, back }
        })
        .collect();
    let mut parts = Vec::new();
    let mut points = 0;
    for (i, node) in list(&j["nodes"]).iter().enumerate() {
        let Some(m) = n(&node["mesh"]) else { continue };
        let skin = n(&node["skin"]).filter(|s| *s < skins.len());
        for p in list(&j["meshes"][m]["primitives"]) {
            if let Some(p) = part(&d, p, i, m, skin, looks.len()) {
                points += p.at.len();
                parts.push(p);
            }
            if points > MOST_POINTS {
                return Err("That avatar is too detailed for a live picture.".to_owned());
            }
        }
    }
    if parts.is_empty() {
        return Err(BROKEN.to_owned());
    }
    // Points may ask for a bone that the skin does not have.
    for p in &mut parts {
        let most = p.skin.map_or(0, |s| skins[s].joints.len());
        for j in &mut p.joints {
            for k in j {
                if usize::from(*k) >= most {
                    *k = 0;
                }
            }
        }
        if most == 0 {
            p.skin = None;
        }
    }
    Ok(Model {
        follows: follows(j, nodes.len()),
        name,
        old,
        nodes,
        order,
        bones,
        skins,
        parts,
        looks,
        pictures,
        faces: faces(j, old),
    })
}
