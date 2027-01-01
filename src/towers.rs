//! `cargo run --release -- --import model.json name` turns a tower from
//! Studio K'ak''s web viewer (`model.json` with `model.bin` beside it) into
//! `content/models/name.bin`, small enough for a phone.
//!
//! The viewer keeps each floor once and repeats it. Here all of it is written
//! out at a reduced scale, without what nobody could see at that size, and
//! with a piece of city around it: its streets follow the grid of a real
//! neighbourhood, simplified and without names, and its buildings are invented.

use crate::{
    Res,
    model::{Mesh, P3, Paint},
};
use serde_json::Value;
use std::{collections::{BTreeMap, HashMap}, fs, path::Path};

/// The tallest tower is as high as a big house, so it fits the same stage.
pub const SCALE: f64 = 0.2;
/// Half the side of the site and of the city.
const SITE: f64 = 30.0;
const EDGE: f64 = 160.0;
const STREET_Y: f64 = -0.6;

fn paint(material: &str) -> Option<Paint> {
    Some(match material {
        "stone" | "block" | "granitel" => Paint::Wall,
        "bronzed" | "terrace" => Paint::Blush,
        "wood" => Paint::Wood,
        "glass" => Paint::Glass,
        "water" => Paint::Water,
        "pv" => Paint::Ink,
        "plaster" | "concrete" => Paint::White,
        "slab" | "roof" | "paving" => Paint::Floor,
        "redfloor" => Paint::Tile,
        "grass" => Paint::Ground,
        _ => return None,
    })
}

/// Where a group stands in the tower `t` (0 is the tall one): its floors, or
/// none. Groups that are no part of a tower stand once.
fn floors(group: &str, t: usize) -> Option<Vec<f64>> {
    let (tall, level) = (t == 0, |k: f64| vec![17.5 + 3.4 * (k - 5.0)]);
    Some(match group {
        "low" | "fins" => vec![0.0],
        "5" => level(5.0),
        "6" => vec![20.9, 24.3, 27.7],
        "20" => if tall { vec![31.1, 34.5, 37.9, 41.3] } else { vec![] },
        "mid" | "top" => if tall { vec![] } else { vec![0.0] },
        "mida" | "topa" => if tall { vec![0.0] } else { vec![] },
        "9" | "10" | "11" | "12" => if tall { vec![] } else { level(group.parse().ok()?) },
        "13" | "14" | "15" | "16" => if tall { level(group.parse().ok()?) } else { vec![] },
        _ => return None,
    })
}

/// From metres with z up to the painter's space.
fn place([x, y, z]: P3) -> P3 {
    [x * SCALE, z * SCALE, -y * SCALE]
}

/// A box between two corners given in metres with z up.
fn block(m: &mut Mesh, a: P3, b: P3, p: Paint) {
    let (a, b) = (place(a), place(b));
    m.cuboid([a[0], a[1], b[2]], [b[0], b[1], a[2]], p, true);
}

/// Even numbers from 0 to 1 that are the same on every run.
struct Dice(u32);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(self.0 >> 8) / f64::from(1u32 << 24)
    }

    fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.roll()
    }
}

/// A rectangle in plan: two corners.
type Plot = [[f64; 2]; 2];

fn within([a, b]: Plot, by: f64) -> Plot {
    [[a[0] + by, a[1] + by], [b[0] - by, b[1] - by]]
}

/// A block on a plot, from one height to another.
fn slab(m: &mut Mesh, [a, b]: Plot, z: [f64; 2], p: Paint) {
    block(m, [a[0], a[1], z[0]], [b[0], b[1], z[1]], p);
}

/// Where blocks begin and end from west to east, then from south to north.
/// Two wide avenues cross at the south-west corner of the site.
const COLUMNS: [[f64; 2]; 5] = [[-EDGE, -103.0], [-97.0, -48.0], [-34.0, 34.0], [40.0, 95.0], [101.0, EDGE]];
const ROWS: [[f64; 2]; 4] = [[-EDGE, -122.0], [-114.0, -50.0], [-34.0, 47.0], [53.0, EDGE]];

/// Narrow streets and two avenues, blocks full of buildings and a park. The
/// cut never reaches them. The page can show the building alone, with the
/// streets and parks, or with everything.
fn city(m: &mut Mesh) {
    let (from, y) = (m.len(), STREET_Y);
    let road = y - 0.15;
    // The street lies around the site, which stands alone when the city hides.
    let s = SITE;
    for (a, b) in [([-EDGE, -EDGE], [EDGE, -s]), ([-EDGE, s], [EDGE, EDGE]), ([-EDGE, -s], [-s, s]), ([s, -s], [EDGE, s])] {
        slab(m, [a, b], [y - 2.4, road], Paint::Street);
    }
    for (a, b) in [([-34.0, -34.0], [34.0, -s]), ([-34.0, -s], [-s, s]), ([s, -s], [34.0, s]), ([-34.0, s], [34.0, 47.0])] {
        slab(m, [a, b], [road, y], Paint::City);
    }
    let mut dice = Dice(11);
    for (i, xs) in COLUMNS.iter().enumerate() {
        for (j, ys) in ROWS.iter().enumerate() {
            let block = [[xs[0], ys[0]], [xs[1], ys[1]]];
            match (i, j) {
                // Behind the site its block goes on.
                (2, 2) => row(m, &mut dice, [[-32.0, 33.0], [32.0, 45.0]], 0, false),
                (2, 0) => park(m, [block[0], [95.0, ys[1]]]),
                (3, 0) => {}
                // A short street splits the blocks west of the avenue.
                (0 | 1, 1) => {
                    houses(m, &mut dice, [block[0], [xs[1], -85.0]]);
                    houses(m, &mut dice, [[xs[0], -80.0], block[1]]);
                }
                _ => houses(m, &mut dice, block),
            }
        }
    }
    traffic(m, &mut dice, road);
    m.surround(from, 2);
}

/// A block: its pavement, then lots back to back with yards between them.
fn houses(m: &mut Mesh, dice: &mut Dice, whole: Plot) {
    let y = STREET_Y;
    slab(m, whole, [y - 0.15, y], Paint::City);
    let [a, b] = within(whole, 2.0);
    slab(m, [a, b], [y, y + 0.08], Paint::Ground);
    let k = usize::from(b[0] - a[0] < b[1] - a[1]);
    let middle = (a[1 - k] + b[1 - k]) / 2.0;
    let (mut low, mut high) = ([a, b], [a, b]);
    low[1][1 - k] = middle;
    high[0][1 - k] = middle;
    row(m, dice, low, k, false);
    row(m, dice, high, k, true);
    for t in 0..((b[k] - a[k]) / 16.0) as u32 {
        let mut c = [middle; 2];
        c[k] = a[k] + 9.0 + 16.0 * f64::from(t);
        tree(m, [c[0], c[1], y], dice.between(1.3, 2.2));
    }
}

/// Buildings side by side along the axis `k`. They face away from the far
/// side of the strip if `back`, or else from its near side.
fn row(m: &mut Mesh, dice: &mut Dice, [a, b]: Plot, k: usize, back: bool) {
    let n = ((b[k] - a[k]) / 13.0).round().max(1.0) as u32;
    // Widths differ, and add up to the whole side.
    let widths: Vec<f64> = (0..n).map(|_| dice.between(0.7, 1.4)).collect();
    let (sum, mut at) = (widths.iter().sum::<f64>(), a[k]);
    for w in widths {
        let w = w / sum * (b[k] - a[k]);
        let deep = (b[1 - k] - a[1 - k]) * dice.between(0.68, 0.92);
        let mut plot = [a, b];
        (plot[0][k], plot[1][k]) = (at + 0.3, at + w - 0.3);
        if back { plot[0][1 - k] = b[1 - k] - deep } else { plot[1][1 - k] = a[1 - k] + deep }
        at += w;
        let c = [(plot[0][0] + plot[1][0]) / 2.0, (plot[0][1] + plot[1][1]) / 2.0];
        // Tall ones stand along the avenues, but leave the towers in view.
        let avenue = (c[0] + 41.0).abs().min((c[1] + 42.0).abs());
        let far = c[0].hypot(c[1]);
        let most = if far < 62.0 { 3.0 } else if far < 92.0 { 6.0 } else { 13.0 };
        let luck = dice.roll();
        let floors = if avenue < 40.0 || luck > 0.86 { dice.between(4.0, 14.0) } else { 1.0 + dice.roll().powf(1.4) * 5.0 };
        let floors = floors.min(most).floor();
        let from = m.len();
        if luck < 0.05 {
            tree(m, [c[0], c[1], STREET_Y], 3.0);
            continue;
        }
        if floors >= 5.0 {
            hotel(m, dice, plot, floors);
        } else {
            building(m, dice, plot, floors);
        }
        m.surround(from, 3);
    }
}

/// A tall building by the sea: open floors with balconies, straight, stepped
/// like a pyramid or round, over a base with a pool.
fn hotel(m: &mut Mesh, dice: &mut Dice, plot: Plot, floors: f64) {
    let (y, storey) = (STREET_Y, 3.2);
    let paint = if dice.roll() < 0.75 { Paint::White } else { Paint::Floor };
    let base = y + 4.6;
    slab(m, plot, [y, base], paint);
    windows(m, plot, [y + 0.3, 1.0], storey);
    parapet(m, plot, base, paint);
    let [a, b] = within(plot, 1.2);
    let k = usize::from(b[0] - a[0] < b[1] - a[1]);
    let kind = dice.roll();
    let mut body = [a, b];
    // The pool takes the end of the base that is left free.
    body[1][k] = a[k] + (b[k] - a[k]) * 0.72;
    let mut pool = within([a, b], 0.6);
    pool[0][k] = body[1][k] + 0.9;
    slab(m, pool, [base, base + 0.25], Paint::Water);
    let c = [0, 1].map(|i| (body[0][i] + body[1][i]) / 2.0);
    let r = (body[1][0] - body[0][0]).min(body[1][1] - body[0][1]) / 2.0;
    let mut top = base;
    for f in 0..floors as u32 - 1 {
        let (z, next) = (top, top + storey);
        top = next;
        if kind < 0.2 {
            let at = [c[0] * SCALE, -c[1] * SCALE];
            m.cone(at, [z * SCALE, (next - 0.9) * SCALE], [(r - 0.5) * SCALE; 2], 14, Paint::Glass, true);
            m.cone(at, [(next - 0.9) * SCALE, next * SCALE], [r * SCALE; 2], 14, paint, true);
            continue;
        }
        let mut level = body;
        if kind < 0.5 {
            // Each pair of floors steps back from the pool.
            let step = f64::from(f / 2) * 1.5;
            level[1][k] = (body[1][k] - step).max(body[0][k] + 4.0);
        }
        slab(m, within(level, 0.7), [z, next - 0.9], Paint::Glass);
        slab(m, level, [next - 0.9, next], paint);
    }
    let roof = [[c[0] - 1.4, c[1] - 1.4], [c[0] + 1.4, c[1] + 1.4]];
    if kind < 0.2 || kind >= 0.5 {
        slab(m, roof, [top, top + 2.4], paint);
    }
}

/// One of a few kinds of building: with a tiled roof, stepped back at the
/// top, or flat with something on its roof.
fn building(m: &mut Mesh, dice: &mut Dice, plot: Plot, floors: f64) {
    let y = STREET_Y;
    let paint = [Paint::City, Paint::City, Paint::White, Paint::Floor, Paint::Blush][(dice.roll() * 5.0) as usize];
    let storey = 3.3;
    let mut top = y + floors * storey + 0.4;
    slab(m, plot, [y, top], paint);
    windows(m, plot, [y, floors], storey);
    let kind = dice.roll();
    if floors <= 2.0 && kind < 0.55 {
        roof(m, plot, top);
        return;
    }
    let mut plot = plot;
    if floors >= 3.0 && kind < 0.6 {
        // A terrace around a smaller top floor.
        parapet(m, plot, top, paint);
        plot = within(plot, 1.3);
        slab(m, plot, [top, top + storey], paint);
        windows(m, plot, [top - 0.4, 1.0], storey);
        top += storey;
    }
    parapet(m, plot, top, paint);
    let [a, b] = within(plot, 1.0);
    if b[0] - a[0] < 1.5 || b[1] - a[1] < 1.5 {
        return;
    }
    match (dice.roll() * 4.0) as u32 {
        0 => slab(m, [a, [a[0] + 2.2, a[1] + 1.8]], [top, top + 2.2], paint), // the stairs
        1 => m.cone([(a[0] + 0.7) * SCALE, -(b[1] - 0.7) * SCALE], [top * SCALE, (top + 1.5) * SCALE], [0.7 * SCALE; 2], 8, Paint::White, true), // a water tank
        2 => slab(m, [a, b], [top, top + 0.3], Paint::Leaf), // a roof garden
        _ => {}
    }
}

fn parapet(m: &mut Mesh, [a, b]: Plot, z: f64, p: Paint) {
    let t = 0.3;
    for side in [[a, [b[0], a[1] + t]], [[a[0], b[1] - t], b], [[a[0], a[1] + t], [a[0] + t, b[1] - t]], [[b[0] - t, a[1] + t], [b[0], b[1] - t]]] {
        slab(m, side, [z, z + 0.6], p);
    }
}

/// A band of glass on each floor, all around.
fn windows(m: &mut Mesh, [a, b]: Plot, [y, floors]: [f64; 2], storey: f64) {
    for f in 0..floors as u32 {
        let z = [y + storey * f64::from(f) + 1.2, y + storey * f64::from(f) + 2.5];
        slab(m, [[a[0] + 1.0, a[1] - 0.06], [b[0] - 1.0, b[1] + 0.06]], z, Paint::Glass);
        slab(m, [[a[0] - 0.06, a[1] + 1.0], [b[0] + 0.06, b[1] - 1.0]], z, Paint::Glass);
    }
}

/// A tiled roof with two slopes, its ridge along the longer side.
fn roof(m: &mut Mesh, plot: Plot, z: f64) {
    let [a, b] = within(plot, -0.4);
    let (w, d) = (b[0] - a[0], b[1] - a[1]);
    let rise = z + 0.32 * w.min(d);
    let ridge = if w > d { [[a[0], (a[1] + b[1]) / 2.0], [b[0], (a[1] + b[1]) / 2.0]] } else { [[(a[0] + b[0]) / 2.0, a[1]], [(a[0] + b[0]) / 2.0, b[1]]] };
    let (r, s) = (place([ridge[0][0], ridge[0][1], rise]), place([ridge[1][0], ridge[1][1], rise]));
    // South-west, south-east, north-east, north-west.
    let c = [[a[0], a[1]], [b[0], a[1]], [b[0], b[1]], [a[0], b[1]]].map(|p| place([p[0], p[1], z]));
    let p = Paint::Tile;
    if w > d {
        m.face(&[c[0], c[1], s, r], p, true);
        m.face(&[c[2], c[3], r, s], p, true);
        m.face(&[c[1], c[2], s], p, true);
        m.face(&[c[3], c[0], r], p, true);
    } else {
        m.face(&[c[1], c[2], s, r], p, true);
        m.face(&[c[3], c[0], r, s], p, true);
        m.face(&[c[0], c[1], r], p, true);
        m.face(&[c[2], c[3], s], p, true);
    }
    m.face(&[c[3], c[2], c[1], c[0]], p, true);
}

/// Lawns, paths, a pond and many trees.
fn park(m: &mut Mesh, whole: Plot) {
    let y = STREET_Y;
    slab(m, whole, [y - 0.15, y], Paint::City);
    let [a, b] = within(whole, 2.0);
    slab(m, [a, b], [y, y + 0.1], Paint::Leaf);
    let c = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    slab(m, [[a[0], c[1] - 1.2], [b[0], c[1] + 1.2]], [y + 0.1, y + 0.16], Paint::City);
    for x in [-32.0, 0.0, 32.0] {
        slab(m, [[c[0] + x - 1.2, a[1]], [c[0] + x + 1.2, b[1]]], [y + 0.1, y + 0.16], Paint::City);
    }
    for (r, top, p) in [(8.0, 0.5, Paint::City), (7.0, 0.56, Paint::Water)] {
        m.cone([c[0] * SCALE, -c[1] * SCALE], [y * SCALE, (y + top) * SCALE], [r * SCALE; 2], 24, p, true);
    }
    let mut dice = Dice(5);
    for i in 0..44u32 {
        // Steps of an irrational ratio spread evenly without a visible grid.
        let at = |by: f64, k: usize| a[k] + 2.0 + (f64::from(i) * by).fract() * (b[k] - a[k] - 4.0);
        let (x, z) = (at(0.754_877, 0), at(0.569_84, 1));
        let path = (z - c[1]).abs() < 2.6 || [-32.0, 0.0, 32.0].iter().any(|p| (x - c[0] - p).abs() < 2.6);
        if !path && (x - c[0]).hypot(z - c[1]) > 10.0 {
            tree(m, [x, z, y], dice.between(1.6, 2.9));
        }
    }
}

/// Cars, the dashes of each street, and the trees of the avenues.
fn traffic(m: &mut Mesh, dice: &mut Dice, road: f64) {
    // The box of something long at `u` along a street and `v` across it.
    let on = |m: &mut Mesh, along: bool, [u, v]: [f64; 2], [hu, hv]: [f64; 2], z: [f64; 2], p: Paint| {
        let (c, h) = if along { ([u, v], [hu, hv]) } else { ([v, u], [hv, hu]) };
        slab(m, [[c[0] - h[0], c[1] - h[1]], [c[0] + h[0], c[1] + h[1]]], z, p);
    };
    let gaps = |b: &[[f64; 2]]| b.windows(2).map(|p| [p[0][1], p[1][0]]).collect::<Vec<_>>();
    let (streets, crossings) = (gaps(&COLUMNS), gaps(&ROWS));
    for (along, these, others) in [(false, &streets, &crossings), (true, &crossings, &streets)] {
        for [from, to] in these {
            let (mid, wide) = ((from + to) / 2.0, to - from);
            let avenue = wide > 10.0;
            let mut u = -EDGE + 3.0;
            while u < EDGE - 3.0 {
                let crossing = others.iter().any(|p| u > p[0] - 3.5 && u < p[1] + 3.5);
                // One street ends at the park.
                let ended = !along && (from - 34.0).abs() < 0.1 && u < -120.0;
                if !crossing && !ended {
                    if avenue {
                        // A green strip with its trees.
                        on(m, along, [u, mid], [2.8, 0.8], [road, road + 0.2], Paint::Leaf);
                        let c = if along { [u, mid] } else { [mid, u] };
                        tree(m, [c[0], c[1], road + 0.2], dice.between(1.3, 1.9));
                    } else {
                        on(m, along, [u, mid], [1.0, 0.12], [road, road + 0.05], Paint::City);
                    }
                    for side in [-1.0, 1.0] {
                        if dice.roll() < if avenue { 0.34 } else { 0.14 } {
                            let v = mid + side * wide * 0.27;
                            let p = [Paint::Red, Paint::Water, Paint::White, Paint::Blush][(dice.roll() * 4.0) as usize];
                            on(m, along, [u, v], [2.2, 0.9], [road + 0.25, road + 1.0], p);
                            on(m, along, [u - 0.2, v], [1.15, 0.76], [road + 1.0, road + 1.6], Paint::Glass);
                        }
                    }
                }
                u += 5.6;
            }
        }
    }
}

/// A round tree as Studio K'ak' draws them; `r` is the radius of its crown.
fn tree(m: &mut Mesh, at: P3, r: f64) {
    let [x, y, z] = place(at);
    let r = r * SCALE;
    m.cone([x, z], [y, y + 1.3 * r], [0.1 * r, 0.07 * r], 5, Paint::Leaf, true);
    m.orb([x, y + 1.9 * r, z], [r, 0.85 * r, r], Paint::Leaf, 5, 9);
}

fn root(up: &mut [usize], mut i: usize) -> usize {
    while up[i] != i {
        up[i] = up[up[i]];
        i = up[i];
    }
    i
}

fn sub(a: P3, b: P3) -> P3 {
    [0, 1, 2].map(|k| a[k] - b[k])
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The normal of a triangle, as long as twice its area.
fn cross([a, b, c]: [P3; 3]) -> P3 {
    let (u, v) = (sub(b, a), sub(c, a));
    [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
}

/// One closed piece of a part: its corners and triangles.
type Solid = (Vec<P3>, Vec<[usize; 3]>);

/// How far a simplified surface may move, in metres: less than a pixel on screen.
const SLACK: f64 = 0.14;

/// Takes away the corners of a solid that its shape doesn't need, such as
/// those of fine bevels and of curves with too many steps. Each corner in
/// turn slides along an edge to a neighbour if every face it touched stays
/// within `SLACK` of where it was and none turns over.
fn simplify((pos, mut tris): Solid) -> Solid {
    // Thin things, such as glass, allow less, or their two sides would meet.
    let (mut area, mut volume) = (0.0, 0.0);
    for t in &tris {
        let p = t.map(|i| sub(pos[i], pos[tris[0][0]]));
        let n = cross(p);
        area += dot(n, n).sqrt() / 2.0;
        volume += dot(n, p[0]) / 6.0;
    }
    let thick = 2.0 * volume.abs() / area.max(1e-9);
    let most = SLACK.min(0.4 * thick);
    // The planes each corner has to answer for.
    let mut planes: Vec<Vec<(P3, f64)>> = vec![Vec::new(); pos.len()];
    for t in &tris {
        let p = t.map(|i| pos[i]);
        let n = cross(p);
        let l = dot(n, n).sqrt();
        if l > 1e-9 {
            let n = n.map(|v| v / l);
            for i in t {
                if !planes[*i].iter().any(|q| dot(q.0, n) > 0.9999 && (q.1 - dot(n, p[0])).abs() < 1e-3) {
                    planes[*i].push((n, dot(n, p[0])));
                }
            }
        }
    }
    for slack in [most * 0.1, most * 0.4, most, most] {
        let mut around: Vec<Vec<usize>> = vec![Vec::new(); pos.len()];
        for (k, t) in tris.iter().enumerate() {
            t.iter().for_each(|i| around[*i].push(k));
        }
        let mut gone = vec![false; tris.len()];
        for u in 0..pos.len() {
            around[u].retain(|k| !gone[*k] && tris[*k].contains(&u));
            let near: Vec<usize> = around[u].iter().flat_map(|k| tris[*k]).filter(|i| *i != u).collect();
            let off = |v: usize| planes[u].iter().map(|(n, d)| (dot(*n, pos[v]) - d).abs()).fold(0.0, f64::max);
            let mut to: Vec<(f64, usize)> = near.iter().map(|v| (off(*v), *v)).filter(|x| {
                let edge = sub(pos[x.1], pos[u]);
                x.0 < slack && (thick > 0.3 || x.0 < 0.5 * dot(edge, edge).sqrt())
            }).collect();
            to.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            to.dedup();
            let fits = |v: usize| {
                around[u].iter().filter(|k| !tris[**k].contains(&v)).all(|k| {
                    let t = tris[*k];
                    let (old, new) = (cross(t.map(|i| pos[i])), cross(t.map(|i| pos[if i == u { v } else { i }])));
                    let size = (dot(old, old) * dot(new, new)).sqrt();
                    dot(new, new) > 1e-10 && (dot(old, old) < 1e-10 || dot(old, new) > 0.6 * size)
                }) && {
                    // Both ends may share only the two corners beside their edge.
                    let mut shared: Vec<usize> = around[v].iter().filter(|k| !gone[**k] && tris[**k].contains(&v)).flat_map(|k| tris[*k]).filter(|i| *i != u && *i != v && near.contains(i)).collect();
                    shared.sort_unstable();
                    shared.dedup();
                    shared.len() <= 2
                }
            };
            let Some((_, v)) = to.into_iter().find(|x| fits(x.1)) else { continue };
            for k in std::mem::take(&mut around[u]) {
                if tris[k].contains(&v) {
                    gone[k] = true;
                } else {
                    tris[k] = tris[k].map(|i| if i == u { v } else { i });
                    around[v].push(k);
                }
            }
            let owed = std::mem::take(&mut planes[u]);
            planes[v].extend(owed);
        }
        let mut k = 0;
        tris.retain(|_| { k += 1; !gone[k - 1] });
    }
    (pos, tris)
}

/// A carved panel becomes a plain board, turned as the panel is.
fn board(pos: &[P3]) -> Solid {
    let side = |f: &dyn Fn(&P3) -> f64| pos.iter().map(f).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    // The direction in plan that gives the smallest board.
    let (_, turn) = (0..90).map(|d| {
        let (s, c) = f64::from(d).to_radians().sin_cos();
        let (x, y) = (side(&|p| p[0] * c + p[1] * s), side(&|p| p[1] * c - p[0] * s));
        ((x.1 - x.0) * (y.1 - y.0), d)
    }).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or_default();
    let (s, c) = f64::from(turn).to_radians().sin_cos();
    let (x, y, z) = (side(&|p| p[0] * c + p[1] * s), side(&|p| p[1] * c - p[0] * s), side(&|p| p[2]));
    let corners = (0..8).map(|i| {
        let (a, b) = (if i & 1 == 0 { x.0 } else { x.1 }, if i & 2 == 0 { y.0 } else { y.1 });
        [a * c - b * s, a * s + b * c, if i & 4 == 0 { z.0 } else { z.1 }]
    }).collect();
    let faces = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    (corners, faces.iter().flat_map(|f| [[f[0], f[1], f[2]], [f[0], f[2], f[3]]]).collect())
}

/// What is left of a solid at this scale. Its size is that of its box, in
/// plan and in height.
fn reduce(group: &str, material: &str, (pos, tris): Solid) -> Option<Solid> {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in &pos {
        for k in 0..3 {
            (lo[k], hi[k]) = (lo[k].min(p[k]), hi[k].max(p[k]));
        }
    }
    let [x, y, tall] = sub(hi, lo);
    let wide = x.hypot(y);
    let shows = match material {
        "stone" if group == "ring" => wide > 3.0 || tall > 1.0,
        "stone" | "bronzed" => tall > 0.5 || (wide > 3.0 && tall > 0.28),
        "wood" => wide > 1.4 && tall > 0.6 && group != "ring",
        "block" | "plaster" => wide > 1.2 && tall > 1.0,
        "granitel" => wide > 3.0,
        _ => wide > 1.0,
    };
    shows.then(|| if wide < 1.6 && tris.len() > 12 { board(&pos) } else { simplify((pos, tris)) })
}

/// The solids of a part that still show, in metres with z up.
fn read(part: &Value, bin: &[u8]) -> Res<Vec<Solid>> {
    let int = |k: &str| part[k].as_u64().map(|v| v as usize).ok_or_else(|| format!("a part has no {k}"));
    let three = |k: &str| -> Res<P3> {
        let v: Vec<f64> = part[k].as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
        v.try_into().map_err(|_| format!("a part has no {k}").into())
    };
    let shorts = |at: usize, n: usize| -> Res<Vec<u16>> {
        let raw = bin.get(at..at + n * 2).ok_or("model.bin ends too soon")?;
        Ok(raw.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect())
    };
    let (lo, span) = (three("lo")?, three("sp")?);
    let raw = shorts(int("v")?, int("nv")? * 3)?;
    let idx = shorts(int("i")?, int("ni")?)?;
    if idx.iter().any(|i| usize::from(*i) >= raw.len() / 3) {
        return Err("a part's numbers don't match".into());
    }
    // Corners at one place are one corner, and hold a solid together.
    let (mut places, mut pos) = (HashMap::new(), Vec::new());
    let at: Vec<usize> = raw.chunks_exact(3).map(|c| *places.entry([c[0], c[1], c[2]]).or_insert_with(|| {
        pos.push([0, 1, 2].map(|k| lo[k] + f64::from(c[k]) / 65535.0 * span[k]));
        pos.len() - 1
    })).collect();
    let tris: Vec<[usize; 3]> = idx.chunks_exact(3).map(|t| [0, 1, 2].map(|k| at[usize::from(t[k])])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]).collect();
    let mut up: Vec<usize> = (0..pos.len()).collect();
    for t in &tris {
        for k in 1..3 {
            let (a, b) = (root(&mut up, t[0]), root(&mut up, t[k]));
            up[a] = b;
        }
    }
    let mut solids: BTreeMap<usize, (HashMap<usize, usize>, Solid)> = BTreeMap::new();
    for t in &tris {
        let (names, s) = solids.entry(root(&mut up, t[0])).or_default();
        let t = t.map(|i| *names.entry(i).or_insert_with(|| { s.0.push(pos[i]); s.0.len() - 1 }));
        s.1.push(t);
    }
    let (group, material) = (part["g"].as_str().unwrap_or_default(), part["m"].as_str().unwrap_or_default());
    Ok(solids.into_values().filter_map(|(_, s)| reduce(group, material, s)).collect())
}

pub fn import(file: &Path) -> Res<Mesh> {
    let json: Value = serde_json::from_str(&fs::read_to_string(file)?)?;
    let bin = fs::read(file.with_extension("bin"))?;
    let mut m = Mesh::default();
    for part in json["parts"].as_array().ok_or("the file has no parts")? {
        let (group, material) = (part["g"].as_str().unwrap_or_default(), part["m"].as_str().unwrap_or_default());
        let Some(paint) = paint(material) else { continue };
        // The basement is under the street, out of sight.
        if group == "base" && material != "stone" && material != "granitel" {
            continue;
        }
        let solids = read(part, &bin)?;
        for (t, turn) in [0.0f64, -120.0, 120.0].into_iter().enumerate() {
            let Some(at) = floors(group, t).or_else(|| (t == 0).then(|| vec![0.0])) else { continue };
            let (s, c) = turn.to_radians().sin_cos();
            for z in at {
                for tri in solids.iter().flat_map(|(pos, tris)| tris.iter().map(|t| t.map(|i| pos[i]))) {
                    let p = tri.map(|p| place([p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2] + z]));
                    m.face(&p, paint, false);
                }
            }
        }
    }
    for t in json["trees"].as_array().into_iter().flatten() {
        let n: Vec<f64> = t.as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
        if let [x, y, z, kind, r] = n[..] {
            // Palms are slender; the rest have round crowns.
            tree(&mut m, [x, y, z], if kind == 0.0 { 1.3 } else { r });
        }
    }
    slab(&mut m, [[-SITE; 2], [SITE; 2]], [STREET_Y - 2.4, STREET_Y - 0.02], Paint::Floor);
    city(&mut m);
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn towers_have_their_floors() {
        let top = |t: usize| ["low", "5", "6", "20", "9", "10", "11", "12", "13", "14", "15", "16"].iter().flat_map(|g| floors(g, t).unwrap()).collect::<Vec<_>>();
        // The lower four levels come as one.
        assert_eq!((top(0).len() + 3, top(1).len() + 3), (16, 12));
        assert!((top(0).into_iter().fold(0.0, f64::max) - 54.9).abs() < 1e-9);
        assert!(floors("site", 0).is_none());
    }

    #[test]
    fn the_city_stays_low_and_around() {
        let mut m = Mesh::default();
        city(&mut m);
        let [lo, hi] = m.bounds();
        assert!(hi[1] < 50.0 * SCALE && lo[0] >= -EDGE * SCALE - 1e-9 && hi[2] <= EDGE * SCALE + 1e-9);
        assert!(m.normals_agree());
    }
}
