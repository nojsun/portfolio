//! 3D models for `static/painter.js`, written at build time as one small mesh:
//!
//! ```text
//! "AGUA"  u32 vertices  u32 indices  f32 scale (metres per position unit)
//! vertex: i16 x, y, z   u8 paint   u8 loose (2, 3: around, never cut)   i8 normal x, y, z   0
//! index:  u16, or u32 with more than 65,536 vertices
//! colour: u8 red, green, blue for each vertex, only if the model has its own
//! ```
//!
//! They travel as "AGUB" (see `thread`), which gzip makes three times smaller.
//!
//! Little endian, metres, y pointing up. The buildings made here name paints,
//! so the page's palette decides what they look like. Models made elsewhere
//! come from `content/models/*.obj` with their own colours.

use crate::Res;
use std::collections::HashMap;

/// The numbers index `PAINTS` in `static/painter.js`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Paint {
    Wall,
    Blush,
    Red,
    Water,
    Leaf,
    Ground,
    Floor,
    Deck,
    Glass,
    White,
    Wood,
    Tile,
    Ink,
    /// Never outlined.
    Grass,
    /// Around a project.
    City,
    Street,
}

pub type P3 = [f64; 3];

#[derive(Default)]
pub struct Mesh {
    pos: Vec<P3>,
    /// Paint, loose, normal.
    attr: Vec<(u8, u8, P3)>,
    idx: Vec<u32>,
    /// The model's own colours, or none.
    rgb: Vec<[u8; 3]>,
}

impl Mesh {
    /// A flat convex face, its corners counter-clockwise seen from outside.
    /// Cut faces of `loose` things are drawn lighter than those of walls.
    pub fn face(&mut self, corners: &[P3], paint: Paint, loose: bool) {
        // Newell's method: the normal, whatever corners are doubled.
        let mut n = [0.0; 3];
        for (i, a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            for k in 0..3 {
                let (u, v) = ((k + 1) % 3, (k + 2) % 3);
                n[k] += (a[u] - b[u]) * (a[v] + b[v]);
            }
        }
        let normals = vec![n; corners.len()];
        self.smooth_face(corners, &normals, paint, loose);
    }

    fn smooth_face(&mut self, corners: &[P3], normals: &[P3], paint: Paint, loose: bool) {
        let first = self.pos.len() as u32;
        for (p, n) in corners.iter().zip(normals) {
            let l = n.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
            self.pos.push(*p);
            self.attr.push((paint as u8, u8::from(loose), n.map(|v| v / l)));
        }
        for i in 1..corners.len() as u32 - 1 {
            self.idx.extend([first, first + i, first + i + 1]);
        }
    }

    pub fn triangle(&mut self, corners: [P3; 3], normals: [P3; 3], paint: Paint, loose: bool) {
        self.smooth_face(&corners, &normals, paint, loose);
    }

    pub fn bounds(&self) -> [P3; 2] {
        let side = |k: usize| self.pos.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[k]), b.max(p[k])));
        let [x, y, z] = [side(0), side(1), side(2)];
        [[x.0, y.0, z.0], [x.1, y.1, z.1]]
    }

    pub fn len(&self) -> usize {
        self.pos.len()
    }

    /// Marks everything from a corner on as surroundings, which are never cut:
    /// 3 for their buildings, 2 for all else. What is marked already stays.
    pub fn surround(&mut self, from: usize, mark: u8) {
        self.attr[from..].iter_mut().filter(|a| a.1 < 2).for_each(|a| a.1 = mark);
    }

    /// Puts the middle of the model at the origin. Its height stays.
    pub fn settle(&mut self) {
        let [lo, hi] = self.bounds();
        for p in &mut self.pos {
            p[0] -= (lo[0] + hi[0]) / 2.0;
            p[2] -= (lo[2] + hi[2]) / 2.0;
        }
    }

    /// An axis-aligned box between two corners. Empty boxes are skipped.
    pub fn cuboid(&mut self, a: P3, b: P3, paint: Paint, loose: bool) {
        if (0..3).any(|k| b[k] - a[k] < 1e-4) {
            return;
        }
        let v = |i: usize| [if i & 1 == 0 { a[0] } else { b[0] }, if i & 2 == 0 { a[1] } else { b[1] }, if i & 4 == 0 { a[2] } else { b[2] }];
        for f in [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]] {
            self.face(&f.map(v), paint, loose);
        }
    }

    /// An upright round prism that tapers from `r0` to `r1`.
    pub fn cone(&mut self, c: [f64; 2], y: [f64; 2], r: [f64; 2], n: u32, paint: Paint, loose: bool) {
        let dir = |i: u32| (f64::from(i) / f64::from(n) * std::f64::consts::TAU).sin_cos();
        let at = |i: u32, k: usize| {
            let (s, t) = dir(i);
            [c[0] + r[k] * t, y[k], c[1] + r[k] * s]
        };
        let slope = (r[0] - r[1]) / (y[1] - y[0]);
        let normal = |i: u32| {
            let (s, t) = dir(i);
            [t, slope, s]
        };
        for i in 0..n {
            let j = i + 1;
            self.smooth_face(&[at(i, 0), at(i, 1), at(j, 1), at(j, 0)], &[normal(i), normal(i), normal(j), normal(j)], paint, loose);
        }
        self.face(&(0..n).map(|i| at(i, 0)).collect::<Vec<_>>(), paint, loose);
        if r[1] > 0.0 {
            self.face(&(0..n).rev().map(|i| at(i, 1)).collect::<Vec<_>>(), paint, loose);
        }
    }

    /// The crown of a tree.
    pub fn ball(&mut self, c: P3, r: P3, paint: Paint) {
        self.orb(c, r, paint, 9, 18);
    }

    /// A ball of `rows` by `n` faces.
    pub fn orb(&mut self, c: P3, r: P3, paint: Paint, rows: u32, n: u32) {
        let dir = |i: u32, j: u32| {
            let (s, t) = (f64::from(j) / f64::from(rows) * std::f64::consts::PI).sin_cos();
            let (u, v) = (f64::from(i) / f64::from(n) * std::f64::consts::TAU).sin_cos();
            [s * v, -t, s * u]
        };
        for j in 0..rows {
            for i in 0..n {
                let d = [dir(i, j), dir(i, j + 1), dir(i + 1, j + 1), dir(i + 1, j)];
                self.smooth_face(&d.map(|d| [0, 1, 2].map(|k| c[k] + d[k] * r[k])), &d, paint, true);
            }
        }
    }

    /// A convex outline in x and y, counter-clockwise from the front,
    /// extruded from `z0` forward to `z1`.
    pub fn extrude(&mut self, outline: &[[f64; 2]], z0: f64, z1: f64, paint: Paint) {
        let at = |p: &[f64; 2], z: f64| [p[0], p[1], z];
        self.face(&outline.iter().map(|p| at(p, z1)).collect::<Vec<_>>(), paint, false);
        self.face(&outline.iter().rev().map(|p| at(p, z0)).collect::<Vec<_>>(), paint, false);
        for (i, a) in outline.iter().enumerate() {
            let b = &outline[(i + 1) % outline.len()];
            self.face(&[at(a, z0), at(b, z0), at(b, z1), at(a, z1)], paint, false);
        }
    }

    /// The file, each corner written once.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut seen = HashMap::new();
        let mut m = Mesh::default();
        for i in &self.idx {
            let i = *i as usize;
            let (p, a) = (self.pos[i], self.attr[i]);
            let key = (p.map(|v| (v * 2000.0).round() as i64), a.0, a.1, a.2.map(|v| (v * 127.0).round() as i8), self.rgb.get(i));
            let at = *seen.entry(key).or_insert_with(|| {
                m.pos.push(p);
                m.attr.push(a);
                m.rgb.extend(self.rgb.get(i));
                m.pos.len() as u32 - 1
            });
            m.idx.push(at);
        }
        m.write()
    }

    fn write(&self) -> Vec<u8> {
        let max = self.pos.iter().flatten().fold(1.0, |m: f64, v| m.max(v.abs()));
        let scale = max / 32767.0;
        let mut o = b"AGUA".to_vec();
        o.extend((self.pos.len() as u32).to_le_bytes());
        o.extend((self.idx.len() as u32).to_le_bytes());
        o.extend((scale as f32).to_le_bytes());
        for (p, (paint, loose, n)) in self.pos.iter().zip(&self.attr) {
            for v in p {
                o.extend(((v / scale).round() as i16).to_le_bytes());
            }
            o.extend([*paint, *loose]);
            o.extend(n.map(|v| (v * 127.0).round() as i8 as u8));
            o.push(0);
        }
        for i in &self.idx {
            match u16::try_from(*i) {
                Ok(i) if self.pos.len() <= 65536 => o.extend(i.to_le_bytes()),
                _ => o.extend(i.to_le_bytes()),
            }
        }
        o.extend(self.rgb.iter().flatten());
        o
    }

    #[cfg(test)]
    pub fn volume(&self) -> f64 {
        self.idx
            .chunks(3)
            .map(|t| {
                let [a, b, c] = [0, 1, 2].map(|k| self.pos[t[k] as usize]);
                a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])
            })
            .sum::<f64>()
            / 6.0
    }

    /// Whether every normal agrees with the way its triangle faces.
    #[cfg(test)]
    pub fn normals_agree(&self) -> bool {
        self.idx.chunks(3).all(|t| {
            let [a, b, c] = [0, 1, 2].map(|k| self.pos[t[k] as usize]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let m = self.attr[t[0] as usize].2;
            n[0] * m[0] + n[1] * m[1] + n[2] * m[2] >= -1e-9
        })
    }
}

/// The same model with the bytes of one kind in a row: after the 16 bytes at
/// the top, each of x, y, z as steps from the last corner (all the low bytes,
/// then all the high ones), the other six bytes of a vertex one kind after the
/// other, the index as steps too (its bytes from low to high), then the rest.
pub fn thread(b: &[u8]) -> Vec<u8> {
    if b.get(..4) != Some(b"AGUA") {
        return b.to_vec(); // it is threaded already
    }
    let int = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
    let (n, count) = (int(4), int(8));
    let wide = if n > 65536 { 4 } else { 2 };
    let (corners, index) = (&b[16..16 + n * 12], &b[16 + n * 12..][..count * wide]);
    let mut o = b"AGUB".to_vec();
    o.extend(&b[4..16]);
    for k in 0..3 {
        let mut last = 0u16;
        let steps: Vec<[u8; 2]> = corners.chunks_exact(12).map(|c| {
            let v = u16::from_le_bytes([c[2 * k], c[2 * k + 1]]);
            v.wrapping_sub(std::mem::replace(&mut last, v)).to_le_bytes()
        }).collect();
        (0..2).for_each(|i| o.extend(steps.iter().map(|s| s[i])));
    }
    (6..12).for_each(|k| o.extend(corners.chunks_exact(12).map(|c| c[k])));
    let mut last = 0u32;
    let steps: Vec<[u8; 4]> = index.chunks_exact(wide).map(|c| {
        let v = c.iter().rev().fold(0, |v, b| v << 8 | u32::from(*b));
        v.wrapping_sub(std::mem::replace(&mut last, v)).to_le_bytes()
    }).collect();
    (0..wide).for_each(|i| o.extend(steps.iter().map(|s| s[i])));
    o.extend(&b[16 + n * 12 + count * wide..]);
    o
}

/// How long the longest side of a model from outside is made, in metres.
const LONGEST: f64 = 13.0;

/// Reads an OBJ file with colours on its vertices (`v x y z r g b`) and
/// normals, as Blender and three.js write it. The model is centred, stood on
/// the ground and scaled, so its units don't matter.
pub fn obj(text: &str) -> Res<Mesh> {
    let (mut v, mut n, mut m) = (Vec::<[f64; 6]>::new(), Vec::<P3>::new(), Mesh::default());
    let mut seen = HashMap::new();
    for (row, line) in text.lines().enumerate() {
        let wrong = || format!("line {}: {line}", row + 1);
        let mut words = line.split_whitespace();
        let kind = words.next();
        if kind == Some("v") || kind == Some("vn") {
            let x = words.map(str::parse).collect::<Result<Vec<f64>, _>>().map_err(|_| wrong())?;
            match x[..] {
                [a, b, c, r, g, l] if kind == Some("v") => v.push([a, b, c, r, g, l]),
                [a, b, c] if kind == Some("v") => v.push([a, b, c, 0.9, 0.9, 0.9]),
                [a, b, c] => n.push([a, b, c]),
                _ => return Err(wrong().into()),
            }
        } else if kind == Some("f") {
            let mut face = Vec::new();
            for w in words {
                // "place/picture/normal", counted from 1.
                let mut part = w.split('/').map(|s| s.parse::<usize>().ok().and_then(|i| i.checked_sub(1)));
                let (Some(Some(a)), Some(Some(b))) = (part.next(), part.nth(1)) else { return Err(wrong().into()) };
                let (Some(p), Some(normal)) = (v.get(a), n.get(b)) else { return Err(wrong().into()) };
                face.push(*seen.entry((a, b)).or_insert_with(|| {
                    m.pos.push([p[0], p[1], p[2]]);
                    m.attr.push((0, 1, *normal));
                    m.rgb.push([p[3], p[4], p[5]].map(|c| (c * 255.0).round() as u8));
                    m.pos.len() as u32 - 1
                }));
            }
            for i in 2..face.len() {
                m.idx.extend([face[0], face[i - 1], face[i]]);
            }
        }
    }
    let side = |k: usize| m.pos.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[k]), b.max(p[k])));
    let [x, y, z] = [side(0), side(1), side(2)];
    let long = [x, y, z].iter().map(|s| s.1 - s.0).fold(0.0, f64::max);
    if m.idx.is_empty() || long <= 0.0 {
        return Err("the model is empty".into());
    }
    let (k, from) = (LONGEST / long, [(x.0 + x.1) / 2.0, y.0, (z.0 + z.1) / 2.0]);
    for p in &mut m.pos {
        *p = [0, 1, 2].map(|i| (p[i] - from[i]) * k);
    }
    Ok(m)
}

/// The building on the home page. It is an illustration, not a project: a
/// small stepped pavilion with rounded wings.
pub fn pavilion() -> Mesh {
    use Paint::*;
    let mut m = Mesh::default();
    // Centre in x and z, bottom, then width, height and depth.
    fn block(m: &mut Mesh, p: Paint, x: f64, y: f64, z: f64, w: f64, h: f64, d: f64) {
        m.cuboid([x - w / 2.0, y, z - d / 2.0], [x + w / 2.0, y + h, z + d / 2.0], p, false);
    }
    fn drum(m: &mut Mesh, p: Paint, x: f64, y: f64, r: f64, h: f64, n: u32) {
        m.cone([x, 0.0], [y, y + h], [r, r], n, p, false);
    }
    block(&mut m, Ground, 0.0, -0.3, 1.0, 30.0, 0.3, 20.0);
    block(&mut m, Wall, 0.0, 0.0, 0.0, 19.0, 0.35, 9.4);
    block(&mut m, Wall, 0.0, 0.35, 0.0, 18.0, 0.35, 8.4);
    for s in [-1.0, 1.0] {
        // Wings with rounded ends, banded like a ship.
        block(&mut m, Wall, s * 5.0, 0.7, 0.0, 6.0, 4.4, 5.0);
        drum(&mut m, Wall, s * 8.0, 0.7, 2.5, 4.4, 48);
        for y in [2.0, 3.6] {
            block(&mut m, Water, s * 5.0, y, 0.0, 6.02, 0.8, 5.06);
            drum(&mut m, Water, s * 8.0, y, 2.53, 0.8, 48);
        }
        block(&mut m, Red, s * 5.0, 5.1, 0.0, 6.0, 0.22, 5.5);
        drum(&mut m, Red, s * 8.0, 5.1, 2.75, 0.22, 48);
        block(&mut m, Blush, s * 4.3, 5.32, 0.0, 3.4, 1.3, 3.8);
        block(&mut m, Wall, s * 4.3, 6.62, 0.0, 3.8, 0.2, 4.2);
        for (x, z, r, h) in [(12.0, 3.6, 0.85, 5.4), (12.6, -2.4, 0.75, 4.4)] {
            m.cone([s * x, z], [0.0, 0.8], [0.1, 0.1], 8, Leaf, true);
            m.cone([s * x, z], [0.8, 0.8 + h], [r, 0.0], 20, Leaf, true);
        }
    }
    // The stepped tower, its red fins and the doorway.
    block(&mut m, Blush, 0.0, 0.7, 0.0, 5.2, 7.6, 5.8);
    block(&mut m, Wall, 0.0, 8.3, 0.0, 4.2, 2.2, 4.6);
    block(&mut m, Blush, 0.0, 10.5, 0.0, 3.0, 1.6, 3.4);
    block(&mut m, Wall, 0.0, 12.1, 0.0, 1.8, 1.0, 2.1);
    drum(&mut m, Red, 0.0, 13.1, 0.09, 3.2, 8);
    for i in -3i32..=3 {
        block(&mut m, Red, f64::from(i) * 0.62, 5.0, 2.95, 0.16, 8.4 - f64::from(i.abs()) * 1.15, 0.5);
    }
    for (r, depth, p) in [(1.75, 0.45, Wall), (1.4, 0.6, Blush), (1.05, 0.72, Red)] {
        let mut o = vec![[-r, 0.7], [r, 0.7]];
        o.extend((0..=24).map(|i| {
            let (s, c) = (f64::from(i) / 24.0 * std::f64::consts::PI).sin_cos();
            [r * c, 3.0 + r * s]
        }));
        m.extrude(&o, 2.8, 2.8 + depth, p);
    }
    for i in 0..4 {
        let back = f64::from(3 - i);
        block(&mut m, Wall, 0.0, 0.0, 4.48 + back * 0.42, 4.6 + back * 0.7, 0.17 * f64::from(i + 1), 0.84);
    }
    block(&mut m, Wall, 0.0, 0.0, 8.4, 9.6, 0.16, 2.6);
    block(&mut m, Water, 0.0, 0.1, 8.4, 9.0, 0.1, 2.0);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_point_outwards() {
        let mut m = Mesh::default();
        m.cuboid([1.0, 0.0, 2.0], [3.0, 1.0, 5.0], Paint::Wall, false);
        assert!((m.volume() - 6.0).abs() < 1e-9 && m.normals_agree());
        let mut m = Mesh::default();
        m.cone([1.0, 2.0], [0.0, 1.0], [1.0, 1.0], 4, Paint::Wall, false);
        assert!((m.volume() - 2.0).abs() < 1e-9 && m.normals_agree());
        let mut m = Mesh::default();
        m.extrude(&[[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [0.0, 1.0]], -1.0, 2.0, Paint::Wall);
        assert!((m.volume() - 6.0).abs() < 1e-9 && m.normals_agree());
        let mut m = Mesh::default();
        m.ball([5.0; 3], [1.0; 3], Paint::Leaf);
        assert!((m.volume() - 4.0).abs() < 0.3 && m.normals_agree());
        assert!(pavilion().volume() > 100.0 && pavilion().normals_agree());
    }

    #[test]
    fn file_layout() {
        let mut m = Mesh::default();
        m.cuboid([0.0; 3], [2.0, 1.0, 1.0], Paint::Red, true);
        m.cuboid([0.0; 3], [2.0, 0.0, 1.0], Paint::Red, true); // empty
        let b = m.to_bytes();
        assert_eq!(&b[..4], b"AGUA");
        assert_eq!(b.len(), 16 + 24 * 12 + 36 * 2);
        assert_eq!(b[22..24], [Paint::Red as u8, 1]);
        let t = thread(&b);
        assert_eq!((&t[..4], t.len(), thread(&t) == t), (&b"AGUB"[..], b.len(), true));
        // The paints, all in a row after the positions.
        assert!(t[16 + 24 * 6..][..24].iter().all(|p| *p == Paint::Red as u8));
    }

    #[test]
    fn obj_files() {
        let text = "o x\nv 5 5 5 1 0 0\nv 7 5 5 0 1 0\nv 7 6 5 0 0 1\nv 5 6 5\nvn 0 0 1\nf 1//1 2//1 3//1 4//1\n";
        let m = obj(text).unwrap();
        assert_eq!(m.pos[2], [LONGEST / 2.0, LONGEST / 2.0, 0.0]);
        assert_eq!((m.idx.as_slice(), m.rgb[2]), ([0, 1, 2, 0, 2, 3].as_slice(), [0, 0, 255]));
        assert!(m.normals_agree());
        assert_eq!(m.to_bytes().len(), 16 + 4 * 12 + 6 * 2 + 4 * 3);
        for bad in ["", "v 1 2", "v 0 0 0\nvn 0 0 1\nf 1//1 2//1 3//1", "v 0 0 0\nf 1 1 1"] {
            assert!(obj(bad).is_err(), "{bad}");
        }
    }
}
