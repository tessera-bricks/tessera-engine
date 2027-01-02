// The staging: a cloud sky, a terrain with a packed-earth texture, stones, and lit materials with a
// sun, a hemisphere light and sky reflections, tone mapped like three.js' ACES. Appended to
// shader.wgsl (it shares `Globals`, `g`, `d`, `place`, `encode`, `VIn`).

// One light. `pos_type`: xyz = direction toward the light (directional) or its world position;
// w = type (0 ambient, 1 hemisphere, 2 directional, 3 point, 4 spot, 5 area).
// `color`: rgb in linear light times the intensity (point, spot and area: times the distance to the
// model squared, so the intensity is the illuminance there); w = 1 when this light has the shadow map.
// `dir_cone`: spot/area: unit direction the light points along; w = cosine of the outer angle.
// `extra`: x = cosine of the inner angle; yzw = ground colour of a hemisphere light (times intensity).
struct Light {
    pos_type: vec4<f32>,
    color: vec4<f32>,
    dir_cone: vec4<f32>,
    extra: vec4<f32>,
};

struct PlanetData {
    dir: vec4<f32>,           // xyz: direction, w: angular radius (radians), 0 = none
    look: vec4<f32>,          // x: kind, y: swirl, z: rotation (radians), w: haze
    colors: array<vec4<f32>, 3>, // their w: seed, lights on, city cover
    ring: vec4<f32>,          // x: 0 none, 1 dust, 2 stations; y: radius, z: width, w: thickness (planet radii)
    ring_lean: vec4<f32>,     // the ring x: tilt from edge-on, y: lean; the axis z: towards the viewer, w: lean (radians)
    craters: vec4<f32>,       // x: amount, y: shape, z: size spread; w: facet shape of a crystal one
    burst: vec4<f32>,         // x: exploded (0-1), y: pieces, z: axis drawn, w: build of a ring of stations
    gem: vec4<f32>,           // x: crystals sticking out, y: how far (0-1), z: globe (0) to asteroid (1)
};

struct Stage {
    sun_dir: vec4<f32>,       // xyz: unit vector toward the sun (sky and shadows); w: 1 when shadows are on
    sky_zenith: vec4<f32>,    // rgb; w: cloud coverage
    sky_horizon: vec4<f32>,   // rgb; w: cloud scale
    sky_sun: vec4<f32>,       // rgb: sun colour; w: haze
    sky_ground: vec4<f32>,    // rgb: colour below the horizon; w: sun disc radius (radians)
    misc: vec4<f32>,          // x: sun glow, y: exposure, z: environment intensity
    fog: vec4<f32>,           // rgb: fog colour; w: 1 when fog is on
    fog_range: vec4<f32>,     // x: where fog starts, y: where it is solid, z: thickness (0-1), w: 1 = counted from the map's middle
    fog_center: vec4<f32>,    // xy: the map's middle (x, z); w: 1 = a square map
    rock_color: vec4<f32>,
    counts: vec4<f32>,        // x: number of lights
    light_vp: mat4x4<f32>,
    lights: array<Light, 8>,
    aerial: vec4<f32>,        // x: 1 for an aerial sky, y: cloud height, z: cloud depth (radians), w: cirrus
    aerial2: vec4<f32>,       // x: cloud drift (radians), y: number of suns
    sun2: vec4<f32>,          // xyz: direction, w: disc radius (radians)
    sun2_color: vec4<f32>,
    sun3: vec4<f32>,
    sun3_color: vec4<f32>,
    planets: array<PlanetData, 3>,
    space: array<vec4<f32>, 18>,
    moon: array<vec4<f32>, 3>,  // direction and radius; phase, tilt, craters, halo; colour
};
@group(2) @binding(0) var<uniform> st: Stage;
@group(2) @binding(4) var shadow_tex: texture_depth_2d;
@group(2) @binding(5) var shadow_smp: sampler_comparison;
// What the floor mirrors: the scene seen from below the floor, drawn at half size.
@group(2) @binding(6) var refl_tex: texture_2d<f32>;
@group(2) @binding(7) var refl_smp: sampler;
// The environment panorama (an HDRI, equirectangular, half floats with mips), used when counts.y = 1.
@group(2) @binding(8) var env_tex: texture_2d<f32>;
@group(2) @binding(9) var env_smp: sampler;

// A surface of the setting (ground, wall): its colour and pattern.
struct Surface {
    color: vec4<f32>,         // rgb: colour (linear); w: roughness
    params: vec4<f32>,        // x: tile size; y: bump; z: where the edge fade starts (1: hard rim, 2: no edge treatment, 3 + start: the same on a square, by the largest of |x| and |y|); w: 1 = anti-tiling
    flags: vec4<f32>,         // x: metalness; y: how much it mirrors (0 = not at all); z: reflection blur
    paint_rect: vec4<f32>,    // the painted trail: xy: its smallest x and z; zw: the inverse of its extent
    paint_color: vec4<f32>,   // rgb: the colour of its earth (linear); w: roughness
    paint_params: vec4<f32>,  // x: tile size; y: bump; z: 1 = there is a trail; w: wear of a painted marking (x: its patches)
    material: vec4<f32>,      // x: 0 none, 1 concrete, 2 asphalt, 3 a coating; y: model radii per world unit; z: wear; w: wet
    material_more: vec4<f32>, // x: slab side (0 none); y: cracks; z: stains
};
@group(3) @binding(0) var<uniform> sf: Surface;
@group(3) @binding(1) var surf_tex: texture_2d<f32>;
@group(3) @binding(2) var surf_nrm: texture_2d<f32>;
@group(3) @binding(3) var surf_smp: sampler;
@group(3) @binding(10) var paint_mask: texture_2d<f32>;
@group(3) @binding(11) var paint_tex: texture_2d<f32>;
@group(3) @binding(12) var paint_nrm: texture_2d<f32>;

const PI: f32 = 3.14159265;

// ---------------------------------------------------------------- tone mapping (ACES, as three.js)

fn rrt_odt(v: vec3<f32>) -> vec3<f32> {
    let a = v * (v + 0.0245786) - 0.000090537;
    let b = v * (0.983729 * v + 0.4329510) + 0.238081;
    return a / b;
}

fn aces(color: vec3<f32>) -> vec3<f32> {
    let input_m = mat3x3<f32>(vec3<f32>(0.59719, 0.07600, 0.02840), vec3<f32>(0.35458, 0.90834, 0.13383), vec3<f32>(0.04823, 0.01566, 0.83777));
    let output_m = mat3x3<f32>(vec3<f32>(1.60475, -0.10208, -0.00327), vec3<f32>(-0.53108, 1.10813, -0.07276), vec3<f32>(-0.07367, -0.00605, 1.07602));
    var c = color * st.misc.y / 0.6;
    c = input_m * c;
    c = rrt_odt(c);
    c = output_m * c;
    return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
}

// ---------------------------------------------------------------- the sky (clouds)

fn c_hash(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q += dot(q, q + 45.32);
    return fract(q.x * q.y);
}

fn c_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    var f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    let a = c_hash(i);
    let b = c_hash(i + vec2<f32>(1.0, 0.0));
    let c = c_hash(i + vec2<f32>(0.0, 1.0));
    let e = c_hash(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, e, f.x), f.y);
}

fn c_fbm(p0: vec2<f32>) -> f32 {
    var p = p0;
    var value = 0.0;
    var amplitude = 0.5;
    let rot = mat2x2<f32>(1.6, 1.2, -1.2, 1.6);
    for (var i = 0; i < 6; i++) {
        value += amplitude * c_noise(p);
        p = rot * p;
        amplitude *= 0.5;
    }
    return value;
}

// The sky without clouds: gradient, haze, sun glow and disc. Also the reflections and the ambient.
fn env_color(d: vec3<f32>, lod: f32) -> vec3<f32> {
    let u = atan2(d.z, d.x) / (2.0 * PI) + 0.5;
    let v = acos(clamp(d.y, -1.0, 1.0)) / PI;
    return textureSampleLevel(env_tex, env_smp, vec2<f32>(u, v), lod).rgb;
}

// space all round, or an open sky with no ground under it (else the painted sky of a setting)
fn in_space() -> bool { return st.aerial.x > 1.5 && st.aerial.x < 2.5; }
fn open_air() -> bool { return st.aerial.x > 0.5 && st.aerial.x < 1.5; }

// A sky that follows its sun (all zero otherwise): how much of space shows through the air (space[17].z), how thin the
// air is (space[17].w), how much of the night (space[2].w) and of a low sun (space[3].w) there is in the light of the clouds.
fn hour_tint() -> vec3<f32> {
    let low = mix(vec3<f32>(1.0), vec3<f32>(1.2, 0.72, 0.5), st.space[3].w);
    return mix(low, vec3<f32>(0.07, 0.09, 0.16), st.space[2].w);
}

fn sky_base(d: vec3<f32>, sun_dir: vec3<f32>, with_disc: bool) -> vec3<f32> {
    // The background is the panorama itself; the ambient light and reflections read its blurry levels.
    if (st.counts.y > 0.5) { return env_color(d, select(5.0, 0.0, with_disc)); }
    if (in_space() && st.aerial2.w < 0.5) { return space_light(d, sun_dir); }
    let sun_amount = max(dot(d, sun_dir), 0.0);
    let up = max(d.y, 0.0);
    let haze_amount = st.sky_sun.w;
    var sky = mix(st.sky_horizon.rgb, st.sky_zenith.rgb, pow(up, 0.4));
    // seen from high up there is no ground: the sky goes on below the horizon, down to the colour straight down
    var height = up;
    if (open_air()) {
        height = abs(d.y);
        if (d.y < 0.0) { sky = mix(st.sky_horizon.rgb, st.sky_ground.rgb, pow(min(-d.y, 1.0), 0.55)); }
    }
    let haze = exp(-height * 6.0) * haze_amount;
    sky = mix(sky, st.sky_horizon.rgb + st.sky_sun.rgb * 0.12 * pow(sun_amount, 3.0) * (1.0 - st.space[2].w), haze * 0.7);
    // thinner air: darker, down to the black of space
    let thin = st.space[17].w;
    sky = mix(sky, vec3<f32>(0.004, 0.005, 0.009), thin);
    let glow = (1.0 - thin) * (1.0 - 0.95 * st.space[2].w);
    sky += st.sky_sun.rgb * (0.30 * pow(sun_amount, 6.0) + 0.55 * pow(sun_amount, 48.0)) * st.misc.x * glow;
    if (with_disc) {
        let r = st.sky_ground.w;
        // set: nothing is left of the disc at night, even where no ground hides what is below
        sky += st.sky_sun.rgb * smoothstep(cos(r * 1.25), cos(r), sun_amount) * 5.0 * (1.0 - st.space[2].w * (1.0 - thin));
    }
    if (st.aerial.x > 0.5) {
        if (st.aerial2.y > 1.5) { sky += extra_sun(d, st.sun2, st.sun2_color.rgb, with_disc); }
        if (st.aerial2.y > 2.5) { sky += extra_sun(d, st.sun3, st.sun3_color.rgb, with_disc); }
    }
    return sky;
}

fn sky_color(d: vec3<f32>) -> vec3<f32> {
    let sun_dir = normalize(st.sun_dir.xyz);
    if (in_space()) {
        let sky = space_sky(d, sun_dir);
        // over a ground, what shows below the horizon is the haze it fades into
        if (st.aerial2.z > 0.5 && st.fog.w > 0.5) { return mix(sky, st.fog.rgb, smoothstep(0.0, 0.05, -d.y)); }
        return sky;
    }
    var sky = sky_base(d, sun_dir, true);
    let sun_amount = max(dot(d, sun_dir), 0.0);
    // what a body hides leaves only the air in front of it: no star, no sun behind it
    var air = sky;
    if (st.aerial.x > 0.5) { air = sky_base(d, sun_dir, false); }
    // what is beyond the air shows at night and as the air thins: the stars, then the nebula
    // over a ground, the air near the horizon hides them: the sky there is what the haze of the ground melts into
    let clear_of_air = select(1.0, mix(smoothstep(0.0, 0.22, d.y), 1.0, st.space[17].w), st.aerial.x > 2.5);
    if (st.space[17].z > 0.001) { sky += stars(d) * st.space[17].z * clear_of_air; }
    if (st.space[17].w > 0.001 && st.space[1].x > 0.0) { sky = mix(sky, nebula(d, sky), st.space[17].w * clear_of_air); }
    sky = moon(d, sky, air, max(st.space[2].w, st.space[17].w));
    if (open_air()) { return aerial_clouds(d, sky, air, sun_dir); }
    // bodies added to the painted sky of a setting: behind its clouds
    if (st.aerial.x > 2.5) { sky = far_bodies(d, sky, air, sun_dir); }

    // Clouds on a plane above the viewer, in perspective.
    if (d.y > 0.015 && st.sky_zenith.w > 0.001) {
        let p = d.xz / (d.y + 0.10) * st.sky_horizon.w * 1.7 + vec2<f32>(3.1, 1.7);
        let density = c_fbm(p);
        let threshold = mix(0.72, 0.42, st.sky_zenith.w);
        let cover = smoothstep(threshold, threshold + 0.11, density);
        // A second sample toward the sun: thicker cloud there means this point is in shadow.
        let to_sun = normalize(sun_dir.xz + vec2<f32>(1e-4)) * 0.22;
        let density_to_sun = c_fbm(p + to_sun);
        let lit = clamp(0.55 + (density - density_to_sun) * 9.0, 0.0, 1.0);
        let shadow_color = vec3<f32>(0.34, 0.40, 0.55);
        let lit_color = vec3<f32>(1.15, 1.12, 1.06);
        var cloud = mix(shadow_color, lit_color, lit);
        cloud = mix(cloud, shadow_color, smoothstep(0.30, 1.0, density - threshold) * 0.45);
        let edge = cover * (1.0 - cover) * 4.0;
        cloud += st.sky_sun.rgb * edge * pow(sun_amount, 3.0) * 0.9;
        cloud *= hour_tint();
        let fade = smoothstep(0.015, 0.30, d.y);
        cloud = mix(st.sky_horizon.rgb, cloud, fade);
        sky = mix(sky, cloud, cover * fade);
    }
    // Below the horizon: haze fading into the ground colour.
    let below = smoothstep(0.0, 0.30, -d.y);
    if (d.y >= 0.0) { return sky; }
    return mix(st.sky_horizon.rgb * 0.95, st.sky_ground.rgb, below);
}

// The angle one pixel of the sky covers, for what is drawn there to smooth its own edges.
var<private> sky_pixel: f32;

@fragment
fn fs_sky_stage(v: SkyOut) -> @location(0) vec4<f32> {
    let dir = normalize(unproject(v.ndc, 1.0) - unproject(v.ndc, 0.0));
    let beside = v.ndc + vec2<f32>(2.0 / max(g.rect.z, 1.0), 0.0);
    sky_pixel = length(normalize(unproject(beside, 1.0) - unproject(beside, 0.0)) - dir);
    // The background is shown as authored: no tone mapping.
    if (st.counts.y > 0.5) {
        // An HDRI goes through the same tone mapping as the lit models, so both agree.
        return vec4<f32>(encode(aces(env_color(dir, 0.0))), 1.0);
    }
    return vec4<f32>(encode(sky_color(dir)), 1.0);
}

// ---------------------------------------------------------------- lighting

fn shadow_factor(world: vec3<f32>, n: vec3<f32>) -> f32 {
    if (st.sun_dir.w < 0.5) { return 1.0; }
    let l = normalize(st.sun_dir.xyz);
    // Pushed along the normal a little: no acne on surfaces that face away from the light.
    let p = world + n * 0.6 + l * 0.0;
    let c = st.light_vp * vec4<f32>(p, 1.0);
    let ndc = c.xyz / c.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z > 1.0) { return 1.0; }
    // 3x3 percentage-closer filtering.
    let texel = 1.0 / vec2<f32>(textureDimensions(shadow_tex));
    var sum = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            sum += textureSampleCompareLevel(shadow_tex, shadow_smp, uv + vec2<f32>(f32(x), f32(y)) * texel, ndc.z - 0.0008);
        }
    }
    return sum / 9.0;
}

// A physically based surface under the lights and the sky. Returns linear light (not yet tone mapped).
// One light's contribution (GGX specular + Lambert diffuse) from direction `l` with `radiance`.
fn direct(l: vec3<f32>, radiance: vec3<f32>, n: vec3<f32>, v: vec3<f32>, nv: f32, a2: f32, k: f32, f0: vec3<f32>, diffuse_color: vec3<f32>) -> vec3<f32> {
    let nl = max(dot(n, l), 0.0);
    let h = normalize(l + v);
    let nh = max(dot(n, h), 0.0);
    let denom = nh * nh * (a2 - 1.0) + 1.0;
    let dist = a2 / (PI * denom * denom);
    let vis = (nl / (nl * (1.0 - k) + k)) * (nv / (nv * (1.0 - k) + k));
    let fres = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - max(dot(h, v), 0.0), 5.0);
    let spec = dist * vis * fres / max(4.0 * nl * nv, 1e-4);
    return (diffuse_color * (vec3<f32>(1.0) - fres) / PI + spec) * radiance * nl;
}

// The room a metal mirrors, around 1: a bright ceiling, a dark horizon, a dimmer floor and two tall windows. Without
// these a chrome part looks like a white one.
fn studio(r: vec3<f32>) -> f32 {
    let ceiling = smoothstep(0.05, 0.6, r.y);
    let floor_side = smoothstep(0.05, 0.5, -r.y);
    let window = pow(max(cos(2.0 * atan2(r.z, r.x + 1e-5) + 0.6), 0.0), 8.0) * (1.0 - smoothstep(0.3, 0.7, abs(r.y - 0.15)));
    return 0.3 + 1.0 * ceiling + 0.45 * floor_side + 1.3 * window;
}

fn shade(albedo: vec3<f32>, n: vec3<f32>, world: vec3<f32>, roughness: f32, metalness: f32, specular: f32) -> vec3<f32> {
    let v = normalize(g.eye.xyz - world);
    let sun_dir = normalize(st.sun_dir.xyz);
    let nv = max(dot(n, v), 1e-4);
    let a = max(roughness * roughness, 0.002);
    let a2 = a * a;
    let k = a / 2.0;
    let f0 = mix(vec3<f32>(0.04 * specular), albedo, metalness);
    let diffuse_color = albedo * (1.0 - metalness);
    var color = vec3<f32>(0.0);
    // The light reaching the surface, as a white matte one would send it back: what a metal mirrors indoors.
    var reaching = vec3<f32>(0.0);

    for (var i = 0u; i < u32(st.counts.x); i++) {
        let light = st.lights[i];
        let kind = light.pos_type.w;
        if (kind < 0.5) {
            // Ambient: the same everywhere.
            color += light.color.rgb * diffuse_color / PI;
            reaching += light.color.rgb / PI;
        } else if (kind < 1.5) {
            // Hemisphere: sky colour above, ground colour below.
            let hemi = mix(light.extra.yzw, light.color.rgb, 0.5 * n.y + 0.5);
            color += hemi * diffuse_color / PI;
            reaching += hemi / PI;
        } else if (kind > 5.5) {
            // A ring light: eight points round the ring, each shining forward (no shadow).
            let axis = light.dir_cone.xyz;
            let helper = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(axis.y) > 0.99);
            let tx = normalize(cross(axis, helper));
            let ty = cross(axis, tx);
            for (var j = 0u; j < 8u; j++) {
                let ang = 0.7853982 * f32(j);
                let p = light.pos_type.xyz + (tx * cos(ang) + ty * sin(ang)) * light.extra.x;
                let to_light = p - world;
                let dist2 = max(dot(to_light, to_light), 1.0);
                let l = to_light * inverseSqrt(dist2);
                let radiance = light.color.rgb / (dist2 * 8.0) * max(dot(-l, axis), 0.0);
                color += direct(l, radiance, n, v, nv, a2, k, f0, diffuse_color);
                reaching += radiance * max(dot(n, l), 0.0) / PI;
            }
        } else {
            var l = normalize(light.pos_type.xyz);
            var radiance = light.color.rgb;
            if (kind > 2.5) {
                // A point, a spot or an area light: it dims with the square of the distance.
                let to_light = light.pos_type.xyz - world;
                let dist2 = max(dot(to_light, to_light), 1.0);
                l = to_light * inverseSqrt(dist2);
                radiance = radiance / dist2;
                if (kind > 3.5 && kind < 4.5) {
                    radiance *= smoothstep(light.dir_cone.w, light.extra.x, dot(-l, light.dir_cone.xyz));
                } else if (kind > 4.5) {
                    radiance *= max(dot(-l, light.dir_cone.xyz), 0.0);
                }
            }
            var shadow = 1.0;
            if (light.color.w > 0.5) { shadow = shadow_factor(world, n); }
            color += direct(l, radiance, n, v, nv, a2, k, f0, diffuse_color) * shadow;
            reaching += radiance * max(dot(n, l), 0.0) * shadow / PI;
        }
    }

    // The sky as an environment: a soft diffuse from where the surface faces, a reflection.
    let env = st.misc.z;
    let irradiance = sky_base(normalize(n * vec3<f32>(0.5, 1.0, 0.5) + vec3<f32>(0.0, 0.25, 0.0)), sun_dir, false);
    color += irradiance * diffuse_color * env;
    let r = reflect(-v, n);
    let fresnel_env = f0 + (max(vec3<f32>(1.0 - roughness), f0) - f0) * pow(1.0 - nv, 5.0);
    let blur = mix(1.0, 0.35, roughness);
    let sky = sky_base(r, sun_dir, false) * env * blur;
    // A metal has nothing but its reflection: under a dark or closed sky it would be black, so it also mirrors the room,
    // as bright as the light that reaches it. The smoother it is, the more that room shows its shapes.
    let gloss = (1.0 - roughness) * (1.0 - roughness);
    let room = max(sky, reaching) * mix(1.0, studio(r), gloss);
    color += mix(sky, room, metalness) * fresnel_env;
    return color;
}

// The inverse of `encode`, for a target that is not sRGB (the reflection is stored encoded there).
fn decode(c: vec3<f32>) -> vec3<f32> {
    if (g.light.w < 0.5) { return c; }
    let lo = c / 12.92;
    let hi = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

// The mirrored scene at this pixel, blurred over a disc of `radius` texels (a glossy, not a perfect, mirror).
fn reflection_at(frag: vec2<f32>, radius: f32) -> vec3<f32> {
    let uv = (frag - g.rect.xy) / g.rect.zw;
    let texel = vec2<f32>(1.0) / vec2<f32>(textureDimensions(refl_tex));
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 12; i++) {
        let a = f32(i) * 2.399963;
        let r = sqrt((f32(i) + 0.5) / 12.0) * radius;
        sum += decode(textureSampleLevel(refl_tex, refl_smp, uv + vec2<f32>(cos(a), sin(a)) * r * texel, 0.0).rgb);
    }
    return sum / 12.0;
}

// In the mirrored pass, whatever lies below the mirror plane must not show.
fn below_mirror(world: vec3<f32>) -> bool {
    return g.clip.x > 0.5 && world.y < g.clip.y - 0.2;
}

// Fog in the sky's horizon colour (linear), applied after tone mapping.
fn with_fog(col: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    if (st.fog.w < 0.5) { return col; }
    var dist = length(world - g.eye.xyz);
    if (st.fog_range.w > 0.5) {
        // the same whatever the eye: the distance to the middle of the map (the largest offset on a square one)
        let d = world.xz - st.fog_center.xy;
        dist = select(length(d), max(abs(d.x), abs(d.y)), st.fog_center.w > 0.5);
    }
    let f = clamp((dist - st.fog_range.x) / max(st.fog_range.y - st.fog_range.x, 1.0), 0.0, 1.0);
    return mix(col, st.fog.rgb, f * st.fog_range.z);
}

// ---------------------------------------------------------------- models: lit faces

struct LitIn {
    @location(0) pos: vec3<f32>,
    @location(1) m0: vec4<f32>,
    @location(2) m1: vec4<f32>,
    @location(3) m2: vec4<f32>,
    @location(4) m3: vec4<f32>,
    @location(5) normal: vec3<f32>,
};

struct LitOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // 1 when the instance keeps its handedness (smooth normals are usable), 0 when it is mirrored.
    @location(2) keeps_hand: f32,
};

@vertex
fn vs_lit(i: LitIn) -> LitOut {
    return lit_vertex(i);
}

fn lit_vertex(i: LitIn) -> LitOut {
    let m = mat4x4<f32>(i.m0, i.m1, i.m2, i.m3);
    let w = m * vec4<f32>(i.pos, 1.0);
    var o: LitOut;
    o.world = vec3<f32>(w.x, -w.y, -w.z);
    o.clip = g.view_proj * vec4<f32>(o.world, 1.0);
    // Normals turn with the cofactor matrix (the inverse transpose up to a scale): right for the
    // non-uniform scales some parts use. LDraw is Y-down, turned like the positions.
    let c0 = cross(i.m1.xyz, i.m2.xyz);
    let c1 = cross(i.m2.xyz, i.m0.xyz);
    let c2 = cross(i.m0.xyz, i.m1.xyz);
    let n = c0 * i.normal.x + c1 * i.normal.y + c2 * i.normal.z;
    o.normal = normalize(vec3<f32>(n.x, -n.y, -n.z));
    o.keeps_hand = select(0.0, 1.0, dot(i.m0.xyz, c0) > 0.0);
    return o;
}

@fragment
fn fs_face_lit(v: LitOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return lit_face(v, d.color.rgb, front);
}

struct LitTexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) keeps_hand: f32,
    @location(3) uv: vec2<f32>,
};

@vertex
fn vs_lit_tex(i: LitIn, @location(8) uv: vec2<f32>) -> LitTexOut {
    let o = lit_vertex(i);
    return LitTexOut(o.clip, o.world, o.normal, o.keeps_hand, uv);
}

@fragment
fn fs_lit_tex(v: LitTexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let base = painted(v.uv);
    return lit_face(LitOut(v.clip, v.world, v.normal, v.keeps_hand), base, front);
}

fn lit_face(v: LitOut, face_color: vec3<f32>, front: bool) -> vec4<f32> {
    var n = normalize(cross(dpdx(v.world), dpdy(v.world)));
    let to_eye = normalize(g.eye.xyz - v.world);
    if (dot(n, to_eye) < 0.0) { n = -n; }
    if (look_is(2.0)) {
        if (below_mirror(v.world)) { discard; }
        return vec4<f32>(encode(bfc_tint(front) * plain_light(v.world)), d.color.a);
    }
    let base = looked(face_color, v.world);
    // Smooth normals round off studs and wheels; a mirrored instance keeps its facets (as does the facets look).
    if (st.misc.w > 0.5 && v.keeps_hand > 0.5 && !look_is(3.0)) {
        var sn = normalize(v.normal);
        if (dot(sn, n) < 0.0) { sn = -sn; }
        n = sn;
    }
    // The part's finish; the clay and facets looks draw everything as plain plastic.
    var s = d.surface;
    if (look_is(1.0) || look_is(3.0)) { s = vec4<f32>(0.0, 0.38, 1.0, 0.0); }
    let lit = shade(base, n, v.world, s.y, s.x, s.z);
    if (below_mirror(v.world)) { discard; }
    return vec4<f32>(encode(with_fog(aces(lit), v.world)), d.color.a);
}

// ---------------------------------------------------------------- ground and walls

struct TIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tint: vec3<f32>,
    @location(3) local: vec2<f32>,
    @location(4) uv: vec2<f32>,
};

struct TOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tint: vec3<f32>,
    @location(3) local: vec2<f32>,
    @location(4) uv: vec2<f32>,
};

@vertex
fn vs_surface(i: TIn) -> TOut {
    var o: TOut;
    o.world = i.pos;
    o.normal = i.normal;
    o.tint = i.tint;
    o.local = i.local;
    o.uv = i.uv;
    o.clip = g.view_proj * vec4<f32>(i.pos, 1.0);
    return o;
}

// ---------------------------------------------------------------- materials (concrete, asphalt), from the position alone

fn m_hash(p: vec2<f32>) -> f32 {
    // integer hash: the grain is thousands of cells wide, too many for a float one
    let q = vec2<u32>(vec2<i32>(p) + vec2<i32>(32768));
    var h = (q.x * 1597334677u) ^ (q.y * 3812015801u);
    h = (h ^ (h >> 15u)) * 2246822519u;
    return f32(h ^ (h >> 13u)) / 4294967295.0;
}

fn m_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    var f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(m_hash(i), m_hash(i + vec2<f32>(1.0, 0.0)), f.x), mix(m_hash(i + vec2<f32>(0.0, 1.0)), m_hash(i + vec2<f32>(1.0, 1.0)), f.x), f.y);
}

fn m_fbm(p: vec2<f32>) -> f32 {
    return m_noise(p) * 0.55 + m_noise(p * 2.13 + vec2<f32>(5.2, 1.3)) * 0.3 + m_noise(p * 4.37 + vec2<f32>(1.7, 9.2)) * 0.15;
}

// Cellular noise: x: distance to the nearest point, y: to the second, z: the nearest one's own random.
fn m_cells(p: vec2<f32>) -> vec3<f32> {
    let i = floor(p);
    let f = fract(p);
    var near = 8.0;
    var next = 8.0;
    var id = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let o = vec2<f32>(f32(x), f32(y));
            let at = o + vec2<f32>(m_hash(i + o), m_hash(i + o + vec2<f32>(91.0, 47.0))) - f;
            let d = dot(at, at);
            if (d < near) {
                next = near;
                near = d;
                id = m_hash(i + o + vec2<f32>(13.0, 171.0));
            } else if (d < next) {
                next = d;
            }
        }
    }
    return vec3<f32>(sqrt(near), sqrt(next), id);
}

// How much of a detail `size` wide can be shown when a pixel covers `px`: finer than a pixel it would only shimmer.
fn m_seen(size: f32, px: f32) -> f32 {
    return 1.0 - smoothstep(0.5, 1.5, px / size);
}

// A thin dark line `half` wide at distance `d`, faded out when narrower than a pixel.
fn m_line(d: f32, half: f32, px: f32) -> f32 {
    return (1.0 - smoothstep(half, half + px, d)) * min(1.0, 2.0 * half / px);
}

struct Mat {
    shade: f32,   // multiplies the colour
    rough: f32,   // added to the roughness
    slope: vec2<f32>,
    puddle: f32,
    tint: vec3<f32>,
};

// `q`: the position on the surface's plane in model radii; `px`: how much of it a pixel covers.
fn material_at(q: vec2<f32>, px: f32) -> Mat {
    var m = Mat(1.0, 0.0, vec2<f32>(0.0), 0.0, vec3<f32>(1.0));
    let kind = sf.material.x;
    let wear = sf.material.z;
    if (kind > 4.5) {
        // a chequered flag: squares that stretch to lozenges, rippling in the wind, each edge averaged over the pixel
        let cell = max(sf.material_more.x, 1e-3);
        let ripple = sf.material.z;
        let lozenge = sf.material.w;
        let swell = q.x * 1.35 + 0.9 * sin(q.y * 0.8);
        let warped = q + ripple * vec2<f32>(0.22 * sin(q.y * 2.1 + q.x * 0.6), 0.5 * sin(swell) + 0.12 * sin(q.x * 3.1));
        let c = cos(sf.material_more.y);
        let s = sin(sf.material_more.y);
        let turned = mat2x2<f32>(c, s, -s, c) * warped;
        let e1 = mix(vec2<f32>(1.0, 0.0), vec2<f32>(0.707, 0.43), lozenge);
        let e2 = mix(vec2<f32>(0.0, 1.0), vec2<f32>(-0.707, 0.43), lozenge);
        let p = vec2<f32>(dot(turned, e1), dot(turned, e2)) / cell;
        let w = max(px / cell, 1e-4) * (1.0 + ripple);
        let wave = clamp((abs(fract(p * 0.5) - vec2<f32>(0.5)) - vec2<f32>(0.25)) * 2.0 / w, vec2<f32>(-0.5), vec2<f32>(0.5));
        let mask = 0.5 + 2.0 * wave.x * wave.y;
        m.tint = vec3<f32>(mix(0.22, mix(0.005, 1.0, mask), clamp(sf.material_more.z, 0.0, 1.0)));
        // the folds catch the light on one side and fall in shadow on the other
        m.shade = 1.0 + ripple * 0.45 * cos(swell);
        return m;
    }
    if (kind < 1.5) {
        // concrete: soft clouds, a mottling, a fine grain
        m.shade = 0.80 + 0.28 * m_fbm(q * 0.9) + 0.14 * m_fbm(q * 5.0 + vec2<f32>(3.0, 8.0));
        let grain = m_seen(0.012, px);
        if (grain > 0.0) {
            let p = q / 0.012;
            let h = m_noise(p);
            m.shade += (h - 0.5) * 0.18 * grain;
            m.slope = vec2<f32>(m_noise(p + vec2<f32>(0.5, 0.0)) - h, m_noise(p + vec2<f32>(0.0, 0.5)) - h) * 0.1 * grain;
        }
    } else if (kind < 2.5) {
        // asphalt: stones of several greys set in a darker binder
        m.shade = 0.90 + 0.20 * m_fbm(q * 0.8);
        let stone = m_seen(0.015, px);
        if (stone > 0.0) {
            let c = m_cells(q / 0.015);
            let body = smoothstep(0.0, 0.18, c.y - c.x);
            let tone = mix(0.62, 0.70 + 0.85 * c.z * c.z, body);
            m.shade *= mix(1.0, tone, stone);
            m.slope = vec2<f32>(c.z - 0.5, m_noise(q / 0.01) - 0.5) * 0.35 * stone;
        }
        m.rough = 0.08;
    }
    if (kind > 3.5) {
        // grass: clumps at two sizes, blades seen close, yellowed patches, mowing bands
        m.shade = 0.66 + 0.42 * m_fbm(q * 0.35) + 0.30 * m_fbm(q * 3.0 + vec2<f32>(5.0, 9.0));
        let blade = m_seen(0.03, px);
        if (blade > 0.0) {
            let a = m_noise(q / vec2<f32>(0.012, 0.045));
            let b = m_noise(q.yx / vec2<f32>(0.012, 0.045) + vec2<f32>(17.0, 3.0));
            m.shade *= mix(1.0, 0.55 + 0.9 * max(a, b) * max(a, b), blade);
            m.slope = vec2<f32>(a - 0.5, b - 0.5) * 0.5 * blade;
        }
        let dry = smoothstep(0.75 - 0.35 * wear, 0.95 - 0.35 * wear, m_fbm(q * 0.8 + vec2<f32>(23.0, 41.0)));
        m.tint = mix(vec3<f32>(1.0), vec3<f32>(1.75, 1.25, 0.80), dry * min(wear * 1.5, 1.0));
        // broad irregular patches, lusher or paler, so that a wide field is not one flat tone
        let patchy = m_fbm(q * 0.11 + vec2<f32>(61.0, 13.0)) - 0.5;
        m.shade *= 1.0 + 0.55 * patchy;
        m.tint *= mix(vec3<f32>(1.0), vec3<f32>(1.18, 1.06, 0.82), smoothstep(0.02, 0.3, m_fbm(q * 0.06 + vec2<f32>(9.0, 77.0)) - 0.45));
        let band = sf.material_more.x;
        if (band > 0.0) {
            m.shade *= 1.0 + 0.11 * clamp(sin(q.y * 3.14159 / band) * 5.0, -1.0, 1.0);
        }
        m.rough = 0.05;
    }
    if (kind < 2.5) {
        if (wear > 0.0) {
            let worn = smoothstep(0.45, 0.8, m_fbm(q * 1.7 + vec2<f32>(11.0, 2.0)));
            m.shade *= 1.0 + 0.16 * wear * worn;
            m.rough -= 0.22 * wear * worn;
            // small pits, gathered in the worn places
            let pits = m_cells(q / 0.045);
            let pit = (1.0 - smoothstep(0.04, 0.16, pits.x)) * step(1.0 - 0.18 * wear, pits.z) * m_seen(0.012, px);
            m.shade *= 1.0 - 0.3 * pit * (0.3 + 0.7 * worn);
        }
        let slab = sf.material_more.x;
        if (slab > 0.0) {
            let g2 = abs(fract(q / slab + vec2<f32>(0.5)) - vec2<f32>(0.5)) * slab;
            m.shade *= 1.0 - 0.45 * m_line(min(g2.x, g2.y), 0.004, px);
            // each slab its own tone
            m.shade *= 0.95 + 0.10 * m_hash(floor(q / slab + vec2<f32>(0.5)));
        }
        let cracks = sf.material_more.y;
        if (cracks > 0.0) {
            let warp = vec2<f32>(m_fbm(q * 3.0), m_fbm(q * 3.0 + vec2<f32>(31.0, 17.0)));
            let c = m_cells(q * 0.9 + warp * 0.9);
            let only = smoothstep(0.72 - 0.4 * cracks, 0.85 - 0.4 * cracks, m_fbm(q * 0.7 + vec2<f32>(41.0, 3.0)));
            m.shade *= 1.0 - 0.5 * m_line((c.y - c.x) * 0.55, 0.0022, px) * only;
        }
    }
    let stains = sf.material_more.z;
    if (stains > 0.0) {
        let blot = m_fbm(q * 2.6 + vec2<f32>(19.0, 57.0)) + 0.12 * m_noise(q * 14.0);
        let s = smoothstep(0.86 - 0.22 * stains, 0.98 - 0.22 * stains, blot);
        m.shade *= 1.0 - 0.45 * s;
        m.rough -= 0.3 * s;
    }
    let wet = sf.material.w;
    if (wet > 0.0) {
        m.puddle = smoothstep(0.78 - 0.5 * wet, 0.84 - 0.5 * wet, m_fbm(q * 0.55 + vec2<f32>(7.0, 23.0)));
        // damp everywhere, darker and smooth in the puddles
        m.shade *= (1.0 - 0.15 * wet) * (1.0 - 0.35 * m.puddle);
        m.slope *= 1.0 - m.puddle;
    }
    return m;
}

@fragment
fn fs_surface(v: TOut) -> @location(0) vec4<f32> {
    let uv = v.uv / sf.params.x;
    var tex = textureSample(surf_tex, surf_smp, uv).rgb;
    if (sf.params.w > 0.5) {
        // Hide the repetition: a second reading at another scale and angle, blended by noise.
        let uv_b = mat2x2<f32>(0.80, 0.60, -0.60, 0.80) * uv * 0.37 + vec2<f32>(0.31, 0.57);
        let blend = smoothstep(0.30, 0.70, c_noise(uv * 0.19));
        tex = mix(tex, textureSample(surf_tex, surf_smp, uv_b).rgb, blend);
    }
    var n = normalize(v.normal);
    if (dot(n, normalize(g.eye.xyz - v.world)) < 0.0) { n = -n; }
    if (sf.params.y > 0.0) {
        let t = textureSample(surf_nrm, surf_smp, uv).xyz * 2.0 - 1.0;
        // Tangent space on a mostly horizontal ground: x along +x, the image's y along -z. On a
        // wall the same two axes lie in its plane well enough for a bump.
        n = normalize(n + vec3<f32>(t.x, 0.0, -t.y) * 0.5);
    }
    var base = sf.color.rgb * tex * v.tint;
    var roughness = sf.color.w;
    var puddle = 0.0;
    // the surface's own plane: the floor, or a face turned one way or the other
    let an = abs(normalize(v.normal));
    let plane = select(select(v.world.xy, v.world.zy, an.x > an.z), v.world.xz, an.y >= 0.5);
    let q = plane * sf.material.y;
    let px = max(length(fwidth(q)) * 0.7, 1e-5);
    if (sf.material.x > 0.5) {
        let m = material_at(q, px);
        base = sf.color.rgb * v.tint * m.tint * m.shade;
        n = normalize(v.normal);
        if (dot(n, normalize(g.eye.xyz - v.world)) < 0.0) { n = -n; }
        let tilt = select(select(vec3<f32>(m.slope.x, m.slope.y, 0.0), vec3<f32>(0.0, m.slope.y, m.slope.x), an.x > an.z), vec3<f32>(m.slope.x, 0.0, m.slope.y), an.y >= 0.5);
        n = normalize(n - tilt);
        puddle = m.puddle;
        roughness = mix(clamp(roughness + m.rough, 0.05, 1.0), 0.16, puddle);
    }
    // The trail, painted on the ground: seen from above, so no relief can pierce it.
    let mask_uv = (v.world.xz - sf.paint_rect.xy) * sf.paint_rect.zw;
    let mask = textureSample(paint_mask, surf_smp, mask_uv);
    let paint_uv = v.world.xz / max(sf.paint_params.x, 1.0);
    let paint_b = mat2x2<f32>(0.80, 0.60, -0.60, 0.80) * paint_uv * 0.37 + vec2<f32>(0.31, 0.57);
    let paint_blend = smoothstep(0.30, 0.70, c_noise(paint_uv * 0.19));
    let earth = mix(textureSample(paint_tex, surf_smp, paint_uv).rgb, textureSample(paint_tex, surf_smp, paint_b).rgb, paint_blend);
    let bump = textureSample(paint_nrm, surf_smp, paint_uv).xyz * 2.0 - 1.0;
    let inside = all(mask_uv >= vec2<f32>(0.0)) && all(mask_uv <= vec2<f32>(1.0));
    let cover = select(0.0, mask.a, inside && sf.paint_params.z > 0.5);
    if (cover > 0.0) {
        base = mix(base, sf.paint_color.rgb * earth * mask.rgb * 2.0, cover);
        roughness = mix(roughness, sf.paint_color.w, cover);
        if (sf.paint_params.y > 0.0) {
            n = normalize(mix(n, normalize(n + vec3<f32>(bump.x, 0.0, -bump.y) * 0.5), cover));
        }
    }
    let lit = shade(base, n, v.world, roughness, sf.flags.x, 1.0) + base * sf.flags.w;
    // The edge of a round ground: hard (smoothed over a pixel) or fading into the sky.
    var r = length(v.local);
    var alpha = 1.0;
    var fade = sf.params.z;
    if (fade >= 2.5) {
        // a square ground: the distance to the middle is the largest of the two, so the fade follows its sides
        r = max(abs(v.local.x), abs(v.local.y));
        fade = fade - 3.0;
    }
    if (fade < 1.0) {
        alpha = 1.0 - smoothstep(fade, 1.0, r);
    } else if (fade < 1.5) {
        alpha = clamp((1.0 - r) / max(fwidth(r), 1e-5), 0.0, 1.0);
    }
    if (sf.paint_params.w > 0.0) {
        // Worn paint: the ground drawn before shows through, in patches and in fine chips.
        let q = v.world.xz / sf.paint_params.x;
        let patches = c_noise(q) * 0.6 + c_noise(q * 5.3 + vec2<f32>(7.1, 3.7)) * 0.4;
        let w = sf.paint_params.w;
        alpha *= (1.0 - 0.2 * w) * (1.0 - smoothstep(0.90 - 0.42 * w, 1.08 - 0.42 * w, patches));
    }
    var col = aces(lit);
    if (sf.flags.y > 0.0 && g.clip.z > 0.5) {
        // A glossy floor mirrors the scene, more at grazing angles (Fresnel).
        let nv = max(dot(n, normalize(g.eye.xyz - v.world)), 0.0);
        let fres = 0.10 + 0.90 * pow(1.0 - nv, 5.0);
        let k = clamp(mix(sf.flags.y * fres, 0.12 + 0.8 * fres, puddle), 0.0, 1.0);
        col = mix(col, reflection_at(v.clip.xy, sf.flags.z * 4.0 * (1.0 - puddle)), k);
    }
    if (below_mirror(v.world)) { discard; }
    return vec4<f32>(encode(with_fog(col, v.world)), alpha);
}

// ---------------------------------------------------------------- stones

struct RIn {
    @location(0) pos: vec3<f32>,
    @location(1) m0: vec4<f32>,
    @location(2) m1: vec4<f32>,
    @location(3) m2: vec4<f32>,
    @location(4) m3: vec4<f32>,
};

struct ROut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    // how much lighter or darker this stone is than the others, from where it stands
    @location(1) tone: f32,
};

@vertex
fn vs_rock(i: RIn) -> ROut {
    let m = mat4x4<f32>(i.m0, i.m1, i.m2, i.m3);
    let w = m * vec4<f32>(i.pos, 1.0);
    var o: ROut;
    o.world = w.xyz;
    o.clip = g.view_proj * w;
    let h = fract(sin(dot(i.m3.xz, vec2<f32>(12.9898, 78.233))) * 43758.5453);
    o.tone = 1.0 + (h - 0.5) * 2.0 * st.rock_color.a;
    return o;
}

@fragment
fn fs_rock(v: ROut) -> @location(0) vec4<f32> {
    var n = normalize(cross(dpdx(v.world), dpdy(v.world)));
    if (dot(n, normalize(g.eye.xyz - v.world)) < 0.0) { n = -n; }
    let lit = shade(st.rock_color.rgb * v.tone, n, v.world, 0.95, 0.0, 1.0);
    if (below_mirror(v.world)) { discard; }
    return vec4<f32>(encode(with_fog(aces(lit), v.world)), 1.0);
}

// Depth only, for the shadow map: models and stones seen from the sun.
struct ShadowOut { @builtin(position) clip: vec4<f32> };

@vertex
fn vs_shadow_part(i: VIn) -> ShadowOut {
    var o: ShadowOut;
    o.clip = st.light_vp * vec4<f32>(place(i), 1.0);
    return o;
}

@vertex
fn vs_shadow_rock(i: RIn) -> ShadowOut {
    let m = mat4x4<f32>(i.m0, i.m1, i.m2, i.m3);
    var o: ShadowOut;
    o.clip = st.light_vp * (m * vec4<f32>(i.pos, 1.0));
    return o;
}
