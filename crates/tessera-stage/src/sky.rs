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
