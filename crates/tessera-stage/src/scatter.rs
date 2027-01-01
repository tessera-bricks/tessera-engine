//! Props scattered over the ground, built as real geometry with colours baked into the vertices
//! (dark near the trunk, light at the branch tips, snow on top): spruces and boulders. One call
//! gives one merged mesh, drawn like any other surface.

use crate::clear::Obstacles;
use crate::mesh::{mix, rgb};
use crate::noise::{fbm2, Mulberry32};
use crate::state::ModelContext;
use crate::terrain::TerrainMesh;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScatterKind {
    /// A spruce: tiers of drooping, jagged branches.
    Conifer,
    /// An irregular rock.
    Boulder,
    /// A palm: a leaning trunk and a crown of drooping fronds. `size` is its height, `width` the crown's
    /// radius over the height.
    Palm,
    /// A broadleaf tree: a trunk and a canopy of several leafy lumps. `size` is its height, `width` the
    /// canopy's width over the height (about 0.8 for a round tree).
    Tree,
    /// A small flat stone, light in geometry so that there can be thousands: gravel and pebbles. `size` is its diameter.
    Pebble,
    /// A low bush: a few ragged clumps of leaves on the ground, like the leaf clumps of a tree. `size` is its height, `width`
    /// its width over the height (about 1.6).
    Bush,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ScatterSpec {
    /// Where each prop stands, `[x, z]` in model radii, instead of the random ring; they move with the setting's spots.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f64; 2]>,
    /// Names the group so that its density and ring can be animated (`scatter/<id>/count|min_radius|max_radius|size`); empty = not animatable.
    pub id: String,
    pub kind: ScatterKind,
    pub count: u32,
    pub seed: i32,
    /// Ring where they stand, in model radii from the model's centre.
    pub min_radius: f64,
    pub max_radius: f64,
    /// Mean height (conifer) or diameter (boulder), in model radii, and the random spread (0-1).
    pub size: f64,
    pub size_var: f64,
    /// Width over height (conifer).
    pub width: f64,
    /// Foliage / rock colours (`0xRRGGBB`), picked per prop.
    pub colors: Vec<u32>,
    /// Share (0-1) of the upper surfaces covered with snow.
    pub snow: f64,
    pub snow_color: u32,
    /// Minimum distance between two props, in model radii.
    pub min_gap: f64,
    /// Keep off the ground's trail (the vegetation does not grow on the path).
    pub keep_off_trail: bool,
    /// Stand only on the trail and along its edges (gravel on the path), spread along it, instead of in the ring.
    pub on_trail: bool,
    /// Float on the water instead of standing on the ground (icebergs): only where the ground lies under the water, at its surface, half sunk. Nothing without water.
    pub on_water: bool,
    /// A colour that multiplies every colour of `colors` (white = none): `colors` then holds the shades (light to dark) and `tint` the colour
    /// of the group, so one picker changes them all.
    pub tint: u32,
    /// Boulder shape: how stretched along its heading (1 = as round as it comes, 2 = twice as long as wide, same volume).
    pub stretch: f64,
    /// Boulder shape: its height over the usual one (1 = usual, 0.5 = a flat slab, 2 = a block standing tall).
    pub flat: f64,
    /// Boulder orientation: the heading of the long side, in degrees (0 = toward +X, the camera's side).
    pub heading: f64,
    /// Boulder orientation: how much each one strays from `heading` (0 = all aligned, 1 = every direction).
    pub heading_var: f64,
    /// Boulder orientation: the largest lean, in degrees (0 = level; blocks of ice tipped against each other).
    pub tilt: f64,
}

impl Default for ScatterSpec {
    fn default() -> Self {
        ScatterSpec {
            points: Vec::new(),
            id: String::new(),
            kind: ScatterKind::Conifer,
            count: 40,
            seed: 1,
            min_radius: 5.0,
            max_radius: 16.0,
            size: 3.0,
            size_var: 0.3,
            width: 0.36,
            colors: vec![0x1f4a2c, 0x275535, 0x1a3f26],
            snow: 0.0,
            snow_color: 0xf2f5fa,
            min_gap: 1.2,
            keep_off_trail: true,
            on_trail: false,
            on_water: false,
            tint: 0xffffff,
            stretch: 1.0,
            flat: 1.0,
            heading: 0.0,
            heading_var: 1.0,
            tilt: 0.0,
        }
    }
}

fn scale(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / l, v[1] / l, v[2] / l]
}

struct Builder<'a> {
    m: &'a mut TerrainMesh,
}

impl Builder<'_> {
    fn vertex(&mut self, p: [f32; 3], n: [f32; 3], tint: [f32; 3]) -> u32 {
        self.m.positions.push(p);
        self.m.normals.push(unit(n));
        self.m.tints.push(tint);
        self.m.local.push([0.0, 0.0]);
        self.m.uv.push([p[0], p[2]]);
        (self.m.positions.len() - 1) as u32
    }
    fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.m.indices.extend_from_slice(&[a, b, c]);
    }
    /// Triangles between two rings of the same length (closed), wound to face outward/up.
    fn band(&mut self, lower: &[u32], upper: &[u32]) {
        let n = lower.len();
        for i in 0..n {
            let j = (i + 1) % n;
            self.tri(upper[i], lower[i], lower[j]);
            self.tri(upper[i], lower[j], upper[j]);
        }
    }
}

/// A spruce at `o` (the foot), `h` tall, `w` wide, in world units.
fn conifer(b: &mut Builder, o: [f32; 3], h: f32, w: f32, yaw: f32, rnd: &mut Mulberry32, base: [f32; 3], snow: f32, snow_color: [f32; 3]) {
    let trunk = [0.23, 0.17, 0.13];
    // Trunk: a tapered tube.
    let sides = 7;
    let (mut lo, mut hi) = (Vec::new(), Vec::new());
    for i in 0..sides {
        let a = i as f32 / sides as f32 * std::f32::consts::TAU;
        let (c, s) = (a.cos(), a.sin());
        lo.push(b.vertex([o[0] + c * w * 0.045, o[1] - h * 0.01, o[2] + s * w * 0.045], [c, 0.0, s], scale(trunk, 0.7)));
        hi.push(b.vertex([o[0] + c * w * 0.016, o[1] + h * 0.55, o[2] + s * w * 0.016], [c, 0.0, s], scale(trunk, 0.5)));
    }
    b.band(&lo, &hi);

    let tiers = 17;
    let k = 12usize; // branches a tier; the ring has 2k points (tip, valley, tip...)
    for t in 0..tiers {
        let f = t as f32 / (tiers - 1) as f32;
        let y_top = h * (0.15 + 0.79 * f) + o[1];
        let tier_r = w * 0.5 * (1.0 - f).powf(0.8) * (0.88 + 0.24 * rnd.next() as f32) + h * 0.012;
        let droop = h * (0.075 + 0.025 * (1.0 - f)) * (0.85 + 0.3 * rnd.next() as f32);
        let rot = rnd.next() as f32 * std::f32::consts::TAU;
        // A little colour variation tier to tier, and the snow: more on the upper tiers.
        let tone = 0.85 + 0.3 * rnd.next() as f32;
        let tier_snow = (snow * (0.7 + 0.5 * f)).clamp(0.0, 1.0);
        let n = 2 * k;
        let (mut inner, mut mid, mut outer) = (Vec::new(), Vec::new(), Vec::new());
        for i in 0..n {
            let a = rot + i as f32 / n as f32 * std::f32::consts::TAU;
            let (c, s) = (a.cos(), a.sin());
            let tip = i % 2 == 0;
            let reach = tier_r * if tip { 0.85 + 0.3 * rnd.next() as f32 } else { 0.5 + 0.15 * rnd.next() as f32 };
            let drop = droop * if tip { 1.0 } else { 0.55 };
            let col = |ao: f32, snowy: f32| {
                let green = scale(base, tone * ao);
                mix(green, snow_color, (tier_snow * snowy).clamp(0.0, 1.0))
            };
            let up = if tip { 0.9 } else { 1.2 };
            inner.push(b.vertex([o[0] + c * reach * 0.1, y_top, o[2] + s * reach * 0.1], [c * 0.2, 1.0, s * 0.2], col(0.28, 0.0)));
            // The branch arches up a touch, then droops.
            mid.push(b.vertex([o[0] + c * reach * 0.5, y_top + h * 0.004 - drop * 0.15, o[2] + s * reach * 0.5], [c * 0.5, up, s * 0.5], col(0.6, if tip { 0.55 } else { 0.3 })));
            outer.push(b.vertex([o[0] + c * reach, y_top - drop, o[2] + s * reach], [c * 0.9, up * 0.8, s * 0.9], col(1.0, if tip { 1.0 } else { 0.5 })));
        }
        // Wind each ring so the triangles face up/out (rings go counter-clockwise seen from above).
        b.band(&mid, &inner);
        b.band(&outer, &mid);
    }
    // The leader: a thin cone on top.
    let top = [o[0], o[1] + h, o[2]];
    let ring_y = o[1] + h * 0.93;
    let mut ring = Vec::new();
    for i in 0..6 {
        let a = i as f32 / 6.0 * std::f32::consts::TAU;
        ring.push(b.vertex([o[0] + a.cos() * w * 0.025, ring_y, o[2] + a.sin() * w * 0.025], [a.cos(), 0.4, a.sin()], mix(scale(base, 0.9), snow_color, snow * 0.6)));
    }
    let apex = b.vertex(top, [0.0, 1.0, 0.0], mix(scale(base, 1.0), snow_color, snow * 0.8));
    for i in 0..6 {
        b.tri(ring[i], ring[(i + 1) % 6], apex);
    }
    let _ = yaw;
}

/// A rock at `o` (sunk into the ground), `d` across.
fn boulder(b: &mut Builder, o: [f32; 3], d: f32, seed: i32, base: [f32; 3], snow: f32, snow_color: [f32; 3], shape: &Shape) {
    stone_shaped(b, o, d, seed, base, snow, snow_color, 9, 16, shape);
}

/// How one boulder is deformed after it is modelled: its height, its stretch along `yaw`, and a lean (`tilt_x`, `tilt_z`, radians).
struct Shape {
    flat: f32,
    stretch: f32,
    yaw: f32,
    tilt_x: f32,
    tilt_z: f32,
}

impl Shape {
    /// Untouched: the stone as it was before it could be shaped.
    const PLAIN: Shape = Shape { flat: 1.0, stretch: 1.0, yaw: 0.0, tilt_x: 0.0, tilt_z: 0.0 };

    fn is_plain(&self) -> bool {
        self.stretch == 1.0 && self.tilt_x == 0.0 && self.tilt_z == 0.0
    }

    /// Stretch along x (the volume is kept), lean about x then z, then turn about y.
    fn apply(&self, v: [f32; 3]) -> [f32; 3] {
        let k = self.stretch.max(0.05).sqrt();
        let (x, y, z) = (v[0] * k, v[1], v[2] / k);
        let (sx, cx) = self.tilt_x.sin_cos();
        let (y, z) = (y * cx - z * sx, y * sx + z * cx);
        let (sz, cz) = self.tilt_z.sin_cos();
        let (x, y) = (x * cz - y * sz, x * sz + y * cz);
        let (sy, cy) = self.yaw.sin_cos();
        [x * cy + z * sy, y, -x * sy + z * cy]
    }
}

/// A stone made of `lat` rings of `lon` points: few for gravel, many for a boulder.
fn stone(b: &mut Builder, o: [f32; 3], d: f32, seed: i32, base: [f32; 3], snow: f32, snow_color: [f32; 3], lat: usize, lon: usize) {
    stone_shaped(b, o, d, seed, base, snow, snow_color, lat, lon, &Shape::PLAIN);
}

fn stone_shaped(b: &mut Builder, o: [f32; 3], d: f32, seed: i32, base: [f32; 3], snow: f32, snow_color: [f32; 3], lat: usize, lon: usize, shape: &Shape) {
    let mut rings: Vec<Vec<u32>> = Vec::new();
    let r0 = d * 0.5;
    let flat = 0.62 * shape.flat; // squashed: rocks sit, they do not stand
    for i in 0..=lat {
        let phi = i as f32 / lat as f32 * std::f32::consts::PI; // 0 top .. pi bottom
        let mut ring = Vec::new();
        for j in 0..lon {
            let th = j as f32 / lon as f32 * std::f32::consts::TAU;
            let dir = [phi.sin() * th.cos(), phi.cos(), phi.sin() * th.sin()];
            // Lumps from noise on the sphere's surface, plus a sharper second octave.
            let nz = fbm2(dir[0] as f64 * 2.2 + seed as f64, dir[2] as f64 * 2.2 + dir[1] as f64 * 1.7, seed, 3) as f32;
            let facet = fbm2(dir[0] as f64 * 5.0 + 9.0, dir[1] as f64 * 5.0 + dir[2] as f64 * 3.0, seed + 1, 2) as f32;
            let rr = r0 * (0.62 + 0.7 * nz + 0.18 * facet);
            // Sunk: the lowest lump (rr >= 0.62 r0) ends well under `o`, so no side floats over a slope.
            // (the sunk part keeps its depth whatever the height, so the stone never floats)
            let local = [dir[0] * rr, r0 * 0.62 * 0.3 + dir[1] * rr * flat, dir[2] * rr];
            let local = if shape.is_plain() { local } else { shape.apply(local) };
            let p = [o[0] + local[0], o[1] + local[1], o[2] + local[2]];
            let up = dir[1].max(0.0);
            let shade = 0.55 + 0.7 * nz - 0.2 * (1.0 - up);
            let snowy = if snow > 0.0 { ((up - (1.0 - snow) * 0.6) * 3.0).clamp(0.0, 1.0) * snow.min(1.0) * 1.3 } else { 0.0 };
            let normal = if shape.is_plain() { [dir[0], dir[1] * 1.2, dir[2]] } else { shape.apply([dir[0], dir[1] * 1.2, dir[2]]) };
            ring.push(b.vertex(p, normal, mix(scale(base, shade), snow_color, snowy.clamp(0.0, 1.0))));
        }
        rings.push(ring);
    }
    for i in 0..lat {
        let (a, c) = (&rings[i], &rings[i + 1]);
        for j in 0..lon {
            let k = (j + 1) % lon;
            b.tri(a[j], c[j], c[k]);
            b.tri(a[j], c[k], a[k]);
        }
    }
}

/// A palm at `o` (the foot), `h` tall, its crown `crown` in radius, in world units.
fn palm(b: &mut Builder, o: [f32; 3], h: f32, crown: f32, yaw: f32, rnd: &mut Mulberry32, base: [f32; 3]) {
    let trunk = [0.34, 0.25, 0.17];
    let lean = (0.06 + 0.14 * rnd.next() as f32) * h;
    let (dx, dz) = (yaw.cos(), yaw.sin());
    let centre = |t: f32| [o[0] + dx * lean * t * t, o[1] + h * t, o[2] + dz * lean * t * t];
    let (sections, sides) = (10usize, 6usize);
    let mut rings: Vec<Vec<u32>> = Vec::new();
    for i in 0..=sections {
        let t = i as f32 / sections as f32;
        let (c, r) = (centre(t), h * (0.03 - 0.013 * t));
        // dark rings every other section: the scars of the old fronds
        let tone = if i % 2 == 0 { 0.8 } else { 1.0 };
        rings.push(
            (0..sides)
                .map(|k| {
                    let a = k as f32 / sides as f32 * std::f32::consts::TAU;
                    b.vertex([c[0] + a.cos() * r, c[1], c[2] + a.sin() * r], [a.cos(), 0.0, a.sin()], scale(trunk, tone))
                })
                .collect(),
        );
    }
    for i in 0..sections {
        b.band(&rings[i], &rings[i + 1]);
    }
    // The crown: fronds that rise a little, then arch over and droop, each a strip that narrows to a tip.
    let top = centre(1.0);
    let n = 10 + (rnd.next() * 3.0) as usize;
    let segs = 7usize;
    for f in 0..n {
        let a = f as f32 / n as f32 * std::f32::consts::TAU + rnd.next() as f32 * 0.3;
        let len = crown * (0.8 + 0.4 * rnd.next() as f32);
        let (d, perp) = ([a.cos(), 0.0, a.sin()], [-a.sin(), 0.0, a.cos()]);
        let tone = 0.8 + 0.4 * rnd.next() as f32;
        let (mut left, mut right) = (Vec::new(), Vec::new());
        for s in 0..=segs {
            let u = s as f32 / segs as f32;
            let p = [top[0] + d[0] * len * u, top[1] + len * (0.5 * u - 0.95 * u * u), top[2] + d[2] * len * u];
            let w = crown * 0.13 * (u * std::f32::consts::PI).sin().powf(0.6).max(0.05);
            // paler toward the tip
            let col = mix(scale(base, tone), scale(base, tone * 1.5), u);
            left.push(b.vertex([p[0] - perp[0] * w, p[1], p[2] - perp[2] * w], [0.0, 1.0, 0.0], col));
            right.push(b.vertex([p[0] + perp[0] * w, p[1], p[2] + perp[2] * w], [0.0, 1.0, 0.0], col));
        }
        for s in 0..segs {
            // both faces: a frond is seen from above and below
            b.tri(left[s], right[s], left[s + 1]);
            b.tri(right[s], right[s + 1], left[s + 1]);
            b.tri(left[s], left[s + 1], right[s]);
            b.tri(right[s], left[s + 1], right[s + 1]);
        }
    }
}

/// A ragged clump of leaves centred on `c`, `d` across: big lumps and a fine ragged edge, speckled light and dark,
/// lighter on top and darker underneath.
fn leaf_lump(b: &mut Builder, c: [f32; 3], d: f32, seed: i32, base: [f32; 3]) {
    let (lat, lon) = (8usize, 14usize);
    let r0 = d * 0.5;
    let mut rings: Vec<Vec<u32>> = Vec::new();
    for i in 0..=lat {
        let phi = i as f32 / lat as f32 * std::f32::consts::PI;
        let mut ring = Vec::new();
        for j in 0..lon {
            let th = j as f32 / lon as f32 * std::f32::consts::TAU;
            let dir = [phi.sin() * th.cos(), phi.cos(), phi.sin() * th.sin()];
            let big = fbm2(dir[0] as f64 * 2.2 + seed as f64, dir[2] as f64 * 2.2 + dir[1] as f64 * 1.8, seed, 3) as f32;
            let fine = fbm2(dir[0] as f64 * 7.0 + 3.0, dir[2] as f64 * 7.0 + dir[1] as f64 * 6.0, seed + 5, 2) as f32;
            let rr = r0 * (0.5 + 0.7 * big + 0.5 * (fine - 0.35));
            let shade = 0.45 + 0.6 * (dir[1] * 0.5 + 0.5) + 0.55 * (fine - 0.5);
            ring.push(b.vertex([c[0] + dir[0] * rr, c[1] + dir[1] * rr * 0.7, c[2] + dir[2] * rr], dir, scale(base, shade.max(0.2))));
        }
        rings.push(ring);
    }
    for i in 0..lat {
        let (a, e) = (&rings[i], &rings[i + 1]);
        for j in 0..lon {
            let k = (j + 1) % lon;
            b.tri(a[j], e[j], e[k]);
            b.tri(a[j], e[k], a[k]);
        }
    }
}

/// A thin tapered four-sided tube from `from` to `to`.
fn branch(b: &mut Builder, from: [f32; 3], to: [f32; 3], r_from: f32, r_to: f32, col: [f32; 3]) {
    let d = unit([to[0] - from[0], to[1] - from[1], to[2] - from[2]]);
    let side = unit(if d[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [-d[2], 0.0, d[0]] });
    let up = [d[1] * side[2] - d[2] * side[1], d[2] * side[0] - d[0] * side[2], d[0] * side[1] - d[1] * side[0]];
    let ring = |b: &mut Builder, p: [f32; 3], r: f32| -> Vec<u32> {
        (0..4)
            .map(|k| {
                let a = k as f32 / 4.0 * std::f32::consts::TAU;
                let n = [side[0] * a.cos() + up[0] * a.sin(), side[1] * a.cos() + up[1] * a.sin(), side[2] * a.cos() + up[2] * a.sin()];
                b.vertex([p[0] + n[0] * r, p[1] + n[1] * r, p[2] + n[2] * r], n, col)
            })
            .collect()
    };
    let (lo, hi) = (ring(b, from, r_from), ring(b, to, r_to));
    b.band(&lo, &hi);
    // either winding is seen from some side: draw the tube both ways so no branch vanishes
    let n = lo.len();
    for i in 0..n {
        let j = (i + 1) % n;
        b.tri(lo[i], hi[i], hi[j]);
        b.tri(lo[i], hi[j], lo[j]);
    }
}

/// A broadleaf tree at `o`, `h` tall, its canopy `w` wide: a trunk that forks into branches carrying many small ragged clumps
/// of leaves, in a wide flattened crown, so that it does not read as one ball.
fn broadleaf(b: &mut Builder, o: [f32; 3], h: f32, w: f32, yaw: f32, rnd: &mut Mulberry32, base: [f32; 3], seed: i32) {
    let trunk = [0.26, 0.19, 0.13];
    let lean = (rnd.next() as f32 - 0.5) * 0.12 * h;
    let (dx, dz) = (yaw.cos(), yaw.sin());
    let fork = 0.42; // the trunk's height (share of `h`) where it forks
    let centre = |t: f32| [o[0] + dx * lean * t, o[1] + h * fork * t, o[2] + dz * lean * t];
    let (sections, sides) = (5usize, 7usize);
    let mut rings: Vec<Vec<u32>> = Vec::new();
    for i in 0..=sections {
        let t = i as f32 / sections as f32;
        let (c, r) = (centre(t), h * (0.034 - 0.016 * t));
        rings.push(
            (0..sides)
                .map(|k| {
                    let a = k as f32 / sides as f32 * std::f32::consts::TAU;
                    b.vertex([c[0] + a.cos() * r, c[1], c[2] + a.sin() * r], [a.cos(), 0.0, a.sin()], scale(trunk, 0.7 + 0.3 * t))
                })
                .collect(),
        );
    }
    for i in 0..sections {
        b.band(&rings[i], &rings[i + 1]);
    }
    let top = centre(1.0);
    // Clumps in a wide, flat crown (an umbrella): wider in the middle, each on a branch from the fork.
    let clumps = 11 + (rnd.next() * 6.0) as usize;
    for k in 0..clumps {
        let a = rnd.next() as f32 * std::f32::consts::TAU;
        let up = rnd.next() as f32; // 0 = low in the crown, 1 = high
        let spread = (1.0 - 0.55 * (2.0 * up - 1.0).powi(2)) * (0.25 + 0.75 * (rnd.next() as f32).sqrt());
        let c = [top[0] + a.cos() * w * 0.5 * spread, top[1] + h * (0.1 + 0.42 * up), top[2] + a.sin() * w * 0.5 * spread];
        let d = w * (0.26 + 0.2 * rnd.next() as f32);
        let tone = 0.7 + 0.6 * rnd.next() as f32;
        // a branch from the fork to the clump (a little short of its middle)
        let end = [top[0] + (c[0] - top[0]) * 0.8, top[1] + (c[1] - top[1]) * 0.8, top[2] + (c[2] - top[2]) * 0.8];
        branch(b, top, end, h * 0.014, h * 0.006, scale(trunk, 0.9));
        leaf_lump(b, c, d, seed + k as i32 * 17, scale(base, tone));
    }
}

/// A low bush at `o`, `h` tall and `w` across: several ragged clumps of leaves (some almost black, some light) round a small stem.
fn bush(b: &mut Builder, o: [f32; 3], h: f32, w: f32, rnd: &mut Mulberry32, base: [f32; 3], seed: i32) {
    let clumps = 4 + (rnd.next() * 4.0) as usize;
    for k in 0..clumps {
        let a = rnd.next() as f32 * std::f32::consts::TAU;
        let r = w * 0.5 * (rnd.next() as f32).sqrt();
        let c = [o[0] + a.cos() * r, o[1] + h * (0.28 + 0.3 * rnd.next() as f32), o[2] + a.sin() * r];
        let d = w * (0.34 + 0.28 * rnd.next() as f32);
        // from nearly black to light: the contrast of dense leaves
        let tone = 0.35 + 1.0 * rnd.next() as f32;
        leaf_lump(b, c, d, seed + k as i32 * 11, scale(base, tone));
    }
}

/// The most props of one group (or stones of a ground) that are placed, whatever a file asks for.
pub const MAX_PROPS: u32 = 20_000;

/// A ring that refused this many spots in a row is full: the search stops there.
const MAX_MISSES: usize = 20_000;

/// Draws spots until there are `count` of them, none closer than `min_gap` to another.
fn spots(count: u32, tries_each: usize, min_gap: f64, mut draw: impl FnMut() -> Option<(f64, f64)>) -> Vec<(f64, f64)> {
    let count = count.min(MAX_PROPS) as usize;
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let mut misses = 0;
    for _ in 0..count * tries_each {
        if pts.len() >= count || misses >= MAX_MISSES {
            break;
        }
        match draw().filter(|p| min_gap <= 0.0 || pts.iter().all(|q| (q.0 - p.0).hypot(q.1 - p.1) >= min_gap)) {
            Some(p) => {
                pts.push(p);
                misses = 0;
            }
            None => misses += 1,
        }
    }
    pts
}

/// Where the props stand: random spots in the ring, no two closer than `min_gap` (radii). Deterministic.
pub fn scatter_points(spec: &ScatterSpec) -> Vec<(f64, f64)> {
    scatter_points_avoiding(spec, &|_, _| false)
}

/// Like [`scatter_points`], never putting a prop where `skip(x, z)` (model radii) says no: a path, a clearing.
pub fn scatter_points_avoiding(spec: &ScatterSpec, skip: &dyn Fn(f64, f64) -> bool) -> Vec<(f64, f64)> {
    // placed by hand: where the scene says, whatever is there
    if !spec.points.is_empty() {
        return spec.points.iter().map(|p| (p[0], p[1])).collect();
    }
    let mut rnd = Mulberry32::new((spec.seed + 7919) as u32);
    let (lo, hi) = (spec.min_radius, spec.max_radius.max(spec.min_radius + 0.01));
    spots(spec.count, 30, spec.min_gap, || {
        let a = rnd.next() * std::f64::consts::TAU;
        let r = (lo * lo + rnd.next() * (hi * hi - lo * lo)).sqrt();
        let p = (a.cos() * r, a.sin() * r);
        (!skip(p.0, p.1)).then_some(p)
    })
}

/// The lowest height of the ground within `reach` radii of `(x, z)` (the centre and eight points round it).
pub fn lowest_under(height: &dyn Fn(f64, f64) -> f64, x: f64, z: f64, reach: f64) -> f64 {
    let mut low = height(x, z);
    for k in 0..8 {
        let a = k as f64 / 8.0 * std::f64::consts::TAU;
        low = low.min(height(x + a.cos() * reach, z + a.sin() * reach));
    }
    low
}

/// Where a group stands when it is `on_trail`: spread along the path and its edges, `count` of them, deterministic.
pub fn scatter_points_on_trail(spec: &ScatterSpec, trail: &[crate::trail::TrailPoint]) -> Vec<(f64, f64)> {
    let mut rnd = Mulberry32::new((spec.seed + 7919) as u32);
    if trail.is_empty() {
        return Vec::new();
    }
    spots(spec.count, 12, spec.min_gap, || {
        let p = trail[(rnd.next() * trail.len() as f64) as usize % trail.len()];
        // across the width and a little beyond the edges, thicker toward the middle
        let u = (rnd.next() + rnd.next() - 1.0) * (p.neg.max(p.pos) * 1.15 + 0.3);
        Some((p.x - p.dir.1 * u, p.z + p.dir.0 * u))
    })
}

/// The merged mesh of every prop. `height(x, z)` is the ground's height in model radii.
pub fn scatter_mesh(spec: &ScatterSpec, ctx: &ModelContext, height: &dyn Fn(f64, f64) -> f64) -> TerrainMesh {
    scatter_mesh_avoiding(spec, ctx, height, &|_, _| false)
}

/// Like [`scatter_mesh`], keeping the props off the places where `skip(x, z)` (model radii) is true.
pub fn scatter_mesh_avoiding(spec: &ScatterSpec, ctx: &ModelContext, height: &dyn Fn(f64, f64) -> f64, skip: &dyn Fn(f64, f64) -> bool) -> TerrainMesh {
    scatter_mesh_at(spec, ctx, height, &scatter_points_avoiding(spec, skip))
}

/// The mesh of the props standing at the given points (model radii), however they were chosen.
pub fn scatter_mesh_at(spec: &ScatterSpec, ctx: &ModelContext, height: &dyn Fn(f64, f64) -> f64, points: &[(f64, f64)]) -> TerrainMesh {
    scatter_mesh_clear(spec, ctx, height, points, &Obstacles::default())
}

/// [`scatter_mesh_at`] without the props that would go into the model. The others are the same: each prop is built, then
/// taken out, so the random numbers run as before.
pub fn scatter_mesh_clear(spec: &ScatterSpec, ctx: &ModelContext, height: &dyn Fn(f64, f64) -> f64, points: &[(f64, f64)], clear_of: &Obstacles) -> TerrainMesh {
    let mut mesh = TerrainMesh::default();
    let mut rnd = Mulberry32::new((spec.seed + 31) as u32);
    let mut shape_rnd = Mulberry32::new((spec.seed + 977) as u32);
    let tint = rgb(spec.tint);
    let colors: Vec<[f32; 3]> = if spec.colors.is_empty() { vec![[0.3; 3]] } else { spec.colors.iter().map(|&c| { let c = rgb(c); [c[0] * tint[0], c[1] * tint[1], c[2] * tint[2]] }).collect() };
    let snow_color = rgb(spec.snow_color);
    for &(x, z) in points {
        let m = &mesh;
        let before = [m.positions.len(), m.normals.len(), m.tints.len(), m.local.len(), m.uv.len(), m.indices.len()];
        let mut b = Builder { m: &mut mesh };
        let var = 1.0 + (rnd.next() * 2.0 - 1.0) * spec.size_var;
        let size = spec.size * var * ctx.radius;
        // The lowest ground under the prop's footprint, so that on a slope it is buried on the uphill side and never floats.
        let reach = match spec.kind {
            ScatterKind::Boulder => spec.size * var * 0.7,
            ScatterKind::Pebble => spec.size * var * 0.6,
            ScatterKind::Bush => spec.size * var * spec.width * 0.4,
            _ => spec.size * var * 0.06,
        };
        let low = lowest_under(height, x, z, reach);
        let ground = ctx.ground_y - 0.2 + low * ctx.radius;
        let o = [(ctx.center[0] + x * ctx.radius) as f32, ground as f32, (ctx.center[2] + z * ctx.radius) as f32];
        let base = colors[(rnd.next() * colors.len() as f64) as usize % colors.len()];
        match spec.kind {
            ScatterKind::Conifer => {
                let yaw = rnd.next() as f32 * std::f32::consts::TAU;
                conifer(&mut b, o, size as f32, (size * spec.width) as f32, yaw, &mut rnd, base, spec.snow as f32, snow_color);
            }
            ScatterKind::Palm => {
                let yaw = rnd.next() as f32 * std::f32::consts::TAU;
                palm(&mut b, o, size as f32, (size * spec.width) as f32, yaw, &mut rnd, base);
            }
            ScatterKind::Pebble => stone(&mut b, o, size as f32, (rnd.next() * 1000.0) as i32 + spec.seed, base, 0.0, snow_color, 4, 7),
            ScatterKind::Bush => bush(&mut b, o, size as f32, (size * spec.width) as f32, &mut rnd, base, spec.seed + (x * 100.0) as i32),
            ScatterKind::Tree => {
                let yaw = rnd.next() as f32 * std::f32::consts::TAU;
                broadleaf(&mut b, o, size as f32, (size * spec.width) as f32, yaw, &mut rnd, base, spec.seed + (x * 100.0) as i32);
            }
            ScatterKind::Boulder => {
                // the shape has its own random numbers: the layout and the colours of the group do not move when it is changed
                let shape = if spec.stretch == 1.0 && spec.tilt <= 0.0 {
                    Shape { flat: spec.flat as f32, ..Shape::PLAIN }
                } else {
                    let yaw = (spec.heading + (shape_rnd.next() - 0.5) * 360.0 * spec.heading_var.clamp(0.0, 1.0)).to_radians() as f32;
                    let lean = spec.tilt.to_radians();
                    Shape { flat: spec.flat as f32, stretch: spec.stretch as f32, yaw: -yaw, tilt_x: ((shape_rnd.next() * 2.0 - 1.0) * lean) as f32, tilt_z: ((shape_rnd.next() * 2.0 - 1.0) * lean) as f32 }
                };
                boulder(&mut b, o, size as f32, (rnd.next() * 1000.0) as i32 + spec.seed, base, spec.snow as f32, snow_color, &shape)
            }
        }
        if clear_of.touches_points(&mesh.positions[before[0]..]) {
            mesh.positions.truncate(before[0]);
            mesh.normals.truncate(before[1]);
            mesh.tints.truncate(before[2]);
            mesh.local.truncate(before[3]);
            mesh.uv.truncate(before[4]);
            mesh.indices.truncate(before[5]);
        }
    }
    mesh
}

#[cfg(test)]
mod shape_tests {
    use super::*;

    fn extent(spec: &ScatterSpec) -> ([f32; 2], [f32; 2], usize) {
        let ctx = ModelContext { center: [0.0; 3], radius: 100.0, ground_y: 0.0 };
        let m = scatter_mesh_at(spec, &ctx, &|_, _| 0.0, &[(0.0, 0.0)]);
        let (mut x, mut z) = ([f32::MAX, f32::MIN], [f32::MAX, f32::MIN]);
        for p in &m.positions {
            x = [x[0].min(p[0]), x[1].max(p[0])];
            z = [z[0].min(p[2]), z[1].max(p[2])];
        }
        (x, z, m.positions.len())
    }

    #[test]
    fn a_stretched_boulder_is_longer_along_its_heading_and_a_plain_one_is_unchanged() {
        let base = ScatterSpec { kind: ScatterKind::Boulder, size: 0.5, size_var: 0.0, colors: vec![0x888888], ..ScatterSpec::default() };
        let plain = extent(&base);
        assert_eq!(plain, extent(&ScatterSpec { heading: 40.0, heading_var: 0.0, ..base.clone() }), "heading alone changes nothing without stretch or tilt");
        let long = extent(&ScatterSpec { stretch: 3.0, heading: 0.0, heading_var: 0.0, ..base.clone() });
        let (wx, wz) = (long.0[1] - long.0[0], long.1[1] - long.1[0]);
        assert!(wx > wz * 1.8, "long along the heading (x), not along z: {wx} vs {wz}");
        let turned = extent(&ScatterSpec { stretch: 3.0, heading: 90.0, heading_var: 0.0, ..base.clone() });
        assert!((turned.1[1] - turned.1[0]) > (turned.0[1] - turned.0[0]) * 1.8, "heading 90 turns it onto z");
        assert!(extent(&ScatterSpec { tilt: 30.0, ..base }).2 == plain.2, "same number of vertices");
    }
}

#[cfg(test)]
mod tree_tests {
    use super::*;

    fn mesh_of(kind: ScatterKind, width: f64) -> TerrainMesh {
        let spec = ScatterSpec { kind, count: 6, size: 3.0, width, colors: vec![0x2a6a1c], ..ScatterSpec::default() };
        let ctx = ModelContext { center: [0.0; 3], radius: 100.0, ground_y: 0.0 };
        scatter_mesh(&spec, &ctx, &|_, _| 0.0)
    }

    #[test]
    fn palms_and_trees_are_real_geometry_standing_on_the_ground() {
        for (kind, width) in [(ScatterKind::Palm, 0.36), (ScatterKind::Tree, 0.8), (ScatterKind::Bush, 1.6), (ScatterKind::Pebble, 1.0)] {
            let m = mesh_of(kind, width);
            assert!(m.indices.len() > 100 && m.indices.len().is_multiple_of(3), "{kind:?} has triangles");
            assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()), "{kind:?} indices in range");
            assert!(m.positions.iter().all(|p| p.iter().all(|c| c.is_finite())), "{kind:?} finite");
            let (lo, hi) = m.positions.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
            // at the ground, a little buried at most (12% of the height; a stone sinks up to a third of its width): nothing floats, nothing sinks away
            let buried = if kind == ScatterKind::Pebble { 125.0 } else { 36.0 };
            assert!(lo > -0.21 - buried && lo < 5.0, "{kind:?} starts at the ground, got {lo}");
            assert!(hi > 100.0, "{kind:?} is as tall as asked (3 radii of 100): got {hi}");
        }
    }

    #[test]
    fn the_new_kinds_survive_json() {
        for kind in [ScatterKind::Palm, ScatterKind::Tree, ScatterKind::Bush, ScatterKind::Pebble] {
            let spec = ScatterSpec { kind, ..ScatterSpec::default() };
            let back: ScatterSpec = serde_json::from_str(&serde_json::to_string(&spec).unwrap()).unwrap();
            assert_eq!(spec, back);
        }
    }
}

#[cfg(test)]
mod avoid_tests {
    use super::*;

    #[test]
    fn gravel_on_the_trail_stands_on_it_and_along_its_edges_and_nowhere_else() {
        let trail = crate::trail::trail_points(&crate::trail::TrailSpec::default());
        let spec = ScatterSpec { count: 300, min_gap: 0.05, on_trail: true, ..ScatterSpec::default() };
        let pts = scatter_points_on_trail(&spec, &trail);
        assert!(pts.len() > 250, "a good many fit: {}", pts.len());
        assert!(pts.iter().all(|&(x, z)| crate::trail::near_trail(&trail, 0.5, x, z)), "all on or beside the trail");
        assert!(scatter_points_on_trail(&spec, &[]).is_empty(), "no trail, no gravel");
    }

    #[test]
    fn props_stay_off_the_places_that_are_skipped_and_the_count_still_counts() {
        let spec = ScatterSpec { count: 60, min_radius: 3.0, max_radius: 15.0, min_gap: 0.3, ..ScatterSpec::default() };
        let all = scatter_points(&spec);
        let off_the_band = scatter_points_avoiding(&spec, &|x, _| x.abs() < 2.0);
        assert!(all.iter().any(|p| p.0.abs() < 2.0), "without a skip some stand in the band");
        assert!(off_the_band.iter().all(|p| p.0.abs() >= 2.0), "with it none does");
        assert_eq!(off_the_band.len(), 60, "the others fill the count");
    }
}

#[cfg(test)]
mod limits {
    use super::*;

    #[test]
    fn a_huge_count_is_bounded() {
        // as found in a scene file: far more trees than the ring can hold
        let spec = ScatterSpec { count: 650_000, min_radius: 0.0, max_radius: 25.0, min_gap: 1.6, ..ScatterSpec::default() };
        let start = std::time::Instant::now();
        let points = scatter_points(&spec);
        println!("{} points in {:?}", points.len(), start.elapsed());
        assert!(start.elapsed().as_secs() < 5);
        assert!(points.len() > 100);
        assert!(scatter_points(&ScatterSpec { count: u32::MAX, min_gap: 0.0, ..ScatterSpec::default() }).len() <= MAX_PROPS as usize);
    }
}
