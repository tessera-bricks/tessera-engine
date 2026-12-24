// Multi-camera pictures: one layer of a composition (`fs_layer`) or a transition between two pictures (`fs_mix`).
// Distances are in pixels of the frame (the picture being composed), y down.

struct U {
    frame: vec4<f32>,   // x, y, w, h of the frame in the target
    c01: vec4<f32>,     // corners 0 and 1 of the layer
    c23: vec4<f32>,     // corners 2 and 3
    color: vec4<f32>,   // border, background or edge colour
    shape: vec4<f32>,   // layer: opacity, border, feather, shape. mix: progress, angle (rad), softness, kind
    mask: vec4<f32>,    // progress, softness, invert, solid colour only
    fit: vec4<f32>,     // layer: scale of the picture, filled, super-sample, -. mix: edge width, -, invert, -
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex_a: texture_2d<f32>;
@group(0) @binding(2) var tex_b: texture_2d<f32>;
@group(0) @binding(3) var tex_m: texture_2d<f32>;
@group(0) @binding(4) var samp: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

// A side of the frame is not an edge of the layer: no soft fade and no border along it.
fn on_frame(a: vec2<f32>, b: vec2<f32>) -> bool {
    let s = u.frame.zw;
    return (a.x < 0.5 && b.x < 0.5) || (a.y < 0.5 && b.y < 0.5) || (a.x > s.x - 0.5 && b.x > s.x - 0.5) || (a.y > s.y - 0.5 && b.y > s.y - 0.5);
}

// Signed distance to the quadrilateral (negative inside), any winding.
fn quad_distance(p: vec2<f32>) -> f32 {
    var v = array<vec2<f32>, 4>(u.c01.xy, u.c01.zw, u.c23.xy, u.c23.zw);
    var d = 1.0e9;
    var inside = false;
    for (var i = 0; i < 4; i++) {
        let a = v[i];
        let b = v[(i + 1) % 4];
        if ((a.y > p.y) != (b.y > p.y)) {
            if (p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x) {
                inside = !inside;
            }
        }
        if (!on_frame(a, b)) {
            let e = b - a;
            let w = p - a;
            let h = clamp(dot(w, e) / max(dot(e, e), 1.0e-6), 0.0, 1.0);
            d = min(d, length(w - e * h));
        }
    }
    return select(d, -d, inside);
}

fn picture(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(tex_a, samp, uv, 0.0).rgb;
}

@fragment
fn fs_layer(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    if (u.mask.w > 0.5) {
        return vec4<f32>(u.color.rgb, 1.0);
    }
    let p = pos.xy - u.frame.xy;
    let size = u.frame.zw;
    let lo = min(min(u.c01.xy, u.c01.zw), min(u.c23.xy, u.c23.zw));
    let hi = max(max(u.c01.xy, u.c01.zw), max(u.c23.xy, u.c23.zw));
    let kind = i32(u.shape.w + 0.5);
    var d: f32;
    if (kind == 2) {
        let r = max((hi - lo) * 0.5, vec2<f32>(0.5));
        let q = p - (lo + hi) * 0.5;
        let k0 = length(q / r);
        let k1 = length(q / (r * r));
        d = select(k0 * (k0 - 1.0) / k1, -min(r.x, r.y), k1 < 1.0e-6);
    } else {
        d = quad_distance(p);
    }
    var a = clamp(0.5 - d / max(u.shape.z, 1.0), 0.0, 1.0);
    if (kind == 3) {
        var m = textureSampleLevel(tex_m, samp, (p - lo) / max(hi - lo, vec2<f32>(1.0)), 0.0).r;
        if (u.mask.z > 0.5) {
            m = 1.0 - m;
        }
        let s = max(u.mask.y, 0.004);
        a *= clamp((u.mask.x * (1.0 + s) - m) / s, 0.0, 1.0);
    }
    if (a <= 0.0) {
        discard;
    }
    var uv = p / size;
    var scale = 1.0;
    if (u.fit.y > 0.5) {
        scale = max(u.fit.x, 0.01);
        uv = (p - (lo + hi) * 0.5) / (size * scale) + vec2<f32>(0.5);
    }
    var rgb: vec3<f32>;
    if (u.fit.z > 0.5) {
        // a picture shrunk a lot: 16 samples per pixel
        let step = vec2<f32>(1.0) / (size * scale * 4.0);
        var sum = vec3<f32>(0.0);
        for (var j = 0; j < 4; j++) {
            for (var i = 0; i < 4; i++) {
                sum += picture(uv + (vec2<f32>(f32(i), f32(j)) - vec2<f32>(1.5)) * step);
            }
        }
        rgb = sum / 16.0;
    } else {
        rgb = picture(uv);
    }
    if (u.shape.y > 0.0) {
        rgb = mix(rgb, u.color.rgb, clamp(0.5 + d + u.shape.y, 0.0, 1.0));
    }
    return vec4<f32>(rgb, a * u.shape.x);
}

@fragment
fn fs_mix(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = pos.xy - u.frame.xy;
    let size = u.frame.zw;
    let uv = p / size;
    let t = u.shape.x;
    let kind = i32(u.shape.w + 0.5);
    var dir = vec2<f32>(sin(u.shape.y), -cos(u.shape.y));
    if (kind == 3) {
        // push: to the nearest of the four directions
        dir = select(vec2<f32>(0.0, sign(dir.y)), vec2<f32>(sign(dir.x), 0.0), abs(dir.x) >= abs(dir.y));
        let moved = p - dir * size * t;
        var rgb: vec3<f32>;
        if (all(moved >= vec2<f32>(0.0)) && all(moved < size)) {
            rgb = textureSampleLevel(tex_a, samp, moved / size, 0.0).rgb;
        } else {
            rgb = textureSampleLevel(tex_b, samp, (moved + dir * size) / size, 0.0).rgb;
        }
        if (u.fit.x > 0.0 && t > 0.0 && t < 1.0) {
            let seam = select(p - dir * size * t, p - dir * size * t - dir * size, dir.x + dir.y < 0.0);
            if (abs(dot(seam, dir)) < u.fit.x * 0.5) {
                rgb = u.color.rgb;
            }
        }
        return vec4<f32>(rgb, 1.0);
    }
    let a = textureSampleLevel(tex_a, samp, uv, 0.0).rgb;
    let b = textureSampleLevel(tex_b, samp, uv, 0.0).rgb;
    if (kind == 0) {
        return vec4<f32>(mix(a, b, t), 1.0);
    }
    // the others: `v` (0..1) says when each pixel changes; `span` is its length in pixels
    let q = p - size * 0.5;
    var v = 0.0;
    var span = size.x;
    if (kind == 1) {
        span = abs(dir.x) * size.x + abs(dir.y) * size.y;
        v = dot(q, dir) / span + 0.5;
    } else if (kind == 2) {
        span = length(size) * 0.5;
        v = length(q) / span;
    } else if (kind == 4) {
        span = (abs(dir.x) * size.x + abs(dir.y) * size.y) / 8.0;
        v = fract(dot(p, dir) / span);
    } else if (kind == 5) {
        let turn = atan2(q.x, -q.y) / 6.2831853;
        v = fract(turn + 1.0);
        span = max(length(q), 1.0) * 6.2831853;
    } else {
        v = textureSampleLevel(tex_m, samp, uv, 0.0).r;
        if (u.fit.z > 0.5) {
            v = 1.0 - v;
        }
        span = size.x * 0.25;
    }
    let s = max(u.shape.z, 1.0 / span);
    let front = t * (1.0 + s);
    var rgb = mix(a, b, clamp((front - v) / s, 0.0, 1.0));
    if (u.fit.x > 0.0 && t > 0.0 && t < 1.0 && abs(front - s * 0.5 - v) * span < u.fit.x * 0.5) {
        rgb = u.color.rgb;
    }
    return vec4<f32>(rgb, 1.0);
}
