//! Ready-made stagings, as plain data.

use crate::lights::{lighting_preset, LightKind, LightSpec};
use crate::sky::SkySpec;
use crate::state::{Follow, GroundShape, GroundSpec, PlatformSpec, SolidShape, SolidSpec, StageState, TextureSpec, WallShape, WallSpec};
use crate::texture::Procedural;

/// The settings that come with the library: four written as code, then the scenes of `scenes/` that
/// were validated and are shipped inside it (so they work in the browser too, with nothing to fetch).
pub const PRESET_NAMES: [&str; 15] = ["desert", "studio", "showroom", "plateau", "baseplate", "vallee-montagneuse", "desert-arctic", "desert-toundra", "marecage", "jungle", "ocean-tropical", "ocean-arctic", "parking", "racetrack", "aerial"];

/// `scenes/desert/scene.json`, written by that folder's `scene.py`: the default setting.
const DESERT: &str = include_str!("../../../scenes/desert/scene.json");

/// `scenes/vallee-montagneuse/scene.json`, written by that folder's `scene.py`.
const VALLEE_MONTAGNEUSE: &str = include_str!("../../../scenes/vallee-montagneuse/scene.json");

/// `scenes/desert-arctic/scene.json`, written by that folder's `scene.py`.
const DESERT_ARCTIC: &str = include_str!("../../../scenes/desert-arctic/scene.json");

/// `scenes/desert-toundra/scene.json`, written by that folder's `scene.py`.
const DESERT_TOUNDRA: &str = include_str!("../../../scenes/desert-toundra/scene.json");

/// `scenes/marecage/scene.json`, written by that folder's `scene.py`.
const MARECAGE: &str = include_str!("../../../scenes/marecage/scene.json");

/// `scenes/jungle/scene.json`, written by that folder's `scene.py`.
const JUNGLE: &str = include_str!("../../../scenes/jungle/scene.json");

/// `scenes/ocean-tropical/scene.json`, written by that folder's `scene.py`.
const OCEAN_TROPICAL: &str = include_str!("../../../scenes/ocean-tropical/scene.json");

/// `scenes/ocean-arctic/scene.json`, written by that folder's `scene.py`.
const OCEAN_ARCTIC: &str = include_str!("../../../scenes/ocean-arctic/scene.json");

/// An underground car park: concrete, painted bays, pipes and neon tubes under a closed ceiling.
const PARKING: &str = include_str!("../../../scenes/parking/scene.json");
const RACETRACK: &str = include_str!("../../../scenes/racetrack/scene.json");
const AERIAL: &str = include_str!("../../../scenes/aerial/scene.json");

/// Strengths the realistic render mode asks of the `default` light setup.
const MODE_AMBIENT: f64 = 0.15;
const MODE_KEY: f64 = 2.5;

fn lights(name: &str) -> Vec<LightSpec> {
    lighting_preset(name, MODE_AMBIENT, MODE_KEY).expect("a known lighting preset")
}

/// A setting made for an environment panorama (an HDRI): no ground, the panorama all round as the
/// sky, a soft hemisphere light and a sun without shadow, and reflections at full strength. The
/// renderer must be given the panorama (`Renderer::set_environment`).
pub fn environment() -> StageState {
    StageState {
        spots: Vec::new(),
        spot: 0.0,
        raised: 0.0,
        placement: Default::default(),
        decorator: String::new(),
        exposure: 1.0,
        lighting: vec![
            LightSpec::new("sky", LightKind::Hemisphere { ground_color: 0x6b645c }).with_color(0xffffff).with_intensity(0.6),
            LightSpec::new("sun", LightKind::Directional { azimuth: 35.0, elevation: 45.0 }).with_color(0xffffff).with_intensity(1.5),
        ],
        sky: SkySpec::Environment,
        ground: None,
        walls: Vec::new(),
        platform: None,
        solids: Vec::new(),
        smooth_normals: true,
        environment_intensity: 1.0,
        scatter: Vec::new(),
        cavern: None,
        waterfalls: Vec::new(),
        params: Vec::new(),
        pois: Vec::new(),
        compositions: Vec::new(),
    }
}

/// Open desert: packed earth with dunes toward the horizon, scattered stones, and a blue sky with a
/// few clouds and a low sun.
/// Photo studio: soft white floor and backdrop, key / fill / rim lights and a softbox.
fn studio() -> StageState {
    StageState {
        spots: Vec::new(),
        spot: 0.0,
        raised: 0.0,
        placement: Default::default(),
        decorator: String::new(),
        exposure: 0.9,
        lighting: lights("studio"),
        sky: SkySpec::Gradient { top: 0xe6e9ed, bottom: 0xcdd2d9, horizon: 0xf0f2f4 },
        ground: Some(GroundSpec {
            size: 35.0,
            texture: TextureSpec { color: 0xdcdee2, roughness: 0.55, ..TextureSpec::default() },
            ..GroundSpec::default()
        }),
        // A round cyclorama all around, wider than the camera goes: it can turn without passing behind,
        // and there is no corner line between floor and backdrop.
        walls: vec![WallSpec {
            id: "fond".into(),
            side: None,
            angle: 0.0,
            shape: WallShape::Circle,
            arc: 360.0,
            distance: 16.0,
            height: 11.0,
            cove: 4.0,
            texture: TextureSpec { color: 0xe0e2e6, roughness: 0.6, ..TextureSpec::default() },
            ..WallSpec::default()
        }],
        platform: None,
        solids: Vec::new(),
        smooth_normals: true,
        environment_intensity: 0.3,
        scatter: Vec::new(),
        cavern: None,
        waterfalls: Vec::new(),
        params: Vec::new(),
        pois: Vec::new(),
        compositions: Vec::new(),
    }
}

/// Dark showroom: a glossy black floor that mirrors the model, a gridded wall far behind it that
/// the fog nearly swallows, and spots placed like a photographer would: a key from above-left that
/// casts the shadow, a cool rim from behind, a soft fill, and two spots washing the wall.
fn showroom() -> StageState {
    use crate::lights::LightKind::{Ambient, Spot};
    let spot = |id: &str, position: [f64; 3], target: [f64; 3], angle: f64, penumbra: f64, intensity: f64, color: u32| {
        LightSpec::new(id, Spot { position, target, angle, penumbra }).with_color(color).with_intensity(intensity)
    };
    StageState {
        spots: Vec::new(),
        spot: 0.0,
        raised: 0.0,
        placement: Default::default(),
        decorator: String::new(),
        exposure: 1.0,
        lighting: vec![
            LightSpec::new("ambient", Ambient).with_intensity(0.12),
            spot("key", [-2.2, 3.4, 2.6], [0.0, 0.3, 0.0], 26.0, 0.55, 7.0, 0xfff2e0).with_shadow(),
            spot("rim", [2.6, 2.4, -2.0], [0.0, 0.5, 0.0], 28.0, 0.7, 4.2, 0xbcd4ff),
            spot("fill", [3.0, 1.2, 2.6], [0.0, 0.2, 0.0], 40.0, 0.95, 1.4, 0xe8eeff),
            spot("wall-left", [-3.4, 2.8, 0.4], [-2.4, 1.6, -1.3], 24.0, 0.9, 4.2, 0xa9b8ff),
            spot("wall-right", [3.4, 2.8, 0.4], [2.4, 1.6, -1.3], 24.0, 0.9, 3.4, 0xffd9b8),
        ],
        sky: SkySpec::Gradient { top: 0x15161a, bottom: 0x050506, horizon: 0x24262c },
        ground: Some(GroundSpec {
            size: 40.0,
            // The floor runs on to the horizon and fades into the dark: no edge line.
            horizon: true,
            texture: TextureSpec { color: 0x16171b, roughness: 0.14, metalness: 0.0, ..TextureSpec::default() },
            reflection: 0.85,
            reflection_blur: 1.2,
            ..GroundSpec::default()
        }),
        walls: vec![WallSpec {
            id: "backdrop".into(),
            side: None,
            angle: 0.0,
            // A far wall, lost in the dark: the floor reaches it through the fog.
            width: 60.0,
            height: 14.0,
            distance: 12.0,
            cove: 0.0,
            texture: TextureSpec { procedural: Some(Procedural::Grid), color: 0x30333a, tile_size: 200.0, roughness: 0.7, ..TextureSpec::default() },
            ..WallSpec::default()
        }],
        platform: None,
        solids: Vec::new(),
        smooth_normals: true,
        environment_intensity: 0.3,
        scatter: Vec::new(),
        cavern: None,
        waterfalls: Vec::new(),
        params: Vec::new(),
        pois: Vec::new(),
        compositions: Vec::new(),
    }
}

/// The body, the lit lens and (if `rod_top` is given: the height of the bars, in model radii) the
/// hanging rod of a lamp for the light `light`; they follow it when it moves.
pub fn lamp_solids(light: &str, lens_color: u32, rod_top: Option<f64>) -> Vec<SolidSpec> {
    let mut out = vec![
        SolidSpec {
            size: [0.17, 0.34, 0.17],
            color: 0x555862,
            roughness: 0.45,
            metalness: 0.4,
            emissive: 0.45,
            follow: Some(Follow::Beam { light: light.into(), offset: 0.0 }),
            ..SolidSpec::new(&format!("{light}-lamp"), SolidShape::Cylinder)
        },
        SolidSpec {
            size: [0.15, 0.03, 0.15],
            color: lens_color,
            roughness: 0.2,
            metalness: 0.0,
            emissive: 5.0,
            follow: Some(Follow::Beam { light: light.into(), offset: 0.17 }),
            ..SolidSpec::new(&format!("{light}-lens"), SolidShape::Cylinder)
        },
    ];
    if let Some(top) = rod_top {
        out.push(SolidSpec {
            size: [0.03, 1.0, 0.03],
            color: 0x555862,
            roughness: 0.5,
            metalness: 0.4,
            emissive: 0.3,
            follow: Some(Follow::Rod { light: light.into(), top }),
            ..SolidSpec::new(&format!("{light}-rod"), SolidShape::Cylinder)
        });
    }
    out
}

/// A film stage: a mirror-topped platform under the model, a matt dark floor all around it that
/// runs off into the dark, no sky and no wall, and above it the technical ceiling: a grid of bars
/// with the spotlights hanging from them, each lamp body and lens drawn where its light is (move a
/// light and its lamp follows).
fn plateau() -> StageState {
    use crate::lights::LightKind::{Ambient, Ring, Spot};
    // (id, position, target, angle, penumbra, intensity, colour, casts the shadow)
    let spots: [(&str, [f64; 3], [f64; 3], f64, f64, f64, u32, bool); 5] = [
        ("key", [-2.4, 4.6, 2.8], [0.0, 0.3, 0.0], 24.0, 0.5, 8.0, 0xfff2e0, true),
        ("rim", [2.8, 4.4, -2.6], [0.0, 0.5, 0.0], 26.0, 0.6, 4.5, 0xbcd4ff, false),
        ("fill", [3.4, 3.9, 3.0], [0.0, 0.2, 0.0], 38.0, 0.9, 1.4, 0xe8eeff, false),
        ("top", [0.2, 5.0, 0.3], [0.0, 0.0, 0.0], 22.0, 0.7, 3.2, 0xffffff, false),
        ("kick", [-3.2, 4.2, -2.4], [0.0, 0.6, 0.0], 28.0, 0.8, 2.6, 0xffd9b0, false),
    ];
    let mut lighting = vec![LightSpec::new("ambient", Ambient).with_intensity(0.08)];
    let mut solids = Vec::new();
    let bar_y = 5.5;
    let bar = |id: String, position: [f64; 3], aim_at: [f64; 3], length: f64| SolidSpec {
        position,
        size: [0.07, length, 0.07],
        aim_at: Some(aim_at),
        color: 0x6a6e7a,
        roughness: 0.5,
        metalness: 0.3,
        // Faint self-light: black bars on a black ceiling would not read at all.
        emissive: 0.35,
        ..SolidSpec::new(&id, SolidShape::Cylinder)
    };
    // The grid: five bars each way.
    for k in -2..=2 {
        let c = k as f64 * 1.8;
        solids.push(bar(format!("bar-x{k}"), [0.0, bar_y, c], [1.0, bar_y, c], 14.0));
        solids.push(bar(format!("bar-z{k}"), [c, bar_y, 0.0], [c, bar_y, 1.0], 14.0));
    }
    // The ceiling above it, dark and matt, seen from below.
    solids.push(SolidSpec {
        position: [0.0, 8.5, 0.0],
        size: [80.0, 0.2, 80.0],
        color: 0x040405,
        roughness: 0.95,
        metalness: 0.0,
        ..SolidSpec::new("ceiling", SolidShape::Box)
    });
    for (id, position, target, angle, penumbra, intensity, color, casts) in spots {
        let mut l = LightSpec::new(id, Spot { position, target, angle, penumbra }).with_color(color).with_intensity(intensity);
        l.cast_shadow = casts;
        lighting.push(l);
        solids.extend(lamp_solids(id, color, Some(bar_y)));
    }
    // A ring light in front and above: a soft frontal fill with a ring-shaped catch-light, and the
    // glowing tube itself (it follows the light).
    lighting.push(LightSpec::new("ring", Ring { position: [0.0, 2.2, 3.6], target: [0.0, 0.4, 0.0], radius: 0.55 }).with_color(0xfff6ea).with_intensity(1.5));
    solids.push(SolidSpec {
        size: [1.375, 0.6, 1.375],
        color: 0xfff6ea,
        roughness: 0.3,
        metalness: 0.0,
        emissive: 3.5,
        follow: Some(Follow::Beam { light: "ring".into(), offset: 0.0 }),
        ..SolidSpec::new("ring-tube", SolidShape::Torus)
    });
    StageState {
        spots: Vec::new(),
        spot: 0.0,
        raised: 0.0,
        placement: Default::default(),
        decorator: String::new(),
        exposure: 1.0,
        lighting,
        // No sky: black, which is also the colour the floor fades into.
        sky: SkySpec::Color(0x040405),
        ground: Some(GroundSpec {
            size: 60.0,
            horizon: true,
            texture: TextureSpec { procedural: Some(Procedural::Concrete), color: 0x4a4b52, tile_size: 260.0, roughness: 0.9, ..TextureSpec::default() },
            ..GroundSpec::default()
        }),
        walls: Vec::new(),
        platform: Some(PlatformSpec {
            shape: GroundShape::Disc,
            radius: 3.0,
            height: 0.12,
            top: TextureSpec { color: 0x07080b, roughness: 0.05, ..TextureSpec::default() },
            reflection: 0.92,
            reflection_blur: 0.8,
            side: TextureSpec { color: 0x17181c, roughness: 0.35, metalness: 0.6, ..TextureSpec::default() },
        }),
        solids,
        smooth_normals: true,
        environment_intensity: 0.1,
        scatter: Vec::new(),
        cavern: None,
        waterfalls: Vec::new(),
        params: Vec::new(),
        pois: Vec::new(),
        compositions: Vec::new(),
    }
}

/// On a green brick baseplate under a clear blue sky.
fn baseplate() -> StageState {
    StageState {
        spots: Vec::new(),
        spot: 0.0,
        raised: 0.0,
        placement: Default::default(),
        decorator: String::new(),
        exposure: 1.0,
        lighting: lights("sun"),
        sky: SkySpec::Gradient { top: 0x7fb2ff, bottom: 0xdff0ff, horizon: 0xffffff },
        ground: Some(GroundSpec {
            shape: GroundShape::Square,
            size: 4.0,
            texture: TextureSpec { procedural: Some(Procedural::Studs), color: 0x2e7d32, tile_size: 20.0, roughness: 0.4, ..TextureSpec::default() },
            ..GroundSpec::default()
        }),
        walls: Vec::new(),
        platform: None,
        solids: Vec::new(),
        smooth_normals: true,
        environment_intensity: 0.65,
        scatter: Vec::new(),
        cavern: None,
        waterfalls: Vec::new(),
        params: Vec::new(),
        pois: Vec::new(),
        compositions: Vec::new(),
    }
}

pub fn preset(name: &str) -> Option<StageState> {
    match name {
        "desert" => StageState::from_json(DESERT).ok(),
        "vallee-montagneuse" => StageState::from_json(VALLEE_MONTAGNEUSE).ok(),
        "desert-arctic" => StageState::from_json(DESERT_ARCTIC).ok(),
        "desert-toundra" => StageState::from_json(DESERT_TOUNDRA).ok(),
        "marecage" => StageState::from_json(MARECAGE).ok(),
        "jungle" => StageState::from_json(JUNGLE).ok(),
        "ocean-tropical" => StageState::from_json(OCEAN_TROPICAL).ok(),
        "ocean-arctic" => StageState::from_json(OCEAN_ARCTIC).ok(),
        "parking" => StageState::from_json(PARKING).ok(),
        "racetrack" => StageState::from_json(RACETRACK).ok(),
        "aerial" => StageState::from_json(AERIAL).ok(),
        "studio" => Some(studio()),
        "showroom" => Some(showroom()),
        "plateau" => Some(plateau()),
        "baseplate" => Some(baseplate()),
        _ => None,
    }
}
