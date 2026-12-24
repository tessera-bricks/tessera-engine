// Depth of field, after the brick pass: a gather blur whose radius follows the distance from the focus.

struct Dof {
    // The view's rectangle in the target (pixels): x, y, width, height.
    rect: vec4<f32>,
    near: f32,
    far: f32,
    // Distance (from the eye, along the view) that is in focus.
    focus: f32,
    // Blur radius in pixels for a point at twice / half the focus distance.
    aperture: f32,
    max_radius: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
};

@group(0) @binding(0) var<uniform> dof: Dof;
@group(0) @binding(1) var scene: texture_2d<f32>;
@group(0) @binding(2) var depth: texture_depth_multisampled_2d;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
}

fn linear_z(d: f32) -> f32 {
    return dof.near * dof.far / (dof.far - d * (dof.far - dof.near));
}

// The radius (pixels) of the blur disc of a point at view distance z.
fn coc_of(z: f32) -> f32 {
    return min(dof.aperture * abs(1.0 - dof.focus / max(z, 1e-3)), dof.max_radius);
}

@fragment
fn fs_dof(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let c = vec2<i32>(pos.xy);
    let col0 = textureLoad(scene, c, 0);
    let z0 = linear_z(textureLoad(depth, c, 0));
    let r0 = coc_of(z0);
    if (r0 < 0.5) {
        return col0;
    }
    let lo = vec2<i32>(dof.rect.xy);
    let hi = vec2<i32>(dof.rect.xy + dof.rect.zw) - vec2<i32>(1, 1);
    var acc = col0.rgb;
    var wsum = 1.0;
    let n = 28;
    for (var i = 1; i < n; i = i + 1) {
        let fi = f32(i);
        let rad = r0 * sqrt(fi / f32(n));
        let ang = fi * 2.3999632;
        let q = clamp(c + vec2<i32>(round(vec2<f32>(cos(ang), sin(ang)) * rad)), lo, hi);
        let zt = linear_z(textureLoad(depth, q, 0));
        var w = 1.0;
        // A sharper point in front of this one must not bleed onto it: it counts only as far as
        // its own blur reaches here.
        if (zt < z0) {
            w = clamp(coc_of(zt) - rad + 1.0, 0.0, 1.0);
        }
        acc = acc + textureLoad(scene, q, 0).rgb * w;
        wsum = wsum + w;
    }
    return vec4<f32>(acc / wsum, col0.a);
}
