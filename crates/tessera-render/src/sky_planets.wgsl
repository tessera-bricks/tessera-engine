// Giant neighbour planets: lit spheres seen from far away, each with the surface of its kind (gas, terrestrial,
// cratered, lava, city, bionic). Kept apart for other skies to share; uses the noise of `sky_aerial.wgsl`.

struct Surface3 {
    color: vec3<f32>,
    glow: vec3<f32>,
};

// The face of a cube a point of the sphere falls on: its two coordinates (-1 to 1) and which face. Grids drawn on it have
// no pinched poles.
fn face_of(p: vec3<f32>) -> vec3<f32> {
    let a = abs(p);
    if (a.x >= a.y && a.x >= a.z) { return vec3<f32>(p.y / a.x, p.z / a.x, select(0.0, 1.0, p.x > 0.0)); }
    if (a.y >= a.z) { return vec3<f32>(p.x / a.y, p.z / a.y, select(2.0, 3.0, p.y > 0.0)); }
    return vec3<f32>(p.x / a.z, p.y / a.z, select(4.0, 5.0, p.z > 0.0));
}

// Distance to the nearest of one point per cell, and that cell's own number.
fn cells(p: vec3<f32>) -> vec2<f32> {
    let i = floor(p);
    let f = fract(p);
    var best = vec2<f32>(8.0, 0.0);
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            for (var z = -1; z <= 1; z++) {
                let o = vec3<f32>(f32(x), f32(y), f32(z));
                let c = i + o;
                let at = o + vec3<f32>(s_hash(c), s_hash(c + 17.3), s_hash(c + 41.7)) - f;
                let d = length(at);
                if (d < best.x) { best = vec2<f32>(d, s_hash(c + 5.1)); }
            }
        }
    }
    return best;
}

fn warped(p: vec3<f32>, amount: f32) -> vec3<f32> {
    let warp = vec3<f32>(s_fbm(p * 2.3, 4), s_fbm(p * 2.3 + vec3<f32>(9.0), 4), s_fbm(p * 2.3 + vec3<f32>(23.0), 4));
    return p + (warp - 0.47) * amount;
}

fn gas_surface(p: vec3<f32>, seed: vec3<f32>, swirl: f32, c0: vec3<f32>, c1: vec3<f32>, c2: vec3<f32>) -> Surface3 {
    let w = warped(p + seed, swirl * 0.34) - seed;
    let stripe = s_fbm(vec3<f32>(w.x * 0.5, w.y * 9.5, w.z * 0.5) + seed, 5);
    var color = mix(c0, c1, smoothstep(0.40, 0.54, stripe));
    color = mix(color, c2, smoothstep(0.52, 0.66, s_fbm(w * 4.7 + seed, 5) * 0.5 + stripe * 0.5));
    // one great storm
    let at = normalize(vec3<f32>(s_hash(seed) - 0.5, -0.32, 0.6));
    let off = (w - at) * vec3<f32>(1.0, 2.2, 1.0);
    let storm = 1.0 - smoothstep(0.10, 0.20, length(off));
    color = mix(color, mix(c2, c1, s_fbm(w * 22.0, 3)), storm * 0.85);
    return Surface3(color * (0.82 + 0.36 * s_fbm(w * 14.0 + seed, 4)), vec3<f32>(0.0));
}

fn terrestrial_surface(p: vec3<f32>, seed: vec3<f32>, swirl: f32, sea: vec3<f32>, land: vec3<f32>, high: vec3<f32>) -> Surface3 {
    let q = warped(p + seed, 0.45);
    let height = s_fbm(q * 2.1, 7);
    var color = mix(sea * 0.6, sea * 1.25, smoothstep(0.38, 0.50, height));
    let dry = smoothstep(0.50, 0.64, height + (s_fbm(q * 7.0, 4) - 0.47) * 0.35);
    color = mix(color, mix(land, high, dry) * (0.75 + 0.55 * s_fbm(q * 11.0, 4)), smoothstep(0.492, 0.506, height));
    color = mix(color, vec3<f32>(0.85, 0.87, 0.9), smoothstep(0.80, 0.88, abs(p.y) + (s_fbm(q * 6.0, 4) - 0.47) * 0.3));
    let c = warped(p * vec3<f32>(1.0, 2.0, 1.0) + seed + 40.0, 0.3 + swirl * 0.7);
    color = mix(color, vec3<f32>(0.9, 0.91, 0.93), smoothstep(0.48, 0.68, s_fbm(c * 3.0, 6)) * 0.85);
    return Surface3(color, vec3<f32>(0.0));
}

// The nearest of one point per cell (moved inside it): x its distance, y the next one's (y - x is 0 on the border between
// two cells), z its own number, and `to` the way from the point to `p`.
struct Cell {
    near: f32,
    next: f32,
    id: f32,
    to: vec3<f32>,
};

fn border_cells(p: vec3<f32>) -> Cell {
    let i = floor(p);
    let f = fract(p);
    var out = Cell(8.0, 8.0, 0.0, vec3<f32>(0.0));
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            for (var z = -1; z <= 1; z++) {
                let o = vec3<f32>(f32(x), f32(y), f32(z));
                let c = i + o;
                let way = f - o - vec3<f32>(s_hash(c), s_hash(c + 17.3), s_hash(c + 41.7));
                let d = length(way);
                if (d < out.near) {
                    out = Cell(d, out.near, s_hash(c + 5.1), way);
                } else if (d < out.next) {
                    out.next = d;
                }
            }
        }
    }
    return out;
}

fn line_at(c: Cell, width: f32) -> f32 {
    return 1.0 - smoothstep(width * 0.4, width, c.next - c.near);
}

// Craters with sharp rims, lit from the side the sun is on (`sun`, in the planet's frame).
fn cratered_surface(p: vec3<f32>, seed: vec3<f32>, swirl: f32, base: vec3<f32>, pale: vec3<f32>, dark: vec3<f32>, craters: vec4<f32>, sun: vec3<f32>) -> Surface3 {
    let q = warped(p + seed, swirl * 0.18);
    var color = mix(base, pale, smoothstep(0.42, 0.62, s_fbm(q * 3.0, 6)));
    color = mix(color, dark, smoothstep(0.50, 0.55, s_fbm(q * 1.6 + 8.0, 5)));
    let amount = craters.x;
    let shape = craters.y;
    let spread = craters.z;
    let flat_sun = normalize(sun - p * dot(sun, p) + vec3<f32>(1e-4));
    for (var i = 0; i < 4; i++) {
        let freq = array<f32, 4>(2.6, 5.5, 11.0, 23.0)[i];
        let c = border_cells(q * freq + vec3<f32>(f32(i) * 13.0));
        if (fract(c.id * 7.13) >= amount) { continue; }
        let radius = mix(0.30, 0.07 + 0.40 * c.id * c.id, spread);
        // a rough crater is out of round
        // every outline is broken: bumps and notches at the crater's own scale, then finer crumbs
        let near_it = c.to / radius + vec3<f32>(c.id * 50.0);
        let bumps = s_fbm(near_it * 2.3, 4) - 0.47;
        let crumbs = s_fbm(near_it * 8.0, 3) - 0.47;
        let d = c.near / radius + bumps * (0.28 + 0.5 * shape) + crumbs * (0.16 + 0.12 * shape);
        if (d > 2.4) { continue; }
        let way = c.to - p * dot(c.to, p);
        let out_dir = way / max(length(way), 1e-4);
        let toward = dot(out_dir, flat_sun);
        let inside = 1.0 - smoothstep(0.96, 1.0, d);
        // the wall on the sun's side is in shadow, the far one catches the light
        let wall = smoothstep(0.35, 0.95, d);
        color = mix(color, color * (0.82 - 0.75 * toward * wall), inside);
        // the raised rim: a hard bright lip, then its own shadow
        // crumbled: wider here, worn away there, grainy
        let wide = 1.08 + bumps * 0.35 + crumbs * 0.25;
        let lip = smoothstep(0.90, 0.95, d) * (1.0 - smoothstep(wide, wide + 0.07, d));
        let worn = smoothstep(0.30, 0.55, s_noise(near_it * 3.1 + 7.0));
        let grain = 0.7 + 0.6 * s_noise(near_it * 14.0);
        color = mix(color, pale * (1.15 + 0.6 * toward) * grain, lip * (0.35 + 0.65 * worn));
        let foot = smoothstep(1.11, 1.15, d) * (1.0 - smoothstep(1.2, 1.38, d));
        color *= 1.0 - foot * 0.45 * (0.6 - 0.4 * toward);
        // a rough one: terraces, a central peak, rays thrown out
        let terrace = (1.0 - smoothstep(0.02, 0.05, abs(d - 0.72))) * smoothstep(0.35, 0.7, shape);
        color *= 1.0 - terrace * 0.35;
        if (i < 2) {
            let peak = (1.0 - smoothstep(0.13, 0.2, d)) * smoothstep(0.4, 0.8, shape);
            color = mix(color, pale * (1.0 + 0.8 * toward), peak);
            let rays = smoothstep(0.55, 0.75, s_noise(out_dir * 9.0 + c.id * 40.0)) * (1.0 - smoothstep(1.2, 2.4, d)) * step(1.12, d);
            color = mix(color, pale * 1.25, rays * smoothstep(0.55, 0.9, shape) * step(0.6, fract(c.id * 3.7)) * 0.8);
        }
    }
    return Surface3(color * (0.82 + 0.36 * s_fbm(q * 24.0, 4)), vec3<f32>(0.0));
}

// A crust broken into plates afloat on fire: wide rifts and fine cracks, seas of lava, the hottest parts yellow.
fn lava_surface(p: vec3<f32>, seed: vec3<f32>, swirl: f32, crust: vec3<f32>, ash: vec3<f32>, fire: vec3<f32>) -> Surface3 {
    let q = warped(p + seed, 0.18 + swirl * 0.45);
    let big = border_cells(q * 3.2);
    let small = border_cells(warped(q, 0.12) * 9.0);
    let activity = smoothstep(0.34, 0.62, s_fbm(q * 2.2 + 3.0, 5));
    let sea = smoothstep(0.585, 0.64, s_fbm(q * 1.5 + 19.0, 5));
    var color = mix(crust, ash, s_fbm(q * 9.0, 5) * 0.8 + big.id * 0.35) * (0.75 + 0.5 * small.id);
    // plates catch the light on one edge
    color *= 0.8 + 0.4 * smoothstep(0.0, 0.35, big.next - big.near);
    let rift = line_at(big, 0.05 + 0.13 * activity);
    let crack = line_at(small, 0.05 + 0.08 * activity) * (0.25 + 0.75 * activity);
    let banks = (1.0 - smoothstep(0.0, 0.35, big.next - big.near)) * activity * 0.35;
    let flow = s_fbm(warped(q * 6.0, 1.4), 5);
    var heat = clamp(max(rift, crack * 0.75) + banks, 0.0, 1.0);
    heat = mix(heat, clamp((flow - 0.28) * 2.2, 0.15, 1.0), sea);
    // the floating crusts in the seas
    heat *= 1.0 - sea * smoothstep(0.62, 0.7, s_fbm(q * 13.0, 4)) * 0.85;
    var glow = mix(fire * vec3<f32>(0.45, 0.12, 0.1), fire, smoothstep(0.2, 0.7, heat)) * smoothstep(0.03, 0.35, heat);
    glow += vec3<f32>(0.55, 0.5, 0.12) * smoothstep(0.78, 1.0, heat) * (0.6 + 0.8 * s_noise(q * 30.0));
    return Surface3(color * (1.0 - heat * 0.7), glow);
}

// A world grown over like ours seen at night: coasts, towns gathered on them, road nets that follow no ruler.
fn city_surface(p: vec3<f32>, seed: vec3<f32>, swirl: f32, nature: vec3<f32>, stone: vec3<f32>, light: vec3<f32>, cover: f32, lights: f32) -> Surface3 {
    let q = warped(p + seed, 0.25 + swirl * 0.4);
    let height = s_fbm(q * 2.0, 7);
    let land = smoothstep(0.425, 0.44, height);
    let coast = 1.0 - smoothstep(0.0, 0.07, abs(height - 0.44));
    let want = s_fbm(q * 4.3 + 11.0, 6) + coast * 0.09;
    let level = mix(0.72, 0.30, cover);
    let town = smoothstep(level, level + 0.10, want) * land;
    let heart = smoothstep(level + 0.07, level + 0.2, want) * land;
    let streets = border_cells(warped(q, 0.07) * 24.0);
    let lanes = border_cells(warped(q, 0.04) * 62.0);
    let highways = border_cells(warped(q, 0.16) * 6.5);
    var color = mix(vec3<f32>(0.012, 0.035, 0.075), vec3<f32>(0.02, 0.09, 0.14), smoothstep(0.32, 0.44, height));
    let country = nature * (0.6 + 0.9 * s_fbm(q * 10.0, 5));
    color = mix(color, country, land);
    let roofs = stone * (0.45 + 1.0 * lanes.id) * (1.0 - 0.45 * max(line_at(streets, 0.09), line_at(lanes, 0.12) * 0.5));
    color = mix(color, roofs, town * (0.55 + 0.45 * heart));
    // lit roads and windows: `lights` of them are on
    let at = p + seed;
    let on_street = step(s_hash(floor(at * 46.0)), lights);
    let on_lane = step(s_hash(floor(at * 100.0) + 3.0), lights);
    let windows = step(1.0 - lights * 0.5, s_hash(floor(at * 130.0) + 9.0));
    var lit = line_at(streets, 0.11) * on_street * town + line_at(lanes, 0.14) * on_lane * heart * 0.75;
    lit += windows * town * 0.45 + heart * heart * lights * 0.3;
    lit += line_at(highways, 0.035) * land * step(0.12, s_noise(q * 14.0)) * lights * (0.25 + 0.5 * town);
    let tint = mix(light, vec3<f32>(0.75, 0.85, 1.0), step(0.9, lanes.id) * 0.6);
    return Surface3(color, tint * min(lit, 1.4));
}

// One facet of a regular tiling of the sphere: `edge` is the distance to its border and `middle` the way from its centre
// (both about 1 for a facet's width), `id` tells it from the others.
struct Facet {
    edge: f32,
    middle: f32,
    id: vec3<f32>,
};

// The corner `k` of an icosahedron.
fn ico(k: i32) -> vec3<f32> {
    let a = 0.525731;
    let b = 0.850651;
    let two = vec2<f32>(select(-a, a, (k & 1) == 0), select(-b, b, (k & 2) == 0));
    switch k / 4 {
        case 0: { return vec3<f32>(0.0, two.x, two.y); }
        case 1: { return vec3<f32>(two.x, two.y, 0.0); }
        default: { return vec3<f32>(two.y, 0.0, two.x); }
    }
}

fn tag(d: vec3<f32>) -> vec3<f32> {
    return floor(d * 61.0 + 0.37);
}

// The geodesic dome: each face of an icosahedron cut in `n` along its sides. Triangles (2), hexagons round the corners
// of the net (1, with the twelve pentagons a sphere asks for), or both, hexagons with triangles between (4).
fn dome_facet(p: vec3<f32>, n: f32, shape: i32) -> Facet {
    // the face that holds p is made of the three corners nearest to it
    var best = vec3<f32>(-2.0);
    var at = vec3<i32>(0);
    for (var k = 0; k < 12; k++) {
        let d = dot(p, ico(k));
        if (d > best.x) { best = vec3<f32>(d, best.x, best.y); at = vec3<i32>(k, at.x, at.y); }
        else if (d > best.y) { best = vec3<f32>(best.x, d, best.y); at = vec3<i32>(at.x, k, at.y); }
        else if (d > best.z) { best.z = d; at.z = k; }
    }
    let a = ico(at.x);
    let b = ico(at.y);
    let c = ico(at.z);
    var w = vec3<f32>(dot(p, cross(b, c)), dot(p, cross(c, a)), dot(p, cross(a, b)));
    w /= w.x + w.y + w.z;
    let g = w * n;
    let base = floor(g);
    let f = g - base;
    let up = f.x + f.y + f.z < 1.5;
    // the corners of the small triangle round p, and p's share of each
    var share = f;
    var c0 = base + vec3<f32>(1.0, 0.0, 0.0);
    var c1 = base + vec3<f32>(0.0, 1.0, 0.0);
    var c2 = base + vec3<f32>(0.0, 0.0, 1.0);
    if (!up) {
        share = 1.0 - f;
        c0 = base + vec3<f32>(0.0, 1.0, 1.0);
        c1 = base + vec3<f32>(1.0, 0.0, 1.0);
        c2 = base + vec3<f32>(1.0, 1.0, 0.0);
    }
    let d0 = normalize(a * c0.x + b * c0.y + c * c0.z);
    let d1 = normalize(a * c1.x + b * c1.y + c * c1.z);
    let d2 = normalize(a * c2.x + b * c2.y + c * c2.z);
    let middle = normalize(d0 + d1 + d2);
    if (shape == 2) {
        let edge = min(share.x, min(share.y, share.z));
        return Facet(edge * 0.87, 0.333 - edge, tag(middle));
    }
    var near = d0;
    var other = d1;
    var third = d2;
    var most = share.x;
    if (share.y > most) { near = d1; other = d0; most = share.y; }
    if (share.z > most) { near = d2; other = d0; third = d1; most = share.z; }
    let step_width = 1.2 / n;
    if (shape == 4) {
        // the hexagons reach half way to their neighbours, the triangles fill what is left
        if (most > 0.5) { return Facet((most - 0.5) * 0.87, 1.0 - most, tag(near)); }
        return Facet((0.5 - most) * 0.87, most - 0.333, tag(middle) + 200.0);
    }
    let e1 = dot(near + other, near - other) * 0.5 - dot(p, near - other);
    let e2 = dot(near + third, near - third) * 0.5 - dot(p, near - third);
    let edge = min(-e1 / length(near - other), -e2 / length(near - third));
    return Facet(edge / step_width, length(p - near) / step_width, tag(near));
}

// Pentagons all alike (the Cairo tiling): the cells nearest to the points of a snubbed square net, laid on the faces of a
// cube so that each edge of the cube is one of its mirrors.
fn pentagon_facet(p: vec3<f32>) -> Facet {
    let f = face_of(p);
    let uv = atan(f.xy) * 1.27324;
    let g = vec2<f32>(uv.x - uv.y, uv.x + uv.y) * 1.5 + vec2<f32>(0.5, 1.5);
    let cell = round(g);
    var near = vec2<f32>(100.0);
    var id = vec2<f32>(0.0);
    var reach = 100.0;
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            let k = cell + vec2<f32>(f32(x), f32(y));
            let odd = abs(k) % vec2<f32>(2.0);
            let seat = k + 0.134 * vec2<f32>(1.0 - 2.0 * odd.y, 2.0 * odd.x - 1.0);
            if (distance(g, seat) < distance(g, near)) { near = seat; id = k; }
        }
    }
    for (var x = -2; x <= 2; x++) {
        for (var y = -2; y <= 2; y++) {
            let k = cell + vec2<f32>(f32(x), f32(y));
            let odd = abs(k) % vec2<f32>(2.0);
            let seat = k + 0.134 * vec2<f32>(1.0 - 2.0 * odd.y, 2.0 * odd.x - 1.0);
            let apart = seat - near;
            if (dot(apart, apart) > 0.01) { reach = min(reach, dot((seat + near) * 0.5 - g, normalize(apart))); }
        }
    }
    let at = (near - vec2<f32>(0.5, 1.5)) / 1.5;
    var on_face = vec2<f32>(at.x + at.y, at.y - at.x) * 0.5;
    // the two halves of a facet on an edge take the number of the point of the edge between them
    on_face = select(on_face, sign(on_face), abs(on_face) > vec2<f32>(0.82));
    let seat = tan(on_face * 0.785398);
    var centre = vec3<f32>(select(-1.0, 1.0, f.z % 2.0 > 0.5), seat);
    if (f.z > 1.5) { centre = vec3<f32>(seat.x, centre.x, seat.y); }
    if (f.z > 3.5) { centre = vec3<f32>(seat, select(-1.0, 1.0, f.z > 4.5)); }
    return Facet(reach, distance(g, near), tag(normalize(centre)));
}

// A world grown into crystal: facets all of one size on a regular net (hexagons, pentagons, triangles, squares, or
// hexagons and triangles together), each cut a little its own way, light living in the seams and inside some.
fn crystal_surface(p: vec3<f32>, seed: vec3<f32>, swirl: f32, deep: vec3<f32>, ice: vec3<f32>, light: vec3<f32>, facets: f32, lights: f32, sun: vec3<f32>) -> Surface3 {
    var cell: Facet;
    switch i32(facets + 0.5) {
        case 1: { cell = pentagon_facet(p); }
        case 2: { cell = dome_facet(p, 4.0, 2); }
        case 3: {
            let f = face_of(p);
            let g = atan(f.xy) * 1.27324 * 6.0;
            let in_it = fract(g) - 0.5;
            cell = Facet(0.5 - max(abs(in_it.x), abs(in_it.y)), length(in_it), vec3<f32>(floor(g), f.z));
        }
        case 4: { cell = dome_facet(p, 4.0, 4); }
        default: { cell = dome_facet(p, 5.0, 1); }
    }
    let h = s_hash(cell.id + seed);
    let jitter = vec3<f32>(s_hash(cell.id + seed + 3.0), s_hash(cell.id + seed + 5.0), s_hash(cell.id + seed + 7.0)) - 0.5;
    let n = normalize(p + jitter * (0.2 + swirl * 0.7));
    let facing = max(dot(n, sun), 0.0);
    var color = mix(deep, ice, 0.3 + 0.45 * h) * (0.4 + 0.85 * facing);
    color += mix(ice, vec3<f32>(1.0), 0.6) * pow(facing, 14.0) * 0.6;
    // a cut gem: a flat table inside a bevel, the same on every facet
    let table = smoothstep(0.17, 0.2, cell.edge);
    color *= mix(0.82 + 0.3 * smoothstep(0.0, 0.18, cell.edge), 1.08, table);
    color = mix(color, ice * 1.15, (1.0 - smoothstep(0.02, 0.05, cell.edge)) * 0.7);
    let seam = 1.0 - smoothstep(0.02, 0.05, cell.edge);
    var glow = light * seam * lights * 0.8;
    let inner = step(1.0 - lights * 0.2, s_hash(cell.id + seed + 23.0));
    glow += light * inner * (0.3 + 0.7 * table);
    return Surface3(color, min(glow, vec3<f32>(1.4)));
}

// A machine the size of a world: armour in layers, breaches onto a burning lattice, right-angled circuits, cables grown
// like veins, and reactors. Two neons: the chosen one and its turn.
fn bionic_surface(p: vec3<f32>, seed: vec3<f32>, swirl: f32, dark: vec3<f32>, plate: vec3<f32>, power: vec3<f32>, lights: f32) -> Surface3 {
    let neon = power.brg * vec3<f32>(1.0, 0.35, 1.0) + vec3<f32>(0.25, 0.0, 0.05);
    let f = face_of(p);
    var color = dark;
    var seam = 0.0;
    // armour: slabs of unequal sizes, each at its own height
    for (var i = 0; i < 3; i++) {
        let n = array<f32, 3>(3.0, 8.0, 22.0)[i];
        let g = (f.xy + 1.0) * 0.5 * n * vec2<f32>(1.0, select(1.0, 2.0, i == 1));
        let shift = vec2<f32>(s_hash(vec3<f32>(floor(g.y), f.z, f32(i)) + seed), 0.0);
        let h = s_hash(vec3<f32>(floor(g + shift), f.z + f32(i) * 11.0) + seed);
        color = mix(color, mix(dark * 0.5, plate * 1.3, h * h), array<f32, 3>(0.65, 0.5, 0.35)[i]);
        let in_slab = fract(g + shift);
        seam = max(seam, (1.0 - smoothstep(0.02, 0.06, min(in_slab.x, in_slab.y))) * array<f32, 3>(1.0, 0.8, 0.45)[i]);
        color *= 1.0 + 0.35 * (1.0 - smoothstep(0.05, 0.14, 1.0 - max(in_slab.x, in_slab.y))) * array<f32, 3>(1.0, 0.7, 0.4)[i];
    }
    color *= 1.0 - seam * 0.75;
    var glow = vec3<f32>(0.0);
    // circuits: pieces of a fine grid, only some of them laid
    let g = (f.xy + 1.0) * 24.0;
    let id = vec3<f32>(floor(g), f.z + 29.0) + seed;
    let k = s_hash(id);
    let u = fract(g) - 0.5;
    var trace = 0.0;
    if (k < 0.16) { trace = 1.0 - smoothstep(0.05, 0.11, abs(u.x)); }
    else if (k < 0.32) { trace = 1.0 - smoothstep(0.05, 0.11, abs(u.y)); }
    else if (k < 0.40) { trace = (1.0 - smoothstep(0.05, 0.11, min(abs(u.x), abs(u.y)))) * step(0.0, u.x) * step(0.0, u.y) + (1.0 - smoothstep(0.12, 0.18, length(u))); }
    let zone = smoothstep(0.45, 0.55, s_fbm(p * 3.0 + seed, 4));
    glow += mix(power, neon, step(0.62, s_noise(p * 2.0 + seed))) * trace * zone * step(s_hash(id + 2.0), lights);
    // cables: dark pipes winding over the armour, with pulses along them
    let w = warped(p + seed, 0.5 + swirl);
    let vein = 1.0 - abs(s_fbm(w * 3.4, 4) * 2.0 - 1.0);
    let pipe = smoothstep(0.88, 0.93, vein);
    color = mix(color, dark * 0.25 + plate * 0.55 * smoothstep(0.93, 1.0, vein), pipe);
    glow *= 1.0 - pipe;
    glow += neon * pipe * smoothstep(0.76, 0.84, s_noise(w * 26.0)) * smoothstep(0.95, 0.99, vein) * lights * 1.3;
    // breaches: the armour is torn open on a lattice of hexagons lit from deep inside
    let breach = smoothstep(0.60, 0.63, s_fbm(warped(p + seed, 0.35) * 2.1 + 51.0, 5));
    let h = vec2<f32>(f.x * 34.0, f.y * 34.0 * 1.1547);
    let row = floor(h.y);
    let hex = fract(vec2<f32>(h.x + 0.5 * (row - 2.0 * floor(row * 0.5)), h.y)) - 0.5;
    let wall = smoothstep(0.30, 0.42, max(abs(hex.x), abs(hex.x) * 0.5 + abs(hex.y) * 0.866));
    let depth = s_fbm(p * 9.0 + seed, 4);
    color = mix(color, mix(dark * 0.15, plate * 0.7, wall), breach);
    glow = mix(glow, mix(neon, power, smoothstep(0.40, 0.56, depth)) * (1.0 - wall) * smoothstep(0.28, 0.6, depth) * (0.35 + lights), breach);
    // the lip of each breach
    let lip = breach * (1.0 - smoothstep(0.62, 0.66, s_fbm(warped(p + seed, 0.35) * 2.1 + 51.0, 5)));
    color = mix(color, plate * 1.6, lip);
    // reactors: rings in segments round a bright eye
    let c = border_cells(p * 2.3 + seed);
    if (c.id > 0.72) {
        let t1 = normalize(cross(p, vec3<f32>(0.0, 1.0, 0.02)));
        let a = atan2(dot(c.to, t1), dot(c.to, cross(p, t1)));
        let d = c.near;
        let size = 1.0 - smoothstep(0.33, 0.34, d);
        color = mix(color, dark * 0.35 + plate * step(0.5, fract(d * 22.0)) * 0.6, size);
        glow *= 1.0 - size;
        let outer = (1.0 - smoothstep(0.012, 0.022, abs(d - 0.29))) * step(0.25, fract(a * 2.8648));
        let inner = (1.0 - smoothstep(0.008, 0.016, abs(d - 0.17))) * step(0.5, fract(a * 1.2732 + 0.2));
        let spoke = size * step(0.08, d) * (1.0 - step(0.17, d)) * (1.0 - smoothstep(0.02, 0.05, abs(fract(a * 0.9549) - 0.5)));
        glow += power * (outer + spoke * 0.8) + neon * inner + mix(power, vec3<f32>(1.0), 0.6) * (1.0 - smoothstep(0.045, 0.07, d)) * (0.5 + lights);
    }
    // the trench round the middle
    let trench = 1.0 - smoothstep(0.02, 0.032, abs(p.y));
    color = mix(color, dark * 0.2, trench);
    glow = mix(glow, neon * step(1.0 - lights, s_hash(vec3<f32>(floor(atan2(p.z, p.x) * 60.0), 3.0, 1.0))) * step(abs(p.y), 0.009), trench);
    return Surface3(color * (0.85 + 0.3 * s_fbm(p * 34.0 + seed, 3)), glow);
}

// A point of a ring of stations: `along` counts its sections (the whole part names one), `across` goes from -1 (inner
// edge) to 1. The colour comes multiplied by its cover (0: open space).
fn station(i: i32, style: i32, along: f32, across: f32, count: f32, sun: f32) -> vec4<f32> {
    let id = floor(along) % count;
    let u = fract(along) - 0.5;
    let v = across;
    let seed = st.planets[i].colors[0].w;
    let h = s_hash(vec3<f32>(id, seed, 3.0));
    let dark = st.planets[i].colors[0].rgb;
    let metal = mix(st.planets[i].colors[1].rgb, vec3<f32>(0.72, 0.75, 0.8), 0.35);
    let light = st.planets[i].colors[2].rgb;
    let lights = 0.35 + st.planets[i].colors[1].w;
    let shine = 0.35 + 0.75 * sun;
    var color = vec3<f32>(0.0);
    var solid = false;
    if (style == 1) {
        // rails: three tracks, ties, and trains of light
        let track = min(abs(v), abs(abs(v) - 0.72));
        if (abs(u) < 0.035 && abs(v) < 0.86) { color = dark * 0.8 * shine; solid = true; }
        if (track < 0.11) { color = metal * shine * (1.0 - track * 3.0); solid = true; }
        let lane = select(1.0, 0.0, abs(v) < 0.3) + select(0.0, 1.0, v > 0.3);
        let train = step(0.72, s_hash(vec3<f32>(floor(along * 0.34 + lane * 2.3), lane, seed)));
        if (track < 0.045 && train > 0.5) { color = light * min(lights, 1.2); solid = true; }
    } else if (style == 2) {
        // solar panels on a spine
        if (abs(v) < 0.09) { color = metal * shine; solid = true; }
        if (abs(u) < 0.03) { color = metal * 0.8 * shine; solid = true; }
        if (abs(u) < 0.42 && abs(v) > 0.2 && abs(v) < 0.96) {
            let cell = vec2<f32>(fract(u * 4.8), fract(v * 5.2));
            let wire = min(min(cell.x, 1.0 - cell.x), min(cell.y, 1.0 - cell.y));
            let glint = pow(max(1.0 - abs(u + v * 0.3 - 0.1), 0.0), 8.0) * sun;
            color = mix(vec3<f32>(0.04, 0.09, 0.24) + dark * 0.4, vec3<f32>(0.35, 0.55, 0.85), glint) * (0.6 + 0.6 * sun);
            if (wire < 0.09 || abs(u) > 0.39 || abs(v) > 0.92) { color = metal * 0.9 * shine; }
            solid = true;
        }
    } else if (style == 3) {
        // round modules on a tube
        if (abs(v) < 0.13) { color = metal * 0.7 * shine * (1.0 - abs(v) * 3.0); solid = true; }
        let size = 0.55 + 0.4 * step(0.6, h);
        let p = vec2<f32>(u * 2.3, v) / size;
        let r = length(p);
        if (r < 1.0) {
            let round = sqrt(1.0 - r * r);
            color = metal * (0.25 + 0.85 * round) * shine;
            if (abs(p.y) < 0.11 && fract(p.x * 3.5) < 0.6) { color = light * min(lights, 1.2); }
            if (abs(r - 0.86) < 0.05) { color *= 0.55; }
            solid = true;
        }
    } else if (style == 4) {
        // an open truss with lamps at its knots
        let rail = abs(abs(v) - 0.86);
        let zig = abs(v - (abs(u) * 4.0 - 1.0) * 0.82);
        if (zig < 0.12 && abs(v) < 0.9) { color = metal * 0.75 * shine; solid = true; }
        if (abs(u) > 0.46 && abs(v) < 0.86) { color = metal * 0.85 * shine; solid = true; }
        if (rail < 0.11) { color = metal * shine * (1.0 - rail * 3.0); solid = true; }
        if (length(vec2<f32>((abs(u) - 0.5) * 2.0, abs(v) - 0.86)) < 0.14) { color = light * min(lights, 1.2); solid = true; }
    } else {
        // docks: blocks of several sizes between two rails, their windows lit
        if (abs(abs(v) - 0.9) < 0.07 || abs(v) < 0.06) { color = metal * 0.8 * shine; solid = true; }
        if (abs(u) < 0.05 && abs(v) < 0.9) { color = metal * 0.6 * shine; solid = true; }
        let wide = 0.26 + 0.17 * step(0.45, h);
        let tall = 0.38 + 0.44 * s_hash(vec3<f32>(id, seed, 8.0));
        let edge = max(abs(u) - wide, abs(v) - tall);
        if (edge < 0.0) {
            color = mix(metal, dark * 1.6, step(0.75, s_hash(vec3<f32>(id, seed, 11.0)))) * shine;
            // a bevel, lit from one side
            color *= 1.0 + 0.3 * smoothstep(-0.09, 0.0, u - wide + 0.09) - 0.35 * smoothstep(-0.09, 0.0, -u - wide + 0.09);
            let row = abs(fract(v * 2.6) - 0.5);
            let pane = fract(u * 11.0);
            if (row < 0.13 && pane > 0.3 && edge < -0.07 && s_hash(vec3<f32>(floor(u * 11.0), floor(v * 2.6), id + seed)) < lights * 0.7) { color = light * 1.15; }
            solid = true;
        }
    }
    if (!solid) { return vec4<f32>(0.0); }
    return vec4<f32>(color, 1.0);
}

// The ring round planet `i` at `q` (planet radii, in the disc): colour and how much of the pixel it covers. It is a flat
// band seen at an angle, given some depth; the half behind is hidden by the planet.
// How near the viewer the body drawn at this pixel is (planet radii, 0 at its centre): a ring behind it is hidden.
var<private> body_depth: f32;

fn orbit_ring(i: i32, q: vec2<f32>, sun_dir_lit: f32) -> vec4<f32> {
    let ring = st.planets[i].ring;
    if (ring.x < 0.5) { return vec4<f32>(0.0); }
    let tilt = st.planets[i].ring_lean.x;
    let lean = st.planets[i].ring_lean.y;
    let t = vec2<f32>(q.x * cos(lean) + q.y * sin(lean), q.y * cos(lean) - q.x * sin(lean));
    let squash = max(sin(tilt), 0.02);
    // a drawn-out rock takes a wider ring
    let wider = 1.0 + 0.35 * st.planets[i].gem.z;
    let radius = ring.y * wider;
    let half = ring.z * wider * 0.5;
    var at = vec2<f32>(0.0);
    var cover = 0.0;
    // the depth: every height of the band falls on the pixel at once, so the radii it sees form a range; the near half
    // first, then the far one (hidden behind the planet)
    let rise = ring.w * cos(tilt) * 0.5;
    let low = (t.y - rise) / squash;
    let high = (t.y + rise) / squash;
    for (var k = 0; k < 2; k++) {
        let near_y = select(max(low, 0.0), low, k == 0);
        let far_y = select(high, min(high, 0.0), k == 0);
        if (far_y < near_y) { continue; }
        let least = select(min(abs(near_y), abs(far_y)), 0.0, near_y <= 0.0 && far_y >= 0.0);
        let inner = max(length(vec2<f32>(t.x, least)), radius - half);
        let outer = min(length(vec2<f32>(t.x, max(abs(near_y), abs(far_y)))), radius + half);
        let c = smoothstep(-0.008, 0.008, outer - inner);
        let r = (inner + outer) * 0.5;
        let here = vec2<f32>(t.x, sqrt(max(r * r - t.x * t.x, 0.0)) * select(1.0, -1.0, k == 0));
        // behind the body there
        if (-here.y * cos(tilt) < body_depth) { continue; }
        if (c > cover) {
            cover = c;
            at = here;
        }
    }
    if (cover <= 0.0) { return vec4<f32>(0.0); }
    let d = (length(at) - radius) / max(half, 0.001);
    let a = atan2(at.y, at.x);
    let c1 = st.planets[i].colors[1].rgb;
    let c2 = st.planets[i].colors[2].rgb;
    let seed = st.planets[i].colors[0].w;
    if (ring.x < 1.5) {
        // dust: ringlets of many densities, and a gap or two
        let fine = s_noise(vec3<f32>(d * 9.0, seed, 1.0));
        let finer = s_noise(vec3<f32>(d * 31.0, seed, 7.0));
        let density = clamp(fine * 0.8 + finer * 0.6 - 0.15, 0.0, 1.0) * smoothstep(0.03, 0.09, abs(d - 0.25 * s_hash(vec3<f32>(seed))));
        let color = mix(c2, c1, finer) * (0.55 + 0.6 * sun_dir_lit);
        return vec4<f32>(color, cover * density * 0.95);
    }
    // stations: several looks a pixel, averaged, so that their fine work does not break up
    let pixel = sky_pixel / max(sin(st.planets[i].dir.w), 1e-3);
    let style = i32(st.planets[i].burst.w + 0.5);
    let count = max(floor(6.2832 * radius / max(half * 1.5, 0.05)), 8.0);
    var sum = vec4<f32>(0.0);
    for (var x = 0; x < 3; x++) {
        for (var y = 0; y < 3; y++) {
            let off = (vec2<f32>(f32(x), f32(y)) - 1.0) * pixel / 3.0;
            let moved = vec2<f32>(off.x * cos(lean) + off.y * sin(lean), (off.y * cos(lean) - off.x * sin(lean)) / max(squash, 0.12));
            let here = at + moved;
            let across = d + (length(here) - length(at)) / max(half, 0.001);
            if (abs(across) > 1.0) { continue; }
            let turns = atan2(here.y, here.x) / 6.2832 + 0.5;
            sum += station(i, style, turns * count, across, count, sun_dir_lit);
        }
    }
    sum /= 9.0;
    if (sum.a <= 0.0) { return vec4<f32>(0.0); }
    return vec4<f32>(sum.rgb / sum.a, sum.a);
}

// The planet's own axes: its axis (leant on the picture and towards the viewer) and two across it, after its turn.
struct PlanetFrame {
    u: vec3<f32>, // right on the picture
    v: vec3<f32>, // up
    c: vec3<f32>, // away from the viewer
    side: vec3<f32>,
    axis: vec3<f32>,
    front: vec3<f32>,
    turn: f32,
};

fn planet_frame(i: i32) -> PlanetFrame {
    let c = st.planets[i].dir.xyz;
    let u = normalize(cross(c, vec3<f32>(0.0, 1.0, 0.001)));
    let v = cross(u, c);
    let tilt = st.planets[i].ring_lean.z;
    let roll = st.planets[i].ring_lean.w;
    let axis = (u * sin(roll) + v * cos(roll)) * cos(tilt) - c * sin(tilt);
    let side = v * sin(roll) - u * cos(roll);
    return PlanetFrame(u, v, c, side, axis, cross(side, axis), st.planets[i].look.z);
}

fn to_planet(f: PlanetFrame, w: vec3<f32>) -> vec3<f32> {
    return turned(vec3<f32>(dot(w, f.side), dot(w, f.axis), dot(w, f.front)), f.turn);
}

fn from_planet(f: PlanetFrame, p: vec3<f32>) -> vec3<f32> {
    let l = turned(p, -f.turn);
    return f.side * l.x + f.axis * l.y + f.front * l.z;
}

fn planet_surface(i: i32, p: vec3<f32>, local_sun: vec3<f32>) -> Surface3 {
    let look = st.planets[i].look;
    let c0 = st.planets[i].colors[0].rgb;
    let c1 = st.planets[i].colors[1].rgb;
    let c2 = st.planets[i].colors[2].rgb;
    let seed = vec3<f32>(st.planets[i].colors[0].w * 7.31);
    let lights = st.planets[i].colors[1].w;
    let cover = st.planets[i].colors[2].w;
    switch i32(look.x + 0.5) {
        case 1: { return terrestrial_surface(p, seed, look.y, c0, c1, c2); }
        case 2: { return cratered_surface(p, seed, look.y, c0, c1, c2, st.planets[i].craters, local_sun); }
        case 3: { return lava_surface(p, seed, look.y, c0, c1, c2); }
        case 4: { return city_surface(p, seed, look.y, c0, c1, c2, cover, lights); }
        case 5: { return bionic_surface(p, seed, look.y, c0, c1, c2, lights); }
        case 7: { return crystal_surface(p, seed, look.y, c0, c1, c2, 2.0, lights, local_sun); }
        case 6: { return crystal_surface(p, seed, look.y, c0, c1, c2, st.planets[i].craters.w, lights, local_sun); }
        default: { return gas_surface(p, seed, look.y, c0, c1, c2); }
    }
}

// The colour of a point of the planet seen over the sky: `n` its normal, `z` how much it faces the viewer.
fn planet_light(s: Surface3, n: vec3<f32>, z: f32, clear: vec3<f32>, sun_dir: vec3<f32>, rim_color: vec3<f32>, night: f32, haze: f32) -> vec3<f32> {
    let lit = smoothstep(-0.12, 0.75, dot(n, sun_dir));
    var color = s.color * (0.07 + 1.02 * lit) * (0.55 + 0.45 * z) + rim_color * pow(1.0 - z, 3.0) * lit * 0.9;
    // a dark side is lost in the sky (less so on a world with lights of its own), and the air in front fades the whole
    let seen = (night + (1.0 - night) * lit) * (1.0 - haze * 0.75);
    color = mix(clear, color + clear * (0.25 * haze), seen);
    let glow = s.glow * (1.0 - 0.6 * lit) * (1.0 - haze * 0.5);
    return color * (1.0 - 0.85 * clamp(max(glow.r, max(glow.g, glow.b)), 0.0, 1.0)) + glow;
}

// The middle of piece `j` of an exploded planet, on the unit sphere.
fn piece_at(j: i32, count: f32, seed: f32) -> vec3<f32> {
    let y = 1.0 - (f32(j) + 0.5) * 2.0 / count;
    let a = f32(j) * 2.39996 + seed;
    let jitter = vec3<f32>(s_hash(vec3<f32>(f32(j), seed, 1.0)), s_hash(vec3<f32>(f32(j), seed, 2.0)), s_hash(vec3<f32>(f32(j), seed, 3.0))) - 0.5;
    return normalize(vec3<f32>(cos(a) * sqrt(1.0 - y * y), y, sin(a) * sqrt(1.0 - y * y)) + jitter * 1.6 / sqrt(count));
}

fn spun(v: vec3<f32>, k: vec3<f32>, a: f32) -> vec3<f32> {
    return v * cos(a) + cross(k, v) * sin(a) + k * dot(k, v) * (1.0 - cos(a));
}

// How an asteroid is drawn out, in the planet's frame (1 on every axis for a globe).
fn planet_stretch(i: i32) -> vec3<f32> {
    let seed = st.planets[i].colors[0].w * 7.31;
    let pull = vec3<f32>(1.30, 0.74, 0.92) + (vec3<f32>(s_hash(vec3<f32>(seed, 1.0, 2.0)), s_hash(vec3<f32>(seed, 3.0, 4.0)), s_hash(vec3<f32>(seed, 5.0, 6.0))) - 0.5) * 0.25;
    return mix(vec3<f32>(1.0), pull, st.planets[i].gem.z);
}

// The radius of an asteroid towards `u`: broad lumps, rough ground and a few great hollows.
fn rock_radius(u: vec3<f32>, seed: f32, amount: f32) -> f32 {
    var r = 1.0 + (s_fbm(u * 1.7 + seed, 4) - 0.47) * 0.95 + (s_noise(u * 4.3 + seed) - 0.5) * 0.16 + (s_noise(u * 11.0 + seed) - 0.5) * 0.05;
    for (var k = 0; k < 5; k++) {
        let at = piece_at(k, 5.0, seed + 41.0);
        let wide = 0.16 + 0.3 * s_hash(vec3<f32>(f32(k), seed, 21.0));
        let inside = max(0.0, 1.0 - (1.0 - dot(u, at)) / wide);
        r -= 0.2 * inside * inside * (3.0 - 2.0 * inside);
    }
    return mix(1.0, r, amount);
}

fn rock_field(x: vec3<f32>, seed: f32, amount: f32) -> f32 {
    let len = length(x);
    return len - rock_radius(x / max(len, 1e-4), seed, amount);
}

fn rock_slope(x: vec3<f32>, seed: f32, amount: f32) -> vec3<f32> {
    let e = vec2<f32>(0.012, 0.0);
    return vec3<f32>(
        rock_field(x + e.xyy, seed, amount) - rock_field(x - e.xyy, seed, amount),
        rock_field(x + e.yxy, seed, amount) - rock_field(x - e.yxy, seed, amount),
        rock_field(x + e.yyx, seed, amount) - rock_field(x - e.yyx, seed, amount));
}

// A planet that is not round, walked towards until the ray is inside it.
fn rock_planet(i: i32, q: vec2<f32>, frame: PlanetFrame, clear: vec3<f32>, behind: vec3<f32>, sun_dir: vec3<f32>) -> vec3<f32> {
    let seed = st.planets[i].colors[0].w * 7.31;
    let amount = st.planets[i].gem.z;
    let stretch = planet_stretch(i);
    let origin = to_planet(frame, frame.u * q.x + frame.v * q.y - frame.c * 4.0) / stretch;
    let ray = to_planet(frame, frame.c) / stretch;
    let most = 1.0 + 0.5 * amount;
    let a = dot(ray, ray);
    let b = dot(origin, ray);
    let disc = b * b - a * (dot(origin, origin) - most * most);
    if (disc <= 0.0) { return behind; }
    var t = (-b - sqrt(disc)) / a;
    let step_len = 2.0 * sqrt(disc) / a / 56.0;
    var outside = t;
    var found = false;
    for (var k = 0; k < 56; k++) {
        t += step_len;
        if (rock_field(origin + ray * t, seed, amount) < 0.0) { found = true; break; }
        outside = t;
    }
    if (!found) { return behind; }
    for (var k = 0; k < 6; k++) {
        let mid = (outside + t) * 0.5;
        if (rock_field(origin + ray * mid, seed, amount) < 0.0) { t = mid; } else { outside = mid; }
    }
    let x = origin + ray * t;
    body_depth = 4.0 - t;
    let slope = rock_slope(x, seed, amount);
    let n = from_planet(frame, normalize(slope / stretch));
    let z = clamp(dot(n, -frame.c), 0.0, 1.0);
    var s = planet_surface(i, normalize(x), to_planet(frame, sun_dir));
    // the hollows gather shade
    s.color *= mix(1.0, smoothstep(0.62, 1.08, length(x)) * 0.5 + 0.6, amount);
    return planet_light(s, n, z, clear, sun_dir, vec3<f32>(0.0), 0.93, st.planets[i].look.w);
}

// A planet blown apart, seen at `q` (planet radii): its pieces are the parts of a shell nearest to their middle, each
// thrown out and tumbling; their broken faces show the hot inside, round a core, among rubble.
fn exploded_planet(i: i32, q: vec2<f32>, frame: PlanetFrame, clear: vec3<f32>, behind: vec3<f32>, sun_dir: vec3<f32>, rim_color: vec3<f32>) -> vec3<f32> {
    let kind = i32(st.planets[i].look.x + 0.5);
    let haze = st.planets[i].look.w;
    let amount = st.planets[i].burst.x;
    let count = st.planets[i].burst.y;
    let seed = st.planets[i].colors[0].w * 7.31;
    let spread = amount * 0.75;
    // an asteroid breaks into pieces of its own lumpy shape
    let rock = st.planets[i].gem.z;
    let most = 1.0 + 0.5 * rock;
    let stretch = planet_stretch(i);
    let origin = to_planet(frame, frame.u * q.x + frame.v * q.y - frame.c * 4.0) / stretch;
    let ray = to_planet(frame, frame.c) / stretch;
    var hot = vec3<f32>(1.0, 0.42, 0.08);
    if (kind >= 5) { hot = st.planets[i].colors[2].rgb; }

    var best = 100.0;
    var best_x = vec3<f32>(0.0);
    var best_normal = vec3<f32>(0.0);
    var face = 0; // 0 the old ground, 1 a broken face, 2 the inside
    for (var k = 0; k < i32(count); k++) {
        let s = piece_at(k, count, seed);
        let h = s_hash(vec3<f32>(f32(k), seed, 4.0));
        let offset = s * spread * (0.35 + 0.9 * h);
        let pivot = s * 0.75;
        let turn_axis = normalize(piece_at(k, count, seed + 9.0) + vec3<f32>(0.01));
        let angle = (s_hash(vec3<f32>(f32(k), seed, 5.0)) - 0.5) * amount * 1.6;
        // the ray as the piece sees it
        let o = spun(origin - offset - pivot, turn_axis, -angle) + pivot;
        let d = spun(ray, turn_axis, -angle);
        let a = dot(d, d);
        let b = dot(o, d);
        let disc = b * b - a * (dot(o, o) - most * most);
        if (disc < 0.0) { continue; }
        var near = (-b - sqrt(disc)) / a;
        var far = (-b + sqrt(disc)) / a;
        var cut = -1;
        for (var j = 0; j < i32(count); j++) {
            if (j == k) { continue; }
            let plane = s - piece_at(j, count, seed);
            let at = dot(o, plane);
            let along = dot(d, plane);
            if (along > 1e-5) {
                if (-at / along > near) { near = -at / along; cut = j; }
            } else if (along < -1e-5) {
                far = min(far, -at / along);
            } else if (at < 0.0) {
                far = -1.0;
            }
            if (near > far) { break; }
        }
        if (near > far || near >= best) { continue; }
        var t = near;
        var kind_of_face = select(1, 0, cut < 0);
        // outside the rock where the ray comes into the piece: walk on to its ground, if the piece has any there
        if (rock > 0.001 && rock_field(o + d * near, seed, rock) > 0.0) {
            let end = min(far, best);
            let step_len = (end - near) / 24.0;
            var outside = near;
            var found = false;
            for (var m = 0; m < 24; m++) {
                t += step_len;
                if (rock_field(o + d * t, seed, rock) < 0.0) { found = true; break; }
                outside = t;
            }
            if (!found) { continue; }
            for (var m = 0; m < 5; m++) {
                let mid = (outside + t) * 0.5;
                if (rock_field(o + d * mid, seed, rock) < 0.0) { t = mid; } else { outside = mid; }
            }
            kind_of_face = 0;
        }
        // the shell is hollow
        let inner = b * b - a * (dot(o, o) - 0.2);
        if (inner > 0.0 && length(o + d * near) < 0.447) {
            t = (-b + sqrt(inner)) / a;
            kind_of_face = 2;
            if (t > far || t >= best) { continue; }
        }
        best = t;
        face = kind_of_face;
        best_x = o + d * t;
        var normal = normalize(best_x);
        if (kind_of_face == 0 && rock > 0.001) { normal = normalize(rock_slope(best_x, seed, rock)); }
        if (kind_of_face == 1) { normal = normalize(piece_at(cut, count, seed) - s); }
        if (kind_of_face == 2) { normal = -normal; }
        best_normal = spun(normal, turn_axis, angle);
    }

    // the core, and its light in the gaps
    let r = length(q);
    var color = behind + hot * exp(-r * r * 2.6) * amount * 0.7 * (1.0 - haze);
    let core = 0.3;
    if (r < core) {
        let z = sqrt(core * core - r * r);
        if (4.0 - z < best) {
            let at = to_planet(frame, frame.u * q.x + frame.v * q.y - frame.c * z);
            let boil = s_fbm(warped(at * 6.0 + seed, 0.8), 5);
            color = mix(hot * vec3<f32>(0.6, 0.25, 0.2), hot + vec3<f32>(0.5), smoothstep(0.3, 0.7, boil));
            best = 4.0 - z;
            face = 3;
        }
    }
    let local_sun = to_planet(frame, sun_dir);
    if (best < 100.0 && face != 3) {
        let n = from_planet(frame, normalize(best_normal / stretch));
        let z = clamp(dot(n, -frame.c), 0.0, 1.0);
        var s: Surface3;
        if (face == 0) {
            s = planet_surface(i, normalize(best_x), local_sun);
            s.color *= mix(1.0, smoothstep(0.62, 1.08, length(best_x)) * 0.5 + 0.6, rock);
        } else {
            let depth = length(best_x);
            let rock = mix(st.planets[i].colors[0].rgb, st.planets[i].colors[1].rgb, s_fbm(vec3<f32>(depth * 14.0, seed, 0.0) + best_x * 2.0, 4));
            let grain = 0.5 + s_fbm(best_x * 16.0, 4);
            let heat = smoothstep(0.9, 0.45, depth);
            let veins = pow(1.0 - abs(s_fbm(best_x * 5.0 + seed, 5) * 2.0 - 1.0), 8.0);
            s = Surface3(rock * 0.45 * grain, hot * (heat * heat * 0.9 + veins * (0.25 + heat)));
        }
        color = planet_light(s, n, z, clear, sun_dir, rim_color * select(0.0, 1.0, face == 0), 0.93, haze);
    }
    // rubble
    for (var k = 0; k < 60; k++) {
        let at = piece_at(k, 60.0, seed + 31.0) * (0.55 + s_hash(vec3<f32>(f32(k), seed, 6.0)) * 1.3) * (0.6 + amount * 0.6);
        let size = (0.008 + 0.045 * pow(s_hash(vec3<f32>(f32(k), seed, 7.0)), 3.0)) * smoothstep(0.02, 0.3, amount);
        let way = q - vec2<f32>(at.x, at.y);
        let lumpy = size * (0.6 + 0.8 * s_noise(vec3<f32>(way / max(size, 0.001) * 1.7, f32(k))));
        if (length(way) < lumpy && 4.0 - at.z < best) {
            let normal = normalize(vec3<f32>(way / max(size, 0.001), 0.6));
            let world = frame.u * normal.x + frame.v * normal.y - frame.c * normal.z;
            let lit = smoothstep(-0.2, 0.8, dot(world, sun_dir));
            let rock = st.planets[i].colors[1].rgb * 0.4 * (0.25 + lit);
            color = mix(mix(rock, hot * 0.6, smoothstep(0.9, 0.4, length(at))), clear, haze * 0.75);
            best = 4.0 - at.z;
        }
    }
    if (best < 100.0) { body_depth = 4.0 - best; }
    return color;
}

// The part of a ray inside a convex solid: it enters at `near` through the face of normal `normal`, leaves at `far`.
struct Span {
    near: f32,
    far: f32,
    normal: vec3<f32>,
};

// `span` cut by the half-space dot(x, n) <= k.
fn clip(span: Span, o: vec3<f32>, d: vec3<f32>, n: vec3<f32>, k: f32) -> Span {
    var out = span;
    let room = k - dot(o, n);
    let toward = dot(d, n);
    if (toward < -1e-5) {
        if (room / toward > out.near) { out.near = room / toward; out.normal = n; }
    } else if (toward > 1e-5) {
        out.far = min(out.far, room / toward);
    } else if (room < 0.0) {
        out.far = -100.0;
    }
    return out;
}

// Face `j` (normal and offset) of the solid `s` of a gem: -1 its cut body, else one of its crystals, a six-sided prism
// with a pointed end, closed at its root.
fn gem_face(i: i32, s: i32, j: i32) -> vec4<f32> {
    let seed = st.planets[i].colors[0].w * 7.31;
    if (s < 0) {
        let n = piece_at(j, 30.0, seed);
        return vec4<f32>(n, 0.80 + (0.14 + 0.3 * st.planets[i].gem.z) * s_hash(vec3<f32>(f32(j), seed, 11.0)) - 0.12 * st.planets[i].gem.z);
    }
    let h = s_hash(vec3<f32>(f32(s), seed, 12.0));
    let g = s_hash(vec3<f32>(f32(s), seed, 13.0));
    let axis = piece_at(s, st.planets[i].gem.x, seed + 17.0);
    if (j == 12) { return vec4<f32>(-axis, -0.4); }
    let width = 0.05 + 0.13 * g * g;
    let reach = 0.95 + st.planets[i].gem.y * (0.15 + 0.75 * h);
    let e1 = normalize(cross(axis, vec3<f32>(0.31, 1.0, 0.17)));
    let e2 = cross(axis, e1);
    let a = f32(j % 6) * 1.0472 + h * 6.0;
    let side = e1 * cos(a) + e2 * sin(a);
    if (j < 6) { return vec4<f32>(side, width); }
    let point = width * 2.2;
    let len = length(vec2<f32>(point, width));
    return vec4<f32>((side * point + axis * width) / len, reach * width / len);
}

// A world that is one great cut stone bristling with crystals, traced face by face.
fn gem_planet(i: i32, q: vec2<f32>, frame: PlanetFrame, clear: vec3<f32>, behind: vec3<f32>, sun_dir: vec3<f32>) -> vec3<f32> {
    let haze = st.planets[i].look.w;
    let deep = st.planets[i].colors[0].rgb;
    let ice = st.planets[i].colors[1].rgb;
    let light = st.planets[i].colors[2].rgb;
    let lights = st.planets[i].colors[1].w;
    let seed = st.planets[i].colors[0].w * 7.31;
    let stretch = planet_stretch(i);
    let origin = to_planet(frame, frame.u * q.x + frame.v * q.y - frame.c * 4.0) / stretch;
    let ray = to_planet(frame, frame.c) / stretch;
    var best = 100.0;
    var best_normal = vec3<f32>(0.0);
    var solid = -2;
    for (var s = -1; s < i32(st.planets[i].gem.x); s++) {
        // a crystal the ray passes far from is not looked at
        if (s >= 0) {
            let axis = piece_at(s, st.planets[i].gem.x, seed + 17.0);
            let across = cross(ray, axis);
            if (abs(dot(origin, across)) > 0.45 * length(across)) { continue; }
        }
        var span = Span(-100.0, 100.0, vec3<f32>(0.0));
        let faces = select(13, 30, s < 0);
        for (var j = 0; j < faces; j++) {
            let f = gem_face(i, s, j);
            span = clip(span, origin, ray, f.xyz, f.w);
            if (span.near > span.far) { break; }
        }
        if (span.near <= span.far && span.near < best) {
            best = span.near;
            best_normal = span.normal;
            solid = s;
        }
    }
    let r = length(q);
    let halo = light * exp(-max(r - 0.95, 0.0) * 5.0) * 0.22 * lights * (1.0 - haze);
    if (solid == -2) { return behind + halo; }
    let x = origin + ray * best;
    body_depth = 4.0 - best;
    // how near an edge: the second nearest face
    var first = 10.0;
    var second = 10.0;
    for (var j = 0; j < select(13, 30, solid < 0); j++) {
        let f = gem_face(i, solid, j);
        let slack = abs(f.w - dot(x, f.xyz));
        if (slack < first) { second = first; first = slack; } else if (slack < second) { second = slack; }
    }
    let edge = 1.0 - smoothstep(0.004, 0.018, second);
    let n = from_planet(frame, normalize(best_normal / stretch));
    let z = clamp(dot(n, -frame.c), 0.0, 1.0);
    let lit = smoothstep(-0.3, 0.85, dot(n, sun_dir));
    // seen into: clouds and planes deeper in the stone, shifted by the face that bends the look
    let inside = x * 2.6 + (ray - best_normal * 0.6) * 0.9;
    let cloud = s_fbm(warped(inside + seed, 0.6), 5);
    let flaw = pow(1.0 - abs(s_fbm(inside * 1.7 + 5.0, 4) * 2.0 - 1.0), 7.0);
    let face_tone = s_hash(floor(best_normal * 37.0) + seed);
    var color = mix(deep, ice, clamp((cloud - 0.46) * 1.7 + face_tone * 0.45 - 0.08, 0.0, 1.0)) * (0.2 + 0.85 * lit);
    color += ice * (pow(1.0 - z, 2.0) * 0.35 + flaw * 0.12) * (0.2 + 0.8 * lit);
    color += vec3<f32>(1.0) * pow(max(dot(reflect(frame.c, n), sun_dir), 0.0), 18.0) * 0.9;
    color = mix(color, ice * 1.1, edge * (0.15 + 0.45 * lit));
    // the light living in it: brightest towards the points and in the flaws
    let tip = select(smoothstep(0.75, 1.5, length(x)), 0.0, solid < 0);
    let core = select(0.0, smoothstep(0.55, 0.75, cloud) * 0.35 + flaw * 0.4, solid < 0);
    let glow = light * lights * (tip * 0.65 + core + edge * 0.15);
    color = mix(color, clear, 0.1 + haze * 0.7);
    color += glow * (1.0 - haze * 0.5);
    return color;
}

// The axis and the equator, drawn over the planet while they are set.
fn axis_guide(q: vec2<f32>, frame: PlanetFrame, color: vec3<f32>) -> vec3<f32> {
    let amber = vec3<f32>(1.0, 0.62, 0.05);
    let along = vec3<f32>(dot(frame.axis, frame.u), dot(frame.axis, frame.v), -dot(frame.axis, frame.c));
    let r = length(q);
    var mark = 0.0;
    if (r < 1.0) {
        let n = frame.u * q.x + frame.v * q.y - frame.c * sqrt(1.0 - r * r);
        mark = 1.0 - smoothstep(0.006, 0.014, abs(dot(n, frame.axis)));
    }
    let flat_axis = along.xy;
    let len = max(length(flat_axis), 1e-3);
    let dir = flat_axis / len;
    let t = dot(q, dir) / (len * 1.45);
    let across = abs(q.x * dir.y - q.y * dir.x);
    if (abs(t) <= 1.0) {
        // the end that goes behind the planet is dashed there
        var line = 1.0 - smoothstep(0.012, 0.022, across);
        if (t * along.z < 0.0 && r < 1.0) { line *= step(0.5, fract(t * 14.0)) * 0.7; }
        mark = max(mark, line);
    }
    // the arrow at the north end, and the pole itself
    let tip = (dot(q, dir) - len * 1.45) / 0.14;
    if (tip >= 0.0 && tip <= 1.0 && across < 0.07 * (1.0 - tip)) { mark = 1.0; }
    let pole = q - flat_axis * sign(along.z);
    if (abs(along.z) > 0.02) { mark = max(mark, 1.0 - smoothstep(0.03, 0.045, length(pole))); }
    return mix(color, amber, mark);
}

// Planet `i` over `behind`; `clear` is the sky without any planet, which its night side is lost into.
fn neighbour_planet(i: i32, d: vec3<f32>, clear: vec3<f32>, behind: vec3<f32>, sun_dir: vec3<f32>) -> vec3<f32> {
    let radius = st.planets[i].dir.w;
    let c = st.planets[i].dir.xyz;
    let band = st.planets[i].ring;
    let burst = st.planets[i].burst.x;
    let guide = st.planets[i].burst.z > 0.5;
    var extent = select(1.3, max(1.3, (band.y + band.z) * (1.0 + 0.35 * st.planets[i].gem.z) + band.w), band.x > 0.5);
    if (burst > 0.0) { extent = max(extent, 1.3 + burst); }
    if (guide) { extent = max(extent, 1.65); }
    // how far the body itself reaches: an asteroid is drawn out and lumpy, and its pieces go further still
    let rock = st.planets[i].gem.z;
    var reach = select(1.0 + 0.5 * rock, 2.0 + 0.6 * rock, i32(st.planets[i].look.x + 0.5) == 7);
    reach = (reach + 0.95 * burst) * (1.0 + 0.43 * rock) + 0.15;
    extent = max(extent, reach);
    // `extent` is in planet radii across the view, as `q` below: the angle it covers is wider than that many radii
    let limit = min(asin(min(sin(radius) * extent, 0.999)), 1.55);
    if (radius <= 0.0 || dot(d, c) < cos(limit)) { return behind; }
    let frame = planet_frame(i);
    let q = vec2<f32>(dot(d, frame.u), dot(d, frame.v)) / sin(radius);
    let r = length(q);
    let kind = i32(st.planets[i].look.x + 0.5);
    let haze = st.planets[i].look.w;
    // the air round it, which a world without one has not
    var rim_color = st.planets[i].colors[1].rgb;
    if (kind == 1) { rim_color = vec3<f32>(0.35, 0.6, 1.0); }
    if (kind == 2) { rim_color = vec3<f32>(0.0); }
    if (kind >= 3) { rim_color = st.planets[i].colors[2].rgb; }
    let outward = normalize(frame.u * q.x + frame.v * q.y + vec3<f32>(1e-5));
    let halo = exp(-max(r - 1.0, 0.0) * 22.0) * step(1.0, r) * smoothstep(-0.2, 0.6, dot(outward, sun_dir)) * 0.35;
    var color = behind;
    body_depth = -100.0;
    if (burst > 0.001) {
        color = exploded_planet(i, q, frame, clear, behind, sun_dir, rim_color);
    } else if (kind == 7) {
        color = gem_planet(i, q, frame, clear, behind, sun_dir);
    } else if (rock > 0.001) {
        color = rock_planet(i, q, frame, clear, behind, sun_dir);
    } else if (r >= 1.0) {
        color = behind + rim_color * halo * (1.0 - haze);
    } else {
        let z = sqrt(max(1.0 - r * r, 0.0));
        let n = frame.u * q.x + frame.v * q.y - c * z;
        body_depth = z;
        let s = planet_surface(i, to_planet(frame, n), to_planet(frame, sun_dir));
        color = mix(behind, planet_light(s, n, z, clear, sun_dir, rim_color, select(0.3, 0.88, kind >= 3), haze), 1.0 - smoothstep(0.992, 1.0, r));
    }
    var ring = orbit_ring(i, q, clamp(dot(sun_dir, -c) * 0.5 + 0.6, 0.0, 1.0));
    ring.a *= 1.0 - haze * 0.6;
    color = mix(color, ring.rgb, ring.a);
    if (guide) { color = axis_guide(q, frame, color); }
    return color;
}
