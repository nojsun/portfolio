//! A building drawn from data: `content/plans/<name>.toml` → the plan of every
//! level, a section, the street elevation, a room schedule and a 3D model.
//!
//! Everything is measured in millimetres, y pointing down the sheet. Heights
//! are in metres. The format is documented in `content/plans/README.md`.

pub mod solid;
pub mod view;

use crate::wash::{BLUSH, INK, Paper, WATER};
use serde::Deserialize;
use std::{collections::BTreeMap, fmt::Write, fs};

// The plans only fix the 3 m from floor to floor. The rest is assumed.
pub const STOREY: f64 = 3.0;
pub const CLEAR: f64 = 2.7;
pub const PARAPET: f64 = 0.3;
/// Glass railing around a terrace.
pub const RAILING: f64 = 0.95;
const DOOR_HEAD: f64 = 2.1;
const WINDOW_HEAD: f64 = 2.3;

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    N,
    E,
    S,
    W,
}

impl Dir {
    fn v(self) -> (f64, f64) {
        match self {
            Dir::N => (0.0, -1.0),
            Dir::E => (1.0, 0.0),
            Dir::S => (0.0, 1.0),
            Dir::W => (-1.0, 0.0),
        }
    }
    fn angle(self) -> f64 {
        match self {
            Dir::N => 0.0,
            Dir::E => 90.0,
            Dir::S => 180.0,
            Dir::W => 270.0,
        }
    }
}

/// A rectangle by its corners, or by corner and size where it is called `rect`.
pub type Rect = [f64; 4];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    wall: f64,
    partition: f64,
    #[serde(default)]
    north: f64,
    section: f64,
    garden: Rect,
    deck: Option<Rect>,
    pool: Option<Rect>,
    #[serde(default)]
    trees: Vec<[f64; 3]>,
    #[serde(default)]
    people: Vec<[f64; 2]>,
    level: Vec<Level>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Level {
    name: String,
    /// Closed polygon of outer wall centrelines.
    outline: Vec<[f64; 2]>,
    #[serde(default)]
    xdims: Vec<f64>,
    #[serde(default)]
    ydims: Vec<f64>,
    #[serde(default)]
    partitions: Vec<Rect>,
    #[serde(default)]
    doors: Vec<Door>,
    #[serde(default)]
    windows: Vec<Window>,
    #[serde(default)]
    stairs: Vec<Stair>,
    #[serde(default)]
    furniture: Vec<Furniture>,
    #[serde(default)]
    rooms: Vec<Room>,
    #[serde(default)]
    entries: Vec<Entry>,
}

#[derive(Deserialize, Clone)]
struct Door {
    /// Hinge point on the wall centreline.
    at: [f64; 2],
    w: f64,
    /// Direction from the hinge along the wall.
    run: Dir,
    /// The side the leaf opens to.
    swing: Option<Dir>,
    /// "opening" has no leaf.
    style: Option<String>,
}

impl Door {
    fn is_opening(&self) -> bool {
        self.style.as_deref() == Some("opening")
    }
}

#[derive(Deserialize, Clone)]
struct Window {
    at: [f64; 2],
    w: f64,
    run: Dir,
}

/// Two flights with a half landing between them.
#[derive(Deserialize, Clone)]
struct Stair {
    rect: Rect,
    /// The way up, on the first flight.
    dir: Dir,
    /// Steps in each flight.
    steps: u32,
    /// The first flight is on the left of `dir` instead of the right.
    #[serde(default)]
    left: bool,
    label: String,
}

#[derive(Deserialize, Clone)]
struct Furniture {
    kind: String,
    rect: Rect,
    /// The side that is the piece's back (against the wall).
    side: Option<Dir>,
    /// Chairs on each side of a table.
    seats: Option<u32>,
}

#[derive(Deserialize, Clone)]
struct Room {
    name: String,
    rect: Option<Rect>,
    #[serde(default)]
    rects: Vec<Rect>,
    /// Label position, if not the centre of the first rectangle.
    at: Option<[f64; 2]>,
    floor: Option<String>,
    style: Option<String>,
    /// Listed, but not counted inside.
    #[serde(default)]
    outdoor: bool,
    area: Option<f64>,
}

impl Room {
    fn all_rects(&self) -> impl Iterator<Item = Rect> {
        self.rect.into_iter().chain(self.rects.iter().copied())
    }
    fn area(&self) -> f64 {
        self.area.unwrap_or_else(|| self.all_rects().map(|r| r[2] * r[3]).sum::<f64>() / 1e6)
    }
    fn label_at(&self) -> [f64; 2] {
        self.at.unwrap_or_else(|| self.all_rects().next().map_or([0.0; 2], |r| [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]))
    }
}

#[derive(Deserialize, Clone)]
struct Entry {
    at: [f64; 2],
    /// Direction of walking in.
    dir: Dir,
}

pub fn load(name: &str) -> Result<Plan, String> {
    let path = format!("content/plans/{name}.toml");
    let text = fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    let plan: Plan = toml::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    if plan.level.is_empty() {
        return Err(format!("{path}: a plan needs at least one [[level]]"));
    }
    for l in &plan.level {
        for (a, b) in l.segs(&plan).iter().map(|s| (s.a, s.b)) {
            if a[0] != b[0] && a[1] != b[1] {
                return Err(format!("{path}: {}: walls run along x or y, not {a:?} to {b:?}", l.name));
            }
        }
    }
    Ok(plan)
}

// ----------------------------------------------------------------- walls ---

#[derive(Clone, Copy)]
struct Seg {
    a: [f64; 2],
    b: [f64; 2],
    t: f64,
    outer: bool,
}

impl Seg {
    fn horizontal(&self) -> bool {
        self.a[1] == self.b[1]
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Fill {
    Glass,
    Leaf,
    Open,
}

/// A gap in a wall: from–to along the wall (mm), bottom and top (m).
#[derive(Clone, Copy, Debug)]
struct Gap {
    from: f64,
    to: f64,
    sill: f64,
    head: f64,
    fill: Fill,
}

fn window_sill(w: f64) -> f64 {
    // Wide windows are garden glazing.
    if w >= 2700.0 { 0.1 } else { 0.9 }
}

impl Level {
    fn segs(&self, plan: &Plan) -> Vec<Seg> {
        let n = self.outline.len();
        let outer = (0..n).map(|i| Seg { a: self.outline[i], b: self.outline[(i + 1) % n], t: plan.wall, outer: true });
        let inner = self.partitions.iter().map(|p| Seg { a: [p[0], p[1]], b: [p[2], p[3]], t: plan.partition, outer: false });
        outer.chain(inner).collect()
    }

    /// Bounding box of the wall centrelines.
    fn bounds(&self) -> Rect {
        self.outline.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])])
    }

    /// The openings in a wall, in order.
    fn gaps(&self, seg: &Seg) -> Vec<Gap> {
        let (k, line) = if seg.horizontal() { (0, seg.a[1]) } else { (1, seg.a[0]) };
        let (from, to) = (seg.a[k].min(seg.b[k]), seg.a[k].max(seg.b[k]));
        let mut gaps = Vec::new();
        let mut add = |at: [f64; 2], run: Dir, w: f64, sill: f64, head: f64, fill: Fill| {
            let (dx, dy) = run.v();
            if (dx != 0.0) != seg.horizontal() || (at[1 - k] - line).abs() >= 1.0 {
                return;
            }
            let end = at[k] + (dx + dy) * w;
            let g = Gap { from: at[k].min(end).max(from), to: at[k].max(end).min(to), sill, head, fill };
            if g.to - g.from > 1.0 {
                gaps.push(g);
            }
        };
        for d in &self.doors {
            if d.is_opening() {
                add(d.at, d.run, d.w, 0.0, WINDOW_HEAD, Fill::Open);
            } else {
                add(d.at, d.run, d.w, 0.0, DOOR_HEAD, Fill::Leaf);
            }
        }
        for w in &self.windows {
            add(w.at, w.run, w.w, window_sill(w.w), WINDOW_HEAD, Fill::Glass);
        }
        gaps.sort_by(|a, b| a.from.total_cmp(&b.from));
        gaps
    }

    /// Thickness of the wall an opening sits in.
    fn thickness_at(&self, plan: &Plan, at: [f64; 2], run: Dir) -> f64 {
        let k = if matches!(run, Dir::E | Dir::W) { 1 } else { 0 };
        let outer = self.segs(plan).iter().any(|s| s.outer && s.a[k] == s.b[k] && s.a[k] == at[k]);
        if outer { plan.wall } else { plan.partition }
    }
}

// ----------------------------------------------------------- translation ---

/// The drawings' words in one language. English needs no translation.
pub struct Dict(Option<BTreeMap<String, String>>);

impl Dict {
    pub fn load(english: bool) -> Result<Dict, String> {
        if english {
            return Ok(Dict(None));
        }
        let path = "content/plans/words.toml";
        let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        toml::from_str(&text).map(|m| Dict(Some(m))).map_err(|e| format!("{path}: {e}"))
    }

    fn find(&self, s: &str) -> Option<String> {
        let Some(words) = &self.0 else { return Some(s.into()) };
        if let Some(w) = words.get(s) {
            return Some(w.clone());
        }
        let (head, n) = s.rsplit_once(' ')?;
        (n.bytes().all(|c| c.is_ascii_digit())).then(|| words.get(head).map(|w| format!("{w} {n}")))?
    }

    pub fn t(&self, s: &str) -> String {
        self.find(s).unwrap_or_else(|| s.into())
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn area_text(a: f64) -> String {
    format!("{a:.1}\u{a0}m²")
}

// --------------------------------------------------------------- drawing ---

/// Millimetres → drawing units, which are the units of the SVG's viewBox.
struct Pen {
    s: f64,
    ox: f64,
    oy: f64,
    /// Size of the lettering.
    k: f64,
}

impl Pen {
    fn x(&self, v: f64) -> f64 {
        self.ox + v * self.s
    }
    fn y(&self, v: f64) -> f64 {
        self.oy + v * self.s
    }
    fn l(&self, v: f64) -> f64 {
        v * self.s
    }
    fn rect(&self, r: Rect) -> Rect {
        [self.x(r[0]), self.y(r[1]), self.l(r[2]), self.l(r[3])]
    }
}

pub const WIDTH: f64 = 1000.0;

/// Ink as SVG, and the washes that lie over it.
pub struct Drawing {
    pub svg: String,
    pub paint: Paper,
}

pub fn levels(plan: &Plan) -> usize {
    plan.level.len()
}

pub fn level_name(plan: &Plan, i: usize, d: &Dict) -> String {
    d.t(&plan.level[i].name)
}

/// The plan of level `i`. All levels share a scale, so they can be compared.
pub fn draw(plan: &Plan, i: usize, d: &Dict) -> Drawing {
    let lv = &plan.level[i];
    let g = plan.garden;
    let left = 62.0;
    let s = (WIDTH - left - 6.0) / (g[2] - g[0]);
    let ground = i == 0;
    let (top, bottom) = if ground { (g[1], g[3]) } else { (-700.0, lv.bounds()[3] + 700.0) };
    let p = Pen { s, ox: left - g[0] * s, oy: 52.0 - top * s, k: 1.12 };
    let height = ((bottom - top) * s + 52.0 + 40.0).round();
    let mut o = String::new();
    let mut c = Paper::new(WIDTH, height);
    let _ = write!(
        o,
        r##"<svg viewBox="0 0 {WIDTH} {height}" role="img" aria-label="{}" xmlns="http://www.w3.org/2000/svg">"##,
        esc(&format!("{}, {}", d.t("Floor plan"), d.t(&lv.name).to_lowercase()))
    );
    for (id, w, h) in [("tile", 600.0, 600.0), ("timber", 0.0, 300.0)] {
        let (w, h) = (if w > 0.0 { p.l(w) } else { 40.0 }, p.l(h));
        let v = if id == "tile" { format!("M0 0V{h:.2}") } else { String::new() };
        let _ = write!(o, r##"<pattern id="{id}{i}" width="{w:.2}" height="{h:.2}" patternUnits="userSpaceOnUse"><path class="fl" d="M0 0H{w:.2}{v}"/></pattern>"##);
    }
    let seed = 40 * (i as u32 + 1);

    if ground {
        let q = [g[0], g[1], g[2] - g[0], g[3] - g[1]];
        c.rect(p.rect(q), WATER, 0.42, seed, 14.0);
        let b = lv.bounds();
        c.clear(p.rect([b[0], b[1], b[2] - b[0], b[3] - b[1]]));
        if let Some(k) = plan.deck {
            let q = p.rect([k[0], k[1], k[2] - k[0], k[3] - k[1]]);
            c.clear(q);
            c.rect(q, BLUSH, 0.45, seed + 1, 2.0);
            rect(&mut o, "th", q, Some(&format!("timber{i}")));
        }
        for (n, t) in plan.trees.iter().enumerate() {
            let (x, y, r) = (p.x(t[0]), p.y(t[1]), p.l(t[2]));
            c.disc([x, y, r], WATER, 0.95, seed + 30 + n as u32, 3.0);
            let _ = write!(o, r#"<circle class="th" cx="{x:.1}" cy="{y:.1}" r="{r:.1}"/><circle class="th" cx="{x:.1}" cy="{y:.1}" r="{:.1}"/><circle class="inkf" cx="{x:.1}" cy="{y:.1}" r="1.6"/>"#, r * 0.6);
        }
    }

    // Floors: blush to live in, water where it is wet, faint ink outdoors.
    for (n, r) in lv.rooms.iter().enumerate() {
        let (colour, strength) = match r.floor.as_deref() {
            Some("water") => (WATER, 1.25),
            Some("tile") => (WATER, 0.8),
            _ if r.outdoor => (INK, 0.13),
            _ => (BLUSH, [0.75, 0.5, 0.62][n % 3]),
        };
        for q in r.all_rects() {
            let q = p.rect(q);
            if let Some(f @ ("tile" | "timber")) = r.floor.as_deref() {
                rect(&mut o, "", q, Some(&format!("{f}{i}")));
            }
            if r.floor.as_deref() == Some("water") {
                c.clear(q);
                rect(&mut o, "f", q, None);
            }
        }
        let inset: Vec<Rect> = r.all_rects().map(|q| p.rect(q)).map(|q| [q[0] + 1.5, q[1] + 1.5, q[2] - 3.0, q[3] - 3.0]).collect();
        c.rects(&inset, colour, strength, seed + 10 + n as u32, 1.6);
    }

    // Walls: an ink outline under red poché. Each layer is drawn whole, so
    // the corners merge.
    let segs = lv.segs(plan);
    for (class, grow) in [("wo", 1.4), ("wi", -1.0)] {
        let _ = write!(o, r#"<g class="{class}">"#);
        for g in &segs {
            let _ = write!(
                o,
                r#"<line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke-width="{:.2}"/>"#,
                p.x(g.a[0]), p.y(g.a[1]), p.x(g.b[0]), p.y(g.b[1]), p.l(g.t) + grow
            );
        }
        o.push_str("</g>");
    }
    for x in &lv.doors {
        door(&mut o, &p, x, lv.thickness_at(plan, x.at, x.run));
    }
    for x in &lv.windows {
        window(&mut o, &p, x, lv.thickness_at(plan, x.at, x.run));
    }
    for st in &lv.stairs {
        c.clear(p.rect(st.rect));
        stair(&mut o, &p, st, &d.t(&st.label));
    }
    for f in &lv.furniture {
        let side = f.side.unwrap_or(Dir::N);
        let q = p.rect(f.rect);
        c.clear(q);
        let (w, h) = if matches!(side, Dir::N | Dir::S) { (q[2], q[3]) } else { (q[3], q[2]) };
        let _ = write!(o, r#"<g transform="translate({:.1} {:.1}) rotate({})">"#, q[0] + q[2] / 2.0, q[1] + q[3] / 2.0, side.angle());
        symbol(&mut o, &f.kind, w, h, s, f.seats);
        o.push_str("</g>");
    }
    for e in &lv.entries {
        let (x, y) = (p.x(e.at[0]), p.y(e.at[1]));
        let _ = write!(o, r#"<path class="acf" transform="translate({x:.1} {y:.1}) rotate({})" d="M0 -5L6 6H-6Z"/>"#, e.dir.angle());
    }
    for r in lv.rooms.iter().filter(|r| r.style.as_deref() != Some("none")) {
        let [x, y] = r.label_at();
        let (x, y) = (p.x(x), p.y(y));
        // Long names in small rooms take two lines.
        let name = d.t(&r.name);
        let width = r.all_rects().next().map_or(0.0, |q| p.l(q[2]));
        let words: Vec<&str> = name.split(' ').collect();
        let lines: Vec<String> =
            if words.len() > 1 && name.chars().count() as f64 * 5.4 * p.k > width { vec![words[0].into(), words[1..].join(" ")] } else { vec![name.clone()] };
        let first = y - (lines.len() - 1) as f64 * 9.0 * p.k;
        for (n, l) in lines.iter().enumerate() {
            let _ = write!(o, r#"<text class="lbl rn" x="{x:.1}" y="{:.1}" text-anchor="middle" font-size="{:.1}">{}</text>"#, first + n as f64 * 9.0 * p.k, 9.0 * p.k, esc(l));
        }
        let _ = write!(o, r#"<text class="lbl" x="{x:.1}" y="{:.1}" text-anchor="middle" font-size="{:.1}">{}</text>"#, y + 9.0 * p.k, 7.6 * p.k, area_text(r.area()));
    }

    let b = lv.bounds();
    let (dy, dx) = (30.0, 30.0);
    for w in lv.xdims.windows(2) {
        dim(&mut o, p.x(w[0]), dy, p.x(w[1]), dy, w[1] - w[0], false, 1.15);
    }
    for w in lv.ydims.windows(2) {
        dim(&mut o, dx, p.y(w[0]), dx, p.y(w[1]), w[1] - w[0], true, 1.15);
    }
    // Where section A–A is cut.
    let y = p.y(plan.section);
    for x in [p.x(b[0]) - 34.0, WIDTH - 22.0] {
        let _ = write!(o, r#"<g transform="translate({x:.1} {y:.1})"><path class="acf" d="M0 -20L8 -7H-8Z"/><circle class="f" r="9"/><text y="3.6" text-anchor="middle" font-size="10">A</text></g>"#);
    }
    if ground {
        north_arrow(&mut o, left + 14.0, height - 17.0, plan.north);
    }
    scale_bar(&mut o, s, WIDTH - 24.0, height - 26.0);
    o.push_str("</svg>");
    Drawing { svg: o, paint: c }
}

fn rect(o: &mut String, class: &str, r: Rect, pattern: Option<&str>) {
    let fill = pattern.map_or(String::new(), |id| format!(r##" fill="url(#{id})""##));
    let stroke = if class.is_empty() { r#" stroke="none""# } else { "" };
    let _ = write!(o, r#"<rect class="{class}" x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}"{fill}{stroke}/>"#, r[0], r[1], r[2], r[3]);
}

/// Half a red sun over the horizon, its ray pointing north.
fn north_arrow(o: &mut String, x: f64, y: f64, turn: f64) {
    let a = turn.to_radians();
    let _ = write!(
        o,
        r#"<g transform="translate({x:.1} {y:.1}) rotate({turn})"><path class="acf" d="M-9 0a9 9 0 0 1 18 0z"/><path d="M-13 0H13M0 -9V-15"/></g><text x="{:.1}" y="{:.1}" text-anchor="middle" font-size="9">N</text>"#,
        x + 20.0 * a.sin(),
        y - 20.0 * a.cos() + 3.0
    );
}

/// The rooms of all levels with their areas, as an HTML table.
pub fn schedule(plan: &Plan, d: &Dict) -> String {
    let mut rows = String::new();
    let mut total = 0.0;
    for lv in &plan.level {
        let _ = write!(rows, r#"<tr class="lv"><th colspan="2" scope="rowgroup">{}</th></tr>"#, esc(&d.t(&lv.name)));
        for r in &lv.rooms {
            if !r.outdoor {
                total += r.area();
            }
            let _ = write!(rows, "<tr><td>{}</td><td>{}</td></tr>", esc(&d.t(&r.name)), area_text(r.area()));
        }
    }
    format!(
        r#"<table><thead><tr><th scope="col">{}</th><th scope="col">{}</th></tr></thead><tbody>{rows}</tbody><tfoot><tr><td>{}</td><td>{}</td></tr></tfoot></table>"#,
        d.t("Room"),
        d.t("Area"),
        d.t("Net area inside"),
        area_text(total)
    )
}

/// A dimension line with tick marks; `vertical` writes the text sideways.
#[allow(clippy::too_many_arguments)]
fn dim(o: &mut String, x1: f64, y1: f64, x2: f64, y2: f64, mm: f64, vertical: bool, k: f64) {
    let t = 3.0;
    let _ = write!(
        o,
        r#"<g class="dm"><line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}"/>"#,
        x1 - if vertical { 0.0 } else { 6.0 },
        y1 - if vertical { 6.0 } else { 0.0 },
        x2 + if vertical { 0.0 } else { 6.0 },
        y2 + if vertical { 6.0 } else { 0.0 }
    );
    for (x, y) in [(x1, y1), (x2, y2)] {
        let _ = write!(o, r#"<line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}"/>"#, x - t, y + t, x + t, y - t);
        if vertical {
            let _ = write!(o, r#"<line x1="{:.1}" y1="{y:.1}" x2="{:.1}" y2="{y:.1}"/>"#, x - 5.0, x + 5.0);
        } else {
            let _ = write!(o, r#"<line x1="{x:.1}" y1="{:.1}" x2="{x:.1}" y2="{:.1}"/>"#, y - 5.0, y + 5.0);
        }
    }
    o.push_str("</g>");
    let label = format!("{:.2}", mm.max(0.0) / 1000.0);
    let fs = 6.6 * k.min(1.3);
    if vertical {
        let (x, y) = (x1 - 4.0, (y1 + y2) / 2.0);
        let _ = write!(o, r#"<text class="dt" transform="translate({x:.1} {y:.1}) rotate(-90)" text-anchor="middle" font-size="{fs:.1}">{label}</text>"#);
    } else {
        let _ = write!(o, r#"<text class="dt" x="{:.1}" y="{:.1}" text-anchor="middle" font-size="{fs:.1}">{label}</text>"#, (x1 + x2) / 2.0, y1 - 4.0);
    }
}

fn window(o: &mut String, p: &Pen, win: &Window, t: f64) {
    let (rx, ry) = win.run.v();
    let (nx, ny) = (-ry, rx);
    let (hx, hy) = (p.x(win.at[0]), p.y(win.at[1]));
    let w = p.l(win.w);
    let th = p.l(t);
    let (ax, ay) = (hx - nx * th / 2.0, hy - ny * th / 2.0);
    let (bx, by) = (hx + rx * w + nx * th / 2.0, hy + ry * w + ny * th / 2.0);
    let (x, y, ww, hh) = (ax.min(bx), ay.min(by), (ax - bx).abs(), (ay - by).abs());
    let _ = write!(o, r#"<rect class="cut" x="{x:.1}" y="{y:.1}" width="{ww:.1}" height="{hh:.1}"/><rect class="th" x="{x:.1}" y="{y:.1}" width="{ww:.1}" height="{hh:.1}"/>"#);
    for off in [-0.12, 0.12] {
        let _ = write!(
            o,
            r#"<line class="gl" x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}"/>"#,
            hx + nx * th * off,
            hy + ny * th * off,
            hx + rx * w + nx * th * off,
            hy + ry * w + ny * th * off
        );
    }
}

fn arrowhead(o: &mut String, x: f64, y: f64, dx: f64, dy: f64) {
    let a = 4.0;
    let (nx, ny) = (-dy, dx);
    let _ = write!(
        o,
        r#"<path class="inkf" d="M{x:.1} {y:.1}L{:.1} {:.1}L{:.1} {:.1}Z"/>"#,
        x - dx * a * 1.6 + nx * a * 0.7,
        y - dy * a * 1.6 + ny * a * 0.7,
        x - dx * a * 1.6 - nx * a * 0.7,
        y - dy * a * 1.6 - ny * a * 0.7
    );
}

/// Draws a piece of furniture centred on the origin, `w`×`h` pixels, its
/// back towards -y. `s` converts millimetres to pixels.
fn symbol(o: &mut String, kind: &str, w: f64, h: f64, s: f64, seats: Option<u32>) {
    let (x0, y0) = (-w / 2.0, -h / 2.0);
    let rect = |o: &mut String, x: f64, y: f64, w: f64, h: f64, rx: f64| {
        let _ = write!(o, r#"<rect class="f" x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="{rx:.1}"/>"#);
    };
    let line = |o: &mut String, x1: f64, y1: f64, x2: f64, y2: f64| {
        let _ = write!(o, r#"<line class="th" x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}"/>"#);
    };
    let (cw, cd, gap) = (450.0 * s, 420.0 * s, 70.0 * s);
    let chair = |o: &mut String, x: f64, y: f64, rot: f64| {
        let _ = write!(
            o,
            r#"<g transform="translate({x:.1} {y:.1}) rotate({rot:.0})"><rect class="f" x="{:.1}" y="{:.1}" width="{cw:.1}" height="{cd:.1}" rx="1"/><line class="th" x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}"/></g>"#,
            -cw / 2.0,
            -cd / 2.0,
            -cw / 2.0,
            -cd / 2.0 + cd * 0.22,
            cw / 2.0,
            -cd / 2.0 + cd * 0.22
        );
    };
    match kind {
        "bed" => {
            rect(o, x0, y0, w, h, 1.0);
            let n = if w > 1300.0 * s { 2.0 } else { 1.0 };
            let m = w * 0.06;
            let pw = (w - m * (n + 1.0)) / n;
            for i in 0..(n as u32) {
                rect(o, x0 + m + f64::from(i) * (pw + m), y0 + h * 0.04, pw, h * 0.13, 1.5);
            }
            line(o, x0, y0 + h * 0.3, x0 + w, y0 + h * 0.3);
            line(o, x0 + w * 0.62, y0 + h * 0.3, x0 + w, y0 + h * 0.42);
        }
        "sofa" => {
            rect(o, x0, y0, w, h, 1.5);
            let arm = (200.0 * s).min(w * 0.15);
            line(o, x0 + arm, y0 + h * 0.28, x0 + w - arm, y0 + h * 0.28);
            line(o, x0 + arm, y0 + h * 0.28, x0 + arm, y0 + h);
            line(o, x0 + w - arm, y0 + h * 0.28, x0 + w - arm, y0 + h);
            let seats = ((w - 2.0 * arm) / (650.0 * s)).round().max(1.0);
            for i in 1..(seats as u32) {
                let x = x0 + arm + (w - 2.0 * arm) * f64::from(i) / seats;
                line(o, x, y0 + h * 0.28, x, y0 + h);
            }
        }
        "table" | "desk" => {
            if kind == "desk" {
                chair(o, 0.0, y0 + h + gap + cd / 2.0, 180.0);
            } else {
                let horizontal = w >= h;
                let len = if horizontal { w } else { h };
                let n = seats.unwrap_or_else(|| (len / (650.0 * s)).floor().max(1.0) as u32);
                for i in 0..n {
                    let t = -len / 2.0 + len * (f64::from(i) + 0.5) / f64::from(n);
                    if horizontal {
                        chair(o, t, y0 - gap - cd / 2.0, 0.0);
                        chair(o, t, -y0 + gap + cd / 2.0, 180.0);
                    } else {
                        chair(o, x0 - gap - cd / 2.0, t, 270.0);
                        chair(o, -x0 + gap + cd / 2.0, t, 90.0);
                    }
                }
            }
            rect(o, x0, y0, w, h, 0.5);
        }
        "wc" => {
            rect(o, x0, y0, w, h * 0.28, 1.0);
            let _ = write!(o, r#"<ellipse class="f" cx="0" cy="{:.1}" rx="{:.1}" ry="{:.1}"/>"#, y0 + h * 0.64, w * 0.4, h * 0.36);
        }
        "basin" => {
            rect(o, x0, y0, w, h, 2.0);
            let _ = write!(o, r#"<ellipse class="f" cx="0" cy="{:.1}" rx="{:.1}" ry="{:.1}"/><circle class="inkf" cx="0" cy="{:.1}" r="0.9"/>"#, h * 0.06, w * 0.34, h * 0.3, y0 + h * 0.13);
        }
        "shower" => {
            rect(o, x0, y0, w, h, 0.5);
            line(o, x0, y0, x0 + w, y0 + h);
            line(o, x0 + w, y0, x0, y0 + h);
            let _ = write!(o, r#"<circle class="f" cx="0" cy="0" r="2"/>"#);
        }
        "sink" => {
            rect(o, x0, y0, w, h, 1.0);
            let m = w * 0.06;
            let bw = (w - 3.0 * m) / 2.0;
            rect(o, x0 + m, y0 + h * 0.2, bw, h * 0.7, 1.5);
            rect(o, x0 + 2.0 * m + bw, y0 + h * 0.2, bw, h * 0.7, 1.5);
        }
        "hob" => {
            rect(o, x0, y0, w, h, 0.5);
            let r = (w.min(h) / 2.0) * 0.32;
            for (fx, fy) in [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)] {
                let _ = write!(o, r#"<circle class="th" cx="{:.1}" cy="{:.1}" r="{r:.1}"/>"#, w * fx, h * fy);
            }
        }
        "counter" => {
            rect(o, x0, y0, w, h, 0.0);
            let _ = write!(o, r#"<line class="hid" x1="{x0:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}"/>"#, y0 + h * 0.6, -x0, y0 + h * 0.6);
        }
        _ => rect(o, x0, y0, w, h, 0.0),
    }
}

/// A bar of five segments, right-aligned at `right`.
fn scale_bar(o: &mut String, s: f64, right: f64, y: f64) {
    let step_m = [1.0, 2.0, 5.0, 10.0].into_iter().find(|m| m * 1000.0 * s * 5.0 >= 90.0).unwrap_or(10.0);
    let seg = step_m * 1000.0 * s;
    let x0 = right - seg * 5.0;
    let _ = write!(o, r#"<g class="sb">"#);
    for i in 0..5 {
        let x = x0 + seg * f64::from(i);
        let cls = if i % 2 == 0 { "inkf" } else { "f" };
        let _ = write!(o, r#"<rect class="{cls} th" x="{x:.1}" y="{y:.1}" width="{seg:.1}" height="4"/>"#);
    }
    o.push_str("</g>");
    for i in [0, 1, 5] {
        let x = x0 + seg * f64::from(i);
        let v = step_m * f64::from(i);
        let t = if i == 5 { format!("{v} m") } else { format!("{v}") };
        let _ = write!(o, r#"<text class="dt" x="{x:.1}" y="{:.1}" text-anchor="middle" font-size="7">{t}</text>"#, y + 15.0);
    }
}

fn door(o: &mut String, p: &Pen, d: &Door, t: f64) {
    let (rx, ry) = d.run.v();
    // The swing side defaults to the right of the run.
    let (sx, sy) = d.swing.map_or((-ry, rx), Dir::v);
    let (hx, hy) = (p.x(d.at[0]), p.y(d.at[1]));
    let w = p.l(d.w);
    let th = p.l(t) + 0.6;
    // Cut the wall.
    let (ax, ay) = (hx - sx * th / 2.0, hy - sy * th / 2.0);
    let (bx, by) = (hx + rx * w + sx * th / 2.0, hy + ry * w + sy * th / 2.0);
    let _ = write!(
        o,
        r#"<rect class="cut" x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}"/>"#,
        ax.min(bx),
        ay.min(by),
        (ax - bx).abs(),
        (ay - by).abs()
    );
    // Jambs.
    for (jx, jy) in [(hx, hy), (hx + rx * w, hy + ry * w)] {
        let _ = write!(
            o,
            r#"<line class="th" x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}"/>"#,
            jx - sx * th / 2.0,
            jy - sy * th / 2.0,
            jx + sx * th / 2.0,
            jy + sy * th / 2.0
        );
    }
    let face = th / 2.0;
    let leaf = |o: &mut String, hx: f64, hy: f64, rx: f64, ry: f64, w: f64| {
        let (fx, fy) = (hx + sx * face, hy + sy * face);
        let (ox, oy) = (fx + sx * w, fy + sy * w);
        let (cx, cy) = (fx + rx * w, fy + ry * w);
        let sweep = if sx * ry - sy * rx > 0.0 { 1 } else { 0 };
        let _ = write!(
            o,
            r#"<line class="leaf" x1="{fx:.1}" y1="{fy:.1}" x2="{ox:.1}" y2="{oy:.1}"/><path class="arc" d="M{ox:.1} {oy:.1}A{w:.1} {w:.1} 0 0 {sweep} {cx:.1} {cy:.1}"/>"#
        );
    };
    if !d.is_opening() {
        leaf(o, hx, hy, rx, ry, w);
    }
}

fn stair(o: &mut String, p: &Pen, st: &Stair, label: &str) {
    let r = st.rect;
    let (cx, cy) = (p.x(r[0] + r[2] / 2.0), p.y(r[1] + r[3] / 2.0));
    // Local frame: going up is towards -y.
    let (w, h) = match st.dir {
        Dir::N | Dir::S => (p.l(r[2]), p.l(r[3])),
        _ => (p.l(r[3]), p.l(r[2])),
    };
    let ang = st.dir.angle();
    let n = st.steps.max(2) as f64;
    let mut g = String::new();
    let _ = write!(g, r#"<rect class="f" x="{:.1}" y="{:.1}" width="{w:.1}" height="{h:.1}"/>"#, -w / 2.0, -h / 2.0);
    let land = w / 2.0;
    let run = h - land;
    let side = if st.left { -1.0 } else { 1.0 };
    let (c1, c2) = (side * w / 4.0, -side * w / 4.0);
    let step = run / n;
    for i in 1..(n as u32) {
        let y = h / 2.0 - step * f64::from(i);
        let _ = write!(g, r#"<line class="th" x1="{:.1}" y1="{y:.1}" x2="{:.1}" y2="{y:.1}"/>"#, -w / 2.0, w / 2.0);
    }
    let ly = -h / 2.0 + land;
    let _ = write!(
        g,
        r#"<line class="th" x1="{:.1}" y1="{ly:.1}" x2="{:.1}" y2="{ly:.1}"/><line x1="0" y1="{ly:.1}" x2="0" y2="{:.1}" stroke-width="1.4"/>"#,
        -w / 2.0,
        w / 2.0,
        h / 2.0
    );
    let my = -h / 2.0 + land / 2.0;
    let (y0, y3) = (h / 2.0 - step / 2.0, h / 2.0 - step);
    let _ = write!(g, r#"<path class="th" d="M{c1:.1} {y0:.1}V{my:.1}H{c2:.1}V{y3:.1}"/><circle class="inkf" cx="{c1:.1}" cy="{y0:.1}" r="1.6"/>"#);
    arrowhead(&mut g, c2, y3, 0.0, 1.0);
    // Where the label goes, in the local frame.
    let start = (c1, y0 - 10.0);
    let _ = write!(o, r#"<g class="st" transform="translate({cx:.1} {cy:.1}) rotate({ang})">{g}</g>"#);
    let (sa, ca) = (ang.to_radians().sin(), ang.to_radians().cos());
    let (lx, ly) = (cx + start.0 * ca - start.1 * sa, cy + start.0 * sa + start.1 * ca);
    let _ = write!(
        o,
        r#"<text class="lbl dt" x="{lx:.1}" y="{:.1}" text-anchor="middle" font-size="8">{}</text>"#,
        ly + 1.0,
        esc(label)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plans() -> Vec<(String, Plan)> {
        fs::read_dir("content/plans")
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "toml") && !p.ends_with("words.toml"))
            .map(|p| p.file_stem().unwrap().to_str().unwrap().to_string())
            .map(|n| (n.clone(), load(&n).unwrap()))
            .collect()
    }

    #[test]
    fn every_word_has_a_translation() {
        let d = Dict::load(false).unwrap();
        for (name, p) in plans() {
            for l in &p.level {
                let words = l.rooms.iter().map(|r| &r.name).chain(l.stairs.iter().map(|s| &s.label)).chain([&l.name]);
                for w in words {
                    assert!(d.find(w).is_some(), "{name}: {w:?} is missing in words.toml");
                }
            }
        }
        assert_eq!(d.t("Bath 2"), "Baño 2");
        assert_eq!(Dict::load(true).unwrap().t("Bath 2"), "Bath 2");
    }

    /// Rooms are measured to the wall centrelines, so on each level they fill
    /// the outline, give or take what the stair takes.
    #[test]
    fn rooms_fill_their_level() {
        for (name, p) in plans() {
            for l in &p.level {
                let b = l.bounds();
                let outline = (b[2] - b[0]) * (b[3] - b[1]) / 1e6;
                let rooms: f64 = l.rooms.iter().filter(|r| !r.outdoor).map(Room::area).sum();
                let stair = 2.2 * 2.9;
                assert!((outline - rooms - stair).abs() < 0.1, "{name}, {}: {outline} m² of outline, {rooms} m² of rooms", l.name);
            }
        }
    }

    /// Doors and windows sit on a wall: a slip in one number would float them.
    #[test]
    fn openings_sit_in_walls() {
        for (name, p) in plans() {
            for l in &p.level {
                let n: usize = l.segs(&p).iter().map(|s| l.gaps(s).len()).sum();
                assert!(n >= l.doors.len() + l.windows.len(), "{name}, {}: {n} gaps", l.name);
            }
        }
    }

    #[test]
    fn drawings_are_private() {
        for (name, p) in plans() {
            for en in [true, false] {
                let d = Dict::load(en).unwrap();
                let all: String = (0..levels(&p)).map(|i| draw(&p, i, &d).svg).chain(view::all(&p, &d).into_iter().map(|v| v.svg)).collect();
                assert!(!all.contains("NaN"), "{name}");
                for word in ["Lote", "Calle ", "FOS", "FOT", "L.R."] {
                    assert!(!all.contains(word), "{name} shows {word}");
                }
            }
        }
    }
}
