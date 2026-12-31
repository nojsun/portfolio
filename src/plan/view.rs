//! The building seen straight on, looking up the sheet: section A–A, cut
//! along the plan's `section`, and the street elevation, from outside. Things
//! are drawn from the farthest to the nearest, each hiding what is behind it.

use super::*;
use crate::{
    model::Paint,
    plan::solid::{Part, furniture},
    wash::{RED, Rgb},
};

/// Something to draw, `depth` millimetres up the sheet from the viewer.
struct Seen<'a> {
    depth: f64,
    /// Floor it stands on, in metres.
    base: f64,
    what: What<'a>,
}

enum What<'a> {
    Wall { lv: &'a Level, seg: Seg, top: f64 },
    /// The glass around a terrace.
    Railing { from: f64, to: f64 },
    Part(Part),
    Tree { x: f64, r: f64 },
    Person { x: f64 },
}

/// The section, then the elevation.
pub fn all(plan: &Plan, d: &Dict) -> Vec<Drawing> {
    vec![look(plan, true, d), look(plan, false, d)]
}

fn look(plan: &Plan, cut: bool, d: &Dict) -> Drawing {
    let g = plan.garden;
    let s = (WIDTH - 60.0) / (g[2] - g[0]);
    let m = s * 1000.0;
    let from = if cut { plan.section } else { g[3] };
    let top = plan.level.len() as f64 * STOREY + PARAPET;
    let ground = ((top + 0.9) * m).round();
    let height = ground + if cut { 1.0 * m + 26.0 } else { 30.0 };
    let p = Pen { s, ox: 4.0 - g[0] * s, oy: 0.0, k: 1.0 };
    let y = |h: f64| ground - h * m;
    let mut o = String::new();
    let mut c = Paper::new(WIDTH, height);
    let _ = write!(
        o,
        r##"<svg viewBox="0 0 {WIDTH} {height}" role="img" aria-label="{}" xmlns="http://www.w3.org/2000/svg">"##,
        if cut { format!("{} A–A", d.t("Section")) } else { d.t("Street elevation") }
    );
    // The sun and the ground.
    let sun = if cut { 20600.0 } else { 16700.0 };
    c.disc([p.x(sun), y(5.1), 1.75 * m], RED, 0.9, if cut { 3 } else { 4 }, 3.0);
    c.rect([p.x(g[0]), ground + 1.0, p.l(g[2] - g[0]), if cut { 0.75 * m } else { 14.0 }], INK, 0.2, 7, 4.0);

    let mut seen: Vec<Seen> = Vec::new();
    for (i, lv) in plan.level.iter().enumerate() {
        let base = i as f64 * STOREY;
        for seg in lv.segs(plan).into_iter().filter(Seg::horizontal) {
            let top = match (seg.outer, i + 1 == plan.level.len()) {
                (true, true) => STOREY + PARAPET,
                (true, false) => STOREY,
                _ => CLEAR,
            };
            seen.push(Seen { depth: from - seg.a[1] - seg.t / 2.0, base, what: What::Wall { lv, seg, top } });
        }
        for f in &lv.furniture {
            for part in furniture(f) {
                seen.push(Seen { depth: from - part.r[3], base, what: What::Part(part) });
            }
        }
        for r in lv.rooms.iter().filter(|r| r.outdoor && r.floor.as_deref() != Some("water")).flat_map(Room::all_rects) {
            for far in [r[1], r[1] + r[3]] {
                seen.push(Seen { depth: from - far - 140.0, base, what: What::Railing { from: r[0] + 150.0, to: r[0] + r[2] + 150.0 } });
            }
        }
    }
    let hidden = |t: &[f64; 3]| plan.trees.iter().any(|o| o[1] > t[1] && o[1] < from && (o[0] - t[0]).abs() < 500.0);
    for t in plan.trees.iter().filter(|t| !hidden(t)) {
        seen.push(Seen { depth: from - t[1], base: 0.0, what: What::Tree { x: t[0], r: t[2] / 1000.0 } });
    }
    for q in &plan.people {
        seen.push(Seen { depth: from - q[1], base: 0.0, what: What::Person { x: q[0] } });
    }
    // Furniture that the section runs through is drawn whole.
    seen.retain(|s| s.depth > 0.0 || matches!(&s.what, What::Part(q) if from - q.r[1] > 0.0));
    seen.sort_by(|a, b| b.depth.total_cmp(&a.depth));

    for (n, s) in seen.iter().enumerate() {
        let seed = 100 + n as u32;
        let at = |x0: f64, x1: f64, h0: f64, h1: f64| [p.x(x0), y(s.base + h1), p.l(x1 - x0), (h1 - h0) * m];
        match &s.what {
            What::Wall { lv, seg, top } => {
                let (a, b) = (seg.a[0].min(seg.b[0]), seg.a[0].max(seg.b[0]));
                let e = seg.t / 2.0;
                let q = at(a - e, b + e, 0.0, *top);
                block(&mut o, &mut c, q, BLUSH, if cut { 0.55 } else { 0.42 }, seed);
                if seg.outer && *top > STOREY {
                    line(&mut o, "th", [q[0], y(s.base + STOREY), q[0] + q[2], y(s.base + STOREY)]);
                }
                for g in lv.gaps(seg) {
                    let q = at(g.from, g.to, g.sill, g.head);
                    match g.fill {
                        Fill::Glass => {
                            block(&mut o, &mut c, q, WATER, 0.95, seed + 1000);
                            rect(&mut o, "th", [q[0] + 1.5, q[1] + 1.5, q[2] - 3.0, q[3] - 3.0], None);
                            let panes = ((g.to - g.from) / 1100.0).round().max(1.0);
                            for i in 1..panes as u32 {
                                let x = q[0] + q[2] * f64::from(i) / panes;
                                line(&mut o, "th", [x, q[1], x, q[1] + q[3]]);
                            }
                        }
                        Fill::Leaf => {
                            block(&mut o, &mut c, q, if seg.outer { RED } else { BLUSH }, 0.95, seed + 1000);
                            let _ = write!(o, r#"<circle class="th" cx="{:.1}" cy="{:.1}" r="1.2"/>"#, q[0] + q[2] - 4.0, q[1] + q[3] * 0.52);
                        }
                        Fill::Open => {
                            block(&mut o, &mut c, q, INK, 0.16, seed + 1000);
                        }
                    }
                }
            }
            What::Railing { from, to } => {
                let q = at(*from, *to, 0.0, RAILING);
                let _ = write!(o, r#"<rect class="th" x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}"/>"#, q[0], q[1], q[2], q[3]);
                c.rect(q, WATER, 0.35, seed, 0.6);
            }
            What::Part(q) => {
                let (colour, k) = match q.paint {
                    Paint::Water => (WATER, 0.9),
                    Paint::White => (BLUSH, 0.15),
                    _ => (BLUSH, 0.9),
                };
                block(&mut o, &mut c, at(q.r[0], q.r[2], q.y0, q.y1), colour, k, seed);
            }
            What::Tree { x, r } => {
                let (x, r) = (p.x(*x), r * m);
                let top = y(1.7) - r * 1.35;
                c.disc([x, top, r * 1.2], WATER, 1.05, seed, 5.0);
                let _ = write!(
                    o,
                    r#"<path class="th" d="M{x:.1} {ground:.1}V{top:.1}M{x:.1} {:.1}l{:.1} {:.1}M{x:.1} {:.1}l{:.1} {:.1}"/><ellipse class="th" cx="{x:.1}" cy="{top:.1}" rx="{r:.1}" ry="{:.1}"/>"#,
                    top + r * 0.8, r * 0.5, -r * 0.5, top + r * 0.4, -r * 0.45, -r * 0.5, r * 1.3
                );
            }
            What::Person { x } => {
                let h = m * 1.7 / 100.0;
                let _ = write!(o, r#"<g transform="translate({:.1} {ground:.1}) scale({h:.3})"><path class="person" d="M-10 0L-7 -46L-9 -84H9L7 -46L10 0ZM0 -4V-44"/><circle class="person" cy="-93" r="7"/></g>"#, p.x(*x));
            }
        }
    }

    let level = |o: &mut String, h: f64| {
        let (x, v) = (WIDTH - 44.0, y(h));
        let sign = if h == 0.0 { "±" } else { "+" };
        let _ = write!(o, r#"<path class="th" d="M{:.1} {v:.1}H{:.1}"/><path class="acf" d="M{x:.1} {v:.1}l-4 -7h8z"/><text x="{:.1}" y="{:.1}" font-size="10">{sign}{h:.2}</text>"#, x - 12.0, WIDTH - 4.0, x + 8.0, v - 3.5);
    };
    if cut {
        section(&mut o, &mut c, plan, &p, &y, m);
        // Room names go under the building, for the lowest level.
        for r in &plan.level[0].rooms {
            let Some(q) = r.all_rects().find(|q| q[1] < plan.section && plan.section < q[1] + q[3]) else { continue };
            let _ = write!(o, r#"<text x="{:.1}" y="{:.1}" text-anchor="middle" font-size="10.5">{}</text>"#, p.x(q[0] + q[2] / 2.0), height - 7.0, esc(&d.t(&r.name)));
        }
    }
    for i in 0..plan.level.len() {
        level(&mut o, i as f64 * STOREY);
    }
    level(&mut o, top);
    if !cut {
        line(&mut o, "bold", [p.x(g[0]), ground, WIDTH - 60.0, ground]);
    }
    o.push_str("</svg>");
    Drawing { svg: o, paint: c }
}

/// What the section cuts: slabs, walls and the pool, in solid red.
fn section(o: &mut String, c: &mut Paper, plan: &Plan, p: &Pen, y: &impl Fn(f64) -> f64, m: f64) {
    let at = plan.section;
    let mut red = |x0: f64, x1: f64, h0: f64, h1: f64| {
        let q = [p.x(x0), y(h1), p.l(x1 - x0), (h1 - h0) * m];
        c.clear(q);
        rect(o, "poche", q, None);
    };
    let half = plan.wall / 2.0;
    for (i, lv) in plan.level.iter().enumerate() {
        let base = i as f64 * STOREY;
        let b = lv.bounds();
        if i == 0 {
            red(b[0] - half, b[2] + half, -0.3, 0.0);
        }
        red(b[0] - half, b[2] + half, base + CLEAR, base + STOREY);
        for seg in lv.segs(plan).iter().filter(|s| !s.horizontal() && s.a[1].min(s.b[1]) < at && at < s.a[1].max(s.b[1])) {
            let (x0, x1) = (seg.a[0] - seg.t / 2.0, seg.a[0] + seg.t / 2.0);
            match lv.gaps(seg).iter().find(|g| g.from < at && at < g.to) {
                Some(g) => {
                    red(x0, x1, base, base + g.sill);
                    red(x0, x1, base + g.head, base + CLEAR);
                }
                None => red(x0, x1, base, base + CLEAR),
            }
            if seg.outer && i + 1 == plan.level.len() {
                red(x0, x1, base + STOREY, base + STOREY + PARAPET);
            }
        }
    }
    if let Some(q) = plan.pool {
        let t = 200.0;
        red(q[0] - t, q[2] + t, -1.0, -0.8);
        red(q[0] - t, q[0], -0.8, 0.0);
        red(q[2], q[2] + t, -0.8, 0.0);
        let r = [p.x(q[0]), y(-0.12), p.l(q[2] - q[0]), 0.68 * m];
        block(o, c, r, WATER, 1.2, 60);
    }
    // Panes in the cut windows, and the ground line between what is cut.
    for (i, lv) in plan.level.iter().enumerate() {
        for seg in lv.segs(plan).iter().filter(|s| !s.horizontal()) {
            for g in lv.gaps(seg).iter().filter(|g| g.fill == Fill::Glass && g.from < at && at < g.to) {
                let base = i as f64 * STOREY;
                for x in [-25.0, 25.0] {
                    let x = p.x(seg.a[0] + x);
                    line(o, "th", [x, y(base + g.sill), x, y(base + g.head)]);
                }
            }
        }
    }
    let b = plan.level[0].bounds();
    let g = plan.garden;
    let mut x = g[0];
    let holes = [Some([b[0] - half, b[2] + half]), plan.pool.map(|q| [q[0], q[2]])];
    for [from, to] in holes.into_iter().flatten().chain([[g[2], g[2]]]) {
        line(o, "bold", [p.x(x), y(0.0), p.x(from), y(0.0)]);
        x = to;
    }
}

/// An outlined shape on bare paper with a wash in it.
fn block(o: &mut String, c: &mut Paper, q: Rect, colour: Rgb, strength: f32, seed: u32) {
    c.clear(q);
    rect(o, "f", q, None);
    let loose = (q[2].min(q[3]) / 12.0).clamp(0.2, 1.4) as f32;
    c.rect(q, colour, strength, seed, loose);
}

fn line(o: &mut String, class: &str, l: Rect) {
    let _ = write!(o, r#"<line class="{class}" x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}"/>"#, l[0], l[1], l[2], l[3]);
}
