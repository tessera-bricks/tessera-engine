//! Landscapes with a real shape: a canyon cut into a plateau, its walls banded like sedimentary
//! rock. The height is a function of (x, z) in model radii (like `terrain_height`); the colour comes
//! from the height (strata), the slope (dust settles on ledges) and a little noise, so the walls
//! read as rock, not as boxes.

use crate::noise::{fbm2, smoothstep, value_noise};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainStyle {
    Canyon(CanyonStyle),
}

/// A canyon running along z through the model's position. Lengths are in model radii.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct CanyonStyle {
    /// Off = the relief is left out: the ground is a plain one (flat, or with dunes), the style is kept for when it is switched on again.
    pub enabled: bool,
    /// Height of the plateau above the floor.
    pub depth: f64,
    /// Half width of the flat floor.
    pub floor_width: f64,
    /// Horizontal run of the walls from the floor to the plateau.
    pub slope_width: f64,
    /// How far the canyon winds sideways, far from the model.
    pub meander: f64,
    /// Number of benches (ledges) in the walls.
    pub steps: f64,
    /// Share (0-1) of each step that is a flat bench rather than a riser.
    pub bench: f64,
    /// How ragged the rims and walls are (radii).
    pub roughness: f64,
    /// Thickness of one rock layer, in radii.
    pub strata_height: f64,
    /// Layer colours from the floor up (`0xRRGGBB`), repeating.
    pub strata: Vec<u32>,
    /// Sand on the canyon floor and dust on the ledges.
    pub floor_color: u32,
    pub dust_color: u32,
    /// Overall brightness of the colours.
    pub gain: f64,
    /// The layout of the relief: 0 = a valley (`meander` makes it wind), 1 = a ring of mountains round the
    /// model, 2 = a half ring open on one side (a "C"). A whole number: a choice.
    pub shape: f64,
    /// A "C" only: width of the opening, in degrees.
    pub opening: f64,
    /// A "C" only: where the opening faces, in degrees from +Z (the side the camera starts on) toward +X.
    pub opening_dir: f64,
    /// A ring or a "C": width of the crest between the climb and the fall, in radii.
    pub crest: f64,
    /// Bends the whole relief by this many radii with a slow noise, so that no line is straight and
    /// nothing repeats (0 = off).
    pub warp: f64,
    /// Sharp crests and gullies on the flanks (0-1), from ridged noise (0 = off).
    pub ridge: f64,
    /// How much of the stepped profile is kept (1 = benches and risers all the way, 0 = a smooth slope).
    pub terracing: f64,
}

impl Default for CanyonStyle {
    fn default() -> Self {
        CanyonStyle {
            enabled: true,
            depth: 9.0,
            floor_width: 3.2,
            slope_width: 4.5,
            meander: 3.0,
            steps: 6.0,
            bench: 0.45,
            roughness: 1.2,
            strata_height: 0.9,
            strata: vec![0xc9714e, 0x9c5240, 0xd99a72, 0x7d3b2e, 0xe3b088, 0xb2623f],
            floor_color: 0xd9a574,
            dust_color: 0xd8b48c,
            gain: 1.0,
            shape: 0.0,
            opening: 110.0,
            opening_dir: 0.0,
            crest: 3.0,
            warp: 0.0,
            ridge: 0.0,
            terracing: 1.0,
        }
    }
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn rgb(c: u32) -> [f64; 3] {
    [((c >> 16) & 255) as f64 / 255.0, ((c >> 8) & 255) as f64 / 255.0, (c & 255) as f64 / 255.0]
}

/// Ridged noise in `[0, 1)`: sharp crests where the plain noise crosses its middle, then finer ones.
fn ridged(x: f64, y: f64, seed: i32, octaves: u32) -> f64 {
    let (mut sum, mut amplitude, mut norm, mut frequency) = (0.0, 0.5, 0.0, 1.0);
    for i in 0..octaves {
        let n = value_noise(x * frequency, y * frequency, 4096, seed + (i as i32) * 7);
        let r = 1.0 - (2.0 * n - 1.0).abs();
        sum += amplitude * r * r;
        norm += amplitude;
        amplitude *= 0.5;
        frequency *= 2.0;
    }
    sum / norm
}

/// Height (radii above the floor) at `(x, z)`, radii from the model's centre. `flat` keeps a calm
/// zone round the model so it sits level.
pub fn canyon_height(x: f64, z: f64, s: &CanyonStyle, seed: i32, flat: f64) -> f64 {
    let r0 = x.hypot(z);
    // The relief is read at a bent position (except near the model), so nothing runs straight or repeats.
    let (x, z) = if s.warp > 0.0 {
        let k = s.warp * smoothstep(flat, flat + 4.0, r0);
        (x + (fbm2(x / 8.0 + seed as f64, z / 8.0, seed + 51, 3) - 0.5) * 2.0 * k, z + (fbm2(x / 8.0, z / 8.0 + seed as f64, seed + 52, 3) - 0.5) * 2.0 * k)
    } else {
        (x, z)
    };
    let r = x.hypot(z);
    let shape = s.shape.round() as i32;
    // With the organic settings off the relief is exactly what it always was (the scenes already made keep their look).
    let organic = s.warp > 0.0 || s.ridge > 0.0;
    let oct = if organic { 4 } else { 3 };
    let rim = (fbm2(x / 2.4 + seed as f64, z / 2.4, seed + 3, oct) - 0.5) * s.roughness * 2.0
        + (fbm2(x / 0.8, z / 0.8, seed + 9, 3) - 0.5) * s.roughness * 0.6;
    // `d` is the distance from the flat floor (the axis of a valley, the middle of a ring); `open` is 1 where
    // the mountains stand and 0 in the opening of a "C".
    let (d, open) = if shape >= 1 {
        let theta = x.atan2(z);
        // The ring's radius wanders with the angle (whole multiples of the turn, so it closes on itself).
        let wander = s.meander * 0.35 * ((theta * 3.0 + seed as f64 * 0.7).sin() * 0.6 + (theta * 5.0 + 1.3).sin() * 0.4)
            + s.meander * 0.25 * (fbm2(theta.cos() * 3.0 + 9.0, theta.sin() * 3.0, seed + 61, 3) - 0.5) * 2.0;
        let d = r - wander + rim * smoothstep(flat, flat + 3.0, r);
        let open = if shape >= 2 {
            let mut diff = (theta - s.opening_dir.to_radians()).rem_euclid(std::f64::consts::TAU);
            if diff > std::f64::consts::PI {
                diff -= std::f64::consts::TAU;
            }
            let half = (s.opening.to_radians() / 2.0).clamp(0.0, std::f64::consts::PI);
            smoothstep(half - 0.25, half + 0.25, diff.abs())
        } else {
            1.0
        };
        (d, open)
    } else {
        // Straight near the model, winding farther out; two slow noises on top of the sines so it never repeats.
        let calm = smoothstep(2.0, 14.0, z.abs());
        let sines = (z / 9.0 + seed as f64 * 0.7).sin() * 0.7 + (z / 4.3 + 1.3).sin() * 0.3;
        let free = (fbm2(z / 11.0 + 3.0, seed as f64 * 0.37, seed + 71, 3) - 0.5) * 2.0;
        let centre = if s.warp > 0.0 { s.meander * calm * (sines * 0.6 + free * 0.4 * (1.0 + s.warp.min(1.0))) } else { s.meander * calm * sines };
        ((x - centre).abs() + rim * smoothstep(flat, flat + 3.0, r), 1.0)
    };
    let t = smoothstep(s.floor_width, s.floor_width + s.slope_width, d) * open;
    // Benches: the profile climbs in steps, flat for `bench` of each, then a riser; `terracing` mixes it with a smooth slope.
    let u = t * s.steps;
    let k = u.floor();
    let stepped = (k + smoothstep(s.bench, 1.0, u - k)) / s.steps;
    let tt = t + (stepped - t) * s.terracing.clamp(0.0, 1.0);
    let wall = 4.0 * t * (1.0 - t);
    // A ring or a "C" is a chain: the mountains fall away again outside the crest.
    let fall = if shape >= 1 { 1.0 - smoothstep(s.floor_width + s.slope_width + s.crest, s.floor_width + 2.0 * s.slope_width + s.crest, d) } else { 1.0 };
    let mut h = s.depth * tt;
    h += (fbm2(x / 0.9, z / 0.9, seed + 21, 4) - 0.5) * s.depth * 0.12 * wall;
    h += (fbm2(x / 7.0, z / 7.0, seed + 33, oct) - 0.5) * s.depth * 0.14 * t * t;
    if s.ridge > 0.0 {
        // Gullies and crests down the flanks, strongest where the slope is steepest, none on the flat floor.
        h += (ridged(x / 2.6, z / 2.6, seed + 81, 5) - 0.4) * s.depth * 0.30 * s.ridge * (0.25 * smoothstep(0.0, 0.3, t) + wall);
    }
    h *= fall;
    h += fbm2(x / 3.0, z / 3.0, seed + 41, 3) * 0.06 * (1.0 - t) * smoothstep(flat, flat + 2.5, r0);
    h
}

/// Colour multiplier at a point of height `h` (radii) whose surface normal has vertical component `ny`.
pub fn canyon_color(x: f64, z: f64, h: f64, ny: f64, s: &CanyonStyle, seed: i32) -> [f64; 3] {
    let n = s.strata.len().max(1);
    let warp = (fbm2(x / 3.0, z / 3.0, seed + 5, 3) - 0.5) * s.strata_height * 1.6 + (fbm2(x * 2.0, z * 2.0, seed + 6, 2) - 0.5) * s.strata_height * 0.25;
    let f = (h + warp) / s.strata_height;
    let (k, local) = (f.floor(), f - f.floor());
    let pick = |i: f64| rgb(s.strata[((i as i64).rem_euclid(n as i64)) as usize]);
    let (a, b) = (pick(k), pick(k + 1.0));
    let edge = smoothstep(0.82, 1.0, local);
    let mut c = [mix(a[0], b[0], edge), mix(a[1], b[1], edge), mix(a[2], b[2], edge)];
    // Dust settles on flat ledges; the floor is sand.
    let slope = 1.0 - ny;
    let dust = smoothstep(0.22, 0.04, slope) * 0.8;
    let sand = rgb(s.floor_color);
    let dst = rgb(s.dust_color);
    let floor = 1.0 - smoothstep(0.05, 0.45, h);
    for i in 0..3 {
        c[i] = mix(c[i], dst[i], dust);
        c[i] = mix(c[i], sand[i], floor);
    }
    // Streaks down the walls (rain, mineral stains) and broad patches.
    let streak = fbm2(x * 7.0 + z * 5.0, h * 1.5, seed + 12, 3);
    let patch = fbm2(x / 4.0, z / 4.0, seed + 14, 3);
    let shade = (0.8 + streak * 0.4) * (0.9 + patch * 0.2);
    let wall = smoothstep(0.1, 0.5, slope);
    let k = mix(1.0, shade, 0.55 + 0.35 * wall) * s.gain;
    [c[0] * k, c[1] * k, c[2] * k]
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    fn style(shape: f64) -> CanyonStyle {
        CanyonStyle { shape, depth: 10.0, floor_width: 6.0, slope_width: 5.0, crest: 3.0, meander: 0.0, roughness: 0.0, steps: 4.0, ..CanyonStyle::default() }
    }

    /// The highest height met on the ray from the model's centre at `deg` degrees (from +Z toward +X).
    fn peak(s: &CanyonStyle, deg: f64) -> f64 {
        let a = deg.to_radians();
        (0..400).map(|i| i as f64 * 0.1).map(|r| canyon_height(r * a.sin(), r * a.cos(), s, 3, 2.0)).fold(f64::MIN, f64::max)
    }

    #[test]
    fn a_valley_has_walls_to_the_sides_and_an_open_floor_along_it() {
        let s = style(0.0);
        assert!(canyon_height(0.0, 20.0, &s, 3, 2.0) < 0.5, "along the axis it is floor");
        assert!(canyon_height(15.0, 5.0, &s, 3, 2.0) > 8.0, "to the side it is a wall");
    }

    #[test]
    fn a_ring_closes_on_the_model_and_falls_away_outside_its_crest() {
        let s = style(1.0);
        for deg in [0.0, 90.0, 180.0, 270.0] {
            assert!(peak(&s, deg) > 8.0, "mountains at {deg} degrees");
        }
        assert!(canyon_height(0.0, 0.0, &s, 3, 2.0) < 0.5, "the model stands on the floor in the middle");
        // 6 floor + 5 slope + 3 crest + 5 fall: beyond 19 radii it is low ground again.
        assert!(canyon_height(0.0, 24.0, &s, 3, 2.0) < 1.0, "low ground outside the chain");
    }

    #[test]
    fn a_c_is_open_on_one_side_only_and_the_opening_turns() {
        let mut s = style(2.0);
        s.opening = 100.0;
        s.opening_dir = 0.0;
        assert!(peak(&s, 0.0) < 1.5, "open toward +Z");
        assert!(peak(&s, 180.0) > 8.0, "closed behind");
        assert!(peak(&s, 90.0) > 8.0, "and at the sides");
        s.opening_dir = 90.0;
        assert!(peak(&s, 90.0) < 1.5, "the opening follows `opening_dir`");
        assert!(peak(&s, 0.0) > 8.0);
    }

    #[test]
    fn organic_settings_change_the_relief_and_off_they_change_nothing() {
        let plain = style(0.0);
        let mut organic = style(0.0);
        organic.warp = 2.0;
        organic.ridge = 0.8;
        organic.terracing = 0.3;
        let differs = (0..40).any(|i| {
            let (x, z) = (8.0 + i as f64 * 0.37, 5.0 + i as f64 * 0.9);
            (canyon_height(x, z, &plain, 3, 2.0) - canyon_height(x, z, &organic, 3, 2.0)).abs() > 0.2
        });
        assert!(differs);
        // Terracing 1 and no warp or ridge is the stepped profile it always was: a benched, monotone climb.
        let (a, b) = (canyon_height(9.0, 30.0, &plain, 3, 2.0), canyon_height(12.0, 30.0, &plain, 3, 2.0));
        assert!(b >= a - 1e-9);
    }
}
