struct Globals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    light: vec4<f32>,
    /// Backdrop ground: y of the ground, centre x, centre z, radius of the model (Y-up space).
    ground: vec4<f32>,
    /// x = 1 while drawing the mirrored scene for a reflection; y = the height of the mirror plane.
    clip: vec4<f32>,
    /// The view's rectangle in the target, in pixels: x, y, width, height.
    rect: vec4<f32>,
    /// The editor's floor: a point of its plane, its axes (x, up, z), the footprint and the region of the grid in the plane's
    /// own coordinates, and the flags (x = it is the editor's floor, y = grid, z = tint the footprint).
    floor_origin: vec4<f32>,
    floor_x: vec4<f32>,
    floor_up: vec4<f32>,
    floor_z: vec4<f32>,
    floor_footprint: vec4<f32>,
    floor_region: vec4<f32>,
    floor_flags: vec4<f32>,
    // The colour of the clay look, linear.
    clay: vec4<f32>,
};
@group(0) @binding(0) var<uniform> g: Globals;

struct Draw {
    color: vec4<f32>,
    /// The finish: x = metalness, y = roughness, z = strength of the non-metal reflection.
    surface: vec4<f32>,
};
@group(1) @binding(0) var<uniform> d: Draw;

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) m0: vec4<f32>,
    @location(2) m1: vec4<f32>,
    @location(3) m2: vec4<f32>,
    @location(4) m3: vec4<f32>,
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
};

// LDraw is right-handed with Y down: turn it half a turn about X (x, y, z) -> (x, -y, -z) once here (the same turn as the glTF export), so the rest of
// the scene is Y-up and still right-handed (flipping Y alone would draw the model as in a mirror).
fn place(i: VIn) -> vec3<f32> {
    let m = mat4x4<f32>(i.m0, i.m1, i.m2, i.m3);
    let w = m * vec4<f32>(i.pos, 1.0);
    return vec3<f32>(w.x, -w.y, -w.z);
}

@vertex
fn vs_main(i: VIn) -> VOut {
    var o: VOut;
    let w = place(i);
    o.world = w;
    o.clip = g.view_proj * vec4<f32>(w, 1.0);
    return o;
}

// When the target is not an sRGB format the hardware will not encode for us (a web canvas often
// is not): `light.w` is 1 and the colour is encoded here.
fn encode(c: vec3<f32>) -> vec3<f32> {
    if (g.light.w < 0.5) { return c; }
    let lo = c * 12.92;
    let hi = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn plain_light(world: vec3<f32>) -> f32 {
    var n = normalize(cross(dpdx(world), dpdy(world)));
    let to_eye = normalize(g.eye.xyz - world);
    if (dot(n, to_eye) < 0.0) { n = -n; }
    let key = max(dot(n, normalize(g.light.xyz)), 0.0);
    let fill = max(dot(n, to_eye), 0.0);
    return 0.32 + 0.50 * key + 0.28 * fill;
}

// How the surfaces are drawn (`clip.w`, see `Look`): 0 colour, 1 clay, 2 BFC, 3 facets.
fn look_is(k: f32) -> bool {
    return abs(g.clip.w - k) < 0.5;
}

// Clay: every part in one colour, light grey unless another is chosen.
fn clay_color() -> vec3<f32> {
    return g.clay.rgb;
}

// BFC: green where the face shows its front, red where it shows its back.
fn bfc_tint(front: bool) -> vec3<f32> {
    return select(vec3<f32>(0.85, 0.16, 0.16), vec3<f32>(0.18, 0.72, 0.30), front);
}

// Facets: a colour of its own for each flat face, over the part's colour. A face is told from the others by where it looks (its
// normal) and how far it lies along it (its plane), so the flat sides of two bricks differ as do the facets of a round part.
fn facet_color(base: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let n = normalize(cross(dpdx(world), dpdy(world)));
    let q = floor(n * 24.0 + vec3<f32>(0.5));
    let plane = floor(dot(n, world) / 3.0);
    let h = fract(sin(dot(vec3<f32>(q.x + plane * 0.37, q.y + plane * 1.13, q.z - plane * 0.71), vec3<f32>(12.9898, 78.233, 37.719))) * 43758.5453);
    let hue = vec3<f32>(0.5) + vec3<f32>(0.5) * cos(6.2832 * (vec3<f32>(h) + vec3<f32>(0.0, 0.33, 0.67)));
    return mix(base, hue, 0.6) * (0.8 + 0.3 * fract(h * 7.0));
}

// The colour of a face under the current look, before the light.
fn looked(base: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    if (look_is(1.0)) { return clay_color(); }
    if (look_is(3.0)) { return facet_color(base, world); }
    return base;
}

@fragment
fn fs_face(v: VOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    if (look_is(2.0)) {
        return vec4<f32>(encode(bfc_tint(front) * plain_light(v.world)), d.color.a);
    }
    return vec4<f32>(encode(looked(d.color.rgb, v.world) * plain_light(v.world)), d.color.a);
}

// ---- textured faces (`!TEXMAP`): the image over the face colour ----
@group(3) @binding(4) var face_image: texture_2d<f32>;
@group(3) @binding(5) var face_sampler: sampler;

// The face colour showing through the image; outside the image there is only the colour.
fn painted(uv: vec2<f32>) -> vec3<f32> {
    let t = textureSample(face_image, face_sampler, uv);
    let inside = all(uv >= vec2<f32>(-0.001)) && all(uv <= vec2<f32>(1.001));
    return mix(d.color.rgb, t.rgb, select(0.0, t.a, inside));
}

struct TexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

@vertex
fn vs_tex(i: VIn, @location(8) uv: vec2<f32>) -> TexOut {
    var o: TexOut;
    o.world = place(i);
    o.clip = g.view_proj * vec4<f32>(o.world, 1.0);
    o.uv = uv;
    return o;
}

@fragment
fn fs_tex(v: TexOut) -> @location(0) vec4<f32> {
    let base = painted(v.uv);
    return vec4<f32>(encode(base * plain_light(v.world)), d.color.a);
}

@fragment
fn fs_edge(v: VOut) -> @location(0) vec4<f32> {
    return vec4<f32>(encode(d.color.rgb), d.color.a);
}

// ---- conditional lines (LDraw type 5) ----
// Each segment is two vertices carrying: this end, the other end and the two control points.
// The line is drawn only if both control points lie on the same side of it on screen
// (mirrors `conditional_visible` in Rust).
struct VInC {
    @location(0) pos: vec3<f32>,
    @location(5) other: vec3<f32>,
    @location(6) c1: vec3<f32>,
    @location(7) c2: vec3<f32>,
    @location(1) m0: vec4<f32>,
    @location(2) m1: vec4<f32>,
    @location(3) m2: vec4<f32>,
    @location(4) m3: vec4<f32>,
};

fn clip_of(m: mat4x4<f32>, p: vec3<f32>) -> vec4<f32> {
    let w = m * vec4<f32>(p, 1.0);
    return g.view_proj * vec4<f32>(w.x, -w.y, -w.z, 1.0);
}

@vertex
fn vs_cond(i: VInC) -> VOut {
    let m = mat4x4<f32>(i.m0, i.m1, i.m2, i.m3);
    let a = clip_of(m, i.pos);
    let b = clip_of(m, i.other);
    let c = clip_of(m, i.c1);
    let e = clip_of(m, i.c2);
    var o: VOut;
    o.world = vec3<f32>(0.0);
    o.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0); // outside the clip volume: nothing is rasterised
    // Behind the camera the screen-space test is meaningless; the line is clipped anyway.
    if (a.w <= 0.0 || b.w <= 0.0 || c.w <= 0.0 || e.w <= 0.0) { return o; }
    let pa = a.xy / a.w;
    let line = b.xy / b.w - pa;
    let to_c = c.xy / c.w - pa;
    let to_e = e.xy / e.w - pa;
    let side_c = line.x * to_c.y - line.y * to_c.x;
    let side_e = line.x * to_e.y - line.y * to_e.x;
    if (side_c * side_e > 0.0) { o.clip = a; }
    return o;
}

// ---- backdrop: sky, ground and a soft contact shadow, in one full-screen pass ----
struct SkyOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> SkyOut {
    // One triangle covering the screen: (0,0) (2,0) (0,2) in 0..1 -> -1..3 in NDC.
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: SkyOut;
    o.ndc = p * 2.0 - 1.0;
    o.pos = vec4<f32>(o.ndc, 1.0, 1.0);
    return o;
}

fn unproject(ndc: vec2<f32>, z: f32) -> vec3<f32> {
    let h = g.inv_view_proj * vec4<f32>(ndc, z, 1.0);
    return h.xyz / h.w;
}

// The model editor's floor: a plain background and, on the plane the editor counts positions from, a grid of one line per
// stud (stronger every four studs) around the model, with the footprint tinted.
fn editor_floor(eye: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    let background = vec3<f32>(0.323, 0.361, 0.408);
    let up = g.floor_up.xyz;
    // The ray's point on the plane, worked out for every pixel so that the derivatives below stay uniform.
    let facing = dot(dir, up);
    let safe = select(facing, 1.0e-4, abs(facing) < 1.0e-4);
    let t = dot(g.floor_origin.xyz - eye, up) / safe;
    let hit = eye + dir * t - g.floor_origin.xyz;
    let p = vec2<f32>(dot(hit, g.floor_x.xyz), dot(hit, g.floor_z.xyz));
    let studs = p / 20.0;
    let cell = abs(fract(studs - 0.5) - 0.5);
    let w = max(fwidth(studs), vec2<f32>(1.0e-5));
    let major_cell = abs(fract(studs / 4.0 - 0.5) - 0.5);
    let major_w = max(fwidth(studs / 4.0), vec2<f32>(1.0e-5));
    let minor = 1.0 - clamp(min(cell.x / w.x, cell.y / w.y), 0.0, 1.0);
    let major = 1.0 - clamp(min(major_cell.x / major_w.x, major_cell.y / major_w.y), 0.0, 1.0);
    // The grid covers the region, to whole studs.
    let lo = floor(g.floor_region.xy / 20.0) * 20.0;
    let hi = ceil(g.floor_region.zw / 20.0) * 20.0;
    let on_plane = t > 0.0 && abs(facing) >= 1.0e-4;
    let in_grid = on_plane && all(p >= lo) && all(p <= hi);
    var col = background;
    if (in_grid) {
        col = background + vec3<f32>(0.05);
        if (g.floor_flags.z > 0.5 && all(p >= g.floor_footprint.xy) && all(p <= g.floor_footprint.zw)) {
            col = mix(col, vec3<f32>(1.0, 0.43, 0.0), 0.16);
        }
        if (g.floor_flags.y > 0.5) {
            col = mix(col, vec3<f32>(1.0), 0.30 * minor);
            col = mix(col, vec3<f32>(1.0), 0.45 * major);
        }
    }
    return col;
}

@fragment
fn fs_sky(v: SkyOut) -> @location(0) vec4<f32> {
    let eye = g.eye.xyz;
    let dir = normalize(unproject(v.ndc, 1.0) - unproject(v.ndc, 0.0));
    if (g.floor_flags.x > 0.5) {
        return vec4<f32>(encode(editor_floor(eye, dir)), 1.0);
    }

    // Colours in linear light.
    let zenith = vec3<f32>(0.045, 0.14, 0.50);
    let horizon = vec3<f32>(0.60, 0.74, 0.92);
    let floor_col = vec3<f32>(0.30, 0.33, 0.31);

    var col = mix(horizon, zenith, pow(clamp(dir.y, 0.0, 1.0), 0.45));
    // A faint warm glow towards the key light's side of the sky.
    let sun = max(dot(dir, normalize(g.light.xyz)), 0.0);
    col += vec3<f32>(0.20, 0.17, 0.10) * pow(sun, 24.0);

    let radius = max(g.ground.w, 1.0);
    if (dir.y < -1e-4 && eye.y > g.ground.x) {
        let t = (g.ground.x - eye.y) / dir.y;
        let p = eye + dir * t;
        // The ground melts into the horizon colour with distance.
        let fog = 1.0 - exp(-t / (radius * 30.0));
        var ground = floor_col;
        // Soft contact shadow under the model.
        let d = length(p.xz - g.ground.yz) / radius;
        ground *= 1.0 - 0.55 * smoothstep(1.5, 0.15, d);
        // A faint grid every 20 units (one stud) near the model, fading out.
        let cell = abs(fract(p.xz / 20.0 - 0.5) - 0.5);
        let line = 1.0 - smoothstep(0.0, 0.04 * clamp(t / (radius * 3.0), 0.4, 6.0), min(cell.x, cell.y));
        ground += vec3<f32>(0.05) * line * (1.0 - smoothstep(1.0, 3.0, d));
        col = mix(ground, horizon, fog);
    }
    return vec4<f32>(encode(col), 1.0);
}
