//! Lights as data, and the shadow fit of a directional light.
//! Positions of `Space::Model` lights are in model radii from the model's centre, so a setup works
//! for any model size.

/// Unit direction from azimuth (deg, around +y, 0 = +z, 90 = +x) and elevation (deg above the horizon).
pub fn direction_from_angles(azimuth: f64, elevation: f64) -> [f64; 3] {
    let (az, el) = (azimuth.to_radians(), elevation.to_radians());
    [az.sin() * el.cos(), el.sin(), az.cos() * el.cos()]
}

/// Where a light's position is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Space {
    /// Model radii from the model's centre (the default).
    Model,
    /// Absolute world units (LDU).
    World,
    /// Like `Model`, but in the model's own frame, so the light turns with the model.
    Attached,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LightKind {
    /// The same light everywhere.
    Ambient,
    /// Sky colour above, ground colour below. The light's `color` is the sky's.
    Hemisphere { ground_color: u32 },
    /// Parallel rays (the sun).
    Directional { azimuth: f64, elevation: f64 },
    /// From a point; its intensity is the illuminance at the model whatever the distance.
    Point { position: [f64; 3] },
    /// A cone aimed at `target`; its intensity is the illuminance on what it points at.
    Spot { position: [f64; 3], target: [f64; 3], angle: f64, penumbra: f64 },
    /// A soft panel (approximated by a wide soft spot).
    Area { position: [f64; 3], target: [f64; 3], width: f64, height: f64 },
    /// A ring light (a circular tube round the lens, as photographers use): soft light straight
    /// from the front, no hard shadow, a ring-shaped catch-light. Its intensity is the illuminance on
    /// what it faces; `radius` is in model radii.
    Ring { position: [f64; 3], target: [f64; 3], radius: f64 },
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LightSpec {
    pub id: String,
    pub kind: LightKind,
    pub color: u32,
    pub intensity: f64,
    pub enabled: bool,
    pub cast_shadow: bool,
    pub space: Space,
    /// A lamp of the setting for the night: a sky that follows its sun switches it (see [`crate::daylight`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub night: bool,
}

impl LightSpec {
    pub fn new(id: &str, kind: LightKind) -> LightSpec {
        let (color, intensity) = match kind {
            LightKind::Ambient => (0xffffff, 0.5),
            LightKind::Hemisphere { .. } => (0xffffff, 0.6),
            LightKind::Directional { .. } => (0xffffff, 2.0),
            LightKind::Point { .. } => (0xffffff, 2.0),
            LightKind::Spot { .. } => (0xffffff, 2.5),
            LightKind::Area { .. } => (0xffffff, 6.0),
            LightKind::Ring { .. } => (0xfff6ea, 2.2),
        };
        LightSpec { id: id.to_string(), kind, color, intensity, enabled: true, cast_shadow: false, space: Space::Model, night: false }
    }

    pub fn with_color(mut self, color: u32) -> LightSpec {
        self.color = color;
        self
    }

    pub fn with_intensity(mut self, intensity: f64) -> LightSpec {
        self.intensity = intensity;
        self
    }

    pub fn with_shadow(mut self) -> LightSpec {
        self.cast_shadow = true;
        self
    }

    /// The defaults of each type.
    pub fn default_of(id: &str, name: &str) -> Option<LightSpec> {
        let kind = match name {
            "ambient" => LightKind::Ambient,
            "hemisphere" => LightKind::Hemisphere { ground_color: 0x888888 },
            "directional" => LightKind::Directional { azimuth: 25.0, elevation: 50.0 },
            "point" => LightKind::Point { position: [1.5, 1.5, 1.5] },
            "spot" => LightKind::Spot { position: [1.5, 2.0, 1.5], target: [0.0; 3], angle: 35.0, penumbra: 0.4 },
            "area" => LightKind::Area { position: [0.0, 2.0, 0.0], target: [0.0; 3], width: 2.0, height: 2.0 },
            "ring" => LightKind::Ring { position: [0.0, 0.6, 2.6], target: [0.0; 3], radius: 0.5 },
            _ => return None,
        };
        let mut l = LightSpec::new(id, kind);
        if name == "spot" {
            l.intensity = 2.5;
        }
        Some(l)
    }

    pub fn type_name(&self) -> &'static str {
        match self.kind {
            LightKind::Ambient => "ambient",
            LightKind::Hemisphere { .. } => "hemisphere",
            LightKind::Directional { .. } => "directional",
            LightKind::Point { .. } => "point",
            LightKind::Spot { .. } => "spot",
            LightKind::Area { .. } => "area",
            LightKind::Ring { .. } => "ring",
        }
    }
}

/// The named light setups: `default`, `sun`, `none` and the photo studio looks `studio` (= `studio-soft`), `studio-hard`, `studio-contrast`, `studio-catalog`.
/// `ambient` and `key` are the strengths the render mode asks for (realistic: 0.15 and 2.5).
pub fn lighting_preset(name: &str, ambient: f64, key: f64) -> Option<Vec<LightSpec>> {
    use LightKind::*;
    Some(match name {
        "default" => vec![
            LightSpec::new("ambient", Ambient).with_intensity(ambient),
            // The historical key light: from (100, 300, 200).
            LightSpec::new("sun", Directional { azimuth: 26.565, elevation: 53.3 }).with_intensity(key).with_shadow(),
        ],
        "sun" => vec![
            LightSpec::new("sky", Hemisphere { ground_color: 0x8c7f6b }).with_color(0xbcd7ff).with_intensity(0.7),
            LightSpec::new("sun", Directional { azimuth: 35.0, elevation: 48.0 }).with_color(0xfff0d8).with_intensity(3.2).with_shadow(),
        ],
        // Photo studio, four looks. Each has one light that casts the shadow, and the strengths add up to
        // about 3 (the first version stacked 7.5 and burnt a white model out). `studio` is the soft one.
        "studio" | "studio-soft" => vec![
            LightSpec::new("sky", Hemisphere { ground_color: 0xb9b5ae }).with_color(0xffffff).with_intensity(0.35),
            LightSpec::new("key", Directional { azimuth: -40.0, elevation: 45.0 }).with_intensity(1.3).with_shadow(),
            LightSpec::new("fill", Directional { azimuth: 55.0, elevation: 20.0 }).with_color(0xdbe6ff).with_intensity(0.35),
            LightSpec::new("rim", Directional { azimuth: 180.0, elevation: 32.0 }).with_intensity(0.5),
            LightSpec::new("softbox", Area { position: [0.0, 2.2, 0.0], target: [0.0; 3], width: 3.0, height: 3.0 }).with_intensity(1.2),
        ],
        // A tight spot and little fill: a crisp, short shadow.
        "studio-hard" => vec![
            LightSpec::new("sky", Hemisphere { ground_color: 0x8f8b85 }).with_color(0xffffff).with_intensity(0.15),
            LightSpec::new("key", Directional { azimuth: -35.0, elevation: 55.0 }).with_intensity(2.2).with_shadow(),
            LightSpec::new("fill", Directional { azimuth: 60.0, elevation: 15.0 }).with_color(0xdbe6ff).with_intensity(0.1),
            LightSpec::new("rim", Directional { azimuth: 180.0, elevation: 30.0 }).with_intensity(0.8),
        ],
        // A side light and a strong rim: deep shadows, the model modelled by the light.
        "studio-contrast" => vec![
            LightSpec::new("sky", Hemisphere { ground_color: 0x55524e }).with_color(0xcfd8ff).with_intensity(0.1),
            LightSpec::new("key", Directional { azimuth: -80.0, elevation: 30.0 }).with_color(0xfff1de).with_intensity(2.0).with_shadow(),
            LightSpec::new("fill", Directional { azimuth: 70.0, elevation: 10.0 }).with_color(0xdbe6ff).with_intensity(0.05),
            LightSpec::new("rim", Directional { azimuth: 160.0, elevation: 35.0 }).with_color(0xdbe6ff).with_intensity(1.0),
        ],
        // Flat, even light like a lightbox for a catalogue: from above, a wide fill, almost no shadow.
        "studio-catalog" => vec![
            LightSpec::new("sky", Hemisphere { ground_color: 0xd0cdc8 }).with_color(0xffffff).with_intensity(0.5),
            LightSpec::new("key", Directional { azimuth: -20.0, elevation: 70.0 }).with_intensity(0.9).with_shadow(),
            LightSpec::new("fill", Directional { azimuth: 40.0, elevation: 25.0 }).with_intensity(0.6),
            LightSpec::new("rim", Directional { azimuth: 180.0, elevation: 30.0 }).with_intensity(0.3),
        ],
        "none" => Vec::new(),
        _ => return None,
    })
}

pub const LIGHTING_PRESETS: [&str; 7] = ["default", "sun", "studio", "studio-hard", "studio-contrast", "studio-catalog", "none"];

const MAX_SHADOW_LENGTH: f64 = 10.0; // in model radii
const MIN_ELEVATION: f64 = 3.0; // degrees: below this the shadow length is capped anyway

/// Where a casting directional light looks and how wide: around the model *and* the ground its
/// shadow covers, so a low sun does not cut a long shadow off.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowFit {
    /// Offset of the target from the model centre, along the shadow.
    pub shift: [f64; 3],
    pub distance: f64,
    pub half: f64,
    pub near: f64,
    pub far: f64,
    /// Length of the shadow.
    pub length: f64,
}

pub fn directional_shadow_fit(radius: f64, azimuth: f64, elevation: f64) -> ShadowFit {
    let el = elevation.max(MIN_ELEVATION).to_radians();
    let length = ((radius * 1.3) / el.tan()).min(radius * MAX_SHADOW_LENGTH);
    let dir = direction_from_angles(azimuth, elevation);
    let horizontal = dir[0].hypot(dir[2]);
    // The shadow runs away from the light, along the ground.
    let shift = if horizontal > 1e-6 { [-dir[0] / horizontal * (length / 2.0), 0.0, -dir[2] / horizontal * (length / 2.0)] } else { [0.0; 3] };
    let reach = radius * 1.1;
    let half = reach + 0.5 * length * el.sin();
    let margin = reach + 0.5 * length * el.cos();
    let distance = margin + radius * 0.5;
    ShadowFit { shift, distance, half, near: (distance - margin).max(1.0), far: distance + margin, length }
}
