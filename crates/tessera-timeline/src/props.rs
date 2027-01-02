//! The properties of a staged scene, by path. Every one is a single number (a switch is 0 or 1, a
//! colour is three channels 0-255), so every one can be keyed, eased and linked the same way.
//!
//! ```text
//! model/position/0..2  rotation/0..2  scale  step          (position in model radii, rotation in degrees)
//! model/look                                                (how the surfaces are drawn, a choice held between keys: 0 colour, 1 clay, 2 BFC, 3 facets)
//! model/edges  conditional                                (the edge lines and the conditional lines, switches: 0 hidden, 1 shown)
//! model/assembly/progress  spread  distance  stagger  spin  (the model's parts flying in or apart; see tessera-player)
//! model/assembly/mode  scatter  order  unit                        (choices, as the number of the option: held between keys)
//! view/target/0..2  distance  yaw  pitch  fov               (the camera you orbit with the mouse)
//! stage/exposure  environment  enabled                      (the whole setting on/off)
//! sky/coverage  cloud_scale  haze  sun_glow  sun_size  sun_azimuth  sun_elevation  zenith|horizon|sun_color|ground/r|g|b
//! ground/size  relief  relief_scale  edge_fade  variation  reflection  reflection_blur  roughness  bump  color/r|g|b
//! cavern/enabled  radius  stretch  height  belly  cylinder  roughness  scale  ridge  glow   (a closed rough chamber round the model)
//! ground/trail/enabled  angle  length  width  meander  wave  clear  color/r|g|b   (a path winding through the centre)
//! scatter/<id>/count  min_radius  max_radius  size  size_var  min_gap  stretch  flat  heading  heading_var  tilt  snow   (a group of trees/bushes/rocks with an `id`: its density and its ring)
//! ground/water/level  roughness  hole  variation  wave_height  wave_scale  wave_phase  calm  seabed  foam  shore_foam  color/r|g|b         (water lying on the ground, if it has any)
//! ground/fog/start  end  density                            (the horizon fog, in model radii; `end` 0 = automatic)
//! ground/style/depth  floor_width  slope_width  meander  steps  bench  roughness  strata_height  gain   (the mountains of a shaped ground)
//! ground/style/shape  opening  opening_dir  crest  warp  ridge  terracing   (their layout: valley, ring, "C"; how organic they are)
//! params/<id>                                               (a setting the scene declares: writes its targets, see `tessera_stage::params`)
//! platform/radius  height  reflection  reflection_blur  roughness  top_color/r|g|b  side_color/r|g|b
//! walls/<id>/distance  width  height  cove  arc  angle  wing  corner  color/r|g|b  image/scale|gap_x|gap_y|margin_top|margin_right|margin_bottom|margin_left|opacity
//! waterfalls/<id>/enabled  angle  top  width  foam  flow  pool  color/r|g|b   (a waterfall down the relief; `flow` runs the water)
//! lights/<id>/enabled  shadow  intensity  position/0..2  target/0..2  angle  penumbra  radius  width  height
//!             azimuth  elevation  color/r|g|b  ground_color/r|g|b  orbit/yaw|pitch|distance
//! compositions/<id>/<layer>/corner/0..3/x|y  opacity  border  feather  progress  mask_soft
//! cameras/<id>/position/0..2  target/0..2  fov  orbit/yaw|pitch|distance  dof/focus|aperture (when on)
//! pois/<id>/position/0..2                                    (a point of interest, in the units it is in)
//! solids/<id>/position/0..2  size/0..2  emissive  roughness  metalness  color/r|g|b
//! ```
//! Positions are in the units the light or camera is already in (model radii or world).
//!
//! `orbit/*` is the position seen as a turn about the target (a light with no target turns about the
//! model's centre): `yaw` and `pitch` in degrees, `distance` in the same units as the position. Angles
//! are not wrapped when keyed, so 0 -> 720 is two full turns round the target, which keys on
//! `position` cannot do (they would cross in a straight line).

use crate::Animatable;
use tessera_stage::{LightKind, ShotCamera, SkySpec, StageState};

/// The model's own placement, animated about its centre. Position is in model radii.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelState {
    pub position: [f64; 3],
    /// Pitch, yaw, roll in degrees.
    pub rotation: [f64; 3],
    pub scale: f64,
    /// The build step shown (rounded); 0 = the complete model.
    pub step: f64,
    /// How its surfaces are drawn, as the number of the option: 0 colour, 1 clay, 2 BFC (green front, red back), 3 facets.
    pub look: f64,
    /// The edge lines and the conditional lines, as switches (1 shown, 0 hidden).
    pub edges: f64,
    pub conditional: f64,
    /// Its parts flying in or apart.
    pub assembly: AssemblyState,
}

impl Default for ModelState {
    fn default() -> Self {
        ModelState { position: [0.0; 3], rotation: [0.0; 3], scale: 1.0, step: 0.0, look: 0.0, edges: 1.0, conditional: 1.0, assembly: AssemblyState::default() }
    }
}

impl ModelState {
    pub fn is_identity(&self) -> bool {
        self.position == [0.0; 3] && self.rotation == [0.0; 3] && self.scale == 1.0
    }
}

/// The parts of a model flying in (or apart): an attribute of the model, like its placement, so each
/// model of a scene will have its own. `progress` 1 is the model built: the default changes nothing.
/// The kinds of assembly (how parts are pushed apart, where they start, in what order) are choices:
/// each is the number of an option (see `tessera-player`'s `assembly`), keyed as a hold so that it
/// switches at the key. The exploded view is the disassembled model (`progress` 0) started from the
/// `explode` position, without spin or stagger.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AssemblyState {
    /// 0 = every part at its start, 1 = built.
    pub progress: f64,
    /// How much the parts of a sub-model spread inside it (0 = they stay as one piece).
    pub spread: f64,
    /// How far parts start from their place, as a multiple of the model's radius (of the natural spacing for the `explode` start).
    pub distance: f64,
    /// How much of the time the starts are spread over (0 = all fly at once).
    pub stagger: f64,
    /// Degrees a part turns on its way in.
    pub spin: f64,
    /// How the exploded position pushes parts apart: 0 by sub-model, 1 radial.
    pub mode: f64,
    /// Where parts start: 0 exploded, 1 sky, 2 around.
    pub scatter: f64,
    /// In what order they arrive: 0 by steps, 1 by height, 2 outside first.
    pub order: f64,
    /// What flies: 0 each part, 1 the parts block by block (a sub-model after another), 2 whole blocks.
    pub unit: f64,
}

impl Default for AssemblyState {
    fn default() -> Self {
        AssemblyState { progress: 1.0, spread: 0.6, distance: 2.0, stagger: 0.75, spin: 180.0, mode: 0.0, scatter: 0.0, order: 0.0, unit: 0.0 }
    }
}

impl AssemblyState {
    /// Nothing moves: the model is built.
    pub fn is_identity(&self) -> bool {
        self.progress >= 1.0
    }
}

/// The camera you orbit with the mouse. Angles in degrees.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ViewPose {
    pub target: [f64; 3],
    pub distance: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub fov: f64,
}

/// What lives outside the staging and the shooting cameras but can still be animated.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extras {
    pub model: ModelState,
    pub view: ViewPose,
    /// The setting (sky, ground, lights) as a whole is on.
    pub stage_on: bool,
}

impl Default for Extras {
    fn default() -> Self {
        Extras { model: ModelState::default(), view: ViewPose::default(), stage_on: true }
    }
}

/// What kind of number a property is, for the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropKind {
    Number,
    /// 0 or 1: keyed with a hold, so it flips at the key.
    Switch,
    /// A colour channel, 0-255.
    Channel,
    /// A whole number (the build step shown): no decimals in the panel.
    Integer,
    /// One of a few options, as its number (0, 1, 2...): keyed with a hold, so it switches at the key.
    Choice,
}

impl PropKind {
    /// How many options a choice has (`None` for anything else).
    pub fn options(path: &str) -> Option<usize> {
        match path.rsplit('/').next()? {
            "mode" if path.contains("assembly/") => Some(2),
            "scatter" if path.contains("assembly/") => Some(3),
            "order" if path.contains("assembly/") => Some(3),
            "unit" if path.contains("assembly/") => Some(3),
            "shape" if path.contains("style/") => Some(3),
            "look" if path == "model/look" => Some(4),
            _ => None,
        }
    }

    /// The bounds a number is kept within (`None` when it has none): the panels' sliders, the drag of the timeline's
    /// fields, the keys and what is written to the scene all stay inside them.
    pub fn range(path: &str) -> Option<(f64, f64)> {
        if path == "model/step" {
            // 0 is the complete model
            return Some((0.0, 9999.0));
        }
        if path.starts_with("cameras/") {
            return match path.rsplit_once('/')? {
                (rest, "weight") if rest.ends_with("/aim") => Some((0.0, 1.0)),
                (rest, "pitch") if rest.ends_with("/heading") => Some((-89.0, 89.0)),
                _ => None,
            };
        }
        if path.starts_with("compositions/") {
            return match path.rsplit('/').next()? {
                "opacity" | "progress" => Some((0.0, 1.0)),
                "mask_soft" => Some((0.0, 1.0)),
                "border" => Some((0.0, 200.0)),
                "feather" => Some((0.0, 400.0)),
                _ => None,
            };
        }
        if !path.contains("assembly/") {
            return property_range(path);
        }
        let (_, name) = path.rsplit_once("assembly/")?;
        match name {
            "progress" => Some((0.0, 1.0)),
            "spread" => Some((0.0, 2.0)),
            "distance" => Some((0.1, 10.0)),
            "stagger" => Some((0.0, 0.95)),
            "spin" => Some((0.0, 1440.0)),
            _ => None,
        }
    }

    pub fn of(path: &str) -> PropKind {
        let last = path.rsplit('/').next().unwrap_or("");
        match last {
            "enabled" | "shadow" | "from_model" => PropKind::Switch,
            "follow" | "auto_phase" | "own_colors" | "axis_guide" | "shown" | "guide" if path.starts_with("sky/aerial/") => PropKind::Switch,
            "kind" | "ring" | "ring_style" | "facets" | "pieces" | "shards" | "suns" | "planet_count" | "lamps" if path.starts_with("sky/aerial/") => PropKind::Integer,
            "count" if path.starts_with("scatter/") => PropKind::Integer,
            "spot" if path == "stage/spot" => PropKind::Integer,
            "visible" if path.starts_with("solids/") => PropKind::Switch,
            "r" | "g" | "b" => PropKind::Channel,
            "step" if path == "model/step" => PropKind::Integer,
            "mode" | "scatter" | "order" | "unit" if path.contains("assembly/") => PropKind::Choice,
            "shape" if path.contains("style/") => PropKind::Choice,
            "look" if path == "model/look" => PropKind::Choice,
            "edges" | "conditional" if path.starts_with("model/") => PropKind::Switch,
            _ => PropKind::Number,
        }
    }
}

/// The bounds of the numbers of the setting, the cameras and the model that have some. Positions, turns and azimuths
/// have none.
fn property_range(path: &str) -> Option<(f64, f64)> {
    const ANY: f64 = 100_000.0;
    let (object, _) = path.split_once('/')?;
    let last = path.rsplit('/').next()?;
    if path.starts_with("sky/aerial/space/") {
        return match last {
            "stars" | "star_colors" | "band" | "nebula" | "nebula_cover" | "shown" | "guide" => Some((0.0, 1.0)),
            "axis" => Some((-90.0, 90.0)),
            "star_brightness" | "glow" => Some((0.0, 4.0)),
            "nebula_scale" => Some((0.1, 8.0)),
            "nebula_seed" => Some((0.0, 1000.0)),
            "size" => Some((0.5, 60.0)),
            "elevation" => Some((-90.0, 90.0)),
            "detail" => Some((0.0, 8.0)),
            "twist" => Some((0.0, 6.0)),
            _ => None,
        };
    }
    if path.starts_with("sky/aerial/") {
        return match last {
            "cloud_height" => Some((-60.0, 60.0)),
            "cloud_depth" => Some((1.0, 60.0)),
            "cirrus" | "atmosphere" | "follow" | "phase" | "craters" | "light" => Some((0.0, 1.0)),
            "halo" | "lamps" => Some((0.0, 2.0)),
            "suns" => Some((1.0, 3.0)),
            "planet_count" => Some((0.0, 3.0)),
            "kind" => Some((0.0, 7.0)),
            "facets" => Some((0.0, 4.0)),
            "ring" => Some((0.0, 2.0)),
            "ring_style" => Some((0.0, 4.0)),
            "pieces" => Some((5.0, 24.0)),
            "shards" => Some((0.0, 32.0)),
            "size" if path.contains("/planets/") => Some((0.0, 70.0)),
            "size" => Some((0.0, 20.0)),
            "elevation" => Some((-90.0, 90.0)),
            "swirl" | "haze" | "cover" | "lights" | "explode" | "asteroid" | "shard_length" | "crater_amount" | "crater_shape" | "crater_spread" | "own_colors" | "axis_guide" => Some((0.0, 1.0)),
            "seed" => Some((0.0, 1000.0)),
            "ring_size" => Some((1.1, 4.0)),
            "ring_width" => Some((0.01, 2.0)),
            "ring_thickness" => Some((0.0, 0.4)),
            "ring_tilt" => Some((0.0, 90.0)),
            _ => None,
        };
    }
    match (object, last) {
        ("stage", "exposure" | "environment") => Some((0.0, 10.0)),
        ("stage", "spot") => Some((0.0, ANY)),
        ("model", "scale") => Some((0.0, 1000.0)),
        // 0: not set
        ("view" | "cameras", "fov") => Some((0.0, 120.0)),
        ("view", "pitch") => Some((-89.0, 89.0)),
        ("view" | "cameras", "distance") | ("cameras", "focus" | "aperture") => Some((0.0, ANY)),
        ("lights", "intensity") => Some((0.0, 100.0)),
        ("lights", "penumbra") => Some((0.0, 1.0)),
        ("lights", "angle") => Some((0.0, 180.0)),
        ("lights", "radius" | "width" | "height") => Some((0.0, ANY)),
        ("lights" | "sky", "elevation" | "sun_elevation") => Some((-90.0, 90.0)),
        ("sky", "coverage" | "haze") => Some((0.0, 1.0)),
        ("sky", "cloud_scale" | "sun_glow" | "sun_size") => Some((0.0, 20.0)),
        // the relief has a roughness of its own, which goes higher
        ("ground", "roughness") if path.starts_with("ground/style/") => Some((0.0, 10.0)),
        ("ground" | "platform" | "walls" | "solids", "reflection" | "roughness" | "metalness" | "opacity") => Some((0.0, 1.0)),
        ("ground" | "platform", "reflection_blur") => Some((0.0, 10.0)),
        ("ground", "density") if path.starts_with("ground/fog/") => Some((0.0, 1.0)),
        ("ground", "start" | "end") if path.starts_with("ground/fog/") => Some((0.0, ANY)),
        ("ground", "steps") => Some((0.0, 64.0)),
        ("ground", "warp" | "ridge" | "terracing" | "crest") if path.starts_with("ground/style/") => Some((0.0, ANY)),
        ("ground", "level" | "moss" | "rough") if path.starts_with("ground/trail/") => Some((0.0, 1.0)),
        ("waterfalls", "top" | "foam") => Some((0.0, 1.0)),
        ("waterfalls", "width" | "pool" | "length") => Some((0.0, ANY)),
        ("scatter", "count") => Some((0.0, 100_000.0)),
        ("scatter", "size" | "min_radius" | "max_radius" | "min_gap") => Some((0.0, ANY)),
        ("scatter", "size_var" | "flat" | "heading_var" | "snow") => Some((0.0, 1.0)),
        _ => None,
    }
}

/// A staging, its shooting cameras and the rest, as something to animate.
pub struct SceneProps<'a> {
    pub stage: &'a mut StageState,
    pub cameras: &'a mut Vec<ShotCamera>,
    pub extras: &'a mut Extras,
}

fn index(s: &str) -> Option<usize> {
    s.parse::<usize>().ok().filter(|i| *i < 3)
}

fn shift(channel: &str) -> Option<u32> {
    match channel {
        "r" => Some(16),
        "g" => Some(8),
        "b" => Some(0),
        _ => None,
    }
}

/// One of the three numbers of a position seen as an orbit about a pivot.
#[derive(Clone, Copy)]
enum OrbitPart {
    Yaw,
    Pitch,
    Distance,
}

fn orbit_part(name: &str) -> Option<OrbitPart> {
    match name {
        "yaw" => Some(OrbitPart::Yaw),
        "pitch" => Some(OrbitPart::Pitch),
        "distance" => Some(OrbitPart::Distance),
        _ => None,
    }
}

/// (yaw degrees, pitch degrees, distance) of `position` about `pivot`: yaw about +Y with 0 = +Z, the
/// same convention as the shooting cameras' orbit.
pub fn orbit_of(position: [f64; 3], pivot: [f64; 3]) -> (f64, f64, f64) {
    let d = [position[0] - pivot[0], position[1] - pivot[1], position[2] - pivot[2]];
    let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if dist < 1e-12 {
        return (0.0, 0.0, 0.0);
    }
    (d[0].atan2(d[2]).to_degrees(), (d[1] / dist).clamp(-1.0, 1.0).asin().to_degrees(), dist)
}

fn from_orbit(pivot: [f64; 3], yaw: f64, pitch: f64, dist: f64) -> [f64; 3] {
    let (y, p) = (yaw.to_radians(), pitch.to_radians());
    [pivot[0] + dist * y.sin() * p.cos(), pivot[1] + dist * p.sin(), pivot[2] + dist * y.cos() * p.cos()]
}

/// A property found: its number, a colour channel, or a switch.
enum Loc<'a> {
    /// A whole number of things (the props of a group): rounded when set.
    Count(&'a mut u32),
    Orbit(&'a mut [f64; 3], [f64; 3], OrbitPart),
    Num(&'a mut f64),
    Channel(&'a mut u32, u32),
    Switch(&'a mut bool),
}

/// Suffixes tried on an object to see what it offers.
const SUFFIXES: &[&str] = &[
    // The whole thing
    "enabled", "shadow", "intensity", "exposure", "environment",
    // Placement
    "position/0", "position/1", "position/2", "target/0", "target/1", "target/2", "rotation/0", "rotation/1", "rotation/2", "scale", "step", "look", "edges", "conditional", "size/0", "size/1", "size/2",
    // View and cameras
    "distance", "yaw", "pitch", "fov", "orbit/yaw", "orbit/pitch", "orbit/distance", "heading/yaw", "heading/pitch", "aim/weight",
    // Assembly (of a model)
    "assembly/progress", "assembly/spread", "assembly/distance", "assembly/stagger", "assembly/spin", "assembly/mode", "assembly/scatter", "assembly/order", "assembly/unit",
    // Depth of field of a camera (only offered while the camera has one)
    "dof/focus", "dof/aperture",
    // Lights
    "angle", "penumbra", "radius", "width", "height", "azimuth", "elevation", "color/r", "color/g", "color/b", "ground_color/r", "ground_color/g", "ground_color/b",
    // Sky
    "coverage", "cloud_scale", "haze", "sun_glow", "sun_size", "sun_azimuth", "sun_elevation", "zenith/r", "zenith/g", "zenith/b", "horizon/r", "horizon/g", "horizon/b", "sun_color/r", "sun_color/g", "sun_color/b", "ground/r", "ground/g", "ground/b",
    "aerial/cloud_height", "aerial/cloud_depth", "aerial/cirrus", "aerial/drift", "aerial/follow", "aerial/atmosphere", "aerial/lamps", "aerial/suns", "aerial/sun2/azimuth", "aerial/sun2/elevation", "aerial/sun2/size", "aerial/sun3/azimuth", "aerial/sun3/elevation", "aerial/sun3/size", "aerial/planet_count", "aerial/space/stars", "aerial/space/star_brightness", "aerial/space/star_colors", "aerial/space/band", "aerial/space/nebula", "aerial/space/nebula_cover", "aerial/space/nebula_scale", "aerial/space/nebula_seed", "aerial/space/nebula_color_a/r", "aerial/space/nebula_color_a/g", "aerial/space/nebula_color_a/b", "aerial/space/nebula_color_b/r", "aerial/space/nebula_color_b/g", "aerial/space/nebula_color_b/b", "aerial/space/nebula_color_c/r", "aerial/space/nebula_color_c/g", "aerial/space/nebula_color_c/b", "aerial/space/galaxy/shown", "aerial/space/galaxy/azimuth", "aerial/space/galaxy/elevation", "aerial/space/galaxy/size", "aerial/space/galaxy/tilt", "aerial/space/galaxy/roll", "aerial/space/galaxy/turn", "aerial/space/galaxy/axis", "aerial/space/galaxy/guide", "aerial/space/galaxy/glow", "aerial/space/galaxy/detail", "aerial/space/galaxy/twist", "aerial/space/pulsar/shown", "aerial/space/pulsar/azimuth", "aerial/space/pulsar/elevation", "aerial/space/pulsar/size", "aerial/space/pulsar/tilt", "aerial/space/pulsar/roll", "aerial/space/pulsar/turn", "aerial/space/pulsar/axis", "aerial/space/pulsar/guide", "aerial/space/pulsar/glow", "aerial/space/pulsar/detail", "aerial/space/pulsar/twist", "aerial/space/black_hole/shown", "aerial/space/black_hole/azimuth", "aerial/space/black_hole/elevation", "aerial/space/black_hole/size", "aerial/space/black_hole/tilt", "aerial/space/black_hole/roll", "aerial/space/black_hole/turn", "aerial/space/black_hole/axis", "aerial/space/black_hole/guide", "aerial/space/black_hole/glow", "aerial/space/black_hole/detail", "aerial/space/black_hole/twist", "aerial/space/galaxy/color_a/r", "aerial/space/galaxy/color_a/g", "aerial/space/galaxy/color_a/b", "aerial/space/galaxy/color_b/r", "aerial/space/galaxy/color_b/g", "aerial/space/galaxy/color_b/b", "aerial/space/pulsar/color_a/r", "aerial/space/pulsar/color_a/g", "aerial/space/pulsar/color_a/b", "aerial/space/pulsar/color_b/r", "aerial/space/pulsar/color_b/g", "aerial/space/pulsar/color_b/b", "aerial/space/black_hole/color_a/r", "aerial/space/black_hole/color_a/g", "aerial/space/black_hole/color_a/b", "aerial/space/black_hole/color_b/r", "aerial/space/black_hole/color_b/g", "aerial/space/black_hole/color_b/b", "aerial/planets/0/kind", "aerial/planets/0/size", "aerial/planets/0/azimuth", "aerial/planets/0/elevation", "aerial/planets/0/swirl", "aerial/planets/0/rotation", "aerial/planets/0/haze", "aerial/planets/0/seed", "aerial/planets/0/own_colors", "aerial/planets/0/shards", "aerial/planets/0/shard_length", "aerial/planets/0/asteroid", "aerial/planets/0/facets", "aerial/planets/0/axis_tilt", "aerial/planets/0/axis_roll", "aerial/planets/0/axis_guide", "aerial/planets/0/explode", "aerial/planets/0/pieces", "aerial/planets/0/crater_amount", "aerial/planets/0/crater_shape", "aerial/planets/0/crater_spread", "aerial/planets/0/ring", "aerial/planets/0/ring_style", "aerial/planets/0/ring_size", "aerial/planets/0/ring_width", "aerial/planets/0/ring_thickness", "aerial/planets/0/ring_tilt", "aerial/planets/0/ring_roll", "aerial/planets/0/cover", "aerial/planets/0/lights", "aerial/planets/1/kind", "aerial/planets/1/size", "aerial/planets/1/azimuth", "aerial/planets/1/elevation", "aerial/planets/1/swirl", "aerial/planets/1/rotation", "aerial/planets/1/haze", "aerial/planets/1/seed", "aerial/planets/1/own_colors", "aerial/planets/1/shards", "aerial/planets/1/shard_length", "aerial/planets/1/asteroid", "aerial/planets/1/facets", "aerial/planets/1/axis_tilt", "aerial/planets/1/axis_roll", "aerial/planets/1/axis_guide", "aerial/planets/1/explode", "aerial/planets/1/pieces", "aerial/planets/1/crater_amount", "aerial/planets/1/crater_shape", "aerial/planets/1/crater_spread", "aerial/planets/1/ring", "aerial/planets/1/ring_style", "aerial/planets/1/ring_size", "aerial/planets/1/ring_width", "aerial/planets/1/ring_thickness", "aerial/planets/1/ring_tilt", "aerial/planets/1/ring_roll", "aerial/planets/1/cover", "aerial/planets/1/lights", "aerial/planets/2/kind", "aerial/planets/2/size", "aerial/planets/2/azimuth", "aerial/planets/2/elevation", "aerial/planets/2/swirl", "aerial/planets/2/rotation", "aerial/planets/2/haze", "aerial/planets/2/seed", "aerial/planets/2/own_colors", "aerial/planets/2/shards", "aerial/planets/2/shard_length", "aerial/planets/2/asteroid", "aerial/planets/2/facets", "aerial/planets/2/axis_tilt", "aerial/planets/2/axis_roll", "aerial/planets/2/axis_guide", "aerial/planets/2/explode", "aerial/planets/2/pieces", "aerial/planets/2/crater_amount", "aerial/planets/2/crater_shape", "aerial/planets/2/crater_spread", "aerial/planets/2/ring", "aerial/planets/2/ring_style", "aerial/planets/2/ring_size", "aerial/planets/2/ring_width", "aerial/planets/2/ring_thickness", "aerial/planets/2/ring_tilt", "aerial/planets/2/ring_roll", "aerial/planets/2/cover", "aerial/planets/2/lights", "aerial/moon/shown", "aerial/moon/azimuth", "aerial/moon/elevation", "aerial/moon/size", "aerial/moon/phase", "aerial/moon/auto_phase", "aerial/moon/tilt", "aerial/moon/craters", "aerial/moon/halo", "aerial/moon/light", "aerial/moon/color/r", "aerial/moon/color/g", "aerial/moon/color/b",
    // Ground, platform, walls, solids
    "fog/start", "fog/end", "fog/density", "water/level", "water/roughness", "water/hole", "water/variation", "water/wave_height", "water/wave_scale", "water/wave_phase", "water/calm", "water/seabed", "water/foam", "water/shore_foam", "water/color/r", "water/color/g", "water/color/b",
    "style/enabled", "style/depth", "style/floor_width", "style/slope_width", "style/meander", "style/steps", "style/bench", "style/roughness", "style/strata_height", "style/gain",
    "style/shape", "style/opening", "style/opening_dir", "style/crest", "style/warp", "style/ridge", "style/terracing",
    "top", "foam", "flow", "pool", "length", "stretch", "belly", "cylinder", "ridge", "glow", "count", "min_radius", "max_radius", "size", "size_var", "min_gap", "flat", "heading", "heading_var", "tilt", "snow", "tint/r", "tint/g", "tint/b", "snow_color/r", "snow_color/g", "snow_color/b",
    "trail/enabled", "trail/from_model", "trail/moss", "trail/angle", "trail/length", "trail/width", "trail/meander", "trail/wave", "trail/clear", "trail/rough", "trail/level", "trail/shoulder", "trail/color/r", "trail/color/g", "trail/color/b",
    "corner/0/x", "corner/0/y", "corner/1/x", "corner/1/y", "corner/2/x", "corner/2/y", "corner/3/x", "corner/3/y", "opacity", "border", "feather", "progress", "mask_soft",
    "relief", "relief_scale", "edge_fade", "variation", "reflection", "reflection_blur", "roughness", "metalness", "bump", "emissive", "cove", "arc", "angle", "wing", "corner", "image/scale", "image/gap_x", "image/gap_y", "image/margin_top", "image/margin_right", "image/margin_bottom", "image/margin_left", "image/opacity", "top_color/r", "top_color/g", "top_color/b", "side_color/r", "side_color/g", "side_color/b",
];

impl SceneProps<'_> {
    fn locate(&mut self, path: &str) -> Option<Loc<'_>> {
        let parts: Vec<&str> = path.split('/').collect();
        match parts.as_slice() {
            ["model", rest @ ..] => {
                let m = &mut self.extras.model;
                match rest {
                    ["position", k] => m.position.get_mut(index(k)?).map(Loc::Num),
                    ["rotation", k] => m.rotation.get_mut(index(k)?).map(Loc::Num),
                    ["scale"] => Some(Loc::Num(&mut m.scale)),
                    ["step"] => Some(Loc::Num(&mut m.step)),
                    ["look"] => Some(Loc::Num(&mut m.look)),
                    ["edges"] => Some(Loc::Num(&mut m.edges)),
                    ["conditional"] => Some(Loc::Num(&mut m.conditional)),
                    ["assembly", "progress"] => Some(Loc::Num(&mut m.assembly.progress)),
                    ["assembly", "spread"] => Some(Loc::Num(&mut m.assembly.spread)),
                    ["assembly", "distance"] => Some(Loc::Num(&mut m.assembly.distance)),
                    ["assembly", "stagger"] => Some(Loc::Num(&mut m.assembly.stagger)),
                    ["assembly", "spin"] => Some(Loc::Num(&mut m.assembly.spin)),
                    ["assembly", "mode"] => Some(Loc::Num(&mut m.assembly.mode)),
                    ["assembly", "scatter"] => Some(Loc::Num(&mut m.assembly.scatter)),
                    ["assembly", "order"] => Some(Loc::Num(&mut m.assembly.order)),
                    ["assembly", "unit"] => Some(Loc::Num(&mut m.assembly.unit)),
                    _ => None,
                }
            }
            ["view", rest @ ..] => {
                let v = &mut self.extras.view;
                match rest {
                    ["target", k] => v.target.get_mut(index(k)?).map(Loc::Num),
                    ["distance"] => Some(Loc::Num(&mut v.distance)),
                    ["yaw"] => Some(Loc::Num(&mut v.yaw)),
                    ["pitch"] => Some(Loc::Num(&mut v.pitch)),
                    ["fov"] => Some(Loc::Num(&mut v.fov)),
                    _ => None,
                }
            }
            ["stage", "spot"] => Some(Loc::Num(&mut self.stage.spot)),
            ["stage", "exposure"] => Some(Loc::Num(&mut self.stage.exposure)),
            ["stage", "environment"] => Some(Loc::Num(&mut self.stage.environment_intensity)),
            ["stage", "enabled"] => Some(Loc::Switch(&mut self.extras.stage_on)),
            ["sky", rest @ ..] => {
                let SkySpec::Clouds(c) = &mut self.stage.sky else { return None };
                match rest {
                    ["coverage"] => Some(Loc::Num(&mut c.coverage)),
                    ["cloud_scale"] => Some(Loc::Num(&mut c.cloud_scale)),
                    ["haze"] => Some(Loc::Num(&mut c.haze)),
                    ["sun_glow"] => Some(Loc::Num(&mut c.sun_glow)),
                    ["sun_size"] => Some(Loc::Num(&mut c.sun_size)),
                    ["sun_azimuth"] => Some(Loc::Num(&mut c.sun_azimuth)),
                    ["sun_elevation"] => Some(Loc::Num(&mut c.sun_elevation)),
                    ["zenith", ch] => Some(Loc::Channel(&mut c.zenith, shift(ch)?)),
                    ["horizon", ch] => Some(Loc::Channel(&mut c.horizon, shift(ch)?)),
                    ["sun_color", ch] => Some(Loc::Channel(&mut c.sun_color, shift(ch)?)),
                    ["ground", ch] => Some(Loc::Channel(&mut c.ground, shift(ch)?)),
                    ["aerial", rest @ ..] => {
                        let a = c.aerial.as_mut()?;
                        match rest {
                            ["cloud_height"] => Some(Loc::Num(&mut a.cloud_height)),
                            ["cloud_depth"] => Some(Loc::Num(&mut a.cloud_depth)),
                            ["cirrus"] => Some(Loc::Num(&mut a.cirrus)),
                            ["drift"] => Some(Loc::Num(&mut a.drift)),
                            ["follow"] => Some(Loc::Num(&mut a.follow)),
                            ["atmosphere"] => Some(Loc::Num(&mut a.atmosphere)),
                            ["lamps"] => Some(Loc::Num(&mut a.lamps)),
                            ["suns"] => Some(Loc::Num(&mut a.suns)),
                            ["planet_count"] => Some(Loc::Num(&mut a.planet_count)),
                            ["planets", k, rest @ ..] => {
                                let p = a.planets.get_mut(index(k)?)?;
                                match rest {
                                    ["kind"] => Some(Loc::Num(&mut p.kind)),
                                    ["size"] => Some(Loc::Num(&mut p.size)),
                                    ["azimuth"] => Some(Loc::Num(&mut p.azimuth)),
                                    ["elevation"] => Some(Loc::Num(&mut p.elevation)),
                                    ["swirl"] => Some(Loc::Num(&mut p.swirl)),
                                    ["rotation"] => Some(Loc::Num(&mut p.rotation)),
                                    ["haze"] => Some(Loc::Num(&mut p.haze)),
                                    ["seed"] => Some(Loc::Num(&mut p.seed)),
                                    ["own_colors"] => Some(Loc::Num(&mut p.own_colors)),
                                    ["shards"] => Some(Loc::Num(&mut p.shards)),
                                    ["shard_length"] => Some(Loc::Num(&mut p.shard_length)),
                                    ["asteroid"] => Some(Loc::Num(&mut p.asteroid)),
                                    ["facets"] => Some(Loc::Num(&mut p.facets)),
                                    ["axis_tilt"] => Some(Loc::Num(&mut p.axis_tilt)),
                                    ["axis_roll"] => Some(Loc::Num(&mut p.axis_roll)),
                                    ["axis_guide"] => Some(Loc::Num(&mut p.axis_guide)),
                                    ["explode"] => Some(Loc::Num(&mut p.explode)),
                                    ["pieces"] => Some(Loc::Num(&mut p.pieces)),
                                    ["crater_amount"] => Some(Loc::Num(&mut p.crater_amount)),
                                    ["crater_shape"] => Some(Loc::Num(&mut p.crater_shape)),
                                    ["crater_spread"] => Some(Loc::Num(&mut p.crater_spread)),
                                    ["ring"] => Some(Loc::Num(&mut p.ring)),
                                    ["ring_style"] => Some(Loc::Num(&mut p.ring_style)),
                                    ["ring_size"] => Some(Loc::Num(&mut p.ring_size)),
                                    ["ring_width"] => Some(Loc::Num(&mut p.ring_width)),
                                    ["ring_thickness"] => Some(Loc::Num(&mut p.ring_thickness)),
                                    ["ring_tilt"] => Some(Loc::Num(&mut p.ring_tilt)),
                                    ["ring_roll"] => Some(Loc::Num(&mut p.ring_roll)),
                                    ["cover"] => Some(Loc::Num(&mut p.cover)),
                                    ["lights"] => Some(Loc::Num(&mut p.lights)),
                                    ["color_a", ch] => Some(Loc::Channel(&mut p.color_a, shift(ch)?)),
                                    ["color_b", ch] => Some(Loc::Channel(&mut p.color_b, shift(ch)?)),
                                    ["color_c", ch] => Some(Loc::Channel(&mut p.color_c, shift(ch)?)),
                                    _ => None,
                                }
                            }
                            ["space", rest @ ..] => {
                                let s = a.space.as_mut()?;
                                match rest {
                                    ["stars"] => Some(Loc::Num(&mut s.stars)),
                                    ["star_brightness"] => Some(Loc::Num(&mut s.star_brightness)),
                                    ["star_colors"] => Some(Loc::Num(&mut s.star_colors)),
                                    ["band"] => Some(Loc::Num(&mut s.band)),
                                    ["nebula"] => Some(Loc::Num(&mut s.nebula)),
                                    ["nebula_cover"] => Some(Loc::Num(&mut s.nebula_cover)),
                                    ["nebula_scale"] => Some(Loc::Num(&mut s.nebula_scale)),
                                    ["nebula_seed"] => Some(Loc::Num(&mut s.nebula_seed)),
                                    ["nebula_color_a", ch] => Some(Loc::Channel(&mut s.nebula_color_a, shift(ch)?)),
                                    ["nebula_color_b", ch] => Some(Loc::Channel(&mut s.nebula_color_b, shift(ch)?)),
                                    ["nebula_color_c", ch] => Some(Loc::Channel(&mut s.nebula_color_c, shift(ch)?)),
                                    [object @ ("galaxy" | "pulsar" | "black_hole"), rest @ ..] => {
                                        let o = match *object {
                                            "galaxy" => &mut s.galaxy,
                                            "pulsar" => &mut s.pulsar,
                                            _ => &mut s.black_hole,
                                        };
                                        match rest {
                                            ["shown"] => Some(Loc::Num(&mut o.shown)),
                                            ["azimuth"] => Some(Loc::Num(&mut o.azimuth)),
                                            ["elevation"] => Some(Loc::Num(&mut o.elevation)),
                                            ["size"] => Some(Loc::Num(&mut o.size)),
                                            ["tilt"] => Some(Loc::Num(&mut o.tilt)),
                                            ["roll"] => Some(Loc::Num(&mut o.roll)),
                                            ["turn"] => Some(Loc::Num(&mut o.turn)),
                                            ["axis"] => Some(Loc::Num(&mut o.axis)),
                                            ["guide"] => Some(Loc::Num(&mut o.guide)),
                                            ["glow"] => Some(Loc::Num(&mut o.glow)),
                                            ["detail"] => Some(Loc::Num(&mut o.detail)),
                                            ["twist"] => Some(Loc::Num(&mut o.twist)),
                                            ["color_a", ch] => Some(Loc::Channel(&mut o.color_a, shift(ch)?)),
                                            ["color_b", ch] => Some(Loc::Channel(&mut o.color_b, shift(ch)?)),
                                            _ => None,
                                        }
                                    }
                                    _ => None,
                                }
                            }
                            ["moon", rest @ ..] => {
                                let m = &mut a.moon;
                                match rest {
                                    ["shown"] => Some(Loc::Num(&mut m.shown)),
                                    ["azimuth"] => Some(Loc::Num(&mut m.azimuth)),
                                    ["elevation"] => Some(Loc::Num(&mut m.elevation)),
                                    ["size"] => Some(Loc::Num(&mut m.size)),
                                    ["phase"] => Some(Loc::Num(&mut m.phase)),
                                    ["auto_phase"] => Some(Loc::Num(&mut m.auto_phase)),
                                    ["tilt"] => Some(Loc::Num(&mut m.tilt)),
                                    ["craters"] => Some(Loc::Num(&mut m.craters)),
                                    ["halo"] => Some(Loc::Num(&mut m.halo)),
                                    ["light"] => Some(Loc::Num(&mut m.light)),
                                    ["color", ch] => Some(Loc::Channel(&mut m.color, shift(ch)?)),
                                    _ => None,
                                }
                            }
                            [sun @ ("sun2" | "sun3"), rest @ ..] => {
                                let s = if *sun == "sun2" { &mut a.sun2 } else { &mut a.sun3 };
                                match rest {
                                    ["azimuth"] => Some(Loc::Num(&mut s.azimuth)),
                                    ["elevation"] => Some(Loc::Num(&mut s.elevation)),
                                    ["size"] => Some(Loc::Num(&mut s.size)),
                                    ["color", ch] => Some(Loc::Channel(&mut s.color, shift(ch)?)),
                                    _ => None,
                                }
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                }
            }
            ["ground", rest @ ..] => {
                let g = self.stage.ground.as_mut()?;
                match rest {
                    ["texture", "material", "wear"] => g.texture.material.as_mut().map(|m| Loc::Num(&mut m.wear)),
                    ["texture", "material", "wet"] => g.texture.material.as_mut().map(|m| Loc::Num(&mut m.wet)),
                    ["texture", "material", "joints"] => g.texture.material.as_mut().map(|m| Loc::Num(&mut m.joints)),
                    ["texture", "material", "cracks"] => g.texture.material.as_mut().map(|m| Loc::Num(&mut m.cracks)),
                    ["texture", "material", "stains"] => g.texture.material.as_mut().map(|m| Loc::Num(&mut m.stains)),
                    ["size"] => Some(Loc::Num(&mut g.size)),
                    ["relief"] => Some(Loc::Num(&mut g.relief)),
                    ["roll", "height"] => g.roll.as_mut().map(|r| Loc::Num(&mut r.height)),
                    ["relief_scale"] => Some(Loc::Num(&mut g.relief_scale)),
                    ["edge_fade"] => Some(Loc::Num(&mut g.edge_fade)),
                    ["variation"] => Some(Loc::Num(&mut g.variation)),
                    ["glow"] => Some(Loc::Num(&mut g.glow)),
                    ["reflection"] => Some(Loc::Num(&mut g.reflection)),
                    ["reflection_blur"] => Some(Loc::Num(&mut g.reflection_blur)),
                    ["roughness"] => Some(Loc::Num(&mut g.texture.roughness)),
                    ["bump"] => Some(Loc::Num(&mut g.texture.bump)),
                    ["color", ch] => Some(Loc::Channel(&mut g.texture.color, shift(ch)?)),
                    // Only a ground that goes to the horizon has fog; reading it makes the default explicit (no visible change).
                    ["fog", k] if g.horizon => {
                        let f = g.fog.get_or_insert_with(Default::default);
                        match *k {
                            "start" => Some(Loc::Num(&mut f.start)),
                            "end" => Some(Loc::Num(&mut f.end)),
                            "density" => Some(Loc::Num(&mut f.density)),
                            _ => None,
                        }
                    }
                    ["trail", rest @ ..] => {
                        let t = g.trail.as_mut()?;
                        match rest {
                            ["enabled"] => Some(Loc::Switch(&mut t.enabled)),
                            ["angle"] => Some(Loc::Num(&mut t.angle)),
                            ["length"] => Some(Loc::Num(&mut t.length)),
                            ["width"] => Some(Loc::Num(&mut t.width)),
                            ["meander"] => Some(Loc::Num(&mut t.meander)),
                            ["wave"] => Some(Loc::Num(&mut t.wave)),
                            ["clear"] => Some(Loc::Num(&mut t.clear)),
                            ["rough"] => Some(Loc::Num(&mut t.rough)),
                            ["level"] => Some(Loc::Num(&mut t.level)),
                            ["shoulder"] => Some(Loc::Num(&mut t.shoulder)),
                            ["from_model"] => Some(Loc::Switch(&mut t.from_model)),
                            ["moss"] => Some(Loc::Num(&mut t.moss)),
                            ["color", ch] => Some(Loc::Channel(&mut t.color, shift(ch)?)),
                            _ => None,
                        }
                    }
                    ["water", rest @ ..] => {
                        let w = g.water.as_mut()?;
                        match rest {
                            ["level"] => Some(Loc::Num(&mut w.level)),
                            ["roughness"] => Some(Loc::Num(&mut w.roughness)),
                            ["hole"] => Some(Loc::Num(&mut w.hole)),
                            ["variation"] => Some(Loc::Num(&mut w.variation)),
                            ["wave_height"] => Some(Loc::Num(&mut w.wave_height)),
                            ["wave_scale"] => Some(Loc::Num(&mut w.wave_scale)),
                            ["wave_phase"] => Some(Loc::Num(&mut w.wave_phase)),
                            ["calm"] => Some(Loc::Num(&mut w.calm)),
                            ["seabed"] => Some(Loc::Num(&mut w.seabed)),
                            ["foam"] => Some(Loc::Num(&mut w.foam)),
                            ["shore_foam"] => Some(Loc::Num(&mut w.shore_foam)),
                            ["color", ch] => Some(Loc::Channel(&mut w.color, shift(ch)?)),
                            _ => None,
                        }
                    }
                    ["style", k] => {
                        let Some(tessera_stage::TerrainStyle::Canyon(c)) = g.style.as_mut() else { return None };
                        match *k {
                            "enabled" => Some(Loc::Switch(&mut c.enabled)),
                            "depth" => Some(Loc::Num(&mut c.depth)),
                            "floor_width" => Some(Loc::Num(&mut c.floor_width)),
                            "slope_width" => Some(Loc::Num(&mut c.slope_width)),
                            "meander" => Some(Loc::Num(&mut c.meander)),
                            "steps" => Some(Loc::Num(&mut c.steps)),
                            "bench" => Some(Loc::Num(&mut c.bench)),
                            "roughness" => Some(Loc::Num(&mut c.roughness)),
                            "strata_height" => Some(Loc::Num(&mut c.strata_height)),
                            "gain" => Some(Loc::Num(&mut c.gain)),
                            "shape" => Some(Loc::Num(&mut c.shape)),
                            "opening" => Some(Loc::Num(&mut c.opening)),
                            "opening_dir" => Some(Loc::Num(&mut c.opening_dir)),
                            "crest" => Some(Loc::Num(&mut c.crest)),
                            "warp" => Some(Loc::Num(&mut c.warp)),
                            "ridge" => Some(Loc::Num(&mut c.ridge)),
                            "terracing" => Some(Loc::Num(&mut c.terracing)),
                            _ => None,
                        }
                    }
                    _ => None,
                }
            }
            ["platform", rest @ ..] => {
                let p = self.stage.platform.as_mut()?;
                match rest {
                    ["radius"] => Some(Loc::Num(&mut p.radius)),
                    ["height"] => Some(Loc::Num(&mut p.height)),
                    ["reflection"] => Some(Loc::Num(&mut p.reflection)),
                    ["reflection_blur"] => Some(Loc::Num(&mut p.reflection_blur)),
                    ["roughness"] => Some(Loc::Num(&mut p.top.roughness)),
                    ["top_color", ch] => Some(Loc::Channel(&mut p.top.color, shift(ch)?)),
                    ["side_color", ch] => Some(Loc::Channel(&mut p.side.color, shift(ch)?)),
                    _ => None,
                }
            }
            ["walls", id, rest @ ..] => {
                let w = self.stage.walls.iter_mut().find(|w| w.id == *id)?;
                match rest {
                    ["distance"] => Some(Loc::Num(&mut w.distance)),
                    ["width"] => Some(Loc::Num(&mut w.width)),
                    ["height"] => Some(Loc::Num(&mut w.height)),
                    ["cove"] => Some(Loc::Num(&mut w.cove)),
                    ["arc"] => Some(Loc::Num(&mut w.arc)),
                    ["angle"] => Some(Loc::Num(&mut w.angle)),
                    ["wing"] => Some(Loc::Num(&mut w.wing)),
                    ["corner"] => Some(Loc::Num(&mut w.corner)),
                    ["image", what] => {
                        let i = w.image.as_mut()?;
                        match *what {
                            "scale" => Some(Loc::Num(&mut i.scale)),
                            "gap_x" => Some(Loc::Num(&mut i.gap[0])),
                            "gap_y" => Some(Loc::Num(&mut i.gap[1])),
                            "margin_top" => Some(Loc::Num(&mut i.margin[0])),
                            "margin_right" => Some(Loc::Num(&mut i.margin[1])),
                            "margin_bottom" => Some(Loc::Num(&mut i.margin[2])),
                            "margin_left" => Some(Loc::Num(&mut i.margin[3])),
                            "opacity" => Some(Loc::Num(&mut i.opacity)),
                            _ => None,
                        }
                    }
                    ["color", ch] => Some(Loc::Channel(&mut w.texture.color, shift(ch)?)),
                    _ => None,
                }
            }
            ["cavern", rest @ ..] => {
                let c = self.stage.cavern.as_mut()?;
                match rest {
                    ["enabled"] => Some(Loc::Switch(&mut c.enabled)),
                    ["radius"] => Some(Loc::Num(&mut c.radius)),
                    ["stretch"] => Some(Loc::Num(&mut c.stretch)),
                    ["height"] => Some(Loc::Num(&mut c.height)),
                    ["belly"] => Some(Loc::Num(&mut c.belly)),
                    ["cylinder"] => Some(Loc::Num(&mut c.cylinder)),
                    ["roughness"] => Some(Loc::Num(&mut c.roughness)),
                    ["scale"] => Some(Loc::Num(&mut c.scale)),
                    ["ridge"] => Some(Loc::Num(&mut c.ridge)),
                    ["glow"] => Some(Loc::Num(&mut c.glow)),
                    _ => None,
                }
            }
            ["scatter", id, rest @ ..] if !id.is_empty() => {
                let g = self.stage.scatter.iter_mut().find(|g| g.id == *id)?;
                match rest {
                    ["count"] => Some(Loc::Count(&mut g.count)),
                    ["min_radius"] => Some(Loc::Num(&mut g.min_radius)),
                    ["max_radius"] => Some(Loc::Num(&mut g.max_radius)),
                    ["size"] => Some(Loc::Num(&mut g.size)),
                    ["size_var"] => Some(Loc::Num(&mut g.size_var)),
                    ["min_gap"] => Some(Loc::Num(&mut g.min_gap)),
                    ["tint", ch] => Some(Loc::Channel(&mut g.tint, shift(ch)?)),
                    ["snow_color", ch] => Some(Loc::Channel(&mut g.snow_color, shift(ch)?)),
                    ["stretch"] => Some(Loc::Num(&mut g.stretch)),
                    ["flat"] => Some(Loc::Num(&mut g.flat)),
                    ["heading"] => Some(Loc::Num(&mut g.heading)),
                    ["heading_var"] => Some(Loc::Num(&mut g.heading_var)),
                    ["tilt"] => Some(Loc::Num(&mut g.tilt)),
                    ["snow"] => Some(Loc::Num(&mut g.snow)),
                    _ => None,
                }
            }
            ["waterfalls", id, rest @ ..] => {
                let w = self.stage.waterfalls.iter_mut().find(|w| w.id == *id)?;
                match rest {
                    ["enabled"] => Some(Loc::Switch(&mut w.enabled)),
                    ["angle"] => Some(Loc::Num(&mut w.angle)),
                    ["top"] => Some(Loc::Num(&mut w.top)),
                    ["width"] => Some(Loc::Num(&mut w.width)),
                    ["foam"] => Some(Loc::Num(&mut w.foam)),
                    ["flow"] => Some(Loc::Num(&mut w.flow)),
                    ["pool"] => Some(Loc::Num(&mut w.pool)),
                    ["length"] => Some(Loc::Num(&mut w.length)),
                    ["variation"] => Some(Loc::Num(&mut w.variation)),
                    ["color", ch] => Some(Loc::Channel(&mut w.color, shift(ch)?)),
                    _ => None,
                }
            }
            ["lights", id, rest @ ..] => {
                let l = self.stage.lighting.iter_mut().find(|l| l.id == *id)?;
                match (rest, &mut l.kind) {
                    (["enabled"], _) => Some(Loc::Switch(&mut l.enabled)),
                    (["shadow"], _) => Some(Loc::Switch(&mut l.cast_shadow)),
                    (["intensity"], _) => Some(Loc::Num(&mut l.intensity)),
                    (["orbit", part], LightKind::Point { position }) => Some(Loc::Orbit(position, [0.0; 3], orbit_part(part)?)),
                    (["orbit", part], LightKind::Spot { position, target, .. } | LightKind::Area { position, target, .. } | LightKind::Ring { position, target, .. }) => {
                        let pivot = *target;
                        Some(Loc::Orbit(position, pivot, orbit_part(part)?))
                    }
                    (["color", ch], _) => Some(Loc::Channel(&mut l.color, shift(ch)?)),
                    (["ground_color", ch], LightKind::Hemisphere { ground_color }) => Some(Loc::Channel(ground_color, shift(ch)?)),
                    (["position", k], LightKind::Point { position } | LightKind::Spot { position, .. } | LightKind::Area { position, .. } | LightKind::Ring { position, .. }) => position.get_mut(index(k)?).map(Loc::Num),
                    (["target", k], LightKind::Spot { target, .. } | LightKind::Area { target, .. } | LightKind::Ring { target, .. }) => target.get_mut(index(k)?).map(Loc::Num),
                    (["angle"], LightKind::Spot { angle, .. }) => Some(Loc::Num(angle)),
                    (["penumbra"], LightKind::Spot { penumbra, .. }) => Some(Loc::Num(penumbra)),
                    (["radius"], LightKind::Ring { radius, .. }) => Some(Loc::Num(radius)),
                    (["width"], LightKind::Area { width, .. }) => Some(Loc::Num(width)),
                    (["height"], LightKind::Area { height, .. }) => Some(Loc::Num(height)),
                    (["azimuth"], LightKind::Directional { azimuth, .. }) => Some(Loc::Num(azimuth)),
                    (["elevation"], LightKind::Directional { elevation, .. }) => Some(Loc::Num(elevation)),
                    _ => None,
                }
            }
            ["cameras", id, rest @ ..] => {
                let c = self.cameras.iter_mut().find(|c| c.id == *id)?;
                match rest {
                    ["position", k] => c.position.get_mut(index(k)?).map(Loc::Num),
                    ["target", k] => c.target.get_mut(index(k)?).map(Loc::Num),
                    ["fov"] => Some(Loc::Num(&mut c.fov)),
                    // the heading it looks along, and how much it aims by it rather than at its target
                    ["heading", "yaw"] => Some(Loc::Num(&mut c.look[0])),
                    ["heading", "pitch"] => Some(Loc::Num(&mut c.look[1])),
                    ["aim", "weight"] => Some(Loc::Num(&mut c.aim_weight)),
                    // Only while the depth of field is on: a camera with infinite depth has nothing to animate.
                    ["dof", "focus"] => c.dof.as_mut().map(|d| Loc::Num(&mut d.focus)),
                    ["dof", "aperture"] => c.dof.as_mut().map(|d| Loc::Num(&mut d.aperture)),
                    ["orbit", part] => {
                        let pivot = c.target;
                        Some(Loc::Orbit(&mut c.position, pivot, orbit_part(part)?))
                    }
                    _ => None,
                }
            }
            ["compositions", id, cell, rest @ ..] => {
                let c = self.stage.compositions.iter_mut().find(|c| c.id == *id)?;
                c.cells.iter_mut().find(|c| c.id == *cell)?.number(rest).map(Loc::Num)
            }
            ["pois", id, "position", k] => {
                let p = self.stage.pois.iter_mut().find(|p| p.id == *id)?;
                p.position.get_mut(index(k)?).map(Loc::Num)
            }
            ["spots", id, "along"] => self.stage.spots.iter_mut().find(|s| s.id == *id).map(|s| Loc::Num(&mut s.along)),
            ["solids", id, rest @ ..] => {
                let s = self.stage.solids.iter_mut().find(|s| s.id == *id)?;
                match rest {
                    ["position", k] => s.position.get_mut(index(k)?).map(Loc::Num),
                    ["size", k] => s.size.get_mut(index(k)?).map(Loc::Num),
                    ["visible"] => Some(Loc::Switch(&mut s.visible)),
                    ["emissive"] => Some(Loc::Num(&mut s.emissive)),
                    ["roughness"] => Some(Loc::Num(&mut s.roughness)),
                    ["metalness"] => Some(Loc::Num(&mut s.metalness)),
                    ["color", ch] => Some(Loc::Channel(&mut s.color, shift(ch)?)),
                    ["material", "joints"] => s.material.as_mut().map(|m| Loc::Num(&mut m.joints)),
                    ["material", "diamond"] => s.material.as_mut().map(|m| Loc::Num(&mut m.diamond)),
                    ["material", "wave"] => s.material.as_mut().map(|m| Loc::Num(&mut m.wave)),
                    ["material", "angle"] => s.material.as_mut().map(|m| Loc::Num(&mut m.angle)),
                    ["material", "contrast"] => s.material.as_mut().map(|m| Loc::Num(&mut m.contrast)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Every animatable property of an object (`lights/key`, `model`, `sky`, `walls/wall1`...).
    pub fn paths_of(&mut self, object: &str) -> Vec<String> {
        if object == "params" {
            // the ones that matter now: a parameter hidden by `show_when` is not listed (its keys, if any, still play)
            let all = &self.stage.params;
            return all.iter().filter(|p| !p.color && !p.is_button() && tessera_stage::is_visible(all, p)).map(|p| format!("params/{}", p.id)).collect();
        }
        SUFFIXES.iter().map(|s| format!("{object}/{s}")).filter(|p| self.get(p).is_some()).collect()
    }

    /// Everything that can be animated, as object paths: the model, the view, the setting and its
    /// parts, then every light, camera and solid.
    pub fn objects(&mut self) -> Vec<String> {
        let mut out: Vec<String> = ["model", "view", "stage", "sky", "ground", "platform", "cavern"].iter().map(|s| s.to_string()).collect();
        out.retain(|o| !self.paths_of(o).is_empty());
        if !self.stage.params.is_empty() {
            out.insert(0, "params".to_string());
        }
        out.extend(self.stage.walls.iter().map(|w| format!("walls/{}", w.id)));
        out.extend(self.stage.scatter.iter().filter(|g| !g.id.is_empty()).map(|g| format!("scatter/{}", g.id)));
        out.extend(self.stage.waterfalls.iter().map(|w| format!("waterfalls/{}", w.id)));
        out.extend(self.stage.lighting.iter().map(|l| format!("lights/{}", l.id)));
        out.extend(self.cameras.iter().map(|c| format!("cameras/{}", c.id)));
        out.extend(self.stage.pois.iter().map(|p| format!("pois/{}", p.id)));
        out.extend(self.stage.compositions.iter().flat_map(|c| c.cells.iter().map(move |l| format!("compositions/{}/{}", c.id, l.id))));
        out.extend(self.stage.solids.iter().filter(|s| s.follow.is_none()).map(|s| format!("solids/{}", s.id)));
        out
    }
}

impl SceneProps<'_> {
    /// A target path with its `*` replaced by every id there is (`walls/*/height` -> one path per wall); `plafond*` stands for every
    /// id that starts with `plafond` (so a group of solids named `plafond-0`, `plafond-1`... is one target).
    fn expand(&self, path: &str) -> Vec<String> {
        let mut parts: Vec<&str> = path.split('/').collect();
        if parts.len() < 3 || !parts[1].ends_with('*') {
            return vec![path.to_string()];
        }
        let prefix = parts[1].trim_end_matches('*').to_string();
        let ids: Vec<String> = match parts[0] {
            "walls" => self.stage.walls.iter().map(|w| w.id.clone()).collect(),
            "spots" => self.stage.spots.iter().map(|s| s.id.clone()).collect(),
            "solids" => self.stage.solids.iter().map(|s| s.id.clone()).collect(),
            "lights" => self.stage.lighting.iter().map(|l| l.id.clone()).collect(),
            "cameras" => self.cameras.iter().map(|c| c.id.clone()).collect(),
            "pois" => self.stage.pois.iter().map(|p| p.id.clone()).collect(),
            "waterfalls" => self.stage.waterfalls.iter().map(|w| w.id.clone()).collect(),
            "scatter" => self.stage.scatter.iter().filter(|g| !g.id.is_empty()).map(|g| g.id.clone()).collect(),
            _ => Vec::new(),
        };
        ids.iter()
            .filter(|id| id.starts_with(&prefix))
            .map(|id| {
                parts[1] = id;
                parts.join("/")
            })
            .collect()
    }

    /// Sets a parameter: keeps its number and writes every target.
    fn set_param(&mut self, id: &str, value: f64) -> bool {
        let Some(i) = self.stage.params.iter().position(|p| p.id == id) else { return false };
        let p = &self.stage.params[i];
        // a colour and a palette button hold numbers of their own; the rest stays within what the setting accepts
        let value = if p.color || p.is_button() { value } else { p.bounded(value) };
        self.stage.params[i].value = Some(value);
        let targets = self.stage.params[i].targets.clone();
        for t in targets {
            // A parameter drives the setting only (not the model, the view or the shooting cameras), and
            // never another parameter: so a panel that only holds the staging sees what the timeline sees.
            if matches!(t.path.split('/').next(), Some("params" | "model" | "view" | "cameras")) {
                continue;
            }
            if self.stage.params[i].color {
                let rgb = value.round().clamp(0.0, 16_777_215.0) as u32;
                for path in self.expand(&t.path) {
                    for (ch, shift) in [("r", 16), ("g", 8), ("b", 0)] {
                        self.set(&format!("{path}/{ch}"), ((rgb >> shift) & 0xff) as f64);
                    }
                }
                continue;
            }
            let v = t.apply(value);
            for path in self.expand(&t.path) {
                self.set(&path, v);
            }
        }
        true
    }

    /// Writes every parameter's current number to its targets: for a scene just loaded, in case its
    /// file was edited by hand and the targets do not match the parameters.
    pub fn apply_params(&mut self) {
        let ids: Vec<(String, f64)> = self.stage.params.iter().map(|p| (p.id.clone(), p.current())).collect();
        for (id, v) in ids {
            self.set_param(&id, v);
        }
    }
}

impl Animatable for SceneProps<'_> {
    fn get(&mut self, path: &str) -> Option<f64> {
        if let Some(id) = path.strip_prefix("params/") {
            return self.stage.params.iter().find(|p| p.id == id).map(|p| p.current());
        }
        Some(match self.locate(path)? {
            Loc::Orbit(position, pivot, part) => {
                let (yaw, pitch, dist) = orbit_of(*position, pivot);
                match part {
                    OrbitPart::Yaw => yaw,
                    OrbitPart::Pitch => pitch,
                    OrbitPart::Distance => dist,
                }
            }
            Loc::Num(v) => *v,
            Loc::Count(n) => *n as f64,
            Loc::Channel(c, shift) => ((*c >> shift) & 0xff) as f64,
            Loc::Switch(b) => f64::from(*b),
        })
    }

    fn set(&mut self, path: &str, value: f64) -> bool {
        if let Some(id) = path.strip_prefix("params/") {
            return self.set_param(id, value);
        }
        let value = match PropKind::range(path) {
            Some((lo, hi)) => value.clamp(lo, hi),
            None => value,
        };
        let value = if PropKind::of(path) == PropKind::Integer { value.round() } else { value };
        match self.locate(path) {
            Some(Loc::Orbit(position, pivot, part)) => {
                // The other two numbers are read from where the position is now, so setting the
                // three in turn (as the tracks do) builds the same position whatever the order.
                let (mut yaw, mut pitch, mut dist) = orbit_of(*position, pivot);
                match part {
                    OrbitPart::Yaw => yaw = value,
                    OrbitPart::Pitch => pitch = value,
                    OrbitPart::Distance => dist = value.max(0.0),
                }
                *position = from_orbit(pivot, yaw, pitch, dist);
            }
            Some(Loc::Num(v)) => *v = value,
            Some(Loc::Count(n)) => *n = value.round().max(0.0) as u32,
            Some(Loc::Channel(c, shift)) => {
                let ch = value.round().clamp(0.0, 255.0) as u32;
                *c = (*c & !(0xff << shift)) | (ch << shift);
            }
            Some(Loc::Switch(b)) => *b = value >= 0.5,
            None => return false,
        }
        true
    }
}

/// Press the button `id` that lays a ring square to the axis of its planet ([`tessera_stage::ParamSpec::align`]).
pub fn align_stage_ring(stage: &mut StageState, id: &str) -> bool {
    let Some(p) = stage.params.iter().find(|p| p.id == id) else { return false };
    let Some(align) = p.align.clone() else { return false };
    let presses = p.current() + 1.0;
    let angle = |id: &str| stage.params.iter().find(|p| p.id == id).map(|p| p.current());
    let (Some(axis_tilt), Some(axis_roll)) = (angle(&align.axis_tilt), angle(&align.axis_roll)) else { return false };
    let (tilt, lean) = tessera_stage::ring_square_to(axis_tilt, axis_roll);
    set_stage_param(stage, id, presses);
    let tilted = set_stage_param(stage, &align.ring_tilt, tilt.round());
    set_stage_param(stage, &align.ring_roll, lean.round()) || tilted
}

/// Sets a scene parameter on a staging alone (what a settings panel has in hand): the number is kept
/// and every target of the setting written. `false` when the scene has no such parameter.
/// Presses a palette button ([`tessera_stage::Shuffle`]): the next palette goes into the colour settings it names.
pub fn shuffle_stage_colors(stage: &mut StageState, id: &str) -> bool {
    let Some(p) = stage.params.iter().find(|p| p.id == id) else { return false };
    let Some(shuffle) = p.shuffle.clone() else { return false };
    let draw = p.current().round().max(0.0) + 1.0;
    let glowing = stage.params.iter().find(|p| p.id == shuffle.param).is_some_and(|p| shuffle.any_of.contains(&p.current().round()));
    // buttons do not share their palettes: each starts from its own place
    let from = id.bytes().fold(0u32, |n, b| n.wrapping_mul(31).wrapping_add(u32::from(b)));
    let colors = tessera_stage::drawn_colors(glowing, from.wrapping_add(draw as u32));
    set_stage_param(stage, id, draw);
    shuffle.colors.iter().zip(colors).fold(false, |any, (id, c)| set_stage_param(stage, id, f64::from(c)) || any)
}

pub fn set_stage_param(stage: &mut StageState, id: &str, value: f64) -> bool {
    let (mut cameras, mut extras) = (Vec::new(), Extras::default());
    SceneProps { stage, cameras: &mut cameras, extras: &mut extras }.set(&format!("params/{id}"), value)
}
