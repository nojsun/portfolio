//! 3D models for the three.js viewer (`static/viewer.js`), written at build
//! time as small binary files: `dist/models/<name>.bin`.
//!
//! A model is a list of meshes and a list of instances that place them. Models
//! come from two sources: a kit of parts in `content/models/<name>/` (loaded
//! here), or a floor plan stood up in 3D (`floorplan::solid`).
//!
//! File layout, little endian, y pointing up, 4-byte aligned:
//!
//! ```text
//! "KAK1"  u32 meshes  u32 instances  f32 scale (metres per position unit)
//! mesh:      u32 vertices  u32 indices  u32 role
//!            i16 x, y, z, 0  per vertex
//!            u8  r, g, b, a  per vertex (linear colour; 255 - a is the finish)
//!            u16 per index, padded to 4 bytes
//! instance:  f32 mesh, x, y, z, turn about y (radians), and the x, y, z it
//!            moves when the model is pulled fully apart
//! ```

use serde::Deserialize;
use std::{collections::BTreeMap, fs};

pub type Rgb = [u8; 3];

/// What a surface is made of, so the viewer's shader can draw its texture.
/// The numbers are the cases of `finish()` in `static/viewer.js`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Finish {
    /// Painted plaster; also glass, which has a shader of its own.
    Plaster = 0,
    /// Rammed earth, in layers.
    Earth = 1,
    Stone = 2,
    Leaf = 3,
    Metal = 4,
    Cloth = 5,
    /// A timber floor, in boards.
    Boards = 6,
    Tile = 7,
    Paving = 8,
    /// Timber with its grain along x; along y is one more and z two more.
    Wood = 9,
}

/// A colour and what it is painted on.
#[derive(Clone, Copy, Debug)]
pub struct Paint {
    pub rgb: Rgb,
    pub finish: Finish,
}

impl Paint {
    pub const fn new(rgb: Rgb, finish: Finish) -> Self {
        Paint { rgb, finish }
    }

    /// The vertex colour of a surface that measures `size`: grain runs along
    /// the longest side.
    fn vertex(self, size: [f64; 3]) -> [u8; 4] {
        let grain = if self.finish == Finish::Wood { (0..3).fold(0, |a, k| if size[k] > size[a] { k } else { a }) } else { 0 };
        let [r, g, b] = self.rgb.map(linear);
        [r, g, b, 255 - self.finish as u8 - grain as u8]
    }
}

/// What a mesh is, so the viewer can pick its material.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    /// Walls, floors, roofs: cut surfaces are filled like poché.
    Solid = 0,
    Glass = 1,
    /// Furniture and plants: cut surfaces are filled lighter.
    Loose = 2,
}

pub struct Mesh {
    pub role: Role,
    pos: Vec<[f64; 3]>,
    col: Vec<[u8; 4]>,
    idx: Vec<u32>,
}

impl Mesh {
    pub fn new(role: Role) -> Self {
        Mesh { role, pos: vec![], col: vec![], idx: vec![] }
    }

    pub fn is_empty(&self) -> bool {
        self.idx.is_empty()
    }

    fn vertex(&mut self, p: [f64; 3], c: [u8; 4]) -> u32 {
        self.pos.push(p);
        self.col.push(c);
        self.pos.len() as u32 - 1
    }

    /// A flat convex face, its corners counter-clockwise seen from outside.
    fn fan(&mut self, ids: &[u32]) {
        for i in 1..ids.len().saturating_sub(1) {
            self.idx.extend([ids[0], ids[i], ids[i + 1]]);
        }
    }

    /// An axis-aligned box between two corners. Empty boxes are skipped.
    pub fn cuboid(&mut self, a: [f64; 3], b: [f64; 3], paint: Paint) {
        if (0..3).any(|k| b[k] - a[k] < 1e-4) {
            return;
        }
        let c = paint.vertex([b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
        // The viewer shades each triangle flat, so the faces share corners.
        let v: Vec<u32> = (0..8)
            .map(|i| {
                let p = [if i & 1 == 0 { a[0] } else { b[0] }, if i & 2 == 0 { a[1] } else { b[1] }, if i & 4 == 0 { a[2] } else { b[2] }];
                self.vertex(p, c)
            })
            .collect();
        for f in [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]] {
            self.fan(&f.map(|i| v[i]));
        }
    }

    /// An upright prism with `n` sides that tapers from `r0` to `r1`.
    pub fn cone(&mut self, centre: [f64; 2], y: [f64; 2], r0: f64, r1: f64, n: u32, paint: Paint) {
        let c = paint.vertex([r0.max(r1) * 2.0, y[1] - y[0], r0.max(r1) * 2.0]);
        let mut ring = |r: f64, y: f64| -> Vec<u32> {
            (0..n)
                .map(|i| {
                    let a = f64::from(i) / f64::from(n) * std::f64::consts::TAU;
                    self.vertex([centre[0] + r * a.cos(), y, centre[1] + r * a.sin()], c)
                })
                .collect()
        };
        let (lo, hi) = (ring(r0, y[0]), ring(r1, y[1]));
        for i in 0..n as usize {
            let j = (i + 1) % n as usize;
            self.fan(&[lo[i], hi[i], hi[j], lo[j]]);
        }
        self.fan(&lo);
        self.fan(&hi.iter().rev().copied().collect::<Vec<_>>());
    }
}

#[derive(Clone, Copy)]
pub struct Instance {
    pub mesh: usize,
    pub at: [f64; 3],
    pub turn: f64,
    /// How far it moves when the model is pulled fully apart.
    pub apart: [f64; 3],
}

pub struct Model {
    pub meshes: Vec<Mesh>,
    pub instances: Vec<Instance>,
}

fn linear(c: u8) -> u8 {
    let s = f64::from(c) / 255.0;
    let l = if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) };
    (l * 255.0).round() as u8
}

impl Model {
    #[cfg(test)]
    pub fn triangles(&self) -> usize {
        self.instances.iter().map(|i| self.meshes[i.mesh].idx.len() / 3).sum()
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let largest = self.meshes.iter().flat_map(|m| &m.pos).flatten().fold(1e-3_f64, |a, v| a.max(v.abs()));
        let scale = largest / f64::from(i16::MAX);
        let mut o = b"KAK1".to_vec();
        o.extend((self.meshes.len() as u32).to_le_bytes());
        o.extend((self.instances.len() as u32).to_le_bytes());
        o.extend((scale as f32).to_le_bytes());
        for m in &self.meshes {
            if m.pos.len() > usize::from(u16::MAX) {
                return Err(format!("a mesh has {} vertices; the limit is {}", m.pos.len(), u16::MAX));
            }
            for n in [m.pos.len() as u32, m.idx.len() as u32, m.role as u32] {
                o.extend(n.to_le_bytes());
            }
            for p in &m.pos {
                for v in p {
                    o.extend(((v / scale).round() as i16).to_le_bytes());
                }
                o.extend([0, 0]);
            }
            for c in &m.col {
                o.extend(c);
            }
            for i in &m.idx {
                o.extend((*i as u16).to_le_bytes());
            }
            if m.idx.len() % 2 == 1 {
                o.extend([0, 0]);
            }
        }
        for i in &self.instances {
            let [x, y, z] = i.at;
            let [ex, ey, ez] = i.apart;
            for v in [i.mesh as f64, x, y, z, i.turn, ex, ey, ez] {
                o.extend((v as f32).to_le_bytes());
            }
        }
        Ok(o)
    }
}

// ----------------------------------------------------------- kit of parts ---

/// One piece of a kit: vertices in millimetres (z up), and faces as a colour
/// index followed by vertex numbers. Negative colours are glass.
#[derive(Deserialize)]
struct Piece {
    name: String,
    category: String,
    v: Vec<f64>,
    f: Vec<Vec<i64>>,
}

/// Colours of the kit, by index.
const KIT_COLOURS: &str = "ae8d67a4825db798729a7953d6c19dcfb993dcc8a6c9b28bc6b194bea98bcebaa0b6a183cc9259c0864dd79f67b47b4493745a876a519e7f647b5f48a874499c6a40b37f548f5f398f867a80786d9c9387746c62646c7259606770787e4f565c5d4238523a31684b4047322aaa6f559c634bb67b608f5943b7a88fa99a82c4b69e9b8d76d2c8b6c7bca9dcd3c3bbb09c6f8b455f7b3b809c52516b33c9ae6abba05dd6bd7cab90509e2f3a7a2436b8434a6a5a862b2d2f2426283437391d1f20";
const KIT_GLASS: Rgb = [0x39, 0x47, 0x4a];

fn kit_colour(i: i64) -> Option<Rgb> {
    let n = usize::try_from(i).ok()?;
    let hex = KIT_COLOURS.get(n * 6..n * 6 + 6)?;
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// What the colours of the kit are painted on, by index.
fn kit_finish(i: i64) -> Finish {
    match i {
        0..=11 => Finish::Earth,
        12..=27 => Finish::Wood, // up to 23 boards and beams, then weathered shingles
        28..=35 | 60..=63 => Finish::Metal,
        36..=47 => Finish::Stone,
        48..=59 => Finish::Leaf,
        _ => Finish::Plaster,
    }
}

/// How a piece moves when the building is pulled apart: (sideways share of its
/// distance from the middle, share of its height, extra lift in metres).
fn kit_apart(p: &Piece) -> (f64, f64, f64) {
    let starts = |list: &[&str]| list.iter().any(|s| p.name.starts_with(s));
    if starts(&["Paving", "Tree", "Shrub", "Grass", "Flowers", "Garden"]) {
        (0.0, 0.0, 0.0)
    } else if p.category == "Roof" {
        (0.32, 0.45, 3.2)
    } else if starts(&["Rafter", "Clerestory", "Parapet", "Chimney"]) {
        (0.32, 0.45, 2.2)
    } else if p.category == "Timber" {
        (0.32, 0.45, 1.0)
    } else {
        (0.32, 0.45, 0.0)
    }
}

/// Loads `content/models/<name>/`: `kit.json` holds the pieces, and
/// `placement.json` the building, as `[piece, x, y, z, turn in degrees]`.
pub fn load_kit(name: &str) -> Result<Model, String> {
    let read = |file: &str| {
        let path = format!("content/models/{name}/{file}");
        fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))
    };
    let kit: Vec<Piece> = serde_json::from_str(&read("kit.json")?).map_err(|e| format!("{name}/kit.json: {e}"))?;
    let placed: Vec<(String, f64, f64, f64, f64)> =
        serde_json::from_str(&read("placement.json")?).map_err(|e| format!("{name}/placement.json: {e}"))?;
    if placed.is_empty() {
        return Err(format!("{name}/placement.json places nothing"));
    }

    let span = |f: fn(&(String, f64, f64, f64, f64)) -> f64| {
        let (lo, hi) = placed.iter().map(f).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        (lo + hi) / 2.0
    };
    let middle = [span(|p| p.1), span(|p| p.2)];

    let mut model = Model { meshes: vec![], instances: vec![] };
    // Piece name → its meshes (solid, glass), added the first time it is used.
    let mut used: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (piece_name, x, y, z, turn) in &placed {
        let piece = kit.iter().find(|p| p.name == *piece_name).ok_or_else(|| format!("{name}: no piece called {piece_name:?}"))?;
        if !used.contains_key(piece.name.as_str()) {
            let mut ids = vec![];
            for role in [Role::Solid, Role::Glass] {
                let mesh = kit_mesh(piece, role).map_err(|e| format!("{name}: {}: {e}", piece.name))?;
                if !mesh.is_empty() {
                    ids.push(model.meshes.len());
                    model.meshes.push(mesh);
                }
            }
            used.insert(&piece.name, ids);
        }
        let (side, height, lift) = kit_apart(piece);
        let (dx, dy) = (x - middle[0], y - middle[1]);
        for &mesh in &used[piece.name.as_str()] {
            model.instances.push(Instance {
                mesh,
                at: [dx, *z, -dy],
                turn: turn.to_radians(),
                apart: [dx * side, z * height + lift, -dy * side],
            });
        }
    }
    Ok(model)
}

fn kit_mesh(piece: &Piece, role: Role) -> Result<Mesh, String> {
    let mut mesh = Mesh::new(role);
    // Faces of one colour share their corners: the viewer shades them flat.
    let mut shared: BTreeMap<(i64, [u8; 4]), u32> = BTreeMap::new();
    for face in &piece.f {
        let (&colour, corners) = face.split_first().ok_or("an empty face")?;
        if (colour < 0) != (role == Role::Glass) {
            continue;
        }
        let rgb = if colour < 0 { KIT_GLASS } else { kit_colour(colour).ok_or_else(|| format!("no colour {colour}"))? };
        // Millimetres with z up → metres with y up.
        let points = corners
            .iter()
            .map(|&corner| {
                let p = usize::try_from(corner).ok().and_then(|i| piece.v.get(i * 3..i * 3 + 3)).ok_or("a face uses a vertex that does not exist")?;
                Ok([p[0] / 1000.0, p[2] / 1000.0, -p[1] / 1000.0])
            })
            .collect::<Result<Vec<[f64; 3]>, &str>>()?;
        let size = [0, 1, 2].map(|k| {
            let (lo, hi) = points.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[k]), b.max(p[k])));
            hi - lo
        });
        let c = Paint::new(rgb, kit_finish(colour)).vertex(size);
        let ids: Vec<u32> = corners.iter().zip(&points).map(|(&corner, &p)| *shared.entry((corner, c)).or_insert_with(|| mesh.vertex(p, c))).collect();
        mesh.fan(&ids);
    }
    Ok(mesh)
}

// ------------------------------------------------------------------ tests ---

#[cfg(test)]
pub mod tests {
    use super::*;

    const WHITE: Paint = Paint::new([255; 3], Finish::Plaster);

    /// Six times the volume inside a mesh; positive when faces point outwards.
    pub fn signed_volume(m: &Mesh) -> f64 {
        m.idx
            .chunks(3)
            .map(|t| {
                let [a, b, c] = [m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]];
                a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])
            })
            .sum()
    }

    #[test]
    fn faces_point_outwards() {
        let mut m = Mesh::new(Role::Solid);
        m.cuboid([1.0, 0.0, 2.0], [3.0, 1.0, 5.0], WHITE);
        assert!((signed_volume(&m) / 6.0 - 6.0).abs() < 1e-9);
        let mut m = Mesh::new(Role::Solid);
        m.cone([0.0, 0.0], [0.0, 1.0], 1.0, 1.0, 4, WHITE);
        assert!((signed_volume(&m) / 6.0 - 2.0).abs() < 1e-9);
    }

    #[test]
    fn empty_boxes_are_skipped() {
        let mut m = Mesh::new(Role::Solid);
        m.cuboid([0.0; 3], [1.0, 0.0, 1.0], WHITE);
        assert!(m.is_empty());
    }

    #[test]
    fn grain_runs_along_the_longest_side() {
        let alpha = |size, finish| Paint::new([0; 3], finish).vertex(size)[3];
        assert_eq!(alpha([1.0, 3.0, 2.0], Finish::Wood), 255 - 10);
        assert_eq!(alpha([1.0, 2.0, 3.0], Finish::Wood), 255 - 11);
        assert_eq!(alpha([1.0, 3.0, 2.0], Finish::Plaster), 255);
    }

    #[test]
    fn file_layout() {
        let mut m = Mesh::new(Role::Glass);
        m.cuboid([0.0; 3], [2.0, 1.0, 1.0], WHITE);
        let model = Model { meshes: vec![m], instances: vec![Instance { mesh: 0, at: [1.0, 2.0, 3.0], turn: 0.0, apart: [0.0; 3] }] };
        let b = model.to_bytes().unwrap();
        assert_eq!(&b[..4], b"KAK1");
        assert_eq!(b.len(), 16 + 12 + 8 * 8 + 8 * 4 + 36 * 2 + 32);
        assert_eq!(b.len() % 4, 0);
        assert_eq!(b[24..28], 1u32.to_le_bytes());
        assert_eq!(model.triangles(), 12);
    }

    #[test]
    fn the_earth_house_loads() {
        let m = load_kit("earth-house").unwrap();
        assert!(m.instances.len() >= 403, "{} instances", m.instances.len());
        assert!(m.meshes.iter().any(|m| m.role == Role::Glass));
        m.to_bytes().unwrap();
    }
}
