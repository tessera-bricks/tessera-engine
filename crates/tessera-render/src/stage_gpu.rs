//! The staging on the GPU: sky, ground, walls, stones, lights and the lit materials, from a
//! [`tessera_stage::StageState`]. The renderer owns one (see `Renderer::set_stage`).

use crate::renderer::srgb_to_linear;
use tessera_stage::{
    direction_from_angles, directional_shadow_fit, mesh::icosphere, rock_matrices, texture, GroundShape, LightKind, ModelContext, Procedural, SkySpec,
    Bake, Space, StageState, TerrainMesh, TerrainParams, TextureSpec,
};
use std::collections::HashMap;
use std::sync::Arc;
use wgpu::util::DeviceExt;

mod textures;
pub use textures::decode_picture;
pub(crate) use textures::upload_env;
#[cfg(test)]
use textures::mip_chain;
use textures::{upload_mipped, upload_mipped_rect};
mod ground;
mod transport;
mod work;
pub use work::{GroundBuilder, GroundWork};
#[cfg(not(target_arch = "wasm32"))]
pub use work::ThreadBuilder;
pub use transport::{decode_plan, encode_job, run_job};
mod pipelines;
pub(crate) use pipelines::pipelines;

pub(crate) const MAX_LIGHTS: usize = 8;

/// One light, as `Light` in `stage.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct GpuLight {
    pub pos_type: [f32; 4],
    pub color: [f32; 4],
    pub dir_cone: [f32; 4],
    pub extra: [f32; 4],
}

/// Uniforms of the staging, as `Stage` in `stage.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct StageUniforms {
    pub sun_dir: [f32; 4],
    pub sky_zenith: [f32; 4],
    pub sky_horizon: [f32; 4],
    pub sky_sun: [f32; 4],
    pub sky_ground: [f32; 4],
    pub misc: [f32; 4],
    pub fog: [f32; 4],
    pub fog_range: [f32; 4],
    pub fog_center: [f32; 4],
    pub rock_color: [f32; 4],
    pub counts: [f32; 4],
    pub light_vp: [f32; 16],
    pub lights: [GpuLight; MAX_LIGHTS],
    /// An aerial sky. `aerial`: on, cloud height and depth (radians), cirrus; `aerial2`: cloud drift (radians), number of
    /// suns; then the second and third suns, direction with the disc radius, and colour.
    pub aerial: [f32; 4],
    pub aerial2: [f32; 4],
    pub sun2: [f32; 4],
    pub sun2_color: [f32; 4],
    pub sun3: [f32; 4],
    pub sun3_color: [f32; 4],
    /// The neighbour planets, the first in front: direction and angular radius; kind, swirl, rotation (radians), haze;
    /// three colours, the first one's alpha holding the seed.
    pub planets: [[[f32; 4]; 10]; 3],
    /// Space (`aerial.x` = 2): stars (count, brightness, colours, band); nebula (strength, cover, scale, seed) and its
    /// three colours; then the galaxy, the pulsar and the black hole: direction and radius; tilt, roll, turn, glow;
    /// first colour (w: twist); second colour (w: detail). A hidden object has no radius.
    pub space: [[f32; 4]; 18],
    /// The moon: direction and angular radius (0: none); phase, tilt (radians), craters, halo; colour.
    pub moon: [[f32; 4]; 3],
}

/// A surface's material, as `Surface` in `stage.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct SurfaceUniforms {
    pub color: [f32; 4],
    pub params: [f32; 4],
    pub flags: [f32; 4],
    /// The painted trail: its rectangle (smallest x and z, then the inverse of its extent), the colour (w: roughness) and
    /// the pattern (x: tile size; y: bump; z: 1 = painted) of its earth.
    pub paint_rect: [f32; 4],
    pub paint_color: [f32; 4],
    pub paint_params: [f32; 4],
    /// The material: x: 0 none, 1 concrete, 2 asphalt, 3 a coating over one; y: model radii per world unit; z: wear; w: wet.
    pub material: [f32; 4],
    /// x: slab side (radii, 0 none); y: cracks; z: stains. A chequer pattern: x cell side; y angle (radians); z contrast (and in `material`, z wave; w diamond).
    pub material_more: [f32; 4],
}

/// The textures of a surface's painted trail: the picture seen from above, and the maps of its earth.
struct Paint {
    mask: wgpu::TextureView,
    earth: Arc<(wgpu::TextureView, wgpu::TextureView)>,
}

/// `0xRRGGBB` (sRGB) to linear light, times `scale`.
fn linear(hex: u32, scale: f64) -> [f32; 3] {
    let ch = |s: u32| (srgb_to_linear(((hex >> s) & 0xff) as f32 / 255.0) as f64 * scale) as f32;
    [ch(16), ch(8), ch(0)]
}

fn v4(c: [f32; 3], w: f32) -> [f32; 4] {
    [c[0], c[1], c[2], w]
}

fn world(pos: [f64; 3], space: Space, ctx: &ModelContext) -> [f64; 3] {
    match space {
        Space::World => pos,
        // `Attached` lights turn with the model; until the model can be turned they sit like `Model` ones.
        Space::Model | Space::Attached => [ctx.center[0] + pos[0] * ctx.radius, ctx.center[1] + pos[1] * ctx.radius, ctx.center[2] + pos[2] * ctx.radius],
    }
}

fn dist2(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum()
}

fn unit(v: [f64; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
    [(v[0] / l) as f32, (v[1] / l) as f32, (v[2] / l) as f32]
}

impl StageUniforms {
    /// The uniforms for a staging around a model. `light_vp` is the sun's view-projection, and
    /// `shadows` says whether the shadow map is in use.
    pub(crate) fn of(state: &StageState, ctx: &ModelContext, rock_color: u32, light_vp: [f32; 16], shadows: bool) -> StageUniforms {
        let mut u = <StageUniforms as bytemuck::Zeroable>::zeroed();
        // Without a directional light the sun is the sky's (so the clouds and the light agree).
        u.sun_dir = match state.sky {
            SkySpec::Clouds(c) => {
                let d = direction_from_angles(c.sun_azimuth, c.sun_elevation);
                [d[0] as f32, d[1] as f32, d[2] as f32, 0.0]
            }
            _ => [0.0, 1.0, 0.0, 0.0],
        };
        let mut n = 0;
        let caster = if shadows { shadow_caster(state) } else { None };
        let bodies = match state.sky {
            SkySpec::Clouds(c) => c.aerial,
            _ => None,
        };
        // a sky that follows its sun has set the light already (`StageState::under_the_sky`)
        let hour = state.daylight();
        // the sun of such a sky has set: what casts is the moonlight, not the sun the sky draws
        let sun_down = hour.is_some() && matches!(state.sky, SkySpec::Clouds(c) if c.sun_elevation <= 0.0);
        // space over a ground: little light is left from all round, the suns keep theirs
        let night = hour.is_none() && bodies.is_some_and(|a| a.grounded > 0.5 && a.backdrop > 0.5 && a.night > 0.5) && state.ground.is_some();
        let dim = if night { 0.3 } else { 1.0 };
        for (orig, l) in state.lighting.iter().enumerate().filter(|(_, l)| l.enabled) {
            if n == MAX_LIGHTS {
                break;
            }
            if bodies.is_some_and(|a| a.is_hidden(&l.id)) {
                continue;
            }
            let mut g = <GpuLight as bytemuck::Zeroable>::zeroed();
            match l.kind {
                LightKind::Ambient => {
                    g.pos_type[3] = 0.0;
                    g.color = v4(linear(l.color, l.intensity * dim), 0.0);
                }
                LightKind::Hemisphere { ground_color } => {
                    g.pos_type[3] = 1.0;
                    g.color = v4(linear(l.color, l.intensity * dim), 0.0);
                    let c = linear(ground_color, l.intensity * dim);
                    g.extra = [0.0, c[0], c[1], c[2]];
                }
                LightKind::Directional { azimuth, elevation } => {
                    let d = direction_from_angles(azimuth, elevation);
                    g.pos_type = [d[0] as f32, d[1] as f32, d[2] as f32, 2.0];
                    // The casting light owns the shadow map; a casting sun also gives the sky's sun direction.
                    let casts = caster == Some(orig);
                    if casts && sun_down {
                        u.sun_dir[3] = 1.0;
                    } else if casts {
                        u.sun_dir = [d[0] as f32, d[1] as f32, d[2] as f32, 1.0];
                    } else if caster.is_none() && !matches!(state.sky, SkySpec::Clouds(_)) && u.sun_dir[1] == 1.0 {
                        u.sun_dir = [d[0] as f32, d[1] as f32, d[2] as f32, 0.0];
                    }
                    g.color = v4(linear(l.color, l.intensity), if casts { 1.0 } else { 0.0 });
                    // seen from high up, a low sun gives a warm light
                    if matches!(state.sky, SkySpec::Clouds(c) if c.aerial.is_some_and(|a| a.grounded < 0.5 && a.backdrop < 0.5 && a.follow < 0.5)) {
                        let w = warmth(elevation);
                        for (v, tint) in g.color.iter_mut().zip([1.0, 0.72, 0.48]) {
                            *v *= 1.0 + (tint - 1.0) * w;
                        }
                    }
                }
                LightKind::Point { position } => {
                    let p = world(position, l.space, ctx);
                    g.pos_type = [p[0] as f32, p[1] as f32, p[2] as f32, 3.0];
                    // The intensity is the illuminance at the model: scale by the distance squared.
                    g.color = v4(linear(l.color, l.intensity * dist2(p, ctx.center).max(1.0)), 0.0);
                }
                LightKind::Spot { position, target, angle, penumbra } => {
                    let (p, t) = (world(position, l.space, ctx), world(target, l.space, ctx));
                    g.pos_type = [p[0] as f32, p[1] as f32, p[2] as f32, 4.0];
                    let casts = caster == Some(orig);
                    if casts {
                        u.sun_dir[3] = 1.0; // the shadow map is in use (the direction stays the sky's)
                    }
                    g.color = v4(linear(l.color, l.intensity * dist2(p, t).max(1.0)), if casts { 1.0 } else { 0.0 });
                    let d = unit([t[0] - p[0], t[1] - p[1], t[2] - p[2]]);
                    g.dir_cone = [d[0], d[1], d[2], angle.to_radians().cos() as f32];
                    g.extra[0] = (angle * (1.0 - penumbra)).to_radians().cos() as f32;
                }
                LightKind::Area { position, target, width, height } => {
                    let (p, t) = (world(position, l.space, ctx), world(target, l.space, ctx));
                    g.pos_type = [p[0] as f32, p[1] as f32, p[2] as f32, 5.0];
                    // A panel's illuminance is its luminance times its area over the distance squared.
                    let area = width * height * ctx.radius * ctx.radius;
                    g.color = v4(linear(l.color, l.intensity * area), 0.0);
                    let d = unit([t[0] - p[0], t[1] - p[1], t[2] - p[2]]);
                    g.dir_cone = [d[0], d[1], d[2], 0.0];
                }
                LightKind::Ring { position, target, radius } => {
                    let (p, t) = (world(position, l.space, ctx), world(target, l.space, ctx));
                    g.pos_type = [p[0] as f32, p[1] as f32, p[2] as f32, 6.0];
                    g.color = v4(linear(l.color, l.intensity * dist2(p, t).max(1.0)), 0.0);
                    let d = unit([t[0] - p[0], t[1] - p[1], t[2] - p[2]]);
                    g.dir_cone = [d[0], d[1], d[2], 0.0];
                    g.extra[0] = (radius * ctx.radius) as f32;
                }
            }
            u.lights[n] = g;
            n += 1;
        }
        u.counts = [n as f32, if matches!(state.sky, SkySpec::Environment) { 1.0 } else { 0.0 }, 0.0, 0.0];

        // The sky: its own sun drives the clouds.
        let clouds = match state.sky {
            SkySpec::Clouds(c) => c,
            SkySpec::Environment => tessera_stage::CloudSky { coverage: 0.0, haze: 0.0, sun_glow: 0.0, sun_size: 0.0, ..Default::default() },
            SkySpec::Gradient { top, bottom, horizon } => {
                let mut c = tessera_stage::CloudSky::default();
                (c.zenith, c.ground, c.horizon, c.coverage, c.haze, c.sun_glow, c.sun_size) = (top, bottom, horizon, 0.0, 0.0, 0.0, 0.0);
                c
            }
            SkySpec::Color(col) => {
                let mut c = tessera_stage::CloudSky::default();
                (c.zenith, c.ground, c.horizon, c.coverage, c.haze, c.sun_glow, c.sun_size) = (col, col, col, 0.0, 0.0, 0.0, 0.0);
                c
            }
        };
        let mut clouds = clouds;
        if let Some(a) = clouds.aerial {
            // no air in space: a low sun keeps its colour
            // nor is the painted sky of a setting touched by what is added to it
            let air = f64::from(u8::from(a.backdrop < 0.5 && a.grounded < 0.5 && a.follow < 0.5)) as f32;
            let w = warmth(clouds.sun_elevation) * air;
            clouds.zenith = blend(clouds.zenith, blend(clouds.zenith, 0x1d1c4a, 0.7), w);
            clouds.horizon = blend(clouds.horizon, 0xf29a5c, w * 0.85);
            clouds.sun_color = blend(clouds.sun_color, 0xff8a3c, w * 0.8);
            let sun = |s: tessera_stage::ExtraSun| {
                let d = direction_from_angles(s.azimuth, s.elevation);
                let radius = (tessera_stage::sky::SUN_DISC_RADIUS * s.size) as f32;
                ([d[0] as f32, d[1] as f32, d[2] as f32, radius], v4(linear(blend(s.color, 0xff7a30, warmth(s.elevation) * air * 0.6), 1.0), 0.0))
            };
            let airless = a.backdrop > 0.5 || hour.is_some_and(|h| h.air < 0.001);
            u.aerial = [if airless { 2.0 } else if a.grounded > 0.5 { 3.0 } else { 1.0 }, a.cloud_height.to_radians() as f32, a.cloud_depth.max(1.0).to_radians() as f32, a.cirrus.clamp(0.0, 1.0) as f32];
            // w: over a ground in space, lit as the setting was (its painted sky still gives the light from all round)
            let day = hour.is_none() && a.grounded > 0.5 && a.night < 0.5;
            u.aerial2 = [a.drift.to_radians() as f32, a.suns as f32, a.grounded as f32, f32::from(u8::from(day))];
            (u.sun2, u.sun2_color) = sun(a.sun2);
            (u.sun3, u.sun3_color) = sun(a.sun3);
            if a.is_hidden("sun2") {
                (u.sun2[3], u.sun2_color) = (0.0, [0.0; 4]);
            }
            if a.is_hidden("sun3") {
                (u.sun3[3], u.sun3_color) = (0.0, [0.0; 4]);
            }
            if let Some(s) = a.space {
                u.space[0] = [s.stars.clamp(0.0, 1.0) as f32, s.star_brightness.max(0.0) as f32, s.star_colors.clamp(0.0, 1.0) as f32, s.band.clamp(0.0, 1.0) as f32];
                u.space[1] = [s.nebula.clamp(0.0, 1.0) as f32, s.nebula_cover.clamp(0.0, 1.0) as f32, s.nebula_scale.max(0.05) as f32, s.nebula_seed as f32];
                for (k, color) in [s.nebula_color_a, s.nebula_color_b, s.nebula_color_c].into_iter().enumerate() {
                    u.space[2 + k] = v4(linear(color, 1.0), 0.0);
                }
                for (k, o) in [s.galaxy, s.pulsar, s.black_hole].into_iter().enumerate() {
                    let d = direction_from_angles(o.azimuth, o.elevation);
                    let size = if o.shown > 0.5 && !a.is_hidden(["galaxy", "pulsar", "black_hole"][k]) { o.size.clamp(0.0, 60.0) } else { 0.0 };
                    let at = 5 + k * 4;
                    u.space[at] = [d[0] as f32, d[1] as f32, d[2] as f32, size.to_radians() as f32];
                    u.space[at + 1] = [o.tilt.to_radians() as f32, o.roll.to_radians() as f32, o.turn.to_radians() as f32, o.glow.max(0.0) as f32];
                    u.space[at + 2] = v4(linear(o.color_a, 1.0), o.twist as f32);
                    u.space[at + 3] = v4(linear(o.color_b, 1.0), o.detail as f32);
                }
                u.space[17] = [s.pulsar.axis.to_radians() as f32, s.pulsar.guide as f32, 0.0, 0.0];
            }
            if let Some(h) = hour {
                // what the shader needs of the hour: how much of space shows through, how thin the air is, the clouds' light
                u.space[17][2] = h.stars() as f32;
                u.space[17][3] = (1.0 - h.air) as f32;
                u.space[2][3] = (1.0 - h.day) as f32;
                u.space[3][3] = (h.dusk * h.air) as f32;
            }
            let m = a.moon;
            if m.shown > 0.5 && !a.is_hidden("moon") {
                let d = direction_from_angles(m.azimuth, m.elevation);
                u.moon = [
                    [d[0] as f32, d[1] as f32, d[2] as f32, m.size.clamp(0.1, 30.0).to_radians() as f32],
                    [a.moon_share(direction_from_angles(clouds.sun_azimuth, clouds.sun_elevation)) as f32, m.tilt.to_radians() as f32, m.craters.clamp(0.0, 1.0) as f32, m.halo.clamp(0.0, 2.0) as f32],
                    v4(linear(m.color, 1.0), m.auto_phase as f32),
                ];
            }
            for (n, (slot, p)) in u.planets.iter_mut().zip(a.planets).enumerate() {
                let d = direction_from_angles(p.azimuth, p.elevation);
                let shown = (n as f64) < a.planet_count.round() && !a.is_hidden(["planet1", "planet2", "planet3"][n]);
                let size = if shown { p.size.clamp(0.0, 70.0) } else { 0.0 };
                let [first, second, third] = p.colors().map(|c| v4(linear(c, 1.0), 0.0));
                *slot = [
                    [d[0] as f32, d[1] as f32, d[2] as f32, size.to_radians() as f32],
                    [p.kind() as u32 as f32, p.swirl as f32, p.rotation.to_radians() as f32, p.haze.clamp(0.0, 1.0) as f32],
                    [first[0], first[1], first[2], p.seed as f32],
                    [second[0], second[1], second[2], p.lights.clamp(0.0, 1.0) as f32],
                    [third[0], third[1], third[2], p.cover.clamp(0.0, 1.0) as f32],
                    [p.ring.round().clamp(0.0, 2.0) as f32, p.ring_size.clamp(1.1, 4.0) as f32, p.ring_width.clamp(0.01, 2.0) as f32, p.ring_thickness.clamp(0.0, 0.4) as f32],
                    [p.ring_tilt.to_radians() as f32, p.ring_roll.to_radians() as f32, p.axis_tilt.to_radians() as f32, p.axis_roll.to_radians() as f32],
                    [p.crater_amount.clamp(0.0, 1.0) as f32, p.crater_shape.clamp(0.0, 1.0) as f32, p.crater_spread.clamp(0.0, 1.0) as f32, p.facets.round().clamp(0.0, 4.0) as f32],
                    [p.explode.clamp(0.0, 1.0) as f32, p.pieces.round().clamp(4.0, 24.0) as f32, p.axis_guide.round().clamp(0.0, 1.0) as f32, p.ring_style.round().clamp(0.0, 4.0) as f32],
                    [p.shards.round().clamp(0.0, 32.0) as f32, p.shard_length.clamp(0.0, 1.0) as f32, p.asteroid.clamp(0.0, 1.0) as f32, 0.0],
                ];
            }
        }
        u.sky_zenith = v4(linear(clouds.zenith, 1.0), clouds.coverage as f32);
        u.sky_horizon = v4(linear(clouds.horizon, 1.0), clouds.cloud_scale as f32);
        u.sky_sun = v4(linear(clouds.sun_color, 1.0), clouds.haze as f32);
        u.sky_ground = v4(linear(clouds.ground, 1.0), (tessera_stage::sky::SUN_DISC_RADIUS * clouds.sun_size) as f32);
        u.misc = [clouds.sun_glow as f32, state.exposure as f32, state.environment_intensity as f32, if state.smooth_normals { 1.0 } else { 0.0 }];
        // Fog for a ground that goes to the horizon: it starts a few radii from the model and is
        // solid before the ground's edge.
        if let Some(g) = state.ground.as_ref().filter(|g| g.horizon) {
            // The fog hides the horizon and the end of the map, so by default it keeps away from the model (from 45% of the
            // map) and is solid at 9/10 of it; a fog that is set (`FogSpec`) says its own distances, in radii or as a share of the map.
            let size = g.size;
            let (near_r, far_r) = match g.fog {
                None => {
                    let n = 5.0f64.max(size * 0.45);
                    (n, (n * 2.0).max(size * 0.9))
                }
                Some(f) => {
                    let k = if f.relative { size } else { 1.0 };
                    let n = f.start.max(0.0) * k;
                    (n, if f.end > 0.0 { f.end * k } else { (n * 2.0).max(size * 0.9) })
                }
            };
            let (near, far) = (near_r * ctx.radius, (far_r * ctx.radius).max(near_r * ctx.radius + 1.0));
            let fog = g.fog.unwrap_or_default();
            u.fog = v4(linear(fog.color.unwrap_or_else(|| state.sky.horizon_color()), 1.0), 1.0);
            // From the edge: counted from the middle of the map (by the largest of the two offsets on a square one), not from the eye.
            // The automatic fog is of this kind; `FogSpec::from_edge` chooses for a fog that is set.
            let from_edge = g.fog.map_or(true, |f| f.from_edge);
            u.fog_range = [near as f32, far as f32, fog.density.clamp(0.0, 1.0) as f32, if from_edge { 1.0 } else { 0.0 }];
            u.fog_center = [ctx.center[0] as f32, ctx.center[2] as f32, 0.0, if matches!(g.shape, tessera_stage::GroundShape::Square) { 1.0 } else { 0.0 }];
        }
        if night {
            let dark = v4(linear(0x07080f, 1.0), 0.0);
            (u.fog[0], u.fog[1], u.fog[2]) = (dark[0], dark[1], dark[2]);
        }
        // the alpha carries how much the stones' shades differ (the shader reads it)
        u.rock_color = v4(linear(rock_color, 1.0), state.ground.as_ref().and_then(|g| g.rocks).and_then(|r| r.color_variation).unwrap_or(0.0).clamp(0.0, 1.0) as f32);
        u.light_vp = light_vp;
        u
    }
}

/// A ground, a wall: its mesh and its material.
pub(crate) struct SurfaceGpu {
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub index_count: u32,
    pub bind_group: wgpu::BindGroup,
    /// Drawn in the mirror pass (false for the surfaces that show the mirror: the floor and the platform top).
    pub in_mirror: bool,
}

pub(crate) struct RocksGpu {
    pub vertices: wgpu::Buffer,
    pub vertex_count: u32,
    pub instances: wgpu::Buffer,
    pub count: u32,
}

/// What the renderer keeps of a staging.
pub struct StageGpu {
    pub(crate) pictures_epoch: u64,
    /// The ground was built light, while a setting was being dragged.
    pub(crate) draft: bool,
    pub(crate) state: StageState,
    pub(crate) ctx: ModelContext,
    /// The context the staging was handed (the model's), of which `ctx` is the placed form.
    pub(crate) model_ctx: ModelContext,
    #[allow(dead_code)] // kept alive here; the bind groups are what the draws use
    pub(crate) uniforms: wgpu::Buffer,
    /// For the lit draws: reads the shadow map.
    pub(crate) bind_group: wgpu::BindGroup,
    /// For the shadow pass itself, which writes the map and so cannot also read it.
    pub(crate) bind_group_shadow: wgpu::BindGroup,
    /// For the mirrored pass, which draws the reflection and so cannot also read it.
    pub(crate) bind_group_mirror: wgpu::BindGroup,
    /// The ground, then the walls.
    pub(crate) surfaces: Vec<SurfaceGpu>,
    pub(crate) rocks: Option<RocksGpu>,
    pub(crate) rock_color: u32,
    pub(crate) shadow: Option<Arc<ShadowMap>>,
}

/// The sun's depth map.
pub struct ShadowMap {
    pub(crate) view: wgpu::TextureView,
}

/// Size of the shadow map, in texels a side.
pub(crate) const SHADOW_SIZE: u32 = 2048;

/// How warm the light of an aerial sky's sun is: 0 high up, 1 at the horizon.
fn warmth(elevation: f64) -> f32 {
    let t = ((elevation - 3.0) / 29.0).clamp(0.0, 1.0) as f32;
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// The colour a fraction `t` of the way from `a` to `b` (`0xRRGGBB`).
fn blend(a: u32, b: u32, t: f32) -> u32 {
    [16, 8, 0].iter().fold(0, |out, &s| {
        let (x, y) = (((a >> s) & 0xff) as f32, ((b >> s) & 0xff) as f32);
        out | (((x + (y - x) * t).round() as u32) << s)
    })
}

/// Is there nothing but the model: no surface a shadow could fall on?
fn nothing_but_the_model(state: &StageState) -> bool {
    state.ground.is_none() && state.platform.is_none() && state.walls.is_empty() && state.solids.is_empty() && state.cavern.is_none()
}

pub(crate) fn create_shadow_map(device: &wgpu::Device) -> ShadowMap {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("sun shadow"),
        size: wgpu::Extent3d { width: SHADOW_SIZE, height: SHADOW_SIZE, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    ShadowMap { view: tex.create_view(&Default::default()) }
}

/// The light that owns the shadow map: the first enabled casting directional light or spot.
pub(crate) fn shadow_caster(state: &StageState) -> Option<usize> {
    state.lighting.iter().position(|l| l.enabled && l.cast_shadow && matches!(l.kind, LightKind::Directional { .. } | LightKind::Spot { .. }))
}

/// The shadow caster's view-projection (column-major): a sun looks along its rays with an
/// orthographic frame around the model and the ground its shadow covers; a spot looks out of its
/// lamp with a perspective frame wide enough for its cone. `None` when nothing casts.
/// `model` is the model's own context: a smaller or moved setting does not shrink or move what
/// the sun's map must cover.
pub(crate) fn sun_view_proj(state: &StageState, model: &ModelContext) -> Option<[f32; 16]> {
    use glam::Vec3;
    let ctx = &state.placed(model);
    let l = &state.lighting[shadow_caster(state)?];
    match l.kind {
        LightKind::Directional { azimuth: az, elevation: el } => {
            // around the model, and as far as a bigger setting reaches (what stands in it casts too)
            let radius = model.radius.max(ctx.radius);
            let mut fit = directional_shadow_fit(radius, az, el);
            if nothing_but_the_model(state) {
                // no ground to carry a long shadow: the map is framed on the model alone, which makes it sharper
                let half = radius * 1.1;
                fit = tessera_stage::lights::ShadowFit { shift: [0.0; 3], distance: radius * 2.0, half, near: (radius * 0.5).max(1.0), far: radius * 3.5, length: 0.0 };
            }
            let dir = direction_from_angles(az, el);
            let target = Vec3::new((model.center[0] + fit.shift[0]) as f32, (model.center[1] + fit.shift[1]) as f32, (model.center[2] + fit.shift[2]) as f32);
            let eye = target + Vec3::new(dir[0] as f32, dir[1] as f32, dir[2] as f32) * fit.distance as f32;
            // Looking straight down, +Y is no use as "up".
            let up = if dir[1].abs() > 0.99 { Vec3::Z } else { Vec3::Y };
            let view = glam::camera::rh::view::look_at_mat4(eye, target, up);
            let h = fit.half as f32;
            let proj = glam::camera::rh::proj::directx::orthographic(-h, h, -h, h, fit.near as f32, fit.far as f32);
            Some((proj * view).to_cols_array())
        }
        LightKind::Spot { position, target, angle, .. } => {
            let (p, t) = (world(position, l.space, ctx), world(target, l.space, ctx));
            let (eye, at) = (Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32), Vec3::new(t[0] as f32, t[1] as f32, t[2] as f32));
            let axis = (at - eye).normalize_or_zero();
            let up = if axis.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
            let view = glam::camera::rh::view::look_at_mat4(eye, at, up);
            // The cone plus a margin for the soft edge; reach past the target to the far side of the model.
            let fov = ((angle * 2.0 + 8.0).clamp(20.0, 150.0)).to_radians() as f32;
            let dist = (at - eye).length().max(1.0);
            let proj = glam::camera::rh::proj::directx::perspective(fov, 1.0, (dist * 0.05).max(1.0), dist + ctx.radius as f32 * 6.0);
            Some((proj * view).to_cols_array())
        }
        _ => None,
    }
}

/// What the staging needs that does not depend on the model: samplers, the textures of the
/// procedural patterns (made once), and the layouts.
pub(crate) struct StageShared {
    /// The triangles of the ground and the walls last put on the GPU, for rays (aiming at a mountain, not only the floor).
    pub collider: Arc<Vec<(Vec<[f32; 3]>, Vec<u32>)>>,
    /// The highest point of the collider: the height a ray down is cast from.
    pub collider_top: f32,
    pub stage_bgl: wgpu::BindGroupLayout,
    pub surface_bgl: wgpu::BindGroupLayout,
    pub sampler: wgpu::Sampler,
    pub shadow_sampler: wgpu::Sampler,
    pub dummy_shadow: wgpu::TextureView,
    /// A black texel for the passes that must not read the reflection.
    pub dummy_reflection: wgpu::TextureView,
    pub reflection_sampler: wgpu::Sampler,
    /// The environment panorama (an HDRI), when one was given; `dummy_env` otherwise.
    pub env: Option<wgpu::TextureView>,
    pub dummy_env: wgpu::TextureView,
    pub env_sampler: wgpu::Sampler,
    /// (pattern, bump in thousandths) -> (colour map, normal map); `None` = a plain colour.
    textures: HashMap<(Option<Procedural>, u32), Arc<(wgpu::TextureView, wgpu::TextureView)>>,
    /// The picture files the backdrops name (`WallImage::file`), as given, and each one decoded once (`None`: not a picture).
    pub(crate) pictures: HashMap<String, Arc<Vec<u8>>>,
    /// For the materials of the surfaces being put on the GPU: model radii per world unit.
    material_unit: f32,
    /// The surface being put on the GPU is a marking over the ground.
    coating: bool,
    /// The next ground is built light (see `Renderer::set_stage_draft`).
    pub(crate) draft: bool,
    decoded: HashMap<String, (Arc<Vec<u8>>, Option<Arc<tessera_stage::wall_image::Rgba>>)>,
}

impl StageShared {
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> StageShared {
        let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let stage_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("stage"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<StageUniforms>() as u64) },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 5, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison), count: None },
                tex_entry(6),
                tex_entry(8),
                wgpu::BindGroupLayoutEntry { binding: 9, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                wgpu::BindGroupLayoutEntry { binding: 7, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let surface_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("surface"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<SurfaceUniforms>() as u64) },
                    count: None,
                },
                tex_entry(1),
                tex_entry(2),
                wgpu::BindGroupLayoutEntry { binding: 3, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                tex_entry(10),
                tex_entry(11),
                tex_entry(12),
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let dummy = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("no shadow"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let black = upload_mipped(device, queue, "no reflection", &[0, 0, 0, 255], 1, wgpu::TextureFormat::Rgba8Unorm);
        let reflection_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let dummy_env = upload_env(device, queue, 1, 1, &[0.0, 0.0, 0.0, 1.0]);
        // Round the panorama (u repeats), not over the poles (v clamps).
        let env_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        StageShared { collider: Arc::new(Vec::new()), collider_top: 0.0, stage_bgl, surface_bgl, sampler, shadow_sampler, dummy_shadow: dummy.create_view(&Default::default()), dummy_reflection: black, reflection_sampler, env: None, dummy_env, env_sampler, textures: HashMap::new(), pictures: HashMap::new(), decoded: HashMap::new(), draft: false, material_unit: 1.0, coating: false }
    }

    /// The colour map and normal map of a pattern with a bump strength (made once, then reused).
    fn maps(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, kind: Option<Procedural>, bump: f64) -> Arc<(wgpu::TextureView, wgpu::TextureView)> {
        let key = (kind, (bump * 1000.0).round() as u32);
        if let Some(m) = self.textures.get(&key) {
            return m.clone();
        }
        let (albedo, normals, size) = match kind {
            Some(k) => {
                let size = k.size();
                let heights = texture::pixels(k, size);
                let albedo: Vec<u8> = heights.iter().flat_map(|g| [*g, *g, *g, 255]).collect();
                let normals = texture::normals_from_heights(&heights, size, bump.max(0.01));
                (albedo, normals, size)
            }
            // A plain colour: a white texel and a flat normal.
            None => (vec![255; 4], vec![128, 128, 255, 255], 1),
        };
        let maps = Arc::new((
            upload_mipped(device, queue, "surface colour", &albedo, size as u32, wgpu::TextureFormat::Rgba8UnormSrgb),
            upload_mipped(device, queue, "surface normals", &normals, size as u32, wgpu::TextureFormat::Rgba8Unorm),
        ));
        self.textures.insert(key, maps.clone());
        maps
    }

    pub(crate) fn stage_bind_group(&self, device: &wgpu::Device, uniforms: &wgpu::Buffer, shadow: Option<&wgpu::TextureView>, reflection: Option<&wgpu::TextureView>) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stage"),
            layout: &self.stage_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(shadow.unwrap_or(&self.dummy_shadow)) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.shadow_sampler) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(reflection.unwrap_or(&self.dummy_reflection)) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&self.reflection_sampler) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(self.env.as_ref().unwrap_or(&self.dummy_env)) },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::Sampler(&self.env_sampler) },
            ],
        })
    }

    /// The decoded picture of a file the staging names, when it was given and is one.
    fn picture(&mut self, name: &str) -> Option<Arc<tessera_stage::wall_image::Rgba>> {
        let raw = self.pictures.get(name)?.clone();
        if let Some((seen, decoded)) = self.decoded.get(name) {
            if Arc::ptr_eq(seen, &raw) {
                return decoded.clone();
            }
        }
        let decoded = decode_picture(&raw).ok().map(Arc::new);
        self.decoded.insert(name.to_string(), (raw, decoded.clone()));
        decoded
    }

    /// A backdrop: its picture composed over its colour when it has one that can be read, else its plain texture.
    fn wall_surface(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, wall: &tessera_stage::WallSpec, mesh: &mut TerrainMesh, radius: f64) -> SurfaceGpu {
        let picture = wall.image.as_ref().filter(|i| !i.file.is_empty()).and_then(|i| self.picture(&i.file).map(|p| (i, p)));
        let Some((spec, picture)) = picture else {
            return self.surface(device, queue, mesh, &wall.texture, 2.0, (0.0, 0.0), 0.0);
        };
        // the wall's extent along its width and up its surface, from its own coordinates
        let (u_len, v_len) = mesh.uv.iter().fold((1e-6f32, 1e-6f32), |(a, b), uv| (a.max(uv[0]), b.max(uv[1])));
        let composed = tessera_stage::wall_image::compose(&picture, spec, wall.texture.color, radius, u_len as f64, v_len as f64);
        // the texture covers the whole wall once: coordinates 0-1, a tile as large as the wall
        for uv in mesh.uv.iter_mut() {
            *uv = [uv[0] / u_len, uv[1] / v_len];
        }
        let tex = TextureSpec { procedural: None, color: 0xffffff, tile_size: 1.0, bump: 0.0, anti_tiling: false, ..wall.texture };
        let colour = upload_mipped_rect(device, queue, "backdrop picture", &composed.pixels, composed.width, composed.height, wgpu::TextureFormat::Rgba8UnormSrgb);
        let flat = self.maps(device, queue, None, 0.0);
        let none = self.no_paint(device, queue);
        self.surface_with(device, mesh, &tex, 2.0, (0.0, 0.0), 0.0, Arc::new((colour, flat.1.clone())), &none, Default::default())
    }

    fn surface(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, mesh: &TerrainMesh, tex: &TextureSpec, fade_start: f32, mirror: (f64, f64), emissive: f64) -> SurfaceGpu {
        let maps = self.maps(device, queue, tex.procedural, tex.bump);
        let none = self.no_paint(device, queue);
        self.surface_with(device, mesh, tex, fade_start, mirror, emissive, maps, &none, Default::default())
    }

    /// What a surface without a trail binds in its place: nothing shows.
    fn no_paint(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> Paint {
        Paint { mask: self.dummy_reflection.clone(), earth: self.maps(device, queue, None, 0.0) }
    }

    /// A surface worn through in patches: `wear` is how much (0-1) and the size of the patches.
    #[allow(clippy::too_many_arguments)]
    fn worn_surface(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, mesh: &TerrainMesh, tex: &TextureSpec, fade_start: f32, mirror: (f64, f64), emissive: f64, wear: [f32; 2]) -> SurfaceGpu {
        let maps = self.maps(device, queue, tex.procedural, tex.bump);
        let none = self.no_paint(device, queue);
        let uniforms = [[0.0; 4], [0.0; 4], [wear[1], 0.0, 0.0, wear[0]]];
        self.surface_with(device, mesh, tex, fade_start, mirror, emissive, maps, &none, uniforms)
    }

    /// A surface with the trail painted over it.
    #[allow(clippy::too_many_arguments)]
    fn painted_surface(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, mesh: &TerrainMesh, tex: &TextureSpec, fade_start: f32, mirror: (f64, f64), emissive: f64, trail: &tessera_stage::TrailPaint, earth: &TextureSpec) -> SurfaceGpu {
        let maps = self.maps(device, queue, tex.procedural, tex.bump);
        let paint = Paint { mask: upload_mipped_rect(device, queue, "trail", &trail.pixels, trail.width, trail.height, wgpu::TextureFormat::Rgba8Unorm), earth: self.maps(device, queue, earth.procedural, earth.bump) };
        let uniforms = [
            [trail.origin[0], trail.origin[1], 1.0 / trail.size[0], 1.0 / trail.size[1]],
            v4(linear(earth.color, 1.0), earth.roughness as f32),
            [earth.tile_size as f32, earth.bump as f32, 1.0, 0.0],
        ];
        self.surface_with(device, mesh, tex, fade_start, mirror, emissive, maps, &paint, uniforms)
    }

    #[allow(clippy::too_many_arguments)]
    fn surface_with(&mut self, device: &wgpu::Device, mesh: &TerrainMesh, tex: &TextureSpec, fade_start: f32, mirror: (f64, f64), emissive: f64, maps: Arc<(wgpu::TextureView, wgpu::TextureView)>, paint: &Paint, painted: [[f32; 4]; 3]) -> SurfaceGpu {
        let mut interleaved: Vec<f32> = Vec::with_capacity(mesh.positions.len() * 13);
        for i in 0..mesh.positions.len() {
            interleaved.extend_from_slice(&mesh.positions[i]);
            interleaved.extend_from_slice(&mesh.normals[i]);
            interleaved.extend_from_slice(&mesh.tints[i]);
            interleaved.extend_from_slice(&mesh.local[i]);
            interleaved.extend_from_slice(&mesh.uv[i]);
        }
        let u = SurfaceUniforms {
            color: v4(linear(tex.color, 1.0), tex.roughness as f32),
            params: [tex.tile_size as f32, tex.bump as f32, fade_start, if tex.anti_tiling { 1.0 } else { 0.0 }],
            flags: [tex.metalness as f32, mirror.0 as f32, mirror.1 as f32, emissive as f32],
            paint_rect: painted[0],
            paint_color: painted[1],
            paint_params: painted[2],
            material: tex.material.map_or([0.0; 4], |m| {
                let kind = match m.kind {
                    _ if self.coating => 3.0,
                    tessera_stage::MaterialKind::Concrete => 1.0,
                    tessera_stage::MaterialKind::Asphalt => 2.0,
                    tessera_stage::MaterialKind::Grass => 4.0,
                    tessera_stage::MaterialKind::Checker => 5.0,
                };
                match m.kind {
                    tessera_stage::MaterialKind::Checker if !self.coating => [kind, self.material_unit, m.wave as f32, m.diamond as f32],
                    _ => [kind, self.material_unit, m.wear as f32, m.wet as f32],
                }
            }),
            material_more: tex.material.map_or([0.0; 4], |m| match m.kind {
                tessera_stage::MaterialKind::Checker => [m.joints as f32, m.angle.to_radians() as f32, m.contrast as f32, 0.0],
                _ => [m.joints as f32, m.cracks as f32, m.stains as f32, 0.0],
            }),
        };
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("surface"), contents: bytemuck::bytes_of(&u), usage: wgpu::BufferUsages::UNIFORM });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("surface"),
            layout: &self.surface_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&maps.0) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&maps.1) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&paint.mask) },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(&paint.earth.0) },
                wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(&paint.earth.1) },
            ],
        });
        SurfaceGpu {
            vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("surface mesh"), contents: bytemuck::cast_slice(&interleaved), usage: wgpu::BufferUsages::VERTEX }),
            indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("surface indices"), contents: bytemuck::cast_slice(&mesh.indices), usage: wgpu::BufferUsages::INDEX }),
            index_count: mesh.indices.len() as u32,
            bind_group,
            in_mirror: true,
        }
    }
}

pub(crate) struct StagePipelines {
    pub sky: wgpu::RenderPipeline,
    pub surface: wgpu::RenderPipeline,
    pub rocks: wgpu::RenderPipeline,
    pub face: wgpu::RenderPipeline,
    pub face_blend: wgpu::RenderPipeline,
    pub shadow_part: wgpu::RenderPipeline,
    pub shadow_rock: wgpu::RenderPipeline,
}

#[cfg(test)]
mod tests {

    use super::*;
    use tessera_stage::{preset, LightSpec};

    fn ctx() -> ModelContext {
        ModelContext { center: [10.0, 50.0, -20.0], radius: 200.0, ground_y: -50.0 }
    }

    #[test]
    fn the_desert_becomes_the_expected_uniforms() {
        use tessera_stage::{LightKind, SkySpec};
        let desert = preset("desert").unwrap();
        let ctx = ModelContext::default();
        let vp = sun_view_proj(&desert, &ctx).expect("the desert sun casts shadows");
        let u = StageUniforms::of(&desert, &ctx, 0x8a7560, vp, true);
        // Two lights: the hemisphere, then the sun, which owns the shadow map.
        assert_eq!(u.counts[0], 2.0);
        let (hemi, sun) = (u.lights[0], u.lights[1]);
        assert_eq!((hemi.pos_type[3], sun.pos_type[3]), (1.0, 2.0));
        // The numbers are the preset's own (the scene file sets them): the uniforms must carry them over.
        let LightKind::Directional { azimuth, elevation } = desert.lighting[1].kind else { panic!("the second light is the sun") };
        let d = direction_from_angles(azimuth, elevation);
        assert!((0..3).all(|k| (u.sun_dir[k] as f64 - d[k]).abs() < 1e-6) && u.sun_dir[3] == 1.0);
        assert!((0..3).all(|k| (sun.pos_type[k] as f64 - d[k]).abs() < 1e-6) && sun.color[3] == 1.0);
        // Colours are in linear light, times the intensity: the sun is warm, so red is its strongest channel.
        assert!(sun.color[0] >= sun.color[1] && sun.color[1] >= sun.color[2] && sun.color[2] > 0.0, "{:?}", sun.color);
        assert!(sun.color[0] <= desert.lighting[1].intensity as f32 + 1e-4, "{:?}", sun.color);
        assert_eq!(u.misc[1], desert.exposure as f32); // exposure
        assert!((u.misc[2] as f64 - desert.environment_intensity).abs() < 1e-6); // environment intensity
        assert_eq!(u.misc[3], 1.0); // smooth normals
        let SkySpec::Clouds(c) = desert.sky else { panic!("the desert has a cloud sky") };
        assert!((u.sky_zenith[3] as f64 - c.coverage).abs() < 1e-6); // cloud coverage
        assert!(u.fog[3] > 0.0, "the desert's ground goes to the horizon, in fog");
    }

    #[test]
    fn a_point_light_is_the_illuminance_at_the_model_whatever_its_distance() {
        let mut s = preset("studio").unwrap();
        s.lighting = vec![LightSpec::default_of("lamp", "point").unwrap()];
        let ctx = ctx();
        let u = StageUniforms::of(&s, &ctx, 0, [0.0; 16], false);
        let l = u.lights[0];
        // The default point sits at (1.5, 1.5, 1.5) radii from the centre: 1.5 * sqrt(3) radii away.
        let p = [ctx.center[0] + 1.5 * 200.0, ctx.center[1] + 1.5 * 200.0, ctx.center[2] + 1.5 * 200.0];
        assert!((0..3).all(|k| (l.pos_type[k] as f64 - p[k]).abs() < 1e-3) && l.pos_type[3] == 3.0);
        let d2 = 3.0 * (1.5f64 * 200.0).powi(2);
        // intensity 2 * distance squared (white = 1.0 linear): the shader divides it by the distance.
        assert!(((l.color[0] as f64) / (2.0 * d2) - 1.0).abs() < 1e-4, "{}", l.color[0]);
    }

    #[test]
    fn a_spot_has_a_cone_and_a_direction_and_a_world_light_ignores_the_model() {
        let mut s = preset("studio").unwrap();
        let mut spot = LightSpec::default_of("beam", "spot").unwrap();
        spot.space = Space::World;
        spot.kind = LightKind::Spot { position: [0.0, 400.0, 0.0], target: [0.0, 0.0, 0.0], angle: 30.0, penumbra: 0.5 };
        s.lighting = vec![spot];
        let u = StageUniforms::of(&s, &ctx(), 0, [0.0; 16], false);
        let l = u.lights[0];
        assert_eq!((l.pos_type[0], l.pos_type[1], l.pos_type[2], l.pos_type[3]), (0.0, 400.0, 0.0, 4.0), "world space: not moved by the model");
        assert!((l.dir_cone[1] + 1.0).abs() < 1e-6, "pointing straight down: {:?}", l.dir_cone);
        assert!((l.dir_cone[3] - 30f32.to_radians().cos()).abs() < 1e-6, "outer cosine");
        assert!((l.extra[0] - 15f32.to_radians().cos()).abs() < 1e-6, "inner angle is angle * (1 - penumbra)");
    }

    #[test]
    fn disabled_lights_are_skipped_and_the_list_is_capped() {
        let mut s = preset("studio").unwrap();
        s.lighting = (0..12).map(|i| LightSpec::default_of(&format!("l{i}"), "ambient").unwrap()).collect();
        s.lighting[0].enabled = false;
        let u = StageUniforms::of(&s, &ctx(), 0, [0.0; 16], false);
        assert_eq!(u.counts[0], MAX_LIGHTS as f32);
        let mut few = preset("studio").unwrap();
        few.lighting = vec![LightSpec::default_of("a", "ambient").unwrap(), LightSpec::default_of("b", "ambient").unwrap()];
        few.lighting[1].enabled = false;
        assert_eq!(StageUniforms::of(&few, &ctx(), 0, [0.0; 16], false).counts[0], 1.0);
    }

    #[test]
    fn a_small_or_moved_setting_keeps_the_whole_model_in_the_sun_map() {
        let model = ModelContext { center: [900.0, 100.0, -500.0], ..ctx() };
        let mut desert = tessera_stage::preset("desert").unwrap();
        desert.placement.scale = 0.4;
        let m = glam::Mat4::from_cols_array(&sun_view_proj(&desert, &model).unwrap());
        for (dx, dz) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
            let p = glam::Vec3::new((model.center[0] + dx * model.radius) as f32, model.center[1] as f32, (model.center[2] + dz * model.radius) as f32);
            let at = m.project_point3(p);
            assert!(at.x.abs() <= 1.0 && at.y.abs() <= 1.0, "{dx} {dz} falls outside: {at}");
        }
    }

    #[test]
    fn only_the_first_casting_sun_owns_the_shadow_map_and_horizon_fog_is_switched_on_by_the_ground() {
        let mut s = preset("studio").unwrap();
        s.ground.as_mut().unwrap().size = 8.0; // the fog distances below are counted on this size
        // The studio has one casting key light; a second casting sun must not take the map.
        s.lighting.push(LightSpec::new("sun2", LightKind::Directional { azimuth: 10.0, elevation: 60.0 }).with_shadow());
        let vp = sun_view_proj(&s, &ctx()).unwrap();
        let u = StageUniforms::of(&s, &ctx(), 0, vp, true);
        let casters: Vec<f32> = (0..u.counts[0] as usize).map(|i| u.lights[i].color[3]).collect();
        assert_eq!(casters.iter().filter(|c| **c == 1.0).count(), 1, "{casters:?}");
        assert_eq!(u.fog[3], 0.0);
        s.ground.as_mut().unwrap().horizon = true;
        let u = StageUniforms::of(&s, &ctx(), 0, vp, true);
        assert_eq!(u.fog[3], 1.0);
        // It starts 5 radii out and is solid at 3/4 of the ground's size (here 8 radii, so 10 radii).
        assert_eq!((u.fog_range[0], u.fog_range[1], u.fog_range[2]), (1000.0, 2000.0, 1.0));
        // Configured: starts at 8 radii, solid at 30, half thick.
        s.ground.as_mut().unwrap().fog = Some(tessera_stage::FogSpec { start: 8.0, end: 30.0, density: 0.5, color: Some(0x8899aa), relative: false, from_edge: false });
        let u = StageUniforms::of(&s, &ctx(), 0, vp, true);
        assert_eq!((u.fog_range[0], u.fog_range[1], u.fog_range[2]), (1600.0, 6000.0, 0.5));
        // Relative: shares of the map (here 8 radii), so it follows the map's size.
        s.ground.as_mut().unwrap().fog = Some(tessera_stage::FogSpec { start: 0.5, end: 0.9, density: 1.0, color: None, relative: true, from_edge: false });
        // from the edge: the same flag and the map's middle go to the shader, so the fog does not depend on the eye
        let u = StageUniforms::of(&s, &ctx(), 0, [0.0; 16], false);
        assert_eq!(u.fog_range[3], 0.0, "counted from the eye when it says so");
        s.ground.as_mut().unwrap().fog = { let f = s.ground.as_ref().unwrap().fog.unwrap(); Some(tessera_stage::FogSpec { from_edge: true, ..f }) };
        let u = StageUniforms::of(&s, &ctx(), 0, [0.0; 16], false);
        assert_eq!((u.fog_range[3], u.fog_center[0], u.fog_center[1]), (1.0, ctx().center[0] as f32, ctx().center[2] as f32));
        s.ground.as_mut().unwrap().fog = None;
        assert_eq!(StageUniforms::of(&s, &ctx(), 0, [0.0; 16], false).fog_range[3], 1.0, "the automatic fog is from the edge");
        s.ground.as_mut().unwrap().fog = Some(tessera_stage::FogSpec { start: 0.5, end: 0.9, density: 1.0, color: None, relative: true, from_edge: false });
        let u = StageUniforms::of(&s, &ctx(), 0, vp, true);
        assert_eq!((u.fog_range[0], u.fog_range[1]), (800.0, 1440.0));
        s.ground.as_mut().unwrap().size = 20.0;
        let u = StageUniforms::of(&s, &ctx(), 0, vp, true);
        assert_eq!((u.fog_range[0], u.fog_range[1]), (2000.0, 3600.0), "a bigger map pushes the fog out with it");
        // By default on a big map the fog keeps far from the model: from 45% of it, solid at 90%.
        s.ground.as_mut().unwrap().fog = None;
        let u = StageUniforms::of(&s, &ctx(), 0, vp, true);
        assert_eq!((u.fog_range[0], u.fog_range[1]), (1800.0, 3600.0));
    }

    #[test]
    fn the_shadow_camera_sees_the_model_and_the_ground_its_shadow_covers() {
        let desert = preset("desert").unwrap();
        let ctx = ctx();
        let m = glam::Mat4::from_cols_array(&sun_view_proj(&desert, &ctx).unwrap());
        let inside = |p: glam::Vec3| {
            let c = m.project_point3(p);
            c.x.abs() <= 1.0 && c.y.abs() <= 1.0 && (0.0..=1.0).contains(&c.z)
        };
        assert!(inside(glam::Vec3::new(10.0, 50.0, -20.0)));
        assert!(inside(glam::Vec3::new(10.0, 250.0, -20.0)));
        assert!(inside(glam::Vec3::new(10.0 - 150.0, -50.0, -20.0 - 220.0)));
        assert!(!inside(glam::Vec3::new(10.0 + 3000.0, -50.0, -20.0 + 3000.0)));
    }

    #[test]
    fn the_mip_chain_halves_down_to_one_texel() {
        let rgba = vec![200u8; 8 * 8 * 4];
        let levels = mip_chain(&rgba, 8);
        assert_eq!(levels.iter().map(|l| l.len()).collect::<Vec<_>>(), vec![256, 64, 16, 4]);
        assert!(levels.iter().all(|l| l.iter().all(|v| *v == 200)));
    }
}

/// The nearest hit of a ray on triangle meshes (positions and indices), as the distance along `dir` (Möller–Trumbore).
pub(crate) fn ray_meshes(meshes: &[(Vec<[f32; 3]>, Vec<u32>)], o: [f32; 3], d: [f32; 3]) -> Option<f32> {
    let (o, d) = (glam::Vec3::from(o), glam::Vec3::from(d));
    let mut best: Option<f32> = None;
    for (pos, idx) in meshes {
        for tri in idx.chunks_exact(3) {
            let (Some(a), Some(b), Some(c)) = (pos.get(tri[0] as usize), pos.get(tri[1] as usize), pos.get(tri[2] as usize)) else { continue };
            let (a, b, c) = (glam::Vec3::from(*a), glam::Vec3::from(*b), glam::Vec3::from(*c));
            let (e1, e2) = (b - a, c - a);
            let p = d.cross(e2);
            let det = e1.dot(p);
            if det.abs() < 1e-9 {
                continue;
            }
            let inv = 1.0 / det;
            let tv = o - a;
            let u = tv.dot(p) * inv;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = tv.cross(e1);
            let v = d.dot(q) * inv;
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            let t = e2.dot(q) * inv;
            if t > 1e-3 && best.map_or(true, |b| t < b) {
                best = Some(t);
            }
        }
    }
    best
}

#[cfg(test)]
mod ray_tests {
    use super::*;

    #[test]
    fn a_ray_meets_the_nearest_triangle() {
        let wall = (vec![[-5.0, -5.0, -10.0], [5.0, -5.0, -10.0], [0.0, 5.0, -10.0]], vec![0, 1, 2]);
        let far = (vec![[-5.0, -5.0, -20.0], [5.0, -5.0, -20.0], [0.0, 5.0, -20.0]], vec![0, 1, 2]);
        let t = ray_meshes(&[far, wall], [0.0, 0.0, 0.0], [0.0, 0.0, -1.0]).unwrap();
        assert!((t - 10.0).abs() < 1e-4);
        assert_eq!(ray_meshes(&[], [0.0; 3], [0.0, 0.0, -1.0]), None);
    }
}

/// The relief of a staging (its ground and walls) as a handle to ask heights of, apart from the renderer: what keeps a
/// camera out of the ground. Cheap to clone.
#[derive(Clone)]
pub struct Relief {
    meshes: Arc<Vec<(Vec<[f32; 3]>, Vec<u32>)>>,
    top: f32,
}

impl Relief {
    /// The height of the relief at `x`, `z` (where a ray from above meets it), if anything is there.
    pub fn height_at(&self, x: f32, z: f32) -> Option<f32> {
        let top = self.top + 1.0;
        ray_meshes(&self.meshes, [x, top, z], [0.0, -1.0, 0.0]).map(|t| top - t)
    }
}

impl StageShared {
    pub(crate) fn relief(&self) -> Relief {
        Relief { meshes: self.collider.clone(), top: self.collider_top }
    }
}
