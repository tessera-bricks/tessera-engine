//! Procedural textures: tileable grey patterns, and the normal map
//! derived from one.

use crate::noise::{hash2, value_noise};

/// The built-in patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Procedural {
    Checker,
    Grid,
    Noise,
    Studs,
    /// Packed earth.
    Dirt,
    Concrete,
    Pegboard,
}

impl Procedural {
    pub const ALL: [Procedural; 7] = [Procedural::Checker, Procedural::Grid, Procedural::Noise, Procedural::Studs, Procedural::Dirt, Procedural::Concrete, Procedural::Pegboard];

    pub fn name(self) -> &'static str {
        match self {
            Procedural::Checker => "checker",
            Procedural::Grid => "grid",
            Procedural::Noise => "noise",
            Procedural::Studs => "studs",
            Procedural::Dirt => "dirt",
            Procedural::Concrete => "concrete",
            Procedural::Pegboard => "pegboard",
        }
    }

    /// Texels a side: earth needs the detail.
    pub fn size(self) -> usize {
        if self == Procedural::Dirt { 256 } else { 128 }
    }
}

fn clamp255(v: f64) -> u8 {
    // JS `Math.round` rounds halves up; the values here are never negative before clamping.
    (v + 0.5).floor().clamp(0.0, 255.0) as u8
}

/// Grey levels (0-255) of a pattern, `size` x `size`; tileable.
pub fn pixels(kind: Procedural, size: usize) -> Vec<u8> {
    let mut gray = vec![0u8; size * size];
    let vn = value_noise;
    for y in 0..size {
        for x in 0..size {
            let (u, v) = (x as f64 / size as f64, y as f64 / size as f64);
            let g = match kind {
                Procedural::Checker => {
                    if ((u * 8.0).floor() + (v * 8.0).floor()) % 2.0 == 0.0 { 255.0 } else { 190.0 }
                }
                Procedural::Grid => {
                    let line = |t: f64| ((t * 8.0 - js_round(t * 8.0)).abs()).min(1.0) < 0.04;
                    if line(u) || line(v) { 150.0 } else { 235.0 }
                }
                Procedural::Noise => {
                    // Two octaves of tileable value noise, in a narrow light range (a tint, not a picture).
                    let n = vn(u * 8.0, v * 8.0, 8, 1) * 0.65 + vn(u * 32.0, v * 32.0, 32, 2) * 0.35;
                    170.0 + n * 85.0
                }
                Procedural::Dirt => {
                    // Soft large patches, damp darker blotches, grit, and small pebbles.
                    let patches = vn(u * 6.0, v * 6.0, 6, 11) * 0.5 + vn(u * 14.0, v * 14.0, 14, 12) * 0.3;
                    let blotch = vn(u * 3.0, v * 3.0, 3, 13);
                    let grit = hash2(x as i32, y as i32, 14);
                    let pebble = if vn(u * 48.0, v * 48.0, 48, 15) > 0.82 { 0.28 } else { 0.0 };
                    175.0 + patches * 55.0 - if blotch > 0.66 { (blotch - 0.66) * 70.0 } else { 0.0 } - grit * 22.0 + pebble * 60.0
                }
                Procedural::Concrete => {
                    // Poured slabs: fine grit, soft cloudy variation, darker joints between 2x2 slabs.
                    let cloud = vn(u * 5.0, v * 5.0, 5, 21) * 0.5 + vn(u * 12.0, v * 12.0, 12, 22) * 0.3;
                    let grit = hash2(x as i32, y as i32, 23);
                    let joint = (u * 2.0 - js_round(u * 2.0)).abs() < 0.006 || (v * 2.0 - js_round(v * 2.0)).abs() < 0.006;
                    190.0 + cloud * 45.0 - grit * 38.0 - if joint { 55.0 } else { 0.0 }
                }
                Procedural::Pegboard => {
                    // A steel panel with a grid of round holes (6 x 6 per tile) and faint vertical brushing.
                    let cell = 1.0 / 6.0;
                    let cx = (u % cell) / cell - 0.5;
                    let cy = (v % cell) / cell - 0.5;
                    let r = cx.hypot(cy);
                    let brushed = vn(u * 90.0, v * 2.0, 90, 24) * 22.0;
                    if r < 0.2 { 24.0 } else if r < 0.27 { 150.0 } else { 205.0 - brushed }
                }
                Procedural::Studs => {
                    // One round stud per tile: lit top, darker rim, slight falloff; flat plate around it.
                    let (dx, dy) = (u - 0.5, v - 0.5);
                    let d = dx.hypot(dy) / 0.32;
                    if d < 1.0 {
                        if d < 0.78 { 255.0 - d * 25.0 + (0.5 - u - v + 1.0) * 18.0 } else { 140.0 }
                    } else {
                        215.0
                    }
                }
            };
            gray[y * size + x] = clamp255(g);
        }
    }
    gray
}

/// JavaScript's `Math.round`: halves go up.
fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// Grey levels of the packed-earth pattern (kept for callers of the first version).
pub fn dirt_pixels(size: usize) -> Vec<u8> {
    pixels(Procedural::Dirt, size)
}

/// RGBA tangent-space normal map from a height field (bright = high), tileable; `strength`
/// scales the slope.
pub fn normals_from_heights(height: &[u8], size: usize, strength: f64) -> Vec<u8> {
    let at = |x: i64, y: i64| {
        let s = size as i64;
        height[(((y + s) % s) as usize) * size + ((x + s) % s) as usize] as f64 / 255.0
    };
    let mut out = vec![0u8; size * size * 4];
    for y in 0..size as i64 {
        for x in 0..size as i64 {
            let dx = (at(x + 1, y) - at(x - 1, y)) * strength;
            let dy = (at(x, y + 1) - at(x, y - 1)) * strength;
            let len = (dx * dx + dy * dy + 1.0).sqrt();
            let o = ((y as usize) * size + x as usize) * 4;
            out[o] = clamp255(((-dx / len) * 0.5 + 0.5) * 255.0);
            out[o + 1] = clamp255(((dy / len) * 0.5 + 0.5) * 255.0);
            out[o + 2] = clamp255(((1.0 / len) * 0.5 + 0.5) * 255.0);
            out[o + 3] = 255;
        }
    }
    out
}
