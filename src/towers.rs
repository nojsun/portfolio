//! `cargo run --release -- --import model.json name` turns a tower from
//! Studio K'ak''s web viewer (`model.json` with `model.bin` beside it) into
//! `content/models/name.bin`, small enough for a phone.
//!
//! The viewer keeps each floor once and repeats it. Here all of it is written
//! out at a reduced scale, without what nobody could see at that size, and
//! with an invented piece of city around it: no real street is drawn.

use crate::{
    Res,
    model::{Mesh, P3, Paint},
};
use serde_json::Value;
use std::{collections::{BTreeMap, HashMap}, fs, path::Path};

/// The tallest tower is as high as a big house, so it fits the same stage.
pub const SCALE: f64 = 0.2;
/// Half the side of the site, then where its street and the city end.
const SITE: f64 = 30.0;
const STREET: f64 = 44.0;
const EDGE: f64 = 72.0;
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

/// Streets, low buildings and trees around the site, all invented.
fn city(m: &mut Mesh) {
    let y = STREET_Y;
    block(m, [-EDGE, -EDGE, y - 1.6], [EDGE, EDGE, y - 0.15], Paint::Street);
    // The eight blocks around: a pavement, a garden and some buildings each.
    let spans = [[-EDGE, -STREET], [-SITE, SITE], [STREET, EDGE]];
    let mut seed = 7u32;
    let mut dice = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(seed >> 8) / f64::from(1u32 << 24)
    };
    for (i, xs) in spans.iter().enumerate() {
        for (j, ys) in spans.iter().enumerate() {
            block(m, [xs[0], ys[0], y - 0.15], [xs[1], ys[1], y], Paint::City);
            if i == 1 && j == 1 {
                continue;
            }
            // Blocks that reach the edge of the model are cut off there.
            let inner = |s: &[f64; 2], k: usize| [s[0] + if k == 0 { 0.0 } else { 3.0 }, s[1] - if k == 2 { 0.0 } else { 3.0 }];
            let (gx, gy) = (inner(xs, i), inner(ys, j));
            block(m, [gx[0], gy[0], y], [gx[1], gy[1], y + 0.1], Paint::Ground);
            let lots = |s: [f64; 2]| ((s[1] - s[0]) / 14.0).round().max(1.0) as u32;
            let (nx, ny) = (lots(gx), lots(gy));
            for a in 0..nx {
                for b in 0..ny {
                    let (w, d) = ((gx[1] - gx[0]) / f64::from(nx), (gy[1] - gy[0]) / f64::from(ny));
                    let (x0, y0) = (gx[0] + w * f64::from(a), gy[0] + d * f64::from(b));
                    let r = [dice(), dice(), dice(), dice()];
                    if r[0] < 0.12 {
                        // An empty lot with its trees.
                        tree(m, [x0 + w * 0.3, y0 + d * 0.35, y], 1.9);
                        tree(m, [x0 + w * 0.7, y0 + d * 0.62, y], 2.3);
                        continue;
                    }
                    let (hw, hd) = (w * (0.36 + 0.08 * r[1]), d * (0.34 + 0.1 * r[2]));
                    let (x, z) = (x0 + w / 2.0, y0 + d / 2.0);
                    let tall = 3.6 + 3.3 * (r[0] * 2.9).floor();
                    house(m, [x - hw, z - hd], [x + hw, z + hd], tall);
                    if r[3] > 0.72 {
                        tree(m, [x0 + 1.7, y0 + 1.5, y], 1.6);
                    }
                }
            }
        }
    }
    // The dashes in the middle of each street.
    for k in 0..((EDGE / 4.0) as i32) {
        let at = -EDGE + 2.0 + f64::from(k) * 8.0;
        let mid = (SITE + STREET) / 2.0;
        if (at + 2.0).abs() > SITE && (at + 2.0).abs() < STREET {
            continue;
        }
        for s in [-mid, mid] {
            block(m, [at, s - 0.18, y - 0.15], [at + 4.0, s + 0.18, y - 0.1], Paint::City);
            block(m, [s - 0.18, at, y - 0.15], [s + 0.18, at + 4.0, y - 0.1], Paint::City);
        }
    }
}

/// A plain flat-roofed building with a parapet.
fn house(m: &mut Mesh, a: [f64; 2], b: [f64; 2], tall: f64) {
    let y = STREET_Y;
    block(m, [a[0], a[1], y], [b[0], b[1], y + tall], Paint::City);
    let (t, top) = (0.35, y + tall + 0.6);
    for (p, q) in [([a[0], a[1]], [b[0], a[1] + t]), ([a[0], b[1] - t], [b[0], b[1]]), ([a[0], a[1] + t], [a[0] + t, b[1] - t]), ([b[0] - t, a[1] + t], [b[0], b[1] - t])] {
        block(m, [p[0], p[1], y + tall], [q[0], q[1], top], Paint::City);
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
        if group == "base" && material != "stone" && material != "slab" && material != "granitel" {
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
        assert!(hi[1] < 15.0 * SCALE && lo[0] >= -EDGE * SCALE - 1e-9 && hi[2] <= EDGE * SCALE + 1e-9);
        assert!(m.normals_agree());
    }
}
