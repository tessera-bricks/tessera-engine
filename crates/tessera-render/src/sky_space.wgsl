// Space: stars, a nebula, a galaxy, a pulsar and a black hole, painted on directions round the suns and planets of the
// aerial sky (its planets are drawn by sky_planets.wgsl, its noise is in sky_aerial.wgsl).

const SPACE_BLACK: vec3<f32> = vec3<f32>(0.0015, 0.002, 0.0045);

// The plane across a far object: `q` in units of its radius `size` (x right, y up on the picture).
fn space_plane(d: vec3<f32>, c: vec3<f32>, size: f32) -> vec2<f32> {
    let u = normalize(cross(c, vec3<f32>(0.0, 1.0, 0.001)));
    let v = cross(u, c);
    return vec2<f32>(dot(d, u), dot(d, v)) / sin(size);
}

fn space_roll(q: vec2<f32>, a: f32) -> vec2<f32> {
    return vec2<f32>(q.x * cos(a) + q.y * sin(a), q.y * cos(a) - q.x * sin(a));
}

// One layer of stars, `n` cells across each face of a cube: at most one a cell.
fn star_layer(d: vec3<f32>, n: f32, share: f32, size: f32, seed: f32) -> vec3<f32> {
    let a = abs(d);
    var face = 0.0;
    var uv = d.yz / a.x;
    var major = a.x;
    if (a.y >= a.x && a.y >= a.z) { face = 2.0; uv = d.xz / a.y; major = a.y; } else if (a.z >= a.x && a.z >= a.y) { face = 4.0; uv = d.xy / a.z; major = a.z; }
    if (d.x + d.y + d.z < 0.0) { face += 1.0; }
    let p = uv * n;
    let cell = floor(p);
    let key = vec3<f32>(cell, face * 17.0 + seed);
    if (s_hash(key) > share) { return vec3<f32>(0.0); }
    let at = 0.2 + 0.6 * vec2<f32>(s_hash(key + 3.1), s_hash(key + 7.7));
    // the angle to the star, about: a face unit is narrower towards the edges of the cube
    let off = length(p - cell - at) / n * major;
    let radius = max(sky_pixel * 0.85, size);
    let strength = 0.15 + 0.85 * pow(s_hash(key + 11.3), 4.0);
    // a star smaller than a pixel keeps its light, spread over one
    let shape = smoothstep(radius * 1.6, radius * 0.3, off) * min(1.0, size / max(radius, 1e-6) + 0.45);
    let warm = s_hash(key + 19.9);
    var tint = vec3<f32>(1.0);
    if (warm < 0.33) { tint = mix(vec3<f32>(1.0, 0.55, 0.35), vec3<f32>(1.0, 0.88, 0.65), warm * 3.0); }
    if (warm > 0.66) { tint = mix(vec3<f32>(0.82, 0.88, 1.0), vec3<f32>(0.45, 0.62, 1.0), (warm - 0.66) * 3.0); }
    return mix(vec3<f32>(1.0), tint, st.space[0].z) * shape * strength;
}

fn stars(d: vec3<f32>) -> vec3<f32> {
    let count = st.space[0].x;
    if (count <= 0.0) { return vec3<f32>(0.0); }
    // the band of a home galaxy: a tilted great circle, crowded and milky, split by dust
    let pole = normalize(vec3<f32>(0.45, 0.78, -0.43));
    let off = dot(d, pole);
    let near = exp(-off * off * 14.0) * st.space[0].w;
    // uneven, as the sky is: crowded here, nearly empty there
    let crowd = 0.35 + 1.5 * smoothstep(0.3, 0.7, s_fbm(d * 2.3 + vec3<f32>(17.0), 4));
    var light = star_layer(d, 300.0, count * (0.06 + 0.55 * near) * crowd, 0.00035, 1.0) * 0.45;
    light += star_layer(d, 110.0, count * 0.09 * crowd, 0.0008, 41.0) * 0.9;
    light += star_layer(d, 30.0, count * 0.07, 0.0019, 83.0) * 2.2;
    if (near > 0.001) {
        let cloud = s_fbm(d * 7.0 + vec3<f32>(3.0), 5);
        let dust = smoothstep(0.45, 0.68, s_fbm(d * 11.0 + vec3<f32>(29.0), 5)) * exp(-off * off * 60.0);
        light += mix(vec3<f32>(0.14, 0.17, 0.36), vec3<f32>(0.46, 0.3, 0.22), cloud) * near * cloud * cloud * 0.42;
        light *= 1.0 - 0.75 * dust * st.space[0].w;
    }
    return light * st.space[0].y;
}

// The nebula over `behind`: warped noise, two bodies of colour, bright filaments and dark lanes.
fn nebula(d: vec3<f32>, behind: vec3<f32>) -> vec3<f32> {
    let s = st.space[1];
    if (s.x <= 0.0 || s.y <= 0.0) { return behind; }
    let p = d * (1.7 * s.z) + vec3<f32>(s.w * 7.13, s.w * 3.7, s.w * 5.31);
    let warp = vec3<f32>(s_fbm(p * 1.3 + 11.0, 4), s_fbm(p * 1.3 + 23.0, 4), s_fbm(p * 1.3 + 37.0, 4)) - 0.47;
    let w = p + warp * 2.1;
    let density = s_fbm(w, 6);
    let threshold = mix(0.68, 0.28, s.y);
    let body = smoothstep(threshold, threshold + 0.3, density);
    if (body <= 0.0) { return behind; }
    let which = smoothstep(0.35, 0.65, s_fbm(w * 0.7 + 5.0, 4));
    var color = mix(st.space[2].rgb, st.space[3].rgb, which);
    let ridge = pow(1.0 - abs(s_fbm(w * 2.6, 5) * 2.0 - 1.0), 6.0);
    color = color * (0.35 + 1.9 * body * density) + st.space[4].rgb * ridge * body * 1.2;
    let lane = smoothstep(0.5, 0.72, s_fbm(w * 2.1 + 51.0, 5));
    color *= 1.0 - 0.8 * lane;
    return behind * (1.0 - body * lane * 0.85 * s.x) + color * body * s.x;
}

fn galaxy(d: vec3<f32>, behind: vec3<f32>) -> vec3<f32> {
    let dir = st.space[5];
    if (dir.w <= 0.0 || dot(d, dir.xyz) < cos(min(dir.w * 1.8, 1.5))) { return behind; }
    let s = st.space[6];
    let q = space_roll(space_plane(d, dir.xyz, dir.w), s.y);
    let plane = vec2<f32>(q.x, q.y / max(sin(s.x), 0.1));
    let r = length(plane);
    if (r > 1.6) { return behind; }
    let angle = atan2(plane.y, plane.x) + s.z;
    let arms = max(floor(st.space[8].w + 0.5), 1.0);
    let phase = angle * arms - log(r + 0.04) * st.space[7].w * 5.0;
    let turned_plane = vec2<f32>(cos(angle), sin(angle)) * r;
    let clump = s_fbm(vec3<f32>(turned_plane * 7.0, 4.0), 5);
    let fine = s_fbm(vec3<f32>(turned_plane * 24.0, 9.0), 4);
    let arm = pow(0.5 + 0.5 * cos(phase + (clump - 0.5) * 2.5), 3.0);
    let fade = smoothstep(1.5, 0.55, r);
    let core = exp(-r * r * 34.0) * 1.5 + exp(-r * 6.0) * 0.45;
    let disc = (arm * (0.25 + 1.3 * clump * clump) + 0.08) * exp(-r * 1.6) * fade;
    let dust = smoothstep(0.5, 0.75, fine) * arm * smoothstep(0.08, 0.3, r);
    var light = st.space[7].rgb * core + st.space[8].rgb * disc * (1.0 - 0.6 * dust);
    light += mix(st.space[8].rgb, vec3<f32>(1.0, 0.65, 0.75), 0.6) * smoothstep(0.62, 0.8, fine) * arm * fade * 0.5;
    light += vec3<f32>(1.0) * smoothstep(0.72, 0.86, s_noise(vec3<f32>(turned_plane * 90.0, 2.0))) * disc * 1.2;
    return behind * (1.0 - 0.5 * clamp(disc, 0.0, 1.0)) + light * s.w;
}

fn pulsar(d: vec3<f32>, behind: vec3<f32>) -> vec3<f32> {
    let dir = st.space[9];
    // the jets reach far: no disc round it cuts them, they die out on their own
    if (dir.w <= 0.0 || dot(d, dir.xyz) <= 0.0) { return behind; }
    let s = st.space[10];
    let q = space_roll(space_plane(d, dir.xyz, dir.w), s.y);
    let r = length(q);
    // the spin axis (up on the picture, leaning towards the viewer), and the jets turning round it at `s.x` from it
    let lean = st.space[17].x;
    let spin = vec3<f32>(0.0, cos(lean), sin(lean));
    let other = vec3<f32>(0.0, -sin(lean), cos(lean));
    let axis = spin * cos(s.x) + (vec3<f32>(1.0, 0.0, 0.0) * cos(s.z) + other * sin(s.z)) * sin(s.x);
    let flat_axis = axis.xy;
    let reach = max(length(flat_axis), 0.05);
    let along = dot(q, flat_axis) / reach;
    let across = abs(q.x * flat_axis.y - q.y * flat_axis.x) / reach;
    let span = 4.5 * reach * max(st.space[12].w, 0.05);
    let width = 0.035 + abs(along) * 0.085;
    let grain = 0.75 + 0.5 * s_noise(vec3<f32>(along * 3.0, across * 9.0, sin(s.z) * 4.0));
    let beam = exp(-across * across / (width * width)) * exp(-abs(along) / span * 2.2) * smoothstep(span * 1.7, span * 0.5, abs(along)) * grain;
    // a jet that points at the viewer flashes
    let flash = pow(abs(axis.z), 10.0);
    var light = st.space[12].rgb * beam * (1.1 + flash);
    light += st.space[11].rgb * (exp(-r * r * 60.0) * 3.0 + exp(-r * 5.0) * (0.5 + 2.5 * flash));
    // the shells it throws off, going out as it turns
    let ring = abs(fract(r * 1.4 - s.z / 6.2832) - 0.5);
    light += st.space[12].rgb * smoothstep(0.09, 0.0, ring) * exp(-r * 1.3) * smoothstep(0.2, 0.5, r) * 0.22;
    var color = behind + light * s.w * smoothstep(0.0, 0.35, dot(d, dir.xyz));
    // the guide: the axis it spins about, dashed where it points away
    if (st.space[17].y > 0.5) {
        let flat_spin = spin.xy;
        let long = max(length(flat_spin), 0.02);
        let on = dot(q, flat_spin) / long;
        let off = abs(q.x * flat_spin.y - q.y * flat_spin.x) / long;
        let thick = max(sky_pixel / dir.w * 1.3, 0.02);
        var line = smoothstep(thick * 1.6, thick * 0.6, off) * step(abs(on), 3.0 * long);
        if (on * spin.z < 0.0) { line *= step(0.5, fract(on * 5.0)); }
        color = mix(color, vec3<f32>(1.0, 0.6, 0.05), line);
    }
    return color;
}

// The direction the light of the far sky really comes from, seen past the black hole.
fn lensed(d: vec3<f32>) -> vec3<f32> {
    let dir = st.space[13];
    if (dir.w <= 0.0) { return d; }
    let c = dir.xyz;
    let angle = acos(clamp(dot(d, c), -1.0, 1.0));
    if (angle > dir.w * 14.0 || angle < 1e-5) { return d; }
    let einstein = dir.w * 2.1 * sqrt(max(st.space[16].w, 0.0));
    let source = angle - einstein * einstein / angle * smoothstep(dir.w * 14.0, dir.w * 6.0, angle);
    let side = normalize(d - c * dot(d, c));
    return c * cos(source) + side * sin(source);
}

// The gas falling in, at a point of its disc (`r` in shadow radii).
fn accretion(r: f32, angle: f32) -> vec3<f32> {
    let s = st.space[14];
    let turn = angle + s.z + 5.0 / max(r, 1.0);
    let swirl = s_fbm(vec3<f32>(cos(turn) * r * 1.5, sin(turn) * r * 1.5, r * 3.0), 5);
    let streak = s_fbm(vec3<f32>(r * 9.0, cos(turn) * 2.0, sin(turn) * 2.0), 4);
    let fall = smoothstep(1.35, 1.75, r) * smoothstep(4.8, 2.0, r);
    let hot = smoothstep(3.4, 1.4, r);
    let color = mix(st.space[16].rgb, st.space[15].rgb, hot) + vec3<f32>(hot * hot * 0.7);
    return color * fall * (0.2 + 1.7 * swirl * streak) * (0.45 + hot * 1.1);
}

fn black_hole(d: vec3<f32>, behind: vec3<f32>) -> vec3<f32> {
    let dir = st.space[13];
    if (dir.w <= 0.0 || dot(d, dir.xyz) < cos(min(dir.w * 8.0, 1.55))) { return behind; }
    let s = st.space[14];
    let q = space_roll(space_plane(d, dir.xyz, dir.w), s.y);
    let r = length(q);
    let soft = max(sky_pixel / dir.w, 0.004);
    var color = behind * smoothstep(1.0 - soft, 1.0 + soft, r);
    // a soft glow of its hot gas round it all
    color += mix(st.space[16].rgb, st.space[15].rgb, 0.45) * exp(-max(r - 1.0, 0.0) * 0.8) * smoothstep(0.95, 1.3, r) * smoothstep(8.0, 3.5, r) * 0.11 * s.w;
    // the side turning towards the viewer is brighter
    let doppler = 1.0 - 0.55 * clamp(q.x / 3.0, -1.0, 1.0);
    let squash = max(sin(s.x), 0.04);
    let y = q.y / squash;
    let in_plane = length(vec2<f32>(q.x, y));
    // the far side of the disc, bent over and under the shadow by the pull
    let bent = (r - 1.0) * 2.6 + 1.45;
    let arch = smoothstep(1.02, 1.1, r) * smoothstep(2.1, 1.15, r) * (0.3 + 0.7 * smoothstep(-0.2, 0.9, q.y / max(r, 1e-4))) * (1.0 - squash);
    color += accretion(bent, atan2(abs(q.y), q.x)) * arch * doppler * s.w * 1.3;
    // the ring of light held round the shadow
    color += mix(st.space[15].rgb, vec3<f32>(1.0), 0.5) * exp(-pow((r - 1.04) / max(0.025, soft), 2.0)) * s.w * doppler;
    // the disc itself: its far half is behind the shadow, its near half crosses it
    if (q.y < 0.0 || r > 1.0) {
        let gas = accretion(in_plane, atan2(y, q.x)) * doppler * s.w;
        let thick = clamp(max(gas.r, max(gas.g, gas.b)), 0.0, 1.0);
        color = color * (1.0 - thick * 0.85) + gas;
    }
    return color;
}

// How much a sun at `sun` lights the point of normal `n`.
fn lit_by(n: vec3<f32>, sun: vec3<f32>) -> f32 { return smoothstep(-0.04, 0.16, dot(n, sun)); }

// The moon over `behind`, `air` being the sky without anything beyond it. `night` (0 to 1): by day it is a pale shape the air
// shows through, at night it has a halo. Either way it hides the stars behind it.
fn moon(d: vec3<f32>, behind: vec3<f32>, air: vec3<f32>, night: f32) -> vec3<f32> {
    let radius = st.moon[0].w;
    if (radius <= 0.0 || dot(d, st.moon[0].xyz) < 0.3) { return behind; }
    let q = space_plane(d, st.moon[0].xyz, radius);
    let r = length(q);
    let color = st.moon[2].rgb;
    let phase = st.moon[1].x;
    var sky = behind + color * exp(-max(r - 1.0, 0.0) * 1.6) * 0.16 * st.moon[1].w * phase * night * smoothstep(0.9, 1.1, r);
    let edge = max(sky_pixel / radius, 0.01);
    let cover = 1.0 - smoothstep(1.0 - edge, 1.0 + edge, r);
    if (cover <= 0.0) { return sky; }
    let n = vec3<f32>(q, sqrt(max(1.0 - r * r, 0.0)));
    // the light of the sun on it: from the side at a quarter, from behind the viewer when full
    let turn = (1.0 - phase) * PI;
    let lean = space_roll(vec2<f32>(sin(turn), 0.0), st.moon[1].y);
    var sun = vec3<f32>(lean, cos(turn));
    var lit = lit_by(n, sun);
    // or from wherever the suns stand, each lighting its side
    if (st.moon[2].w > 0.5) {
        let c = st.moon[0].xyz;
        let u = normalize(cross(c, vec3<f32>(0.0, 1.0, 0.001)));
        let v = cross(u, c);
        let world = u * n.x + v * n.y - c * n.z;
        let main = normalize(st.sun_dir.xyz);
        // in the frame of the face, for the shadows inside the craters
        sun = vec3<f32>(dot(main, u), dot(main, v), -dot(main, c));
        lit = lit_by(world, main);
        if (st.aerial2.y > 1.5) { lit = 1.0 - (1.0 - lit) * (1.0 - lit_by(world, st.sun2.xyz)); }
        if (st.aerial2.y > 2.5) { lit = 1.0 - (1.0 - lit) * (1.0 - lit_by(world, st.sun3.xyz)); }
    }
    // the ground of a cratered world: broken rims, their shadows, peaks and rays, and dark plains
    let craters = vec4<f32>(st.moon[1].z, 0.55, 0.65, 0.0);
    let ground = cratered_surface(n, vec3<f32>(7.31), 0.5, color * 0.66, color * 0.84, color * 0.38, craters, sun);
    let face = ground.color * (0.85 + 0.15 * n.z);
    // what the sun does not reach is the colour of the air in front of it
    let by_night = air * (1.0 - lit) + face * (lit * 0.9 + 0.012);
    let by_day = air + (sky - behind) + face * lit * 0.4;
    return mix(sky, mix(by_day, by_night, night), cover);
}

fn space_sun(d: vec3<f32>, dir: vec3<f32>, radius: f32, tint: vec3<f32>) -> vec3<f32> {
    if (radius <= 0.0) { return vec3<f32>(0.0); }
    let amount = dot(d, dir);
    if (amount < 0.3) { return vec3<f32>(0.0); }
    let q = space_plane(d, dir, radius);
    let r = length(q);
    let glow = st.misc.x;
    var light = tint * smoothstep(1.06, 0.94, r) * 5.0 + vec3<f32>(smoothstep(0.9, 0.3, r) * 2.0);
    let flame = s_fbm(vec3<f32>(q / max(r, 1e-4) * 6.0, r * 1.5), 4);
    light += tint * (exp(-max(r - 1.0, 0.0) * 2.4) * (0.5 + 1.2 * flame) + exp(-r * 0.45) * 0.14) * glow;
    // four thin spikes, as through a lens
    let spikes = exp(-abs(q.x) * 14.0) * exp(-abs(q.y) * 0.22) + exp(-abs(q.y) * 14.0) * exp(-abs(q.x) * 0.22);
    light += mix(tint, vec3<f32>(1.0), 0.4) * spikes * 0.7 * glow;
    return light;
}

// What space sends onto the model and its reflections: the suns, and the faint light of the nebula.
fn space_light(d: vec3<f32>, sun_dir: vec3<f32>) -> vec3<f32> {
    var light = vec3<f32>(0.006, 0.007, 0.012) + (st.space[2].rgb + st.space[3].rgb) * 0.06 * st.space[1].x * st.space[1].y;
    light += st.sky_sun.rgb * pow(max(dot(d, sun_dir), 0.0), 48.0) * 1.5;
    if (st.aerial2.y > 1.5) { light += st.sun2_color.rgb * pow(max(dot(d, st.sun2.xyz), 0.0), 48.0); }
    if (st.aerial2.y > 2.5) { light += st.sun3_color.rgb * pow(max(dot(d, st.sun3.xyz), 0.0), 48.0); }
    return light;
}

fn space_sky(d: vec3<f32>, sun_dir: vec3<f32>) -> vec3<f32> {
    let far = lensed(d);
    var sky = SPACE_BLACK + stars(far);
    sky = nebula(far, sky);
    sky = galaxy(far, sky);
    sky = pulsar(far, sky);
    sky = black_hole(d, sky);
    sky = moon(d, sky, SPACE_BLACK, 1.0);
    sky += space_sun(d, sun_dir, st.sky_ground.w, st.sky_sun.rgb);
    if (st.aerial2.y > 1.5) { sky += space_sun(d, st.sun2.xyz, st.sun2.w, st.sun2_color.rgb); }
    if (st.aerial2.y > 2.5) { sky += space_sun(d, st.sun3.xyz, st.sun3.w, st.sun3_color.rgb); }
    // the farthest first, so that the first planet is in front; a night side is lost in the black, not in the stars
    sky = neighbour_planet(2, d, SPACE_BLACK, sky, sun_dir);
    sky = neighbour_planet(1, d, SPACE_BLACK, sky, sun_dir);
    return neighbour_planet(0, d, SPACE_BLACK, sky, sun_dir);
}
