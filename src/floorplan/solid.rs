//! Stands a floor plan up in 3D: the same `content/plans/<name>.toml` that
//! draws the SVG becomes a white-card model with walls, openings, glass,
//! stairs and furniture. Millimetres in, metres out; north is -z.
//!
//! The plans carry no heights, so the ones below are assumed for every model.

use super::*;
use crate::model::{Finish, Instance, Mesh, Model, Paint, Role};

/// Clear height of a storey, and the slab on top of it.
pub const CLEAR: f64 = 2.7;
const SLAB: f64 = 0.3;
const STOREY: f64 = CLEAR + SLAB;
const DOOR_HEAD: f64 = 2.1;
const WINDOW_HEAD: f64 = 2.3;
/// How far each level lifts off the one below when the model is pulled apart.
const LIFT: f64 = 4.5;

const WALL: Paint = Paint::new([0xf5, 0xf1, 0xea], Finish::Plaster);
const FLOOR: Paint = Paint::new([0xe6, 0xdd, 0xcf], Finish::Plaster);
const TIMBER: Paint = Paint::new([0xd9, 0xb3, 0x86], Finish::Boards);
const TILE: Paint = Paint::new([0xd5, 0xd9, 0xd6], Finish::Tile);
const PAVING: Paint = Paint::new([0xc9, 0xbd, 0xab], Finish::Paving);
const BASE: Paint = Paint::new([0xd9, 0xcd, 0xbb], Finish::Stone);
const STAIR: Paint = Paint::new([0xe9, 0xc3, 0xa4], Finish::Stone);
const WOOD: Paint = Paint::new([0xc9, 0x8f, 0x62], Finish::Wood);
const SOFT: Paint = Paint::new([0xff, 0xa4, 0x6f], Finish::Cloth);
const LINEN: Paint = Paint::new([0xfb, 0xf6, 0xee], Finish::Cloth);
const FIXTURE: Paint = Paint::new([0xff, 0xff, 0xff], Finish::Plaster);
const DARK: Paint = Paint::new([0x4a, 0x43, 0x3d], Finish::Metal);
const METAL: Paint = Paint::new([0xa9, 0xa4, 0x9c], Finish::Metal);
const LEAF: Paint = Paint::new([0x7d, 0x8f, 0x5a], Finish::Leaf);
const TRUNK: Paint = Paint::new([0x7a, 0x55, 0x3c], Finish::Wood);
const GLASS: Paint = Paint::new([0x9f, 0xbf, 0xc4], Finish::Plaster);

pub struct Solid {
    pub model: Model,
    /// Height of the top level's floor, in metres.
    pub top_floor: f64,
    /// How far the top level lifts when pulled apart (0 with one level).
    pub lift: f64,
}

/// Reads `content/plans/<name>.toml` and builds its model.
pub fn load(name: &str) -> Result<Solid, String> {
    let path = format!("content/plans/{name}.toml");
    let text = fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    let plan: Plan = toml::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    build(&plan).map_err(|e| format!("{path}: {e}"))
}

fn build(plan: &Plan) -> Result<Solid, String> {
    let levels = plan.level.iter().map(|l| resolve(plan, l)).collect::<Result<Vec<_>, _>>()?;
    let first = levels.first().ok_or("the plan has no levels")?;
    let centre = [(first.bb[0] + first.bb[2]) / 2.0, (first.bb[1] + first.bb[3]) / 2.0];

    let mut model = Model { meshes: vec![], instances: vec![] };
    for (i, lv) in levels.iter().enumerate() {
        let mut b = Builder { c: centre, solid: Mesh::new(Role::Solid), loose: Mesh::new(Role::Loose), glass: Mesh::new(Role::Glass) };
        if i == 0 {
            // The board the model stands on.
            let m = 1500.0;
            let bb = lv.bb;
            b.solid_box([bb[0] - m, bb[1] - m, bb[2] + m, bb[3] + m], -SLAB - 0.2, -SLAB, BASE);
        }
        b.level(plan, lv, i > 0)?;
        let n = i as f64;
        for mesh in [b.solid, b.loose, b.glass] {
            if !mesh.is_empty() {
                model.instances.push(Instance { mesh: model.meshes.len(), at: [0.0, n * STOREY, 0.0], turn: 0.0, apart: [0.0, n * LIFT, 0.0] });
                model.meshes.push(mesh);
            }
        }
    }
    let top = (levels.len() - 1) as f64;
    Ok(Solid { model, top_floor: top * STOREY, lift: top * LIFT })
}

/// A gap in a wall: from–to along the wall (mm), bottom and top (m).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Gap {
    from: f64,
    to: f64,
    sill: f64,
    head: f64,
}

fn window_gap(w: f64) -> (f64, f64) {
    // Wide openings are shopfronts and garden glazing; narrow ones light baths.
    let sill = if w >= 2400.0 {
        0.1
    } else if w < 1000.0 {
        1.4
    } else {
        0.9
    };
    (sill, WINDOW_HEAD)
}

fn door_head(d: &Door) -> f64 {
    if d.style.as_deref() == Some("opening") { WINDOW_HEAD } else { DOOR_HEAD }
}

/// The rectangle covered by an opening's width inside a wall `t` thick.
fn along(at: [f64; 2], run: Dir, w: f64, t: f64) -> [f64; 4] {
    let (dx, dy) = run.v();
    let end = [at[0] + dx * w, at[1] + dy * w];
    let (px, py) = (dy.abs() * t / 2.0, dx.abs() * t / 2.0);
    [at[0].min(end[0]) - px, at[1].min(end[1]) - py, at[0].max(end[0]) + px, at[1].max(end[1]) + py]
}

struct Builder {
    c: [f64; 2],
    solid: Mesh,
    loose: Mesh,
    glass: Mesh,
}

impl Builder {
    /// Plan corners (mm) and heights (m) → two corners in metres.
    fn corners(&self, r: [f64; 4], y0: f64, y1: f64) -> ([f64; 3], [f64; 3]) {
        let m = |v: f64, k: usize| (v - self.c[k]) / 1000.0;
        ([m(r[0], 0), y0, m(r[1], 1)], [m(r[2], 0), y1, m(r[3], 1)])
    }
    fn solid_box(&mut self, r: [f64; 4], y0: f64, y1: f64, c: Paint) {
        let (a, b) = self.corners(r, y0, y1);
        self.solid.cuboid(a, b, c);
    }
    fn loose_box(&mut self, r: [f64; 4], y0: f64, y1: f64, c: Paint) {
        let (a, b) = self.corners(r, y0, y1);
        self.loose.cuboid(a, b, c);
    }
    fn glass_box(&mut self, r: [f64; 4], y0: f64, y1: f64) {
        let (a, b) = self.corners(r, y0, y1);
        self.glass.cuboid(a, b, GLASS);
    }

    fn level(&mut self, plan: &Plan, lv: &Lv, upper: bool) -> Result<(), String> {
        self.slab(plan, lv, upper);
        for seg in &lv.segs {
            self.wall(seg, &lv.it).map_err(|e| format!("level {:?}: {e}", lv.src.name))?;
        }
        let h = plan.column / 2.0;
        for c in &lv.it.columns {
            self.solid_box([c[0] - h, c[1] - h, c[0] + h, c[1] + h], 0.0, CLEAR, WALL);
        }
        for w in &lv.it.windows {
            let (sill, head) = window_gap(w.w);
            self.glass_box(along(w.at, w.run, w.w, 40.0), sill, head);
        }
        for d in &lv.it.doors {
            self.door(d);
        }
        for s in &lv.it.stairs {
            // The way down is the stair of the level below.
            if s.label.as_deref() != Some("Dn") {
                self.stair(s);
            }
        }
        for f in &lv.it.furniture {
            self.furniture(f);
        }
        Ok(())
    }

    /// The floor: a slab under the outline (open over stairs from below), and
    /// a thin finish in each room.
    fn slab(&mut self, plan: &Plan, lv: &Lv, upper: bool) {
        let outline = &lv.src.outline;
        let holes: Vec<[f64; 4]> =
            if upper { lv.it.stairs.iter().map(|s| [s.rect[0], s.rect[1], s.rect[0] + s.rect[2], s.rect[1] + s.rect[3]]).collect() } else { vec![] };
        for r in tiles(outline, &holes) {
            self.solid_box(r, -SLAB, 0.0, FLOOR);
        }
        // Carry the slab to the outer face of the exterior walls.
        for i in 0..outline.len() {
            let (a, b, h) = (outline[i], outline[(i + 1) % outline.len()], plan.wall / 2.0);
            self.solid_box([a[0].min(b[0]) - h, a[1].min(b[1]) - h, a[0].max(b[0]) + h, a[1].max(b[1]) + h], -SLAB, 0.0, FLOOR);
        }
        for room in &lv.it.rooms {
            let (c, y) = match room.floor.as_deref() {
                Some("tile") => (TILE, 0.025),
                Some("timber") => (TIMBER, 0.02),
                Some("paving") => (PAVING, 0.015),
                _ if room.outdoor => (PAVING, 0.015),
                _ => continue,
            };
            for r in room.all_rects() {
                let r = [r[0], r[1], r[0] + r[2], r[1] + r[3]];
                let overlaps = holes.iter().any(|h| r[0] < h[2] && h[0] < r[2] && r[1] < h[3] && h[1] < r[3]);
                if !overlaps {
                    // Outdoor floors have no slab below them.
                    self.solid_box(r, if room.outdoor { -SLAB } else { 0.0 }, y, c);
                }
            }
        }
    }

    fn wall(&mut self, seg: &Seg, it: &Items) -> Result<(), String> {
        let horizontal = (seg.a[1] - seg.b[1]).abs() < 1.0;
        if !horizontal && (seg.a[0] - seg.b[0]).abs() >= 1.0 {
            return Err(format!("the model only draws walls along x or y, not {:?}–{:?}", seg.a, seg.b));
        }
        let (k, line) = if horizontal { (0, seg.a[1]) } else { (1, seg.a[0]) };
        let half = seg.t / 2.0;
        let (from, to) = (seg.a[k].min(seg.b[k]) - half, seg.a[k].max(seg.b[k]) + half);

        let mut gaps = Vec::new();
        let mut add = |at: [f64; 2], run: Dir, w: f64, sill: f64, head: f64| {
            let (dx, dy) = run.v();
            if (dx != 0.0) != horizontal || (at[1 - k] - line).abs() >= 1.0 {
                return;
            }
            let end = at[k] + if horizontal { dx } else { dy } * w;
            let g = Gap { from: at[k].min(end).max(from), to: at[k].max(end).min(to), sill, head };
            if g.to - g.from > 1.0 {
                gaps.push(g);
            }
        };
        for d in &it.doors {
            add(d.at, d.run, d.w, 0.0, door_head(d));
        }
        for w in &it.windows {
            let (sill, head) = window_gap(w.w);
            add(w.at, w.run, w.w, sill, head);
        }
        gaps.sort_by(|a, b| a.from.total_cmp(&b.from));

        let rect = |p: f64, q: f64| if horizontal { [p, line - half, q, line + half] } else { [line - half, p, line + half, q] };
        let mut x = from;
        for g in gaps {
            let start = g.from.max(x);
            self.solid_box(rect(x, start), 0.0, CLEAR, WALL);
            self.solid_box(rect(start, g.to), 0.0, g.sill, WALL);
            self.solid_box(rect(start, g.to), g.head, CLEAR, WALL);
            x = x.max(g.to);
        }
        self.solid_box(rect(x, to), 0.0, CLEAR, WALL);
        Ok(())
    }

    /// Doors stand open, square to their wall.
    fn door(&mut self, d: &Door) {
        let (dx, dy) = d.run.v();
        let far = [d.at[0] + dx * d.w, d.at[1] + dy * d.w];
        match (d.style.as_deref(), d.swing) {
            (Some("opening"), _) => {}
            (Some("slide"), _) => self.glass_box(along(d.at, d.run, d.w / 2.0, 40.0), 0.03, DOOR_HEAD),
            (_, None) => {}
            (Some("double"), Some(s)) => {
                for hinge in [d.at, far] {
                    self.loose_box(along(hinge, s, d.w / 2.0, 45.0), 0.03, DOOR_HEAD, WOOD);
                }
            }
            (_, Some(s)) => self.loose_box(along(d.at, s, d.w, 45.0), 0.03, DOOR_HEAD, WOOD),
        }
    }

    fn stair(&mut self, s: &Stair) {
        let f = Frame::new(s.rect, s.dir);
        let n = s.steps.max(2);
        let up = |i: u32, of: u32, total: f64| total * f64::from(i + 1) / f64::from(of);
        if s.kind.as_deref() == Some("u") {
            // Two flights side by side, meeting at a half landing.
            let half = STOREY / 2.0;
            let landing = (f.w / 2.0).min(f.l / 3.0);
            let run = f.l - landing;
            let (first, second) = if s.left { (0.0, f.w / 2.0) } else { (f.w / 2.0, 0.0) };
            let tread = run / f64::from(n);
            for i in 0..n {
                let a = tread * f64::from(i);
                self.solid_box(f.rect(a, first, tread, f.w / 2.0), 0.0, up(i, n, half), STAIR);
                let b = run - tread * f64::from(i + 1);
                let top = (half + up(i, n, half)).min(CLEAR);
                self.solid_box(f.rect(b, second, tread, f.w / 2.0), (top - 0.3).max(0.0), top, STAIR);
            }
            self.solid_box(f.rect(run, 0.0, landing, f.w), half - 0.2, half, STAIR);
        } else {
            let tread = f.l / f64::from(n);
            for i in 0..n {
                let top = up(i, n + 1, STOREY);
                self.solid_box(f.rect(tread * f64::from(i), 0.0, tread, f.w), (top - 0.45).max(0.0), top, STAIR);
            }
        }
    }

    fn furniture(&mut self, p: &Furniture) {
        // u runs from the piece's back to its front, v across it.
        let back = p.side.unwrap_or(Dir::N);
        let f = Frame::new(p.rect, opposite(back));
        let (l, w) = (f.l, f.w);
        let whole = f.rect(0.0, 0.0, l, w);
        let centre = [p.rect[0] + p.rect[2] / 2.0, p.rect[1] + p.rect[3] / 2.0];
        let r = p.rect[2].min(p.rect[3]) / 2000.0;
        let c = [(centre[0] - self.c[0]) / 1000.0, (centre[1] - self.c[1]) / 1000.0];
        match p.kind.as_str() {
            "bed" => {
                self.loose_box(whole, 0.08, 0.3, WOOD);
                self.loose_box(f.rect(60.0, 40.0, l - 90.0, w - 80.0), 0.3, 0.5, LINEN);
                self.loose_box(f.rect(l * 0.4, 30.0, l * 0.6 - 20.0, w - 60.0), 0.5, 0.54, SOFT);
                let pillows = if w > 1200.0 { 2 } else { 1 };
                let pw = w / f64::from(pillows);
                for i in 0..pillows {
                    self.loose_box(f.rect(120.0, pw * f64::from(i) + 90.0, 380.0, pw - 180.0), 0.5, 0.6, FIXTURE);
                }
                self.loose_box(f.rect(0.0, 0.0, 60.0, w), 0.3, 0.95, WOOD);
            }
            "sofa" => {
                self.loose_box(whole, 0.08, 0.42, SOFT);
                self.loose_box(f.rect(0.0, 0.0, 220.0, w), 0.42, 0.8, SOFT);
                for v in [0.0, w - 160.0] {
                    self.loose_box(f.rect(220.0, v, l - 220.0, 160.0), 0.42, 0.6, SOFT);
                }
            }
            "chair" => {
                self.loose_box(whole, 0.1, 0.42, SOFT);
                self.loose_box(f.rect(0.0, 0.0, 120.0, w), 0.42, 0.8, SOFT);
            }
            "table" => {
                self.table(whole, 0.74);
                self.seats_along(p);
            }
            "desk" => {
                self.table(whole, 0.74);
                self.loose_box(f.rect(l + 40.0, w / 2.0 - 220.0, 440.0, 440.0), 0.0, 0.45, SOFT);
            }
            "round" => {
                self.loose.cone(c, [0.7, 0.75], r, r, 16, WOOD);
                self.loose.cone(c, [0.03, 0.7], r * 0.18, r * 0.12, 8, DARK);
                let n = p.seats.unwrap_or(4);
                for i in 0..n {
                    let a = f64::from(i) / f64::from(n) * std::f64::consts::TAU;
                    let d = r + 0.2;
                    self.loose.cone([c[0] + d * a.cos(), c[1] + d * a.sin()], [0.02, 0.45], 0.19, 0.19, 8, SOFT);
                }
            }
            "counter" => {
                self.loose_box(whole, 0.02, 0.86, LINEN);
                self.loose_box(whole, 0.86, 0.9, WOOD);
            }
            "sink" => self.loose_box(whole, 0.5, 0.912, METAL),
            "hob" => self.loose_box(whole, 0.5, 0.915, DARK),
            "display" => {
                self.loose_box(whole, 0.02, 0.8, WOOD);
                self.loose_box(f.rect(80.0, 80.0, l - 160.0, w - 160.0), 0.8, 0.95, SOFT);
            }
            "shelf" => {
                self.loose_box(f.rect(0.0, 0.0, 40.0, w), 0.02, 1.9, WOOD);
                for i in 0..5 {
                    let y = 0.1 + 0.44 * f64::from(i);
                    self.loose_box(whole, y, y + 0.04, WOOD);
                }
                for v in [0.0, w - 40.0] {
                    self.loose_box(f.rect(0.0, v, l, 40.0), 0.02, 1.9, WOOD);
                }
            }
            "wardrobe" => self.loose_box(whole, 0.02, 2.2, WOOD),
            "fridge" => self.loose_box(whole, 0.02, 1.85, METAL),
            "rack" => {
                let long = p.rect[2] >= p.rect[3];
                let bar = if long {
                    [p.rect[0], centre[1] - 20.0, p.rect[0] + p.rect[2], centre[1] + 20.0]
                } else {
                    [centre[0] - 20.0, p.rect[1], centre[0] + 20.0, p.rect[1] + p.rect[3]]
                };
                self.loose_box(bar, 1.5, 1.54, DARK);
                let [x, y, rw, rh] = p.rect;
                let inset = if long { [x + 80.0, y + 60.0, x + rw - 80.0, y + rh - 60.0] } else { [x + 60.0, y + 80.0, x + rw - 60.0, y + rh - 80.0] };
                self.loose_box(inset, 0.5, 1.5, SOFT);
            }
            "lift" => {
                self.loose_box(whole, 0.03, 0.12, METAL);
                self.loose_box(f.rect(0.0, 0.0, 60.0, w), 0.12, 2.2, METAL);
                for v in [0.0, w - 60.0] {
                    self.loose_box(f.rect(60.0, v, l - 60.0, 60.0), 0.12, 2.2, METAL);
                }
            }
            "wc" => {
                self.loose_box(f.rect(0.0, 0.0, 180.0, w), 0.02, 0.8, FIXTURE);
                self.loose_box(f.rect(180.0, w * 0.08, l - 180.0, w * 0.84), 0.02, 0.42, FIXTURE);
            }
            "basin" => {
                self.loose_box(whole, 0.68, 0.85, FIXTURE);
                self.loose_box(f.rect(0.0, w * 0.3, l * 0.5, w * 0.4), 0.02, 0.68, FIXTURE);
            }
            "bath" => {
                let t = 70.0;
                self.loose_box(whole, 0.02, 0.2, FIXTURE);
                for r in [f.rect(0.0, 0.0, t, w), f.rect(l - t, 0.0, t, w), f.rect(t, 0.0, l - 2.0 * t, t), f.rect(t, w - t, l - 2.0 * t, t)] {
                    self.loose_box(r, 0.2, 0.55, FIXTURE);
                }
            }
            "shower" => {
                self.loose_box(whole, 0.03, 0.08, FIXTURE);
                self.glass_box(f.rect(l - 30.0, 0.0, 30.0, w * 0.6), 0.08, 2.0);
            }
            "curtain" => self.loose_box(whole, 0.05, 2.1, LINEN),
            "bench" => self.table(whole, 0.45),
            "plant" => {
                self.loose.cone(c, [0.02, 0.4], r * 0.55, r * 0.7, 8, WOOD);
                self.loose.cone(c, [0.4, 0.8], r * 0.45, r, 7, LEAF);
                self.loose.cone(c, [0.8, 1.35], r, r * 0.15, 7, LEAF);
            }
            "tree" => {
                self.loose.cone(c, [0.0, 1.5], 0.11, 0.08, 6, TRUNK);
                let r = r.min(1.5);
                self.loose.cone(c, [1.4, 2.2], r * 0.55, r, 8, LEAF);
                self.loose.cone(c, [2.2, 3.1], r, r * 0.75, 8, LEAF);
                self.loose.cone(c, [3.1, 3.7], r * 0.75, r * 0.15, 8, LEAF);
            }
            "car" => {
                self.loose_box(whole, 0.25, 0.8, METAL);
                self.loose_box(f.rect(l * 0.25, w * 0.1, l * 0.5, w * 0.8), 0.8, 1.4, DARK);
            }
            _ => self.loose_box(whole, 0.02, 0.75, WOOD),
        }
    }

    fn table(&mut self, r: [f64; 4], h: f64) {
        self.loose_box(r, h - 0.05, h, WOOD);
        let leg = 60.0;
        for x in [r[0] + 40.0, r[2] - 40.0 - leg] {
            for y in [r[1] + 40.0, r[3] - 40.0 - leg] {
                self.loose_box([x, y, x + leg, y + leg], 0.02, h - 0.05, DARK);
            }
        }
    }

    /// Stools on both long sides of a table.
    fn seats_along(&mut self, p: &Furniture) {
        let [x, y, w, h] = p.rect;
        let long = w.max(h);
        let each = p.seats.map_or((long / 650.0).floor() as u32, |s| s / 2);
        for i in 0..each {
            let mid = long * (f64::from(i) + 0.5) / f64::from(each);
            for near in [true, false] {
                let (cx, cy) = if w >= h {
                    (x + mid, if near { y - 160.0 } else { y + h + 160.0 })
                } else {
                    (if near { x - 160.0 } else { x + w + 160.0 }, y + mid)
                };
                self.loose_box([cx - 210.0, cy - 210.0, cx + 210.0, cy + 210.0], 0.02, 0.45, SOFT);
            }
        }
    }
}

fn opposite(d: Dir) -> Dir {
    match d {
        Dir::N => Dir::S,
        Dir::S => Dir::N,
        Dir::E => Dir::W,
        Dir::W => Dir::E,
    }
}

/// Local coordinates in a rectangle: `u` along `dir`, `v` to its right.
struct Frame {
    r: [f64; 4],
    dir: Dir,
    l: f64,
    w: f64,
}

impl Frame {
    fn new(r: [f64; 4], dir: Dir) -> Self {
        let (l, w) = if matches!(dir, Dir::N | Dir::S) { (r[3], r[2]) } else { (r[2], r[3]) };
        Frame { r, dir, l, w }
    }
    /// The plan rectangle from (u, v), `du` long and `dv` wide.
    fn rect(&self, u: f64, v: f64, du: f64, dv: f64) -> [f64; 4] {
        let [x, y, w, h] = self.r;
        match self.dir {
            Dir::N => [x + v, y + h - u - du, x + v + dv, y + h - u],
            Dir::S => [x + w - v - dv, y + u, x + w - v, y + u + du],
            Dir::E => [x + u, y + v, x + u + du, y + v + dv],
            Dir::W => [x + w - u - du, y + h - v - dv, x + w - u, y + h - v],
        }
    }
}

/// Splits a right-angled polygon into rectangles, leaving out the holes.
fn tiles(outline: &[[f64; 2]], holes: &[[f64; 4]]) -> Vec<[f64; 4]> {
    let cuts = |k: usize| {
        let mut v: Vec<f64> = outline.iter().map(|p| p[k]).chain(holes.iter().flat_map(|h| [h[k], h[k + 2]])).collect();
        v.sort_by(f64::total_cmp);
        v.dedup();
        v
    };
    let (xs, ys) = (cuts(0), cuts(1));
    let mut out = Vec::new();
    for x in xs.windows(2) {
        for y in ys.windows(2) {
            let (cx, cy) = ((x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0);
            // Count the outline's upright edges to the right of the centre.
            let mut inside = false;
            for i in 0..outline.len() {
                let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
                if (a[1] > cy) != (b[1] > cy) && cx < a[0] + (cy - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
                    inside = !inside;
                }
            }
            let open = holes.iter().any(|h| cx > h[0] && cx < h[2] && cy > h[1] && cy < h[3]);
            if inside && !open {
                out.push([x[0], y[0], x[1], y[1]]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::signed_volume;

    fn area(rs: &[[f64; 4]]) -> f64 {
        rs.iter().map(|r| (r[2] - r[0]) * (r[3] - r[1])).sum()
    }

    #[test]
    fn tiles_cover_the_outline_and_leave_holes_open() {
        let u = [[0.0, 0.0], [15.0, 0.0], [15.0, 12.0], [10.0, 12.0], [10.0, 4.0], [5.0, 4.0], [5.0, 12.0], [0.0, 12.0]];
        assert_eq!(area(&tiles(&u, &[])), 15.0 * 12.0 - 5.0 * 8.0);
        assert_eq!(area(&tiles(&u, &[[1.0, 1.0, 3.0, 2.0]])), 15.0 * 12.0 - 5.0 * 8.0 - 2.0);
    }

    #[test]
    fn frames_follow_their_direction() {
        let r = [0.0, 0.0, 10.0, 20.0];
        assert_eq!(Frame::new(r, Dir::S).rect(0.0, 0.0, 5.0, 2.0), [8.0, 0.0, 10.0, 5.0]);
        assert_eq!(Frame::new(r, Dir::N).rect(0.0, 0.0, 5.0, 2.0), [0.0, 15.0, 2.0, 20.0]);
        assert_eq!(Frame::new(r, Dir::E).rect(0.0, 0.0, 5.0, 2.0), [0.0, 0.0, 5.0, 2.0]);
        assert_eq!(Frame::new(r, Dir::W).rect(0.0, 0.0, 5.0, 2.0), [5.0, 18.0, 10.0, 20.0]);
    }

    /// A lone 4 m wall: its volume shrinks by exactly the openings in it.
    #[test]
    fn openings_are_cut_out_of_walls() {
        let volume = |openings: &str| {
            let src = format!("[[level]]\nname = \"G\"\nwalls = [[0, 0, 4000, 0, 200]]\n{openings}");
            let plan: Plan = toml::from_str(&src).unwrap();
            let lv = resolve(&plan, &plan.level[0]).unwrap();
            let mut b = Builder { c: [0.0; 2], solid: Mesh::new(Role::Solid), loose: Mesh::new(Role::Loose), glass: Mesh::new(Role::Glass) };
            b.wall(&lv.segs[0], &lv.it).unwrap();
            signed_volume(&b.solid) / 6.0
        };
        let full = 4.2 * 0.2 * CLEAR;
        assert!((volume("") - full).abs() < 1e-9);
        let door = volume("doors = [{ at = [1000, 0], w = 900, run = \"E\", swing = \"S\" }]");
        assert!((full - door - 0.9 * 0.2 * DOOR_HEAD).abs() < 1e-9);
        let window = volume("windows = [{ at = [3000, 0], w = 1000, run = \"W\" }]");
        assert!((full - window - 0.2 * (WINDOW_HEAD - 0.9)).abs() < 1e-9);
        let elsewhere = volume("windows = [{ at = [3000, 500], w = 1000, run = \"W\" }]");
        assert!((full - elsewhere).abs() < 1e-9);
    }

    #[test]
    fn every_plan_stands_up() {
        for entry in fs::read_dir("content/plans").unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("toml") || path.ends_with("words.toml") {
                continue;
            }
            let name = path.file_stem().unwrap().to_str().unwrap();
            let s = load(name).unwrap_or_else(|e| panic!("{e}"));
            assert!(s.model.triangles() > 1000, "{name}: {} triangles", s.model.triangles());
            s.model.to_bytes().unwrap();
        }
    }
}
