//! Watercolour, painted pixel by pixel at build time. A wash lets light
//! through: each one multiplies the paper under it by its colour. The rim is
//! darker, because pigment gathers where a wash dries.

pub type Rgb = [f32; 3];

const fn rgb(hex: u32) -> Rgb {
    [(hex >> 16 & 255) as f32 / 255.0, (hex >> 8 & 255) as f32 / 255.0, (hex & 255) as f32 / 255.0]
}

// The palette, Aguada. `static/style.css` has the same colours.
pub const RED: Rgb = rgb(0xEF3340);
pub const BLUSH: Rgb = rgb(0xF7BDB9);
pub const WATER: Rgb = rgb(0x8CC3C4);
pub const INK: Rgb = rgb(0x1D2A44);

/// Pixels per drawing unit.
const SCALE: f64 = 1.6;

pub struct Paper {
    w: usize,
    h: usize,
    light: Vec<Rgb>,
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / 16_777_216.0
}

fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let (f, g) = (x - i, y - j);
    let (f, g) = (f * f * (3.0 - 2.0 * f), g * g * (3.0 - 2.0 * g));
    let (i, j) = (i as i32, j as i32);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    mix(mix(hash(i, j, seed), hash(i + 1, j, seed), f), mix(hash(i, j + 1, seed), hash(i + 1, j + 1, seed), f), g)
}

fn fbm(x: f32, y: f32, seed: u32) -> f32 {
    (0..4).map(|o| noise(x * (1 << o) as f32, y * (1 << o) as f32, seed + o) * 0.5333 / (1 << o) as f32).sum()
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Paper {
    /// `w` and `h` are drawing units, like all measures here.
    pub fn new(w: f64, h: f64) -> Self {
        let (w, h) = ((w * SCALE).round() as usize, (h * SCALE).round() as usize);
        Paper { w, h, light: vec![[1.0; 3]; w * h] }
    }

    /// Runs `f(x, y)` over the pixels in a box, in drawing units.
    fn each(&mut self, [x0, y0, x1, y1]: [f64; 4], f: impl Fn(f32, f32, &mut Rgb)) {
        let px = |v: f64, max: usize| ((v * SCALE).max(0.0) as usize).min(max);
        for j in px(y0, self.h)..px(y1 + 1.0, self.h) {
            for i in px(x0, self.w)..px(x1 + 1.0, self.w) {
                f((i as f64 / SCALE) as f32, (j as f64 / SCALE) as f32, &mut self.light[j * self.w + i]);
            }
        }
    }

    /// Lays a wash on the shape whose edge is `inside(x, y)` units away.
    fn lay(&mut self, bounds: [f64; 4], inside: impl Fn(f32, f32) -> f32, c: Rgb, strength: f32, seed: u32, loose: f32) {
        let m = f64::from(loose) * 1.5 + 2.0;
        self.each([bounds[0] - m, bounds[1] - m, bounds[2] + m, bounds[3] + m], |x, y, light| {
            let wobble = (fbm(x * 0.03, y * 0.03, seed) - 0.5) * 3.0 * loose + (noise(x * 0.25, y * 0.25, seed + 9) - 0.5) * loose.min(2.0);
            let d = inside(x, y) + wobble;
            if d <= 0.0 {
                return;
            }
            let rim = 1.0 + 0.5 * (-d / 2.6).exp();
            let flow = 0.62 + 0.72 * fbm(x * 0.014, y * 0.014, seed + 20);
            let grain = 1.0 + 0.1 * (noise(x * 0.9, y * 0.9, 5) - 0.5);
            let k = (smooth(0.0, 1.3, d) * rim * flow * grain * strength).min(1.5);
            for (l, c) in light.iter_mut().zip(c) {
                *l *= (1.0 - k * (1.0 - c)).max(0.0);
            }
        });
    }

    /// `[x, y, width, height]`; `loose` is how far the edge wanders.
    pub fn rect(&mut self, [x, y, w, h]: [f64; 4], c: Rgb, strength: f32, seed: u32, loose: f32) {
        self.rects(&[[x, y, w, h]], c, strength, seed, loose);
    }

    /// One wash over several `[x, y, width, height]` that overlap.
    pub fn rects(&mut self, all: &[[f64; 4]], c: Rgb, strength: f32, seed: u32, loose: f32) {
        let bounds = all.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, r| [b[0].min(r[0]), b[1].min(r[1]), b[2].max(r[0] + r[2]), b[3].max(r[1] + r[3])]);
        let edges: Vec<[f32; 4]> = all.iter().map(|r| [r[0], r[1], r[0] + r[2], r[1] + r[3]].map(|v| v as f32)).collect();
        let inside = |x: f32, y: f32| edges.iter().map(|e| (x - e[0]).min(e[2] - x).min(y - e[1]).min(e[3] - y)).fold(f32::MIN, f32::max);
        self.lay(bounds, inside, c, strength, seed, loose);
    }

    pub fn disc(&mut self, [x, y, r]: [f64; 3], c: Rgb, strength: f32, seed: u32, loose: f32) {
        let (cx, cy, cr) = (x as f32, y as f32, r as f32);
        self.lay([x - r, y - r, x + r, y + r], |x, y| cr - (x - cx).hypot(y - cy), c, strength, seed, loose);
    }

    /// Back to bare paper: what stands in front hides what is behind.
    pub fn clear(&mut self, [x, y, w, h]: [f64; 4]) {
        self.each([x, y, x + w - 1.0, y + h - 1.0], |_, _, l| *l = [1.0; 3]);
    }

    pub fn jpeg(&self) -> Result<Vec<u8>, String> {
        let bytes: Vec<u8> = self.light.iter().flatten().map(|v| (v * 255.0).round() as u8).collect();
        let mut out = Vec::new();
        let mut e = jpeg_encoder::Encoder::new(&mut out, 80);
        e.set_progressive(true);
        e.encode(&bytes, self.w as u16, self.h as u16, jpeg_encoder::ColorType::Rgb).map_err(|e| e.to_string())?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wash_stays_near_its_shape_and_clears() {
        let mut p = Paper::new(100.0, 100.0);
        p.rect([30.0, 30.0, 40.0, 40.0], RED, 1.0, 1, 2.0);
        let at = |p: &Paper, x: f64, y: f64| p.light[(y * SCALE) as usize * p.w + (x * SCALE) as usize];
        assert_eq!(at(&p, 10.0, 50.0), [1.0; 3]);
        let mid = at(&p, 50.0, 50.0);
        assert!(mid[0] > 0.8 && mid[1] < 0.7, "{mid:?}");
        p.clear([0.0, 0.0, 100.0, 100.0]);
        assert_eq!(at(&p, 50.0, 50.0), [1.0; 3]);
        assert_eq!(p.jpeg().unwrap()[..2], [0xFF, 0xD8]);
    }
}
