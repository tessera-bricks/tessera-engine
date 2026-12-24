//! Small deterministic noise (32-bit integer arithmetic), the same on every machine.

/// Hash of an integer cell to `[0, 1)`.
pub fn hash2(x: i32, y: i32, seed: i32) -> f64 {
    let mut h = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263) ^ seed.wrapping_mul(2147483647);
    // `h >>> 13` is a logical shift of the 32 bits.
    h = (h ^ ((h as u32) >> 13) as i32).wrapping_mul(1274126177);
    ((h ^ ((h as u32) >> 16) as i32) as u32) as f64 / 4294967296.0
}

/// Value noise in `[0, 1)`; the lattice wraps every `period` cells, so it tiles.
pub fn value_noise(x: f64, y: f64, period: i64, seed: i32) -> f64 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let at = |i: i64, j: i64| hash2((((i % period) + period) % period) as i32, (((j % period) + period) % period) as i32, seed);
    let (x0, y0) = (x0 as i64, y0 as i64);
    let top = at(x0, y0) * (1.0 - sx) + at(x0 + 1, y0) * sx;
    let bottom = at(x0, y0 + 1) * (1.0 - sx) + at(x0 + 1, y0 + 1) * sx;
    top * (1.0 - sy) + bottom * sy
}

/// Fractal noise in `[0, 1)` for terrain (not meant to tile).
pub fn fbm2(x: f64, y: f64, seed: i32, octaves: u32) -> f64 {
    let (mut sum, mut amplitude, mut norm, mut frequency) = (0.0, 0.5, 0.0, 1.0);
    for i in 0..octaves {
        sum += amplitude * value_noise(x * frequency, y * frequency, 4096, seed + (i as i32) * 7);
        norm += amplitude;
        amplitude *= 0.5;
        frequency *= 2.0;
    }
    sum / norm
}

/// Deterministic random numbers in `[0, 1)` (mulberry32).
pub struct Mulberry32(u32);

impl Mulberry32 {
    pub fn new(seed: u32) -> Mulberry32 {
        Mulberry32(seed)
    }

    #[allow(clippy::should_implement_trait)] // an endless stream of numbers, not an iterator
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        (t ^ (t >> 14)) as f64 / 4294967296.0
    }
}

pub fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
