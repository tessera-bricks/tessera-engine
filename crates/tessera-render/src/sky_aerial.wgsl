// The aerial sky: far cloud banks and thin high clouds painted on the sky itself (no volume), and the extra suns. The
// noise is three-dimensional, on directions, so that nothing has a seam. Kept apart for other skies to share.

fn s_hash(p: vec3<f32>) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}

fn s_noise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let x00 = mix(s_hash(i), s_hash(i + vec3<f32>(1.0, 0.0, 0.0)), u.x);
    let x10 = mix(s_hash(i + vec3<f32>(0.0, 1.0, 0.0)), s_hash(i + vec3<f32>(1.0, 1.0, 0.0)), u.x);
    let x01 = mix(s_hash(i + vec3<f32>(0.0, 0.0, 1.0)), s_hash(i + vec3<f32>(1.0, 0.0, 1.0)), u.x);
    let x11 = mix(s_hash(i + vec3<f32>(0.0, 1.0, 1.0)), s_hash(i + vec3<f32>(1.0, 1.0, 1.0)), u.x);
    return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z);
}

fn s_fbm(p0: vec3<f32>, octaves: i32) -> f32 {
    var p = p0;
    var value = 0.0;
    var amplitude = 0.5;
    for (var i = 0; i < octaves; i++) {
        value += amplitude * s_noise(p);
        p = p * 2.03 + vec3<f32>(11.7, 5.3, 8.1);
        amplitude *= 0.5;
    }
    return value;
}

fn extra_sun(d: vec3<f32>, sun: vec4<f32>, color: vec3<f32>, with_disc: bool) -> vec3<f32> {
    let amount = max(dot(d, sun.xyz), 0.0);
    var light = color * (0.20 * pow(amount, 8.0) + 0.45 * pow(amount, 90.0)) * st.misc.x;
    if (with_disc) { light += color * smoothstep(cos(sun.w * 1.25), cos(sun.w), amount) * 4.0; }
    return light;
}

fn turned(d: vec3<f32>, a: f32) -> vec3<f32> {
    return vec3<f32>(d.x * cos(a) - d.z * sin(a), d.y, d.x * sin(a) + d.z * cos(a));
}

// One bank of clouds over `behind`: round the horizon at `centre`, `spread` high on each side, puffs of size 1/`scale`.
// `far` (0-1) is how much of the air is in front of it.
fn cloud_bank(d: vec3<f32>, behind: vec3<f32>, sun_dir: vec3<f32>, centre: f32, spread: f32, scale: f32, seed: f32, far: f32) -> vec3<f32> {
    let coverage = st.sky_zenith.w;
    let off = (asin(clamp(d.y, -1.0, 1.0)) - centre) / spread;
    if (coverage < 0.001 || abs(off) > 1.3) { return behind; }
    let squash = vec3<f32>(1.0, 2.4, 1.0);
    let p = d * squash * scale + vec3<f32>(seed);
    // the tops billow, the bases are flatter
    let band = 1.0 - smoothstep(0.3, 1.0, select(abs(off) * 1.5, abs(off), off > 0.0));
    // a broad field gathers the puffs into banks
    let density = s_fbm(p, 6) * 0.72 + s_fbm(p * 0.38 + vec3<f32>(5.0), 3) * 0.3;
    let threshold = mix(0.74, 0.34, coverage) + (1.0 - band) * 0.28;
    let cover = smoothstep(threshold, threshold + 0.13, density) * smoothstep(0.0, 0.15, band);
    if (cover <= 0.0) { return behind; }
    // thinner toward the sun and above: that side is lit
    let toward = normalize(sun_dir + vec3<f32>(0.0, 0.8, 0.0)) * squash * 0.22;
    let lit = clamp(0.5 + (density - (s_fbm(p + toward, 6) * 0.72 + s_fbm((p + toward) * 0.38 + vec3<f32>(5.0), 3) * 0.3)) * 4.5, 0.0, 1.0);
    let shade = mix(st.sky_zenith.rgb, st.sky_horizon.rgb, 0.55) * 0.82;
    let bright = mix(vec3<f32>(1.0), st.sky_sun.rgb, 0.6) * 1.05 * hour_tint();
    var cloud = mix(shade, bright, lit * lit);
    cloud += st.sky_sun.rgb * pow(max(dot(d, sun_dir), 0.0), 8.0) * (1.0 - cover) * 0.8;
    cloud = mix(cloud, mix(st.sky_horizon.rgb, behind, 0.5), far);
    return mix(behind, cloud, cover);
}

// What stands in a sky with air: the far objects, then the planets.
// `behind` is the sky they stand in, `clear` the air alone, which the night side of a planet is lost into.
fn far_bodies(d: vec3<f32>, behind: vec3<f32>, clear: vec3<f32>, sun_dir: vec3<f32>) -> vec3<f32> {
    var sky = black_hole(d, pulsar(d, galaxy(d, behind)));
    // the farthest first, so that the first planet is in front
    sky = neighbour_planet(2, d, clear, sky, sun_dir);
    sky = neighbour_planet(1, d, clear, sky, sun_dir);
    return neighbour_planet(0, d, clear, sky, sun_dir);
}

fn aerial_clouds(d: vec3<f32>, behind: vec3<f32>, clear: vec3<f32>, sun_dir: vec3<f32>) -> vec3<f32> {
    var sky = far_bodies(d, behind, clear, sun_dir);
    let drift = st.aerial2.x;
    if (st.aerial.w > 0.001 && d.y > 0.02) {
        let p = turned(d, drift * 0.3).xz / (d.y + 0.18);
        let streak = s_fbm(vec3<f32>(p.x * 1.1 + p.y * 0.5, (p.y - p.x * 0.4) * 5.5, 3.0), 5);
        let patchy = s_fbm(vec3<f32>(p * 0.9, 17.0), 3);
        let thin = smoothstep(0.45, 0.85, streak) * smoothstep(0.3, 0.65, patchy) * st.aerial.w * smoothstep(0.02, 0.3, d.y);
        sky = mix(sky, mix(vec3<f32>(1.0), st.sky_sun.rgb, 0.4) * hour_tint(), thin * 0.75);
    }
    let size = 1.0 / max(st.sky_horizon.w, 0.1);
    // the far bank first, smaller puffs nearer the horizon and washed by the air; then the nearer one over it
    let centre = st.aerial.y;
    let spread = st.aerial.z;
    sky = cloud_bank(turned(d, drift * 0.5), sky, sun_dir, centre * 0.35 + 0.02, spread * 0.55, 7.5 * size, 31.0, 0.55);
    sky = cloud_bank(turned(d, drift), sky, sun_dir, centre, spread, 3.0 * size, 7.0, 0.08);
    return sky;
}
