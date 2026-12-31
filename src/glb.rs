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
        car(m, [-9.0, 5.2], 0.13);
    }
    Ok([all, outside])
}

/// A sheet of ground and some trees, as an illustration: the real garden and
/// the shape of the lot stay out.
fn garden(m: &mut Mesh) {
    let [lo, hi] = m.bounds();
    let ground = -0.02;
    // Around the pond, which is dug into the ground.
    let pond = [[1.6, -8.8], [4.8, -7.7]];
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
    // The way in: to the garage, to the front door and to the gallery.
    let ways = [[-12.3, -6.9, 8.0], [-6.5, -4.6, 6.8], [5.9, 7.4, 6.8]];
    for [a, b, from] in ways {
        m.cuboid([a, ground, from], [b, ground + 0.04, z[1]], Paint::Deck, true);
    }
    // Low, round plants against the walls.
    for (x, z, r) in [(-2.9, 6.9, 0.42), (-2.0, 7.1, 0.3), (3.6, 7.0, 0.34), (4.5, 6.9, 0.46), (8.4, 8.7, 0.4), (12.9, 8.8, 0.46), (12.0, 8.9, 0.3), (-14.4, 6.6, 0.42), (-14.5, 5.7, 0.3), (-12.6, -5.9, 0.44), (-11.7, -6.0, 0.3), (14.6, -2.6, 0.42)] {
        m.ball([x, ground + 0.6 * r, z], [r, 0.8 * r, r], Paint::Leaf);
    }
    // Grass in loose handfuls, wherever nothing else stands.
    let built = [[-14.2, -5.6, -6.4, 8.4], [-6.7, -7.1, 5.6, 6.8], [5.3, -5.2, 7.7, 6.8], [7.4, -6.9, 14.3, 8.4], [1.5, -8.9, 4.9, -7.6], [4.9, -6.9, 7.7, -3.5], [7.0, -8.6, 8.6, -5.8]];
    let taken = |x: f64, z: f64| {
        built.iter().any(|b| x > b[0] - 0.3 && z > b[1] - 0.3 && x < b[2] + 0.3 && z < b[3] + 0.3)
            || ways.iter().any(|w| x > w[0] - 0.3 && x < w[1] + 0.3 && z > w[2])
    };
    // Steps of an irrational ratio spread evenly without a visible grid.
    let step = |i: u32, by: f64| (f64::from(i) * by).fract();
    for i in 1..=130 {
        let (cx, cz) = (x[0] + 0.7 + step(i, 0.754_877) * (x[1] - x[0] - 1.4), z[0] + 0.7 + step(i, 0.569_84) * (z[1] - z[0] - 1.4));
        for k in 0..1 + i % 3 {
            let (x, z) = (cx + 0.55 * f64::from(k), cz + 0.35 * step(i + k, 0.618_034));
            if !taken(x, z) && x < hi[0] + 3.0 {
                tuft(m, [x, ground, z], 0.42 + 0.26 * step(i + k, 0.381_966), f64::from(i));
            }
        }
    }
}

/// Five blades of grass that lean apart. They face up to be as
/// bright as the ground, and each has two sides.
fn tuft(m: &mut Mesh, [x, y, z]: P3, tall: f64, turn: f64) {
    for k in 0..5 {
        let (s, c) = (turn + f64::from(k) * 1.257).sin_cos();
        let (w, lean) = (0.06, 0.5 * tall);
        let h = if k % 2 == 0 { tall } else { tall * 0.7 };
        let blade = [[x - s * w, y, z + c * w], [x + s * w, y, z - c * w], [x + c * lean, y + h, z + s * lean]];
        let [a, b, c] = blade;
        for side in [[a, b, c], [a, c, b]] {
            m.triangle(side, [[0.0, 1.0, 0.0]; 3], Paint::Grass, true);
        }
    }
}

/// A block whose top and bottom differ: x, then z, from and to.
fn taper(m: &mut Mesh, y: [f64; 2], low: [f64; 4], high: [f64; 4], paint: Paint) {
    let v = |i: usize| {
        let r = if i & 2 == 0 { low } else { high };
        [r[i & 1], y[i >> 1 & 1], r[2 + (i >> 2)]]
    };
    for f in [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]] {
        m.face(&f.map(v), paint, true);
    }
}

/// A small car, facing the street, so the garage is not empty. It stays lower
/// than the lowest cut.
fn car(m: &mut Mesh, [x, z]: [f64; 2], y: f64) {
    let at = |w: f64, back: f64, front: f64| [x - w, x + w, z + back, z + front];
    taper(m, [y + 0.2, y + 0.5], at(0.8, -1.9, 1.95), at(0.84, -1.95, 2.0), Paint::Water);
    taper(m, [y + 0.5, y + 0.76], at(0.84, -1.95, 2.0), at(0.76, -1.8, 1.75), Paint::Water);
    taper(m, [y + 0.76, y + 1.17], at(0.72, -1.65, 0.85), at(0.58, -1.25, 0.2), Paint::Glass);
    taper(m, [y + 1.17, y + 1.23], at(0.62, -1.3, 0.26), at(0.57, -1.22, 0.18), Paint::White);
    taper(m, [y + 0.24, y + 0.34], at(0.78, 1.9, 2.05), at(0.78, 1.9, 2.05), Paint::White);
    for side in [-1.0, 1.0] {
        let light = [x + side * 0.6 - 0.12, x + side * 0.6 + 0.12, z + 1.8, z + 2.02];
        taper(m, [y + 0.46, y + 0.62], light, light, Paint::White);
        for along in [-1.2, 1.25] {
            let rim = |out: f64| -> Vec<P3> {
                (0..14).map(|i| {
                    let (s, c) = (f64::from(i) / 14.0 * std::f64::consts::TAU).sin_cos();
                    [x + side * out, y + 0.3 + 0.3 * s, z + along - side * 0.3 * c]
                }).collect()
            };
            let (inner, outer) = (rim(0.66), rim(0.88));
            m.face(&outer, Paint::Ink, true);
            for i in 0..14 {
                let j = (i + 1) % 14;
                m.face(&[inner[i], inner[j], outer[j], outer[i]], Paint::Ink, true);
            }
        }
    }
}
