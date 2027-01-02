//! The sky as data. The cloud sky is drawn by the renderer's shader (`CLOUD_SKY` in WGSL); this
//! holds its parameters.

/// What the cloud sky is made of. Colours are `0xRRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct CloudSky {
    pub sun_azimuth: f64,
    pub sun_elevation: f64,
    /// Share of the sky covered by clouds, 0 (clear) to 1 (overcast).
    pub coverage: f64,
    /// Size of the cloud pattern: higher = more, smaller clouds.
    pub cloud_scale: f64,
    /// Colour straight up.
    pub zenith: u32,
    /// Colour at the horizon (also the haze).
    pub horizon: u32,
    pub sun_color: u32,
    /// Colour of the ground below the horizon.
    pub ground: u32,
    /// Haze at the horizon, 0-1.
    pub haze: f64,
    /// Size of the sun disc, 1 = about 1.4 degrees of radius.
    pub sun_size: f64,
    /// Strength of the glow around the sun, 0 = none, 1 = default.
    pub sun_glow: f64,
    /// A sky seen from high up, all round, with no ground: the clouds are far banks round and below the model, and there can
    /// be up to three suns. The colours above stay in charge; `ground` is the colour straight down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aerial: Option<AerialSky>,
}

/// What an aerial sky adds to a [`CloudSky`].
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AerialSky {
    /// The height of the middle of the cloud banks, in degrees above the horizon (negative: below the model).
    pub cloud_height: f64,
    /// How far the banks spread above and below it, in degrees.
    pub cloud_depth: f64,
    /// Thin high clouds, 0 (none) to 1.
    pub cirrus: f64,
    /// Turn of the clouds round the vertical, in degrees: still unless it is animated.
    pub drift: f64,
    /// How many suns there are, 1 to 3: the first is the sky's own.
    pub suns: f64,
    pub sun2: ExtraSun,
    pub sun3: ExtraSun,
    /// How many of `planets` show, 0 to 3; the first is in front.
    pub planet_count: f64,
    pub planets: [Planet; 3],
    /// Out of the atmosphere: with this, the sky is space (no blue, no cloud) and the suns and planets stand in it.
    pub space: Option<SpaceSky>,
    /// 1: bodies added over a setting that has its own sky and ground (the painted sky stays).
    pub grounded: f64,
    /// 1: space behind everything instead of the painted sky.
    pub backdrop: f64,
    /// 1: over a ground, space brings the night (dark haze, little light but the suns).
    pub night: f64,
    /// Bodies kept but not drawn, one bit each (see [`AerialSky::HIDDEN`]).
    pub hidden: f64,
    /// 1: one sky for every hour (see [`crate::daylight`]): the colours, the light and the haze follow the sun's height.
    pub follow: f64,
    /// How thick the air is when the sky follows its sun: 1 as on the ground, 0 none (space).
    pub atmosphere: f64,
    pub moon: Moon,
    /// The setting's night lamps under a sky that follows its sun: 0 on after sunset, 1 off, 2 on.
    pub lamps: f64,
}

/// A moon: it shows where it stands, and lights the night of a sky that follows its sun.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Moon {
    /// 1 shows it.
    pub shown: f64,
    pub azimuth: f64,
    pub elevation: f64,
    /// Apparent radius, in degrees.
    pub size: f64,
    /// 1: the suns light it from where they stand (`phase` and `tilt` are then unused).
    pub auto_phase: f64,
    /// The share of its face that is lit: 0 new, 1 full.
    pub phase: f64,
    /// Degrees the lit side leans on the picture.
    pub tilt: f64,
    /// How marked its craters are, 0 to 1.
    pub craters: f64,
    /// The glow round it, 0 to 2.
    pub halo: f64,
    /// The strength of its light at night, 0 to 1.
    pub light: f64,
    pub color: u32,
}

impl Default for Moon {
    fn default() -> Self {
        Moon { shown: 0.0, azimuth: -60.0, elevation: 30.0, size: 3.0, auto_phase: 1.0, phase: 0.75, tilt: 0.0, craters: 0.6, halo: 0.7, light: 0.3, color: 0xdce3f0 }
    }
}

/// What surrounds a sky in space: stars, a nebula, and far objects.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SpaceSky {
    /// How many stars, 0 to 1.
    pub stars: f64,
    pub star_brightness: f64,
    /// 0: all white; 1: from red to blue.
    pub star_colors: f64,
    /// The faint band of a home galaxy, 0 to 1.
    pub band: f64,
    /// Strength of the nebula, 0 (none) to 1.
    pub nebula: f64,
    /// How much of the sky it covers, 0 to 1.
    pub nebula_cover: f64,
    /// The size of its shapes (more: smaller).
    pub nebula_scale: f64,
    pub nebula_seed: f64,
    pub nebula_color_a: u32,
    pub nebula_color_b: u32,
    pub nebula_color_c: u32,
    pub galaxy: DeepObject,
    pub pulsar: DeepObject,
    pub black_hole: DeepObject,
}

/// A far object of a [`SpaceSky`]: a galaxy, a pulsar or a black hole.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DeepObject {
    /// 1 shows it.
    pub shown: f64,
    pub azimuth: f64,
    pub elevation: f64,
    /// Apparent radius, in degrees (a black hole: that of its shadow).
    pub size: f64,
    /// Degrees: the lean of its disc towards the viewer (0: seen edge on, 90: face on); a pulsar: of its beams from
    /// its spin axis.
    pub tilt: f64,
    /// Degrees: its lean on the picture.
    pub roll: f64,
    /// Degrees it has turned round its axis (animate it).
    pub turn: f64,
    /// A pulsar: degrees its spin axis points towards the viewer.
    pub axis: f64,
    /// 1 draws the spin axis of a pulsar.
    pub guide: f64,
    /// Brightness, 0 to 2.
    pub glow: f64,
    /// A galaxy: its arms; a pulsar: the length of its beams; a black hole: how strongly it bends the light behind.
    pub detail: f64,
    /// A galaxy: how tightly its arms wind.
    pub twist: f64,
    pub color_a: u32,
    pub color_b: u32,
}

impl Default for DeepObject {
    fn default() -> Self {
        DeepObject { shown: 0.0, azimuth: 0.0, elevation: 20.0, size: 10.0, tilt: 30.0, roll: 0.0, turn: 0.0, axis: 0.0, guide: 0.0, glow: 1.0, detail: 2.0, twist: 1.0, color_a: 0xffe8c0, color_b: 0x7aa8ff }
    }
}

impl Default for SpaceSky {
    fn default() -> Self {
        SpaceSky {
            stars: 0.55,
            star_brightness: 1.0,
            star_colors: 0.6,
            band: 0.5,
            nebula: 0.8,
            nebula_cover: 0.6,
            nebula_scale: 1.0,
            nebula_seed: 3.0,
            nebula_color_a: 0x3a2a8c,
            nebula_color_b: 0xc0407a,
            nebula_color_c: 0x40c0d0,
            galaxy: DeepObject { azimuth: -40.0, elevation: 34.0, size: 14.0, tilt: 35.0, roll: 25.0, ..Default::default() },
            pulsar: DeepObject { azimuth: 62.0, elevation: 30.0, size: 7.0, tilt: 35.0, roll: 20.0, detail: 1.0, color_a: 0xbfe4ff, color_b: 0x5a8cff, ..Default::default() },
            black_hole: DeepObject { azimuth: 150.0, elevation: 18.0, size: 6.0, tilt: 12.0, roll: -12.0, detail: 1.0, color_a: 0xffd9a0, color_b: 0xff6a1a, ..Default::default() },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ExtraSun {
    pub azimuth: f64,
    pub elevation: f64,
    /// As [`CloudSky::sun_size`].
    pub size: f64,
    pub color: u32,
}

impl Default for ExtraSun {
    fn default() -> Self {
        ExtraSun { azimuth: -60.0, elevation: 20.0, size: 0.8, color: 0xffb070 }
    }
}

impl AerialSky {
    /// The bits of `hidden`, in order.
    pub const HIDDEN: [&'static str; 9] = ["sun2", "sun3", "planet1", "planet2", "planet3", "galaxy", "pulsar", "black_hole", "moon"];

    /// The share of the moon's face that is lit, the sky's own sun standing towards `sun`.
    pub fn moon_share(&self, sun: [f64; 3]) -> f64 {
        let m = self.moon;
        if m.auto_phase < 0.5 {
            return m.phase.clamp(0.0, 1.0);
        }
        let to = |azimuth, elevation| crate::lights::direction_from_angles(azimuth, elevation);
        let moon = to(m.azimuth, m.elevation);
        let share = |s: [f64; 3]| ((1.0 - (0..3).map(|k| moon[k] * s[k]).sum::<f64>()) / 2.0).clamp(0.0, 1.0);
        let mut lit = share(sun);
        for (n, extra) in [self.sun2, self.sun3].iter().enumerate() {
            if (n as f64) + 2.0 <= self.suns.round() && !self.is_hidden(["sun2", "sun3"][n]) {
                lit = lit.max(share(to(extra.azimuth, extra.elevation)));
            }
        }
        lit
    }

    pub fn is_hidden(&self, body: &str) -> bool {
        Self::HIDDEN.iter().position(|b| *b == body).is_some_and(|bit| (self.hidden as u32) & (1 << bit) != 0)
    }
}

impl Default for AerialSky {
    fn default() -> Self {
        AerialSky {
            space: None,
            grounded: 0.0,
            backdrop: 0.0,
            night: 1.0,
            hidden: 0.0,
            follow: 0.0,
            atmosphere: 1.0,
            moon: Moon::default(),
            lamps: 0.0,
            cloud_height: -12.0,
            cloud_depth: 22.0,
            cirrus: 0.4,
            drift: 0.0,
            suns: 1.0,
            sun2: ExtraSun::default(),
            sun3: ExtraSun { azimuth: 150.0, elevation: 35.0, size: 0.5, color: 0x9fc4ff },
            planet_count: 0.0,
            planets: [
                Planet::default(),
                Planet { kind: 1.0, size: 8.0, azimuth: -112.0, elevation: 40.0, haze: 0.2, seed: 4.0, ..Planet::default() },
                Planet { kind: 2.0, size: 4.0, azimuth: 172.0, elevation: 44.0, haze: 0.15, seed: 7.0, ..Planet::default() },
            ],
        }
    }
}

/// What a [`Planet`] is made of: the value of [`Planet::kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanetKind {
    Gas,
    Terrestrial,
    Cratered,
    Lava,
    City,
    Bionic,
    Crystal,
    Gem,
}

impl PlanetKind {
    pub const ALL: [PlanetKind; 8] = [PlanetKind::Gas, PlanetKind::Terrestrial, PlanetKind::Cratered, PlanetKind::Lava, PlanetKind::City, PlanetKind::Bionic, PlanetKind::Crystal, PlanetKind::Gem];

    /// The colours this kind has when none are chosen: ground, second tone, accent (or glow).
    pub fn colors(self) -> [u32; 3] {
        match self {
            PlanetKind::Gas => [0xb5653a, 0xe8c79a, 0x6d3b4f],
            PlanetKind::Terrestrial => [0x17476e, 0x4f7a39, 0xa88d62],
            PlanetKind::Cratered => [0x77726c, 0xb4aea4, 0x4a4643],
            PlanetKind::Lava => [0x241a18, 0x4a342c, 0xff6a14],
            PlanetKind::City => [0x34432c, 0x6d7079, 0xffbe62],
            PlanetKind::Crystal => [0x2a2560, 0x93c4ee, 0xdc78ff],
            PlanetKind::Gem => [0x0f3a63, 0xa6e8ff, 0xff72d2],
            PlanetKind::Bionic => [0x16171d, 0x4a4f5e, 0x22f0e0],
        }
    }
}

/// A giant neighbour planet in the sky, lit by the first sun, behind the clouds.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Planet {
    /// The index of a [`PlanetKind`].
    pub kind: f64,
    /// Angular radius in degrees; 0: no planet.
    pub size: f64,
    pub azimuth: f64,
    pub elevation: f64,
    /// How much the pattern swirls, 0 to 1.
    pub swirl: f64,
    /// Turn about its own axis, in degrees: still unless it is animated.
    pub rotation: f64,
    /// How much the air in front fades it, 0 to 1.
    pub haze: f64,
    /// Another number, another surface of the same kind.
    pub seed: f64,
    /// 1: the three colours below; 0: those of its kind.
    pub own_colors: f64,
    /// Cratered kind: how many craters (0 to 1), how rough their shape is (0: round bowls, 1: jagged rims, central peaks
    /// and rays) and how much their sizes differ (0 to 1).
    pub crater_amount: f64,
    pub crater_shape: f64,
    pub crater_spread: f64,
    /// Rings: 0 none, 1 dust, 2 a chain of stations.
    pub ring: f64,
    /// Radius of the middle of the ring, its width and its thickness, in planet radii.
    pub ring_size: f64,
    pub ring_width: f64,
    pub ring_thickness: f64,
    /// The build of a ring of stations: 0 docks, 1 rails, 2 solar panels, 3 chained modules, 4 truss.
    pub ring_style: f64,
    /// Degrees: how far the ring plane opens from edge-on, and its lean on the picture.
    pub ring_tilt: f64,
    pub ring_roll: f64,
    /// Crystal kind: the shape of its facets, 0 hexagons, 1 pentagons, 2 triangles, 3 squares, 4 mixed.
    pub facets: f64,
    /// The axis it turns about, in degrees: `axis_roll` leans it on the picture, `axis_tilt` towards the viewer.
    pub axis_tilt: f64,
    pub axis_roll: f64,
    /// 1: the axis and the equator are drawn over the planet, to set them.
    pub axis_guide: f64,
    /// 0 whole, 1 blown apart, into `pieces` chunks.
    pub explode: f64,
    pub pieces: f64,
    /// Gem kind: how many crystals stick out of it (0 to 32) and how far (0 to 1).
    pub shards: f64,
    pub shard_length: f64,
    /// 0 a globe, 1 an asteroid: stretched, lumpy and dented, the form drawn from `seed`.
    pub asteroid: f64,
    /// City kinds: the share of the land that is built, 0 to 1.
    pub cover: f64,
    /// City and bionic kinds: the share of the lights that are on, 0 to 1.
    pub lights: f64,
    pub color_a: u32,
    pub color_b: u32,
    pub color_c: u32,
}

impl Planet {
    pub fn kind(&self) -> PlanetKind {
        PlanetKind::ALL[(self.kind.round().max(0.0) as usize).min(PlanetKind::ALL.len() - 1)]
    }

    /// The colours it shows.
    pub fn colors(&self) -> [u32; 3] {
        if self.own_colors >= 0.5 { [self.color_a, self.color_b, self.color_c] } else { self.kind().colors() }
    }
}

/// A palette drawn by number, kept in balance: one hue leads, a neighbour of it is the light tone and a third one, away
/// from both, the accent; the lightness of each stays in its own range. A kind that glows keeps a dark ground under a bright
/// accent.
pub fn drawn_colors(glowing: bool, draw: u32) -> [u32; 3] {
    let mut x = draw.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        f64::from(x % 10_000) / 10_000.0
    };
    let hue = next() * 360.0;
    let near = hue + (next() - 0.5) * 70.0;
    // mostly a close family of hues; now and then a touch of the opposite one
    let far = if next() < 0.3 { hue + 165.0 + next() * 30.0 } else { hue - 25.0 - next() * 40.0 };
    if glowing {
        [hsl(hue, 0.25, 0.13 + 0.06 * next()), hsl(near, 0.2, 0.34 + 0.12 * next()), hsl(far, 0.9, 0.6)]
    } else {
        [hsl(hue, 0.28 + 0.24 * next(), 0.40 + 0.12 * next()), hsl(near, 0.22 + 0.26 * next(), 0.70 + 0.12 * next()), hsl(far, 0.18 + 0.22 * next(), 0.26 + 0.12 * next())]
    }
}

/// `0xRRGGBB` of a hue (degrees), saturation and lightness (0-1).
fn hsl(h: f64, s: f64, l: f64) -> u32 {
    let a = s * l.min(1.0 - l);
    let channel = |n: f64| {
        let k = (n + h.rem_euclid(360.0) / 30.0) % 12.0;
        ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u32
    };
    channel(0.0) << 16 | channel(8.0) << 8 | channel(4.0)
}

impl Default for Planet {
    fn default() -> Self {
        Planet { kind: 0.0, size: 18.0, azimuth: -150.0, elevation: 22.0, swirl: 0.5, rotation: 0.0, haze: 0.25, seed: 1.0, own_colors: 0.0, crater_amount: 0.6, crater_shape: 0.4, crater_spread: 0.6, asteroid: 0.0, shards: 20.0, shard_length: 0.5, facets: 0.0, axis_tilt: 0.0, axis_roll: 19.0, axis_guide: 0.0, explode: 0.0, pieces: 14.0, ring: 0.0, ring_style: 0.0, ring_size: 1.55, ring_width: 0.35, ring_thickness: 0.02, ring_tilt: 14.0, ring_roll: 20.0, cover: 0.55, lights: 0.6, color_a: 0xb5653a, color_b: 0xe8c79a, color_c: 0x6d3b4f }
    }
}

impl Default for CloudSky {
    fn default() -> Self {
        CloudSky {
            sun_azimuth: 35.0,
            sun_elevation: 48.0,
            coverage: 0.35,
            cloud_scale: 0.85,
            zenith: 0x2468d6,
            horizon: 0xaed2f0,
            sun_color: 0xfff1d6,
            ground: 0x9a8f7e,
            haze: 0.35,
            sun_size: 1.0,
            sun_glow: 1.0,
            aerial: None,
        }
    }
}

/// Angular radius of the sun disc at size 1, in radians (about 1.4 degrees).
pub const SUN_DISC_RADIUS: f64 = 0.0244;

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkySpec {
    /// A flat colour.
    Color(u32),
    /// Vertical gradient with a horizon colour.
    Gradient { top: u32, bottom: u32, horizon: u32 },
    /// Procedural daylight sky with clouds and a sun.
    Clouds(CloudSky),
    /// The environment picture the renderer was given (an HDRI panorama): background, ambient light and reflections.
    Environment,
}

impl SkySpec {
    /// The colour at the horizon, for fog and the ground's far edge to match.
    pub fn horizon_color(&self) -> u32 {
        match self {
            SkySpec::Color(c) => *c,
            SkySpec::Gradient { horizon, .. } => *horizon,
            SkySpec::Clouds(c) => c.horizon,
            SkySpec::Environment => 0x9aa3ad,
        }
    }
}

/// A starting point for the cloud sky: one click sets the clouds, the haze, the sun's glow and the two sky colours, which stay free
/// to change afterwards (the mood is a shortcut, it drives nothing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkyMood {
    Clear,
    Hazy,
    Overcast,
    Stormy,
}

impl SkyMood {
    pub const ALL: [SkyMood; 4] = [SkyMood::Clear, SkyMood::Hazy, SkyMood::Overcast, SkyMood::Stormy];

    /// Key of the name in the interface's texts (`stage.mood.<key>`).
    pub fn key(self) -> &'static str {
        match self {
            SkyMood::Clear => "clear",
            SkyMood::Hazy => "hazy",
            SkyMood::Overcast => "overcast",
            SkyMood::Stormy => "stormy",
        }
    }

    /// (coverage, cloud scale, haze, sun glow, zenith, horizon)
    fn values(self) -> (f64, f64, f64, f64, u32, u32) {
        match self {
            SkyMood::Clear => (0.2, 0.8, 0.1, 1.0, 0x3f7fd8, 0xcfe0f2),
            SkyMood::Hazy => (0.45, 0.9, 0.35, 0.8, 0x6f95c8, 0xd5dce3),
            SkyMood::Overcast => (0.85, 1.0, 0.45, 0.2, 0x7e8a97, 0xb9c0c7),
            SkyMood::Stormy => (1.0, 1.4, 0.55, 0.0, 0x3a4350, 0x6b7580),
        }
    }

    /// Sets the clouds, haze, glow and colours of `sky`; the sun's direction, size and colour are left as they are.
    pub fn apply(self, sky: &mut CloudSky) {
        let (coverage, cloud_scale, haze, sun_glow, zenith, horizon) = self.values();
        *sky = CloudSky { coverage, cloud_scale, haze, sun_glow, zenith, horizon, ..*sky };
    }

    /// The weather alone: clouds, haze and glow; the colours stay the scene's.
    pub fn apply_weather(self, sky: &mut CloudSky) {
        let (coverage, cloud_scale, haze, sun_glow, ..) = self.values();
        *sky = CloudSky { coverage, cloud_scale, haze, sun_glow, ..*sky };
    }
}

#[cfg(test)]
mod mood_tests {
    use super::*;

    #[test]
    fn a_mood_sets_the_look_and_keeps_the_sun() {
        let mut sky = CloudSky { sun_azimuth: 77.0, sun_elevation: 12.0, sun_size: 2.0, ..CloudSky::default() };
        SkyMood::Stormy.apply(&mut sky);
        assert_eq!((sky.sun_azimuth, sky.sun_elevation, sky.sun_size), (77.0, 12.0, 2.0));
        assert_eq!((sky.coverage, sky.sun_glow), (1.0, 0.0));
        let mut clear = sky;
        SkyMood::Clear.apply(&mut clear);
        assert!(clear.coverage < sky.coverage && clear.zenith != sky.zenith);
    }
}
