//! The state of a staging as plain data: lights, sky, ground (colours are `0xRRGGBB`, distances in
//! model radii).

use crate::lights::LightSpec;
use crate::sky::SkySpec;
use crate::texture::Procedural;

/// Where the loaded model is and how big, in world space; the staging is arranged around it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelContext {
    pub center: [f64; 3],
    /// Radius of the sphere around the model.
    pub radius: f64,
    /// World y of the lowest point of the model (the ground level).
    pub ground_y: f64,
}

impl Default for ModelContext {
    fn default() -> Self {
        ModelContext { center: [0.0; 3], radius: 200.0, ground_y: 0.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroundShape {
    Disc,
    Square,
}

/// A material worked out point by point from the position (no picture, so it never repeats), its grain in model radii.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialKind {
    #[default]
    Concrete,
    Asphalt,
    /// Mown grass: blades, clumps, dry patches (`wear`) and mowing stripes (`joints` = their width).
    Grass,
    /// A chequered flag in the tint of the surface: `joints` = side of a cell, `angle`, `diamond`, `wave` and
    /// `contrast`.
    Checker,
}

/// The material of a surface and its state.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct MaterialSpec {
    pub kind: MaterialKind,
    /// 0 (new) to 1: polished patches, pits and chips.
    pub wear: f64,
    /// 0 (dry) to 1: puddles that darken and mirror.
    pub wet: f64,
    /// Side of the slabs in model radii, between their joints; 0 = none.
    pub joints: f64,
    /// 0 to 1.
    pub cracks: f64,
    /// 0 to 1: oily, darker blotches.
    pub stains: f64,
    /// Of a [`MaterialKind::Checker`]: 0 squares to 1 tall lozenges.
    pub diamond: f64,
    /// Of a [`MaterialKind::Checker`]: 0 flat to 1, rippling like a flag in the wind, with its folds shaded.
    pub wave: f64,
    /// Of a [`MaterialKind::Checker`]: the pattern turned on its surface, degrees.
    pub angle: f64,
    /// Of a [`MaterialKind::Checker`]: 0 (one grey) to 1 (black and the full colour).
    pub contrast: f64,
}

/// A surface look: a procedural pattern tinted by `color`, or just the colour.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TextureSpec {
    /// The pattern, tinted by `color`; `None` is a plain colour.
    pub procedural: Option<Procedural>,
    pub color: u32,
    /// Size of one tile in LDU (the pattern keeps its scale on any ground).
    pub tile_size: f64,
    /// Relief of the pattern, 0-4 (a normal map is derived from it).
    pub bump: f64,
    pub roughness: f64,
    pub metalness: f64,
    /// Read the colour map twice, at two scales and angles, and blend: hides the repetition.
    pub anti_tiling: bool,
    /// Concrete or asphalt instead of the pattern (which is then ignored).
    pub material: Option<MaterialSpec>,
}

impl Default for TextureSpec {
    fn default() -> Self {
        TextureSpec { procedural: None, color: 0xffffff, tile_size: 200.0, bump: 0.0, roughness: 0.8, metalness: 0.0, anti_tiling: false, material: None }
    }
}

/// Stones scattered around the model. Sizes and distances are in model radii.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct RocksSpec {
    pub count: Option<u32>,
    pub size: Option<f64>,
    pub color: Option<u32>,
    pub min_radius: Option<f64>,
    pub max_radius: Option<f64>,
    /// How much each stone's shade differs from `color`, 0-1 (default 0: all alike).
    pub color_variation: Option<f64>,
    /// How much the sizes differ, 0-2 (default 1; 0 = all the same size).
    pub size_variation: Option<f64>,
    /// How far a stone is from round in plan view, 0-2 (default 1; 0 = round).
    pub irregularity: Option<f64>,
    /// Multiplies the height of the stones (default 1; below 1 they are flatter).
    pub height: Option<f64>,
    /// How much the stones' heading is free, 0-1 (default 1: every direction; 0 = all alike).
    pub spin: Option<f64>,
    /// Up to how many degrees a stone leans over (default 0: all upright).
    pub tilt: Option<f64>,
    /// Another arrangement of the same stones: added to the scene's seed (default 0).
    pub seed: Option<i32>,
}

/// Distance fog of a ground that goes to the horizon (`GroundSpec::horizon`). Distances are in model
/// radii from the eye. Plain numbers, so each one can be animated.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct FogSpec {
    /// Where the fog starts.
    pub start: f64,
    /// Where it reaches its full thickness; 0 = automatic (9/10 of the ground's size, at least twice `start`).
    pub end: f64,
    /// Thickness: the share (0-1) of the fog colour that covers things at `end` and beyond.
    pub density: f64,
    /// Fog colour (`0xRRGGBB`); `None` = the sky's horizon colour.
    pub color: Option<u32>,
    /// `start` and `end` are shares (0-1) of the ground's size instead of radii, so the fog follows the edge of the map when it is resized.
    pub relative: bool,
    /// Distances are counted from the middle of the map (its edge, by the shape of the ground) instead of from the eye: the fog is the same
    /// seen from anywhere, so the end of the map dissolves alike all the way round it.
    pub from_edge: bool,
}

impl Default for FogSpec {
    fn default() -> Self {
        FogSpec { start: 5.0, end: 0.0, density: 1.0, color: None, relative: false, from_edge: true }
    }
}

/// Water lying on a ground: a smooth, glossy plane at a fixed level that shows only where the relief is
/// lower, so it fills hollows and the floor of a valley (ponds, a stream). Opaque; it reflects the sky.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WaterSpec {
    /// Height of the surface above the ground's base level, in model radii (the floor of a shaped ground
    /// is about 0 to 0.06): a little above 0 floods the lowest hollows, more floods a wider floor.
    pub level: f64,
    /// Colour of the water (`0xRRGGBB`).
    pub color: u32,
    /// 0 = a mirror, 1 = matt.
    pub roughness: f64,
    /// Radius round the model kept dry, in model radii.
    pub hole: f64,
    /// Fluctuations of blue and black in the water (0 = a flat colour, 1 = clear patches of dark and deep blue).
    pub variation: f64,
    /// Height of the swell, in model radii (0 = a flat sea). Made by noise like the dunes of a desert, and calm round the model.
    pub wave_height: f64,
    /// Size of one wave, in model radii.
    pub wave_scale: f64,
    /// Moves the swell (radii): key it to make the sea move.
    pub wave_phase: f64,
    /// Radius of the calm zone round the model (beyond the dry `hole`, if any), in model radii: no swell and no foam there, so that the model shows well; the swell grows beyond it.
    pub calm: f64,
    /// Foam on the crests of the waves, 0-1.
    pub foam: f64,
    /// How far the sea floor lies below the model's base (model radii; 0 = the floor is at the model's base). With it the water level (`level`) is the model's draft: a floating model sits in the water, and the floor stays well below the swell. The dry `hole` keeps the model's own level.
    pub seabed: f64,
    /// Foam along the shore: it shows where the water is shallower than this depth (model radii; 0 = none). A gentle shore gives a wide band.
    pub shore_foam: f64,
}

impl Default for WaterSpec {
    fn default() -> Self {
        WaterSpec { level: 0.03, color: 0x2d5a5a, roughness: 0.04, hole: 3.2, variation: 0.7, wave_height: 0.0, wave_scale: 3.0, wave_phase: 0.0, calm: 3.0, seabed: 0.0, foam: 0.0, shore_foam: 0.0 }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct GroundSpec {
    pub shape: GroundShape,
    /// Half side (or radius) in model radii.
    pub size: f64,
    /// Height of the highest dunes, in model radii. 0 = flat.
    pub relief: f64,
    /// Size of the dunes, in model radii.
    pub relief_scale: f64,
    /// Fraction of the radius over which the edge fades into the sky (0 = hard edge).
    pub edge_fade: f64,
    /// Strength (0-1) of the broad colour variation.
    pub variation: f64,
    pub texture: TextureSpec,
    pub rocks: Option<RocksSpec>,
    pub seed: i32,
    pub flat_radius: Option<f64>,
    /// Infinite ground: it fades into the sky's horizon colour with fog, so there is no visible edge.
    pub horizon: bool,
    /// Settings of that fog; `None` = the defaults.
    pub fog: Option<FogSpec>,
    /// Water on the ground (ponds, a flooded floor); `None` = dry.
    pub water: Option<WaterSpec>,
    /// The light the ground gives off by itself (0 = none): an ambient light for the ground alone, which does not brighten the model.
    pub glow: f64,
    /// A path across the ground, through the model's centre (see `trail`); `None` = none.
    pub trail: Option<crate::trail::TrailSpec>,
    /// How much the ground mirrors the model and the setting, 0 (matt) to 1 (a mirror). Needs a
    /// smooth ground (low roughness) to look right.
    pub reflection: f64,
    /// Blur of that reflection, in 0-3 (0 = sharp).
    pub reflection_blur: f64,
    /// A shaped landscape (a canyon...) replacing the noise relief; `None` = dunes by `relief`.
    pub style: Option<crate::landscape::TerrainStyle>,
    /// Ambient occlusion baked into the relief's colours (0 = none, 1 = strong): crevices and wall
    /// feet darken.
    pub ao: f64,
    /// The sun's shadows cast by the relief onto itself (0-1); needs a directional light.
    pub self_shadow: f64,
    /// Leave out the stones and props that would go into the model (a pebble inside a tyre).
    pub clear_under_model: bool,
    /// Paint on the ground: lines, arrows, parking bays... (see [`crate::paint`]).
    pub paint: Vec<crate::paint::PaintSpec>,
    /// Soft hills that move with the spots.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roll: Option<RollSpec>,
}

impl Default for GroundSpec {
    fn default() -> Self {
        GroundSpec {
            shape: GroundShape::Disc,
            size: 6.0,
            relief: 0.0,
            relief_scale: 3.0,
            edge_fade: 0.0,
            variation: 0.0,
            texture: TextureSpec::default(),
            rocks: None,
            seed: 1,
            flat_radius: None,
            horizon: false,
            fog: None,
            water: None,
            glow: 0.0,
            trail: None,
            reflection: 0.0,
            reflection_blur: 1.0,
            style: None,
            ao: 0.0,
            self_shadow: 0.0,
            clear_under_model: false,
            paint: Vec::new(),
            roll: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WallSide {
    Back,
    Front,
    Left,
    Right,
}

impl WallSide {
    /// The angle (degrees, turning clockwise seen from above, 0 = behind the model) of the side a file of
    /// before the angle called by this name.
    pub fn angle(self) -> f64 {
        match self {
            WallSide::Back => 0.0,
            WallSide::Right => 90.0,
            WallSide::Front => 180.0,
            WallSide::Left => 270.0,
        }
    }
}

/// The plan view of a backdrop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WallShape {
    /// One straight wall.
    #[default]
    Flat,
    /// An arc of a circle round the model.
    Circle,
    /// A "C": the back wall and two wings reaching toward the model, with rounded corners.
    C,
}

/// How a picture is repeated on a backdrop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    /// One picture, in the middle of the placement area.
    #[default]
    None,
    X,
    Y,
    /// A grid.
    Xy,
}

/// A picture laid on a backdrop. Lengths are in model radii. The picture itself is not in the staging: `file` names it, and it
/// travels in the `.tsra` archive (`images/<file>`) or next to the scene file.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WallImage {
    pub file: String,
    pub repeat: Repeat,
    /// Width of one picture, as shown (after the turn).
    pub scale: f64,
    /// Space between two pictures, along X and along Y (what shows of the backdrop's colour).
    pub gap: [f64; 2],
    /// Space kept free along the edges of the backdrop: top, right, bottom, left.
    pub margin: [f64; 4],
    /// Quarter turns, clockwise (0-3).
    pub turn: u8,
    pub mirror_x: bool,
    pub mirror_y: bool,
    /// 0-1: how much the picture covers the colour behind it.
    pub opacity: f64,
}

impl Default for WallImage {
    fn default() -> Self {
        WallImage { file: String::new(), repeat: Repeat::None, scale: 1.0, gap: [0.0; 2], margin: [0.0; 4], turn: 0, mirror_x: false, mirror_y: false, opacity: 1.0 }
    }
}

/// A vertical panel standing around the model (a backdrop).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WallSpec {
    pub id: String,
    /// The name the panels and the timeline show; empty = a default one (the number). The `id` is the key of the timeline's tracks and never changes.
    pub name: String,
    /// Hidden = not drawn (the wall and its tracks stay).
    pub visible: bool,
    /// Older files: the side the wall stood on. Read once into `angle` (see `StageState::walls`), never written.
    #[serde(skip_serializing)]
    pub side: Option<WallSide>,
    /// Where the wall stands round the model, in degrees turning clockwise seen from above: 0 = behind it (the
    /// default view), 90 = to its right, 180 = in front, 270 = to its left. A circle or a C is centred on it.
    pub angle: f64,
    /// The plan view: one wall, a circular arc or a C. `Flat` is the only shape older files know.
    pub shape: WallShape,
    /// `Circle`: the angle the arc covers, in degrees, centred on `side` (the circle's radius is `distance`).
    pub arc: f64,
    /// `C`: how far the two wings reach back toward the model's centre from the wall, in model radii.
    pub wing: f64,
    /// `C`: the radius of the two vertical corners, in model radii (0 = sharp, but never less than `cove`).
    pub corner: f64,
    /// In model radii. Default 6.
    pub width: f64,
    /// In model radii. Default 3.
    pub height: f64,
    /// Gap from the model's centre, in model radii. Default 1.3.
    pub distance: f64,
    /// Radius, in model radii, of the curve that joins the wall to the floor (a studio "cove": no
    /// corner line). 0 = a flat wall meeting the floor at an angle.
    pub cove: f64,
    pub texture: TextureSpec,
    /// A picture on the backdrop, over its colour. Without one the backdrop is its `texture` (a colour or a pattern).
    pub image: Option<WallImage>,
}

impl WallSpec {
    /// What the panels and the timeline call it: its name, or its `id` when it has none.
    pub fn label(&self) -> &str {
        if self.name.is_empty() { &self.id } else { &self.name }
    }
}

impl Default for WallSpec {
    fn default() -> Self {
        WallSpec { id: "wall".into(), name: String::new(), visible: true, side: None, angle: 0.0, shape: WallShape::Flat, arc: 240.0, wing: 2.0, corner: 1.0, width: 6.0, height: 3.0, distance: 1.3, cove: 0.0, texture: TextureSpec::default(), image: None }
    }
}

/// A raised stage under the model: a slab with a (mirror) top and sides, standing on the floor. The
/// model rests on its top.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PlatformSpec {
    pub shape: GroundShape,
    /// Radius (disc) or half side (square), in model radii.
    pub radius: f64,
    /// Height of the slab, in model radii.
    pub height: f64,
    pub top: TextureSpec,
    /// How much the top mirrors what is around it (0-1) and how blurred (0-3).
    pub reflection: f64,
    pub reflection_blur: f64,
    pub side: TextureSpec,
}

impl Default for PlatformSpec {
    fn default() -> Self {
        PlatformSpec {
            shape: GroundShape::Disc,
            radius: 3.0,
            height: 0.12,
            top: TextureSpec { color: 0x07080b, roughness: 0.05, ..TextureSpec::default() },
            reflection: 0.9,
            reflection_blur: 0.8,
            side: TextureSpec { color: 0x17181c, roughness: 0.35, metalness: 0.6, ..TextureSpec::default() },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SolidShape {
    /// A box: `size` is width, height, depth.
    Box,
    /// A cylinder along Y: `size` is (diameter, length, diameter).
    Cylinder,
    /// A cone along Y, base down: `size` is (base diameter, height, base diameter).
    Cone,
    /// A ring (torus) lying in the XZ plane: `size` is its outer diameter on X and Z and its
    /// thickness on Y; the tube is a quarter of the diameter.
    Torus,
    /// A ball: `size` is its diameter on X, Y and Z (unequal values give an ellipsoid).
    Sphere,
}

/// Where a solid takes its place from, when not from its own `position`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Follow {
    /// Placed `offset` radii from a light along its beam, aimed like it (a lamp body, its lens).
    Beam { light: String, offset: f64 },
    /// A vertical rod from a light up to the height `top` (the bracket that hangs it).
    Rod { light: String, top: f64 },
}

/// Soft hills that belong to the setting: they move with its spots, and solids, lamps and ground paint follow them.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RollSpec {
    /// The most the ground rises or sinks, in model radii.
    pub height: f64,
    /// The distance from one hill to the next, in model radii.
    pub length: f64,
    #[serde(default)]
    pub seed: i32,
    /// A part of the setting that stays level, `[x0, z0, x1, z1]`, the hills rising around it.
    #[serde(default)]
    pub flat: Option<[f64; 4]>,
    /// Other places that stay level, `[x, z, radius]`: the foot of a building away from the main one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pads: Vec<[f64; 3]>,
    /// Where the model stands in the setting (the chosen spot) and the direction it faces; worked out, not written.
    #[serde(default)]
    pub at: [f64; 2],
    #[serde(default)]
    pub angle: f64,
    /// Set once the solids and lamps have been raised, so that a built setting is not raised again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub built: bool,
}

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl RollSpec {
    /// The height at `[x, z]` of the setting, before the model is taken into account.
    fn field(&self, x: f64, z: f64) -> f64 {
        let waves: f64 = [(0.55, 1.0, 0.4), (0.30, 1.73, 2.3), (0.15, 2.9, 4.6)]
            .iter()
            .enumerate()
            .map(|(i, &(share, often, turn))| {
                let (s, c) = f64::sin_cos(turn + self.seed as f64 * 1.7);
                share * (std::f64::consts::TAU * often * (x * c + z * s) / self.length.max(1.0) + self.seed as f64 * (i as f64 + 1.3)).sin()
            })
            .sum();
        let level = self.flat.map_or(1.0, |[x0, z0, x1, z1]| smooth(0.0, 14.0, (x0 - x).max(x - x1).max(0.0).hypot((z0 - z).max(z - z1).max(0.0))));
        let level = self.pads.iter().fold(level, |l, &[px, pz, r]| l * smooth(0.0, 14.0, ((x - px).hypot(z - pz) - r).max(0.0)));
        waves * level * self.height
    }

    /// The height of the ground at `(x, z)` round the model (model radii): none under the model, which stays level.
    pub fn at_model(&self, x: f64, z: f64) -> f64 {
        let (s, c) = self.angle.to_radians().sin_cos();
        let (px, pz) = (self.at[0] + x * c + z * s, self.at[1] - x * s + z * c);
        (self.field(px, pz) - self.field(self.at[0], self.at[1])) * smooth(4.0, 14.0, x.hypot(z))
    }
}

/// A place of the setting where the model can stand.
#[derive(Default, Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SpotSpec {
    pub id: String,
    /// Where it is, `[x, z]` in model radii.
    pub at: [f64; 2],
    /// The direction the model faces there, in degrees: 0 toward +Z, 90 toward +X.
    #[serde(default)]
    pub angle: f64,
    /// A way (`[x, z, angle]` points) the spot travels with `along`, instead of `at` and `angle`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<[f64; 3]>,
    /// The way has two ends (a pit lane), instead of closing on itself (a lap).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open: bool,
    /// How far along the way the spot stands, 0 to 100.
    #[serde(default)]
    pub along: f64,
    /// How high the model stands there, in model radii (a podium step): the setting is built that much lower.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub height: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl SpotSpec {
    /// Where the model stands and the direction it faces, `along` (0 to 100) the path when there is one.
    pub fn place(&self) -> ([f64; 2], f64) {
        if self.path.is_empty() {
            return (self.at, self.angle);
        }
        let n = self.path.len();
        let (t, last) = if self.open { ((self.along / 100.0).clamp(0.0, 1.0) * (n - 1) as f64, n - 1) } else { ((self.along / 100.0).rem_euclid(1.0) * n as f64, n) };
        let (a, b) = (self.path[t as usize % n], self.path[(t as usize + 1).min(last) % n]);
        let f = t.fract();
        let turn = (b[2] - a[2] + 180.0).rem_euclid(360.0) - 180.0;
        ([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f], a[2] + turn * f)
    }
}

impl StageState {
    /// The setting as it is to be built: the chosen spot under the model, facing +Z, and solids and lamps raised by the
    /// ground's hills. Solids, ground paint and lamps move with the spot; the sun, the sky, the walls and the scattered
    /// props do not. An upright solid keeps its axes, so anything that is not round needs an aim.
    pub fn at_spot(&self) -> std::borrow::Cow<'_, StageState> {
        let spot = self.spots.get((self.spot.max(0.0).round() as usize).min(self.spots.len().saturating_sub(1)));
        let rolls = self.ground.as_ref().is_some_and(|g| g.roll.as_ref().is_some_and(|r| !r.built));
        if spot.is_none() && !rolls {
            return std::borrow::Cow::Borrowed(self);
        }
        let mut out = self.clone();
        (out.spots, out.spot) = (Vec::new(), 0.0);
        if let Some(spot) = spot {
            out.raised = spot.height;
            let (at, angle) = spot.place();
            let (s, c) = angle.to_radians().sin_cos();
            let point = |p: [f64; 2]| {
                let (dx, dz) = (p[0] - at[0], p[1] - at[1]);
                [dx * c - dz * s, dx * s + dz * c]
            };
            out.each_point(&mut |p, _| [p[0], p[2]] = point([p[0], p[2]]));
            for paint in out.ground.iter_mut().flat_map(|g| g.paint.iter_mut()) {
                paint.shape.moved(&point, -angle);
            }
            for p in out.scatter.iter_mut().flat_map(|g| g.points.iter_mut()) {
                *p = point(*p);
            }
        }
        if let Some(roll) = out.ground.as_mut().and_then(|g| g.roll.as_mut()) {
            (roll.at, roll.angle) = spot.map_or(([0.0; 2], 0.0), |s| s.place());
            roll.built = true;
            let roll = roll.clone();
            out.each_point(&mut |p, on_ground| {
                if on_ground {
                    p[1] += roll.at_model(p[0], p[2]);
                }
            });
        }
        std::borrow::Cow::Owned(out)
    }

    /// Every point that places a solid or a lamp of the setting, and whether its height counts from the ground.
    fn each_point(&mut self, change: &mut dyn FnMut(&mut [f64; 3], bool)) {
        use crate::lights::{LightKind, Space};
        for solid in self.solids.iter_mut().filter(|s| s.follow.is_none()) {
            let on_ground = solid.on_ground;
            for p in std::iter::once(&mut solid.position).chain(solid.aim_at.as_mut()) {
                change(p, on_ground);
            }
        }
        for light in self.lighting.iter_mut().filter(|l| l.space != Space::World) {
            match &mut light.kind {
                LightKind::Spot { position, target, .. } | LightKind::Area { position, target, .. } | LightKind::Ring { position, target, .. } => {
                    change(position, true);
                    change(target, true);
                }
                LightKind::Point { position } => change(position, true),
                _ => {}
            }
        }
    }
}

/// A solid that is not the model: the bars of a lighting grid, the body of a spotlight, a ceiling.
/// Positions and sizes are in model radii.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SolidSpec {
    pub id: String,
    /// The name the panels and the timeline show; empty = a default one (the shape and the `id`). The `id` is the key of the timeline's tracks and never changes.
    #[serde(default)]
    pub name: String,
    /// Hidden = not drawn (the solid and its tracks stay).
    #[serde(default = "visible_by_default")]
    pub visible: bool,
    pub shape: SolidShape,
    pub position: [f64; 3],
    pub size: [f64; 3],
    /// The solid's long (Y) axis points at this point; `None` = upright.
    pub aim_at: Option<[f64; 3]>,
    pub color: u32,
    pub roughness: f64,
    pub metalness: f64,
    /// Light the solid gives off by itself (a lens): added to its colour, 0 = none.
    pub emissive: f64,
    /// What it gives off instead once the night lamps are on (see [`crate::daylight`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub night_emissive: Option<f64>,
    /// How much its top mirrors the model (0-1), as the platform's does. Only for the solid the model stands on, on a
    /// raised spot: the setting has one mirror, at the model's base.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub reflection: f64,
    /// Placed from a light instead of by `position` (so the lamp stays with its light when it moves).
    pub follow: Option<Follow>,
    /// Measure `position` (and `aim_at`) height from the ground level instead of the model's centre,
    /// so trees, cliffs and buildings stand on the floor whatever the model's height.
    #[serde(default)]
    pub on_ground: bool,
    /// Concrete or asphalt on the object, instead of its flat colour.
    #[serde(default)]
    pub material: Option<MaterialSpec>,
}

fn visible_by_default() -> bool {
    true
}

impl SolidSpec {
    /// What the panels and the timeline call it: its name, or its `id` when it has none.
    pub fn label(&self) -> &str {
        if self.name.is_empty() { &self.id } else { &self.name }
    }

    pub fn new(id: &str, shape: SolidShape) -> SolidSpec {
        SolidSpec { id: id.into(), name: String::new(), visible: true, shape, position: [0.0; 3], size: [1.0; 3], aim_at: None, night_emissive: None, color: 0x202024, roughness: 0.6, metalness: 0.2, emissive: 0.0, reflection: 0.0, follow: None, on_ground: false, material: None }
    }
}

/// Reads the walls, a side of an older file turned into its angle.
fn walls_of<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<WallSpec>, D::Error> {
    let mut walls: Vec<WallSpec> = serde::Deserialize::deserialize(d)?;
    for w in &mut walls {
        if let Some(side) = w.side.take() {
            w.angle = side.angle();
        }
    }
    Ok(walls)
}

/// Where the staging stands in the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageAnchor {
    /// The ground is at the world origin (x = 0, y = 0, z = 0), whatever the model does.
    #[default]
    Origin,
    /// The staging follows the model: centred on its box, the ground at the foot of the model.
    Model,
}

/// Placement and size of a staging.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StagePlacement {
    pub anchor: StageAnchor,
    /// Size of the setting, relative to the size it has by default (the model's size). Above 1 the setting is bigger, so a small
    /// model looks smaller in it.
    pub scale: f64,
}

impl Default for StagePlacement {
    fn default() -> Self {
        StagePlacement { anchor: StageAnchor::default(), scale: 1.0 }
    }
}

/// A whole staging.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StageState {
    /// Places of the setting where the model can stand (a finish line, a corner). Empty: only where the setting was built.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spots: Vec<SpotSpec>,
    /// The number of the chosen spot.
    #[serde(default)]
    pub spot: f64,
    /// The height of the chosen spot once the setting is built (see [`StageState::at_spot`]).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub raised: f64,
    /// Where the setting stands and how big it is (the origin of the world, at the size of the model, by default).
    #[serde(default)]
    pub placement: StagePlacement,
    /// Brightness of the tone-mapped image.
    pub exposure: f64,
    pub lighting: Vec<LightSpec>,
    pub sky: SkySpec,
    pub ground: Option<GroundSpec>,
    #[serde(deserialize_with = "walls_of")]
    pub walls: Vec<WallSpec>,
    /// A raised stage under the model (its top mirrors, if asked).
    pub platform: Option<PlatformSpec>,
    /// Other solids: lighting grids, lamp bodies, a ceiling.
    pub solids: Vec<SolidSpec>,
    /// Blend the normals of neighbouring triangles (round studs and wheels); off = faceted.
    pub smooth_normals: bool,
    /// How much the sky lights the model (reflections).
    pub environment_intensity: f64,
    /// Trees and rocks standing on the ground, as real geometry.
    #[serde(default)]
    pub scatter: Vec<crate::scatter::ScatterSpec>,
    /// A closed chamber round the model, rough like rock (see `cavern`); `None` = none.
    #[serde(default)]
    pub cavern: Option<crate::cavern::CavernSpec>,
    /// Waterfalls that run down the relief of the ground (see `waterfall`).
    #[serde(default)]
    pub waterfalls: Vec<crate::waterfall::WaterfallSpec>,
    /// The settings this scene offers (ceiling height, mountains...), animatable as `params/<id>`.
    #[serde(default)]
    pub params: Vec<crate::params::ParamSpec>,
    /// Points the cameras can look at (see `poi`): they belong to the shot, not to the look of the setting,
    /// so changing the setting keeps them.
    #[serde(default)]
    pub pois: Vec<crate::poi::PoiSpec>,
    /// The multi-camera pictures (see `layout`): like the points of interest they belong to the shot.
    #[serde(default)]
    pub compositions: Vec<crate::layout::Composition>,
    /// Who made this setting (credited in the video's metadata); empty = nobody named.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub decorator: String,
}

impl StageState {
    /// The context the setting is built in: the model's, moved to the world origin when the setting is anchored there, and
    /// scaled by [`StagePlacement::scale`]. Cameras and points of interest keep the model's own context.
    pub fn placed(&self, model: &ModelContext) -> ModelContext {
        let scale = if self.placement.scale.is_finite() && self.placement.scale > 0.0 { self.placement.scale } else { 1.0 };
        let mut ctx = *model;
        if self.placement.anchor == StageAnchor::Origin {
            ctx.center = [0.0, model.center[1], 0.0];
            ctx.ground_y = 0.0;
        }
        ctx.radius = model.radius * scale;
        // the model stands above the setting's ground: the setting goes down
        let height = self.spots.get((self.spot.max(0.0).round() as usize).min(self.spots.len().saturating_sub(1))).map_or(self.raised, |s| s.height);
        ctx.center[1] -= height * ctx.radius;
        ctx.ground_y -= height * ctx.radius;
        ctx
    }

    /// Reads a staging from JSON (what `to_json` writes; fields left out take their defaults where
    /// the type has one).
    pub fn from_json(text: &str) -> Result<StageState, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

#[cfg(test)]
mod json_tests {
    use super::*;
    use crate::presets::{preset, PRESET_NAMES};

    #[test]
    fn every_preset_survives_json() {
        for name in PRESET_NAMES {
            let state = preset(name).unwrap();
            let back = StageState::from_json(&state.to_json()).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(state, back, "{name}");
        }
    }

    #[test]
    fn a_spot_brings_its_place_under_the_model() {
        let mut state = preset("studio").unwrap();
        let mut solid = SolidSpec::new("a", SolidShape::Box);
        (solid.position, solid.aim_at) = ([10.0, 1.0, 5.0], Some([12.0, 1.0, 5.0]));
        state.solids = vec![solid];
        assert!(matches!(state.at_spot(), std::borrow::Cow::Borrowed(_)), "a setting without spots stays as it is");
        // facing +X: two radii further that way is two radii ahead, toward +Z
        state.spots = vec![SpotSpec { id: "start".into(), at: [0.0, 0.0], angle: 0.0, ..Default::default() }, SpotSpec { id: "there".into(), at: [10.0, 5.0], angle: 90.0, ..Default::default() }];
        state.spot = 1.0;
        let moved = state.at_spot();
        let near = |a: [f64; 3], b: [f64; 3]| assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9), "{a:?} instead of {b:?}");
        near(moved.solids[0].position, [0.0, 1.0, 0.0]);
        near(moved.solids[0].aim_at.unwrap(), [0.0, 1.0, 2.0]);
    }

    #[test]
    fn hills_leave_the_model_level_and_lift_what_stands_on_them() {
        let roll = RollSpec { height: 2.0, length: 60.0, seed: 3, flat: None, pads: Vec::new(), at: [0.0; 2], angle: 0.0, built: false };
        assert_eq!(roll.at_model(0.0, 0.0), 0.0);
        assert_eq!(roll.at_model(2.0, 2.0), 0.0, "level under the model");
        assert!((0..40).any(|i| roll.at_model(20.0 + i as f64 * 3.0, 0.0).abs() > 0.5));
        let mut state = preset("studio").unwrap();
        let mut solid = SolidSpec::new("a", SolidShape::Box);
        (solid.position, solid.on_ground) = ([40.0, 1.0, 10.0], true);
        state.solids = vec![solid];
        state.ground.as_mut().unwrap().roll = Some(roll.clone());
        let built = state.at_spot();
        assert_eq!(built.solids[0].position[1], 1.0 + roll.at_model(40.0, 10.0));
        // the renderer keeps the built setting and applies it again: nothing may move a second time, even after a
        // round trip to a worker
        assert_eq!(*built.at_spot(), *built);
        assert_eq!(*StageState::from_json(&built.to_json()).unwrap().at_spot(), *built);
    }

    #[test]
    fn a_raised_spot_lowers_the_setting() {
        let mut state = crate::preset("desert").unwrap();
        let model = crate::ModelContext { center: [0.0, 5.0, 0.0], radius: 10.0, ground_y: 0.0 };
        state.spots = vec![SpotSpec { id: "step".into(), height: 0.5, ..Default::default() }];
        assert_eq!(state.placed(&model).ground_y, -5.0);
        // the same once built, when the spots are gone
        assert_eq!(state.at_spot().placed(&model), state.placed(&model));
    }

    #[test]
    fn a_spot_travels_along_its_path() {
        let mut spot = SpotSpec { id: "lap".into(), path: vec![[0.0, 0.0, 350.0], [0.0, 10.0, 10.0]], ..Default::default() };
        let mut at = |open: bool, along: f64| {
            (spot.open, spot.along) = (open, along);
            spot.place()
        };
        assert_eq!(at(false, 0.0), ([0.0, 0.0], 350.0));
        // a quarter of the lap is half way to the next point, turning the short way through north
        assert_eq!(at(false, 25.0), ([0.0, 5.0], 360.0));
        assert_eq!(at(false, 100.0), at(false, 0.0));
        // a way with two ends goes from one to the other
        assert_eq!(at(true, 0.0).0, [0.0, 0.0]);
        assert_eq!(at(true, 50.0), ([0.0, 5.0], 360.0));
        assert_eq!(at(true, 100.0).0, [0.0, 10.0]);
    }

    #[test]
    fn a_ground_can_leave_fields_out() {
        let text = r#"{ "exposure": 1.0, "lighting": [], "sky": { "color": 16777215 }, "ground": { "size": 4.0 },
            "walls": [], "platform": null, "solids": [], "smooth_normals": true, "environment_intensity": 0.5 }"#;
        let s = StageState::from_json(text).unwrap();
        assert_eq!(s.ground.unwrap().size, 4.0);
    }

    #[test]
    fn a_wall_of_an_older_file_keeps_its_place_as_an_angle() {
        let text = r#"{ "exposure": 1.0, "lighting": [], "sky": { "color": 16777215 }, "ground": null,
            "walls": [{ "id": "a", "side": "left" }, { "id": "b", "side": "front" }, { "id": "c", "angle": 45.0 }, { "id": "d" }],
            "platform": null, "solids": [], "smooth_normals": true, "environment_intensity": 0.5 }"#;
        let s = StageState::from_json(text).unwrap();
        assert_eq!(s.walls.iter().map(|w| w.angle).collect::<Vec<_>>(), [270.0, 180.0, 45.0, 0.0]);
        assert!(!s.to_json().contains("\"side\""), "the side is not written any more");
    }

    #[test]
    fn the_decorator_is_kept_in_the_scene_and_an_old_scene_has_none() {
        let mut s = crate::presets::environment();
        assert!(!s.to_json().contains("decorator"), "nobody named: nothing written");
        s.decorator = "Marie".into();
        assert_eq!(StageState::from_json(&s.to_json()).unwrap().decorator, "Marie");
    }
}
