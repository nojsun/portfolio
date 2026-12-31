//! Stands the plan up in 3D. Millimetres in, metres out; the top of the sheet
//! is -z.

use super::*;
use crate::model::{Mesh, Paint};

/// One simple solid of the furniture. `view` draws them too.
pub(super) struct Part {
    /// Plan corners in millimetres.
    pub r: Rect,
    pub y0: f64,
    pub y1: f64,
    pub paint: Paint,
}

const OUTER: f64 = 150.0;

pub fn build(plan: &Plan) -> Mesh {
    let b = plan.level[0].bounds();
    let mut s = Builder { c: [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], m: Mesh::default() };

    // The garden, with a hole for the pool.
    let g = plan.garden;
    let corners = [[g[0], g[1]], [g[2], g[1]], [g[2], g[3]], [g[0], g[3]]];
    let pool: Vec<Rect> = plan.pool.into_iter().collect();
    for r in tiles(&corners, &pool) {
        s.solid(r, -0.7, -0.15, Paint::Ground);
    }
    if let Some(d) = plan.deck {
        for r in tiles(&[[d[0], d[1]], [d[2], d[1]], [d[2], d[3]], [d[0], d[3]]], &pool) {
            s.solid(r, -0.15, -0.05, Paint::Deck);
        }
    }
    for p in &pool {
        s.solid(*p, -0.7, -0.17, Paint::Water);
    }
    for t in &plan.trees {
        let (x, z, r) = (s.x(t[0]), s.z(t[1]), t[2] / 1000.0);
        s.m.cone([x, z], [-0.15, 2.2], [0.1, 0.07], 8, Paint::Leaf, true);
        s.m.ball([x, 1.7 + r * 1.35, z], [r, r * 1.35, r], Paint::Leaf);
    }

    for (i, lv) in plan.level.iter().enumerate() {
        s.level(plan, lv, i);
    }
    s.m
}

struct Builder {
    c: [f64; 2],
    m: Mesh,
}

impl Builder {
    fn x(&self, v: f64) -> f64 {
        (v - self.c[0]) / 1000.0
    }
    fn z(&self, v: f64) -> f64 {
        (v - self.c[1]) / 1000.0
    }
    fn put(&mut self, r: Rect, y0: f64, y1: f64, p: Paint, loose: bool) {
        if r[2] - r[0] < 1.0 || r[3] - r[1] < 1.0 || y1 - y0 < 1e-3 {
            return;
        }
        // Pieces overlap by a hair: where they only touched, specks of what is
        // inside them showed through the joints.
        let e = 1e-3;
        self.m.cuboid([self.x(r[0]) - e, y0 - e, self.z(r[1]) - e], [self.x(r[2]) + e, y1 + e, self.z(r[3]) + e], p, loose);
    }
    fn solid(&mut self, r: Rect, y0: f64, y1: f64, p: Paint) {
        self.put(r, y0, y1, p, false);
    }

    fn level(&mut self, plan: &Plan, lv: &Level, i: usize) {
        let base = i as f64 * STOREY;
        let grown = |b: Rect| [b[0] - OUTER, b[1] - OUTER, b[2] + OUTER, b[3] + OUTER];
        if i == 0 {
            for r in tiles(&lv.outline, &[]) {
                self.solid(r, -0.3, 0.0, Paint::Wall);
            }
            self.rim(lv, -0.3, 0.0);
        }
        for room in lv.rooms.iter().filter(|r| r.floor.as_deref() != Some("water")) {
            let paint = match room.floor.as_deref() {
                Some("tile") => Paint::Water,
                _ if room.outdoor => Paint::Deck,
                _ => Paint::Floor,
            };
            for r in room.all_rects() {
                self.solid([r[0], r[1], r[0] + r[2], r[1] + r[3]], base, base + 0.02, paint);
            }
            if room.outdoor {
                let b = grown(room.all_rects().next().map_or([0.0; 4], |r| [r[0], r[1], r[0] + r[2], r[1] + r[3]]));
                // The house closes the side the terrace starts from.
                for r in [[b[0] + 2.0 * OUTER, b[1], b[2], b[1] + 60.0], [b[0] + 2.0 * OUTER, b[3] - 60.0, b[2], b[3]], [b[2] - 60.0, b[1], b[2], b[3]]] {
                    self.put(r, base, base + RAILING, Paint::Glass, true);
                }
            }
        }

        for seg in lv.segs(plan) {
            self.wall(lv, &seg, base);
        }
        for d in lv.doors.iter().filter(|d| !d.is_opening()) {
            // Doors stand open, square to their wall.
            if let Some(s) = d.swing {
                let outside = lv.segs(plan).iter().any(|g| g.outer && g.horizontal() && g.a[1] == d.at[1]);
                self.put(along(d.at, s, d.w, 45.0), base + 0.03, base + DOOR_HEAD, if outside { Paint::Red } else { Paint::Blush }, true);
            }
        }
        // The stair is drawn from the level it climbs from.
        for s in lv.stairs.iter().filter(|_| i + 1 < plan.level.len()) {
            for p in stair(s) {
                self.solid(p.r, base + p.y0, base + p.y1, p.paint);
            }
        }
        for f in &lv.furniture {
            for p in furniture(f) {
                self.put(p.r, base + p.y0, base + p.y1, p.paint, true);
            }
        }

        // The slab above, open where the stair comes up, and the roof edge
        // where no level stands on it.
        let above = plan.level.get(i + 1);
        let holes: Vec<Rect> = above.iter().flat_map(|_| &lv.stairs).map(|s| [s.rect[0], s.rect[1], s.rect[0] + s.rect[2], s.rect[1] + s.rect[3]]).collect();
        for r in tiles(&lv.outline, &holes) {
            self.solid(r, base + CLEAR, base + STOREY, Paint::Wall);
        }
        self.rim(lv, base + CLEAR, base + STOREY);
        if above.is_none() {
            for seg in lv.segs(plan).iter().filter(|s| s.outer) {
                self.solid(whole(seg), base + STOREY, base + STOREY + PARAPET, Paint::Wall);
            }
        }
    }

    /// Carries a slab to the outer face of the walls.
    fn rim(&mut self, lv: &Level, y0: f64, y1: f64) {
        let n = lv.outline.len();
        for i in 0..n {
            let (a, b) = (lv.outline[i], lv.outline[(i + 1) % n]);
            self.solid([a[0].min(b[0]) - OUTER, a[1].min(b[1]) - OUTER, a[0].max(b[0]) + OUTER, a[1].max(b[1]) + OUTER], y0, y1, Paint::Wall);
        }
    }

    fn wall(&mut self, lv: &Level, seg: &Seg, base: f64) {
        let w = whole(seg);
        let k = if seg.horizontal() { 0 } else { 1 };
        let part = |p: f64, q: f64| {
            let mut r = w;
            (r[k], r[k + 2]) = (p, q);
            r
        };
        let mut x = w[k];
        for g in lv.gaps(seg) {
            self.solid(part(x, g.from), base, base + CLEAR, Paint::Wall);
            self.solid(part(g.from, g.to), base, base + g.sill, Paint::Wall);
            self.solid(part(g.from, g.to), base + g.head, base + CLEAR, Paint::Wall);
            if g.fill == Fill::Glass {
                let mut r = part(g.from, g.to);
                let mid = (r[1 - k] + r[3 - k]) / 2.0;
                (r[1 - k], r[3 - k]) = (mid - 25.0, mid + 25.0);
                self.put(r, base + g.sill, base + g.head, Paint::Glass, true);
            }
            x = g.to;
        }
        self.solid(part(x, w[k + 2]), base, base + CLEAR, Paint::Wall);
    }
}

/// The plan rectangle of a wall, reaching half its thickness past its ends.
fn whole(s: &Seg) -> Rect {
    let h = s.t / 2.0;
    [s.a[0].min(s.b[0]) - h, s.a[1].min(s.b[1]) - h, s.a[0].max(s.b[0]) + h, s.a[1].max(s.b[1]) + h]
}

/// The rectangle `t` thick that runs `w` from a point.
fn along(at: [f64; 2], run: Dir, w: f64, t: f64) -> Rect {
    let (dx, dy) = run.v();
    let end = [at[0] + dx * w, at[1] + dy * w];
    let (px, py) = (dy.abs() * t / 2.0, dx.abs() * t / 2.0);
    [at[0].min(end[0]) - px, at[1].min(end[1]) - py, at[0].max(end[0]) + px, at[1].max(end[1]) + py]
}

/// Heights here are from the level's floor.
fn stair(s: &Stair) -> Vec<Part> {
    let f = Frame::new(s.rect, s.dir);
    let landing = f.w / 2.0;
    let (first, second) = if s.left { (0.0, landing) } else { (landing, 0.0) };
    let (half, tread) = (STOREY / 2.0, (f.l - landing) / f64::from(s.steps));
    let part = |r: Rect, y0: f64, y1: f64| Part { r, y0, y1, paint: Paint::Blush };
    let mut out = vec![part(f.rect(f.l - landing, 0.0, landing, f.w), half - 0.2, half)];
    for i in 0..s.steps {
        let up = half * f64::from(i + 1) / f64::from(s.steps + 1);
        out.push(part(f.rect(tread * f64::from(i), first, tread, landing), (up - 0.3).max(0.0), up));
        out.push(part(f.rect(f.l - landing - tread * f64::from(i + 1), second, tread, landing), half + up - 0.3, half + up));
    }
    out
}

pub(super) fn furniture(p: &Furniture) -> Vec<Part> {
    use Paint::*;
    // u runs from the piece's back to its front, v across it.
    let f = Frame::new(p.rect, opposite(p.side.unwrap_or(Dir::N)));
    let (l, w) = (f.l, f.w);
    let mut out = Vec::new();
    let mut put = |r: Rect, y0: f64, y1: f64, paint: Paint| out.push(Part { r, y0, y1, paint });
    let whole = f.rect(0.0, 0.0, l, w);
    match p.kind.as_str() {
        "bed" => {
            put(whole, 0.08, 0.3, Blush);
            put(f.rect(60.0, 30.0, l - 80.0, w - 60.0), 0.3, 0.5, White);
            put(f.rect(l * 0.4, 20.0, l * 0.6 - 10.0, w - 40.0), 0.5, 0.54, Water);
            let pillows = if w > 1200.0 { 2 } else { 1 };
            let pw = w / f64::from(pillows);
            for i in 0..pillows {
                put(f.rect(120.0, pw * f64::from(i) + 90.0, 380.0, pw - 180.0), 0.5, 0.6, White);
            }
            put(f.rect(0.0, 0.0, 60.0, w), 0.3, 0.95, Blush);
        }
        "sofa" => {
            put(whole, 0.08, 0.42, Water);
            put(f.rect(0.0, 0.0, 220.0, w), 0.42, 0.8, Water);
            for v in [0.0, w - 160.0] {
                put(f.rect(220.0, v, l - 220.0, 160.0), 0.42, 0.6, Water);
            }
        }
        "table" | "desk" => {
            let h = if p.seats == Some(0) { 0.4 } else { 0.74 };
            put(whole, h - 0.05, h, Blush);
            for u in [40.0, l - 100.0] {
                for v in [40.0, w - 100.0] {
                    put(f.rect(u, v, 60.0, 60.0), 0.02, h - 0.05, Blush);
                }
            }
            if p.kind == "desk" {
                put(f.rect(l + 40.0, w / 2.0 - 220.0, 440.0, 440.0), 0.02, 0.45, Water);
            }
            let n = p.seats.unwrap_or(0);
            for i in 0..n {
                let v = w * (f64::from(i) + 0.5) / f64::from(n) - 200.0;
                for u in [-470.0, l + 70.0] {
                    put(f.rect(u, v, 400.0, 400.0), 0.02, 0.45, Water);
                }
            }
        }
        "counter" => {
            put(whole, 0.02, 0.86, White);
            put(whole, 0.86, 0.9, Blush);
        }
        "sink" | "hob" => put(whole, 0.86, 0.915, Water),
        "wc" => {
            put(f.rect(0.0, 0.0, 180.0, w), 0.02, 0.8, White);
            put(f.rect(180.0, w * 0.08, l - 180.0, w * 0.84), 0.02, 0.42, White);
        }
        "basin" => put(whole, 0.68, 0.85, White),
        "shower" => put(whole, 0.03, 0.08, White),
        _ => put(whole, 0.02, 0.75, Blush),
    }
    out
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
    r: Rect,
    dir: Dir,
    l: f64,
    w: f64,
}

impl Frame {
    fn new(r: Rect, dir: Dir) -> Self {
        let (l, w) = if matches!(dir, Dir::N | Dir::S) { (r[3], r[2]) } else { (r[2], r[3]) };
        Frame { r, dir, l, w }
    }
    /// The plan corners of a piece from (u, v), `du` long and `dv` wide.
    fn rect(&self, u: f64, v: f64, du: f64, dv: f64) -> Rect {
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
fn tiles(outline: &[[f64; 2]], holes: &[Rect]) -> Vec<Rect> {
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
            if inside && !holes.iter().any(|h| cx > h[0] && cx < h[2] && cy > h[1] && cy < h[3]) {
                out.push([x[0], y[0], x[1], y[1]]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_cover_the_outline_and_leave_holes_open() {
        let area = |rs: &[Rect]| rs.iter().map(|r| (r[2] - r[0]) * (r[3] - r[1])).sum::<f64>();
        let u = [[0.0, 0.0], [15.0, 0.0], [15.0, 12.0], [10.0, 12.0], [10.0, 4.0], [5.0, 4.0], [5.0, 12.0], [0.0, 12.0]];
        assert_eq!(area(&tiles(&u, &[])), 140.0);
        assert_eq!(area(&tiles(&u, &[[1.0, 1.0, 3.0, 2.0]])), 138.0);
    }

    #[test]
    fn frames_follow_their_direction() {
        let r = [0.0, 0.0, 10.0, 20.0];
        assert_eq!(Frame::new(r, Dir::S).rect(0.0, 0.0, 5.0, 2.0), [8.0, 0.0, 10.0, 5.0]);
        assert_eq!(Frame::new(r, Dir::N).rect(0.0, 0.0, 5.0, 2.0), [0.0, 15.0, 2.0, 20.0]);
        assert_eq!(Frame::new(r, Dir::E).rect(0.0, 0.0, 5.0, 2.0), [0.0, 0.0, 5.0, 2.0]);
        assert_eq!(Frame::new(r, Dir::W).rect(0.0, 0.0, 5.0, 2.0), [5.0, 18.0, 10.0, 20.0]);
    }

    #[test]
    fn openings_are_cut_out_of_walls() {
        let plan = load("casa-benavidez").unwrap();
        let lv = &plan.level[0];
        let seg = *lv.segs(&plan).iter().find(|s| s.outer && s.a[1] == 6000.0 && s.horizontal()).unwrap();
        let mut b = Builder { c: [0.0; 2], m: Mesh::default() };
        b.wall(lv, &seg, 0.0);
        // The street wall less its door and four windows, plus their glass.
        let small = 2.2 * (WINDOW_HEAD - 0.9);
        let large = (4.7 + 3.7) * (WINDOW_HEAD - 0.1);
        let want = (18.3 * CLEAR - DOOR_HEAD) * 0.3 - (2.0 * small + large) * (0.3 - 0.05);
        assert!((b.m.volume() - want).abs() < 0.2, "{} m³, not {want}", b.m.volume());
    }

    #[test]
    fn the_model_is_whole() {
        let m = build(&load("casa-benavidez").unwrap());
        assert!(m.normals_agree());
        assert!(m.to_bytes().len() < 400_000);
    }
}
