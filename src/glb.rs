//! `cargo run --release -- --import house.glb name` turns a building from
//! Blender into two small models for the painter:
//!
//! - `content/models/name.bin`: all of it, furniture too, to be cut open;
//! - `content/models/name-outside.bin`: what shows from outside.
//!
//! The parts of the file are named `what_material`, as Studio K'ak' does.
//! Materials become paints. Bars with fine bevels become plain boxes, which
//! takes most of the triangles away and changes nothing at this size.

use crate::{
    Res,
    model::{Mesh, P3, Paint},
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Not worth their size at this scale, even with the roof off.
const SKIPPED: [&str; 10] = ["rafter_wood", "furn_book2", "furn_book3", "furn_cord", "furn_throw", "furn_iron", "light_bronze", "light_shade", "light_wood", "hearth_ember"];
/// Only seen from inside.
const INSIDE: [&str; 7] = ["furn", "fix", "ceiling", "lining", "floor", "stair", "rail"];

fn paint(material: &str) -> Paint {
    match material {
        "tile" => Paint::Tile,
        "brick" => Paint::Blush,
        "wood" | "fascia" | "boards" | "bronze" | "iron" | "copper" => Paint::Wood,
        "stucco" | "ceramic" | "linen" => Paint::White,
        "glass" => Paint::Glass,
        "water" | "ceramicg" | "sofa2" | "rubber" => Paint::Water,
        "panel" => Paint::Ink,
        "deck" | "timberfloor" | "claytile" => Paint::Floor,
        "sofa" | "rug" | "rug2" => Paint::Wall,
        "book" | "clay" => Paint::Red,
        _ => Paint::Deck,
    }
}

struct Glb {
    json: Value,
    data: Vec<u8>,
}

fn u32_at(b: &[u8], i: usize) -> Res<usize> {
    Ok(u32::from_le_bytes(b.get(i..i + 4).ok_or("the file ends too soon")?.try_into()?) as usize)
}

impl Glb {
    fn read(bytes: &[u8]) -> Res<Self> {
        if bytes.get(..4) != Some(b"glTF") {
            return Err("not a GLB file".into());
        }
        let end = 20 + u32_at(bytes, 12)?;
        let json = serde_json::from_slice(bytes.get(20..end).ok_or("the file ends too soon")?)?;
        Ok(Glb { json, data: bytes.get(end + 8..).ok_or("the file has no data")?.to_vec() })
    }

    /// The numbers of an accessor, `n` to an item. No interleaving, as Blender writes it.
    fn numbers(&self, accessor: &Value, n: usize) -> Res<Vec<f64>> {
        let int = |v: &Value| v.as_u64().unwrap_or(0) as usize;
        let a = &self.json["accessors"][int(accessor)];
        let view = &self.json["bufferViews"][int(&a["bufferView"])];
        if !view["byteStride"].is_null() {
            return Err("interleaved data is not supported".into());
        }
        let (from, len) = (int(&view["byteOffset"]) + int(&a["byteOffset"]), int(&a["count"]) * n);
        let size = match int(&a["componentType"]) {
            5123 => 2,
            5125 | 5126 => 4,
            t => return Err(format!("number type {t} is not supported").into()),
        };
        let raw = self.data.get(from..from + len * size).ok_or("the data ends too soon")?;
        Ok(match int(&a["componentType"]) {
            5123 => raw.chunks(2).map(|b| f64::from(u16::from_le_bytes([b[0], b[1]]))).collect(),
            5125 => raw.chunks(4).map(|b| f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))).collect(),
            _ => raw.chunks(4).map(|b| f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))).collect(),
        })
    }
}

fn root(up: &mut [usize], mut i: usize) -> usize {
    while up[i] != i {
        up[i] = up[up[i]];
        i = up[i];
    }
    i
}

/// Adds one part to the mesh, its boxes made plain.
fn add(m: &mut Mesh, pos: &[P3], nor: &[P3], idx: &[usize], paint: Paint, loose: bool) {
    // Corners at one place belong together, whatever their normals.
    let mut places = HashMap::new();
    let place: Vec<usize> = pos.iter().map(|p| { let n = places.len(); *places.entry(p.map(|v| (v * 1e4).round() as i64)).or_insert(n) }).collect();
    let mut up: Vec<usize> = (0..places.len()).collect();
    for t in idx.chunks_exact(3) {
        for k in 1..3 {
            let (a, b) = (root(&mut up, place[t[0]]), root(&mut up, place[t[k]]));
            up[a] = b;
        }
    }
    let mut solids: HashMap<usize, Vec<&[usize]>> = HashMap::new();
    for t in idx.chunks_exact(3) {
        solids.entry(root(&mut up, place[t[0]])).or_default().push(t);
    }
    let mut solids: Vec<_> = solids.into_iter().collect();
    solids.sort_by_key(|s| s.0);
    for (_, tris) in solids {
        let (mut lo, mut hi, mut six) = ([f64::MAX; 3], [f64::MIN; 3], 0.0);
        for t in &tris {
            let [a, b, c] = [0, 1, 2].map(|k| pos[t[k]]);
            for p in [a, b, c] {
                for k in 0..3 {
                    (lo[k], hi[k]) = (lo[k].min(p[k]), hi[k].max(p[k]));
                }
            }
            let [a, b, c] = [a, b, c].map(|p| [0, 1, 2].map(|k| p[k] - pos[tris[0][0]][k]));
            six += a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0]);
        }
        let whole: f64 = (0..3).map(|k| hi[k] - lo[k]).product();
        if tris.len() >= 12 && six / 6.0 > whole * 0.93 {
            m.cuboid(lo, hi, paint, loose);
        } else {
            for t in tris {
                m.triangle([0, 1, 2].map(|k| pos[t[k]]), [0, 1, 2].map(|k| nor[t[k]]), paint, loose);
            }
        }
    }
}

pub fn import(bytes: &[u8]) -> Res<[Mesh; 2]> {
    let g = Glb::read(bytes)?;
    let nodes = g.json["nodes"].as_array().ok_or("the file has no parts")?;
    let (mut all, mut outside) = (Mesh::default(), Mesh::default());
    let mut seen = HashSet::new();
    for node in nodes {
        let name = node["name"].as_str().unwrap_or_default();
        if SKIPPED.contains(&name) {
            continue;
        }
        if ["translation", "rotation", "scale", "matrix"].iter().any(|k| !node[k].is_null()) {
            return Err(format!("{name}: apply its transforms before exporting").into());
        }
        let (what, material) = name.split_once('_').ok_or_else(|| format!("{name}: expected what_material"))?;
        seen.insert(what);
        for p in g.json["meshes"][node["mesh"].as_u64().ok_or("a part has no mesh")? as usize]["primitives"].as_array().into_iter().flatten() {
            let three = |v: Vec<f64>| v.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect::<Vec<P3>>();
            let pos = three(g.numbers(&p["attributes"]["POSITION"], 3)?);
            let nor = three(g.numbers(&p["attributes"]["NORMAL"], 3)?);
            let mut idx: Vec<usize> = g.numbers(&p["indices"], 1)?.into_iter().map(|i| i as usize).collect();
            if nor.len() != pos.len() || idx.iter().any(|i| *i >= pos.len()) {
                return Err(format!("{name}: its numbers don't match").into());
            }
            // Mirrored parts come inside out: their corners must run the way their normals say.
            for t in idx.chunks_exact_mut(3) {
                let [a, b, c] = [0, 1, 2].map(|k| pos[t[k]]);
                let (u, v) = ([0, 1, 2].map(|k| b[k] - a[k]), [0, 1, 2].map(|k| c[k] - a[k]));
                let face = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                if (0..3).map(|k| face[k] * (nor[t[0]][k] + nor[t[1]][k] + nor[t[2]][k])).sum::<f64>() < 0.0 {
                    t.swap(1, 2);
                }
            }
            let loose = matches!(what, "furn" | "fix");
            add(&mut all, &pos, &nor, &idx, paint(material), loose);
            if !INSIDE.contains(&what) {
                add(&mut outside, &pos, &nor, &idx, paint(material), loose);
            }
        }
    }
    for m in [&mut all, &mut outside] {
        m.settle();
        garden(m);
    }
    Ok([all, outside])
}

/// A sheet of ground and some trees, as an illustration: the real garden and
/// the shape of the lot stay out.
fn garden(m: &mut Mesh) {
    let [lo, hi] = m.bounds();
    let ground = -0.02;
    // Around the pond, which is dug into the ground.
    let pond = [[-3.9, -8.85], [3.9, -6.95]];
    let (x, z) = ([lo[0] - 3.5, hi[0] + 3.5], [lo[2] - 2.5, hi[2] + 3.5]);
    for (a, b) in [
        ([x[0], z[0]], [pond[0][0], z[1]]),
        ([pond[1][0], z[0]], [x[1], z[1]]),
        ([pond[0][0], z[0]], [pond[1][0], pond[0][1]]),
        ([pond[0][0], pond[1][1]], [pond[1][0], z[1]]),
    ] {
        m.cuboid([a[0], -0.9, a[1]], [b[0], ground, b[1]], Paint::Ground, false);
    }
    for (x, z, r) in [(x[0] + 1.9, 7.2, 1.0), (x[1] - 1.5, 9.2, 1.1), (x[1] - 1.8, -8.6, 1.4), (-9.5, -9.6, 1.5), (8.4, -9.6, 1.1), (1.2, 9.8, 0.8)] {
        m.cone([x, z], [ground, 1.7 * r + 0.6], [0.09 * r, 0.07 * r], 8, Paint::Leaf, true);
        m.ball([x, 2.4 * r + 0.6, z], [r, 1.15 * r, r], Paint::Leaf);
    }
}
