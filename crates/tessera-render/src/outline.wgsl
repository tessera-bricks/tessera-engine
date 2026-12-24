// The outline of the selected parts: a mask of their silhouettes, then its border drawn over the
// picture. Nothing reads a depth texture, so it works on WebGL too.
struct Outline {
    view_proj: mat4x4<f32>,
    /// The view's rectangle in the target, in pixels: x, y, width, height.
    rect: vec4<f32>,
    color: vec4<f32>,
    rim: vec4<f32>,
    /// x: width of the line, y: width for the primary part, z: width of the dark rim (pixels).
    widths: vec4<f32>,
};
@group(0) @binding(0) var<uniform> o: Outline;
@group(1) @binding(0) var mask: texture_2d<f32>;

struct MaskOut {
    @invariant @builtin(position) clip: vec4<f32>,
    // tells one placed part from another: all its colours share the placement
    @location(0) @interpolate(flat) id: u32,
};

@vertex
fn vs_mask(
    @location(0) pos: vec3<f32>,
    @location(1) m0: vec4<f32>,
    @location(2) m1: vec4<f32>,
    @location(3) m2: vec4<f32>,
    @location(4) m3: vec4<f32>,
) -> MaskOut {
    let w = mat4x4<f32>(m0, m1, m2, m3) * vec4<f32>(pos, 1.0);
    var out: MaskOut;
    // LDraw (Y down) to Y-up, as in the main shader
    out.clip = o.view_proj * vec4<f32>(w.x, -w.y, -w.z, 1.0);
    var h = 2166136261u;
    for (var k = 0; k < 3; k++) {
        h = (h ^ bitcast<u32>(m0[k])) * 16777619u;
        h = (h ^ bitcast<u32>(m1[k])) * 16777619u;
        h = (h ^ bitcast<u32>(m3[k])) * 16777619u;
    }
    out.id = h ^ (h >> 16u);
    return out;
}

fn marked(id: u32, mark: f32) -> vec4<f32> {
    return vec4<f32>(f32(id & 255u) / 255.0, f32((id >> 8u) & 255u) / 255.0, 0.0, mark);
}

@fragment
fn fs_mask(v: MaskOut) -> @location(0) vec4<f32> {
    return marked(v.id, 0.5);
}

@fragment
fn fs_mask_primary(v: MaskOut) -> @location(0) vec4<f32> {
    return marked(v.id, 1.0);
}

// Written to the blue channel only, where the part is not behind anything.
@fragment
fn fs_seen(v: MaskOut) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 1.0, 1.0);
}

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn key(m: vec4<f32>) -> u32 {
    if (m.a < 0.25) { return 0u; }
    return 1u + u32(round(m.r * 255.0)) + 256u * u32(round(m.g * 255.0));
}

@fragment
fn fs_line(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(p.xy);
    let lo = vec2<i32>(o.rect.xy);
    let hi = lo + vec2<i32>(o.rect.zw) - vec2<i32>(1);
    let here = key(textureLoad(mask, at, 0));
    let reach = i32(ceil(max(o.widths.x, o.widths.y) + o.widths.z + 1.0));
    var best = vec4<f32>(0.0);
    for (var y = -reach; y <= reach; y++) {
        for (var x = -reach; x <= reach; x++) {
            let m = textureLoad(mask, clamp(at + vec2<i32>(x, y), lo, hi), 0);
            let k = key(m);
            // the line goes outside a part; between two selected parts, on one side only
            if (k == 0u || k == here || (here != 0u && k < here)) { continue; }
            let far = length(vec2<f32>(f32(x), f32(y)));
            let width = select(o.widths.x, o.widths.y, m.a > 0.75);
            let line = clamp(width + 1.0 - far, 0.0, 1.0);
            let all = clamp(width + o.widths.z + 1.0 - far, 0.0, 1.0);
            if (all <= 0.0) { continue; }
            // behind something: faint
            let strength = select(0.55, 1.0, m.b > 0.5);
            let color = mix(o.rim.rgb, o.color.rgb, line / all);
            let alpha = mix(o.rim.a, o.color.a, line / all) * all * strength;
            if (alpha > best.a) { best = vec4<f32>(color, alpha); }
        }
    }
    if (best.a <= 0.0) { discard; }
    return best;
}
