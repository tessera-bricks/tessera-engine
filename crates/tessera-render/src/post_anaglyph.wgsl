// The red/cyan anaglyph of two eye pictures.

@group(0) @binding(0) var left_eye: texture_2d<f32>;
@group(0) @binding(1) var right_eye: texture_2d<f32>;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
}

// Red / cyan, the "optimised" mix: the red channel from the left eye's green and blue so that
// saturated reds do not vanish from one eye.
@fragment
fn fs_anaglyph(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let c = vec2<i32>(pos.xy);
    let l = textureLoad(left_eye, c, 0).rgb;
    let r = textureLoad(right_eye, c, 0).rgb;
    return vec4<f32>(0.7 * l.g + 0.3 * l.b, r.g, r.b, 1.0);
}
