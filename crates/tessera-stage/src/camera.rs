//! Shooting cameras: the cameras you take pictures with, as scene objects. They are separate from
//! the *view* camera (the one you orbit with the mouse to look around while working): a shooting
//! camera has a name, a place, a target and a field of view, and you can have as many as you like
//! (a multi-angle shot renders each one).

use crate::lights::Space;
use crate::state::ModelContext;

/// A camera that takes pictures.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ShotCamera {
    pub id: String,
    /// Name shown in lists and used for file names.
    pub name: String,
    /// Where it stands (model radii from the model's centre, or world units, see `space`).
    pub position: [f64; 3],
    /// What it looks at.
    pub target: [f64; 3],
    /// Vertical field of view in degrees.
    pub fov: f64,
    pub space: Space,
    /// Depth of field of this camera; `None` is infinite depth: everything is sharp.
    #[serde(default)]
    pub dof: Option<CameraDof>,
    /// Read-only: looking through the camera, the mouse does not move it.
    #[serde(default)]
    pub locked: bool,
    /// Kept above the relief of the setting (the ground, a wall): the camera is lifted out of it when it would be inside, whatever its
    /// keys say. Off by default: some shots skim the ground.
    #[serde(default)]
    pub above_ground: bool,
    /// Where it looks when it looks along a heading, not at `target`: the cap (yaw) and the inclination (pitch, negative looks
    /// down), in degrees. See [`ShotCamera::aim_weight`].
    #[serde(default)]
    pub look: [f64; 2],
    /// What it aims by: 1 = at `target` (a point), 0 = along `look` (a direction), in between the two directions mixed.
    /// Animatable. Older files have no weight: they aim at their target.
    #[serde(default = "full_weight")]
    pub aim_weight: f64,
}

fn full_weight() -> f64 {
    1.0
}

/// The direction (unit) a camera looks along for a cap and an inclination in degrees. Cap 0 looks toward -z, 90 toward -x
/// (the yaw of an orbit: the eye of an orbit of yaw 0 is on +z); a negative inclination looks down.
pub fn look_direction(yaw_deg: f64, pitch_deg: f64) -> [f64; 3] {
    let (y, p) = (yaw_deg.to_radians(), pitch_deg.to_radians());
    [-y.sin() * p.cos(), p.sin(), -y.cos() * p.cos()]
}

/// The cap and inclination (degrees) of a direction: the reverse of [`look_direction`].
pub fn look_angles(dir: [f64; 3]) -> [f64; 2] {
    let n = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt().max(1e-12);
    [(-dir[0]).atan2(-dir[2]).to_degrees(), (dir[1] / n).clamp(-1.0, 1.0).asin().to_degrees()]
}

/// The direction a fraction `w` of the way from unit direction `a` to unit direction `b`, along the great circle between them.
fn slerp(a: [f64; 3], b: [f64; 3], w: f64) -> [f64; 3] {
    let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0);
    let angle = dot.acos();
    if angle < 1e-9 || (std::f64::consts::PI - angle) < 1e-9 {
        return if w < 0.5 { a } else { b };
    }
    let (ka, kb) = (((1.0 - w) * angle).sin() / angle.sin(), (w * angle).sin() / angle.sin());
    [0, 1, 2].map(|k| ka * a[k] + kb * b[k])
}

/// The depth of field of a shooting camera.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CameraDof {
    /// The distance in focus, as a fraction of the distance from the camera to its target (1 = the
    /// target is sharp).
    pub focus: f64,
    /// The blur of what is out of focus (a larger value is a wider aperture).
    pub aperture: f64,
}

impl Default for CameraDof {
    fn default() -> Self {
        CameraDof { focus: 1.0, aperture: 18.0 }
    }
}

/// Height of the film the focal lengths refer to (mm): a full-frame 36 x 24 sensor, so the lens
/// names photographers know hold (50 mm is a vertical field of about 27 degrees).
pub const SENSOR_HEIGHT_MM: f64 = 24.0;

/// The usual lenses, wide to tele (mm).
pub const FOCAL_PRESETS: [f64; 8] = [15.0, 20.0, 24.0, 28.0, 35.0, 50.0, 85.0, 135.0];

/// The focal length (mm) that gives a vertical field of view of `fov` degrees.
pub fn focal_of_fov(fov: f64) -> f64 {
    SENSOR_HEIGHT_MM * 0.5 / (fov.to_radians() * 0.5).tan().max(1e-6)
}

/// The vertical field of view (degrees) of a lens of `focal` mm.
pub fn fov_of_focal(focal: f64) -> f64 {
    2.0 * (SENSOR_HEIGHT_MM * 0.5 / focal.max(1e-3)).atan().to_degrees()
}

impl ShotCamera {
    /// A camera in front of and a little above the model, looking at its centre.
    pub fn new(id: &str, name: &str) -> ShotCamera {
        ShotCamera { id: id.into(), name: name.into(), position: [2.2, 1.0, 2.6], target: [0.0, 0.0, 0.0], fov: 35.0, space: Space::Model, dof: None, locked: false, above_ground: false, look: [0.0, 0.0], aim_weight: 1.0 }
    }

    fn to_world(&self, p: [f64; 3], ctx: &ModelContext) -> [f64; 3] {
        match self.space {
            Space::World => p,
            Space::Model | Space::Attached => [0, 1, 2].map(|k| ctx.center[k] + p[k] * ctx.radius),
        }
    }

    #[allow(clippy::wrong_self_convention)] // "from world coordinates", not a constructor
    fn from_world(&self, p: [f64; 3], ctx: &ModelContext) -> [f64; 3] {
        match self.space {
            Space::World => p,
            Space::Model | Space::Attached => [0, 1, 2].map(|k| (p[k] - ctx.center[k]) / ctx.radius),
        }
    }

    /// Aims the camera at a world point (what it looks at moves; where it stands does not).
    pub fn aim_world(&mut self, p: [f64; 3], ctx: &ModelContext) {
        self.target = self.from_world(p, ctx);
        self.aim_weight = 1.0;
        self.sync_look(ctx);
    }

    /// Where it aims in world space: the target point, or the heading it looks along, or the two mixed by `aim_weight`. The
    /// distance is that to the target point (a heading has none of its own).
    pub fn aim_point_world(&self, ctx: &ModelContext) -> [f64; 3] {
        let (eye, point) = (self.to_world(self.position, ctx), self.to_world(self.target, ctx));
        let w = self.aim_weight.clamp(0.0, 1.0);
        if w >= 1.0 {
            return point;
        }
        let to = [0, 1, 2].map(|k| point[k] - eye[k]);
        let distance = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2]).sqrt().max(ctx.radius * 0.01).max(1e-9);
        let to_point = [0, 1, 2].map(|k| to[k] / distance);
        // at the eye itself the point has no direction: the heading alone
        let toward = if (to[0] * to[0] + to[1] * to[1] + to[2] * to[2]) < 1e-18 { look_direction(self.look[0], self.look[1]) } else { to_point };
        let dir = slerp(look_direction(self.look[0], self.look[1]), toward, w);
        [0, 1, 2].map(|k| eye[k] + dir[k] * distance)
    }

    /// Aiming by the heading alone (weight 0), the point is not looked at, so nothing moves it: it goes where the heading points, at
    /// the distance it was. It then shows where the aim would be, and raising the weight later starts from there, with no jump.
    /// Returns whether the point moved.
    pub fn follow_heading(&mut self, ctx: &ModelContext) -> bool {
        if self.aim_weight > 0.0 {
            return false;
        }
        let aim = self.aim_point_world(ctx);
        let target = self.from_world(aim, ctx);
        let moved = (0..3).any(|k| (target[k] - self.target[k]).abs() > 1e-9);
        self.target = target;
        moved
    }

    /// Makes the heading the direction toward the target point: switching from the point to the heading (or moving the point
    /// with the mouse) does not move the picture, whatever the weight.
    pub fn sync_look(&mut self, ctx: &ModelContext) {
        let (eye, point) = (self.to_world(self.position, ctx), self.to_world(self.target, ctx));
        let dir = [0, 1, 2].map(|k| point[k] - eye[k]);
        if dir.iter().map(|v| v * v).sum::<f64>() > 1e-18 {
            self.look = look_angles(dir);
        }
    }

    /// Puts the target point where the camera looks along its heading (at the distance it has now): switching from a heading
    /// to a point does not move the picture.
    pub fn point_from_look(&mut self, ctx: &ModelContext) {
        let aim = self.aim_point_world(ctx);
        self.target = self.from_world(aim, ctx);
        self.aim_weight = 1.0;
    }

    /// Eye and target in world space.
    pub fn world_pose(&self, ctx: &ModelContext) -> ([f64; 3], [f64; 3]) {
        (self.to_world(self.position, ctx), self.aim_point_world(ctx))
    }

    /// The pose as an orbit camera: the target, the distance, and the angles in radians
    /// (`yaw` around +Y with 0 = +Z, `pitch` above the horizon). The eye is
    /// `target + distance * (sin(yaw) cos(pitch), sin(pitch), cos(yaw) cos(pitch))`.
    pub fn orbit(&self, ctx: &ModelContext) -> ([f64; 3], f64, f64, f64) {
        let (eye, target) = self.world_pose(ctx);
        let d = [0, 1, 2].map(|k| eye[k] - target[k]);
        let distance = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
        let yaw = d[0].atan2(d[2]);
        let pitch = (d[1] / distance).clamp(-1.0, 1.0).asin();
        (target, distance, yaw, pitch)
    }

    /// Sets the pose from an orbit camera (the reverse of [`ShotCamera::orbit`]).
    pub fn set_orbit(&mut self, target: [f64; 3], distance: f64, yaw: f64, pitch: f64, ctx: &ModelContext) {
        let eye = [target[0] + distance * yaw.sin() * pitch.cos(), target[1] + distance * pitch.sin(), target[2] + distance * yaw.cos() * pitch.cos()];
        self.position = self.from_world(eye, ctx);
        self.target = self.from_world(target, ctx);
        // the heading follows: what the view does with the mouse is both
        self.sync_look(ctx);
    }
}

/// How the pictures of several cameras make up one image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetLayout {
    /// Cells in a grid, as square as the count allows (2 cameras: side by side; 4: 2 x 2...).
    Grid,
    /// One row.
    Row,
    /// One column.
    Column,
}

/// Rows and columns for `count` cells.
pub fn sheet_grid(count: usize, layout: SheetLayout) -> (usize, usize) {
    let n = count.max(1);
    match layout {
        SheetLayout::Row => (1, n),
        SheetLayout::Column => (n, 1),
        SheetLayout::Grid => {
            let cols = (n as f64).sqrt().ceil() as usize;
            (n.div_ceil(cols), cols)
        }
    }
}

/// The pixel rectangle `(x, y, w, h)` of cell `i` in an image of `size`, with `gap` pixels between
/// cells. Cells share the image evenly; the last row may be shorter.
pub fn sheet_cell(size: (u32, u32), count: usize, layout: SheetLayout, gap: u32, i: usize) -> (u32, u32, u32, u32) {
    let (rows, cols) = sheet_grid(count, layout);
    let w = (size.0.saturating_sub(gap * (cols as u32 - 1))) / cols as u32;
    let h = (size.1.saturating_sub(gap * (rows as u32 - 1))) / rows as u32;
    let (r, c) = (i / cols, i % cols);
    (c as u32 * (w + gap), r as u32 * (h + gap), w.max(1), h.max(1))
}

/// A file-name-safe version of a camera name.
pub fn file_stem(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "camera".into() } else { s }
}

#[cfg(test)]
mod lens_tests {
    use super::*;

    #[test]
    fn focal_length_and_field_of_view_are_the_same_thing() {
        assert!((fov_of_focal(50.0) - 26.99).abs() < 0.05, "a 50 mm lens sees about 27 degrees");
        for f in FOCAL_PRESETS {
            assert!((focal_of_fov(fov_of_focal(f)) - f).abs() < 1e-6);
        }
        assert!(fov_of_focal(15.0) > fov_of_focal(135.0), "wider lens, wider field");
    }
}

#[cfg(test)]
mod aim_tests {
    use super::*;

    fn ctx() -> ModelContext {
        ModelContext { center: [0.0; 3], radius: 100.0, ground_y: 0.0 }
    }

    #[test]
    fn a_heading_and_its_angles_are_the_same_thing() {
        for (yaw, pitch) in [(0.0, 0.0), (90.0, 0.0), (-135.0, 30.0), (12.0, -48.0), (180.0, 80.0)] {
            let [y, p] = look_angles(look_direction(yaw, pitch));
            let wrapped = ((y - yaw + 540.0).rem_euclid(360.0)) - 180.0;
            assert!(wrapped.abs() < 1e-6 && (p - pitch).abs() < 1e-6, "{yaw} {pitch} -> {y} {p}");
        }
        let down = look_direction(0.0, -48.0);
        assert!(down[1] < 0.0 && down[2] < 0.0, "a negative inclination looks down, a zero cap toward -z");
    }

    #[test]
    fn switching_between_a_point_and_a_heading_moves_nothing() {
        let mut c = ShotCamera::new("c", "c");
        c.space = Space::World;
        c.position = [5.0, 20.0, 40.0];
        c.target = [-3.0, 4.0, -8.0];
        let before = c.aim_point_world(&ctx());
        c.sync_look(&ctx());
        c.aim_weight = 0.0;
        let along = c.aim_point_world(&ctx());
        assert!((0..3).all(|k| (before[k] - along[k]).abs() < 1e-6), "the heading is the way to the point");
        c.look[1] -= 20.0;
        c.point_from_look(&ctx());
        assert_eq!(c.aim_weight, 1.0);
        let now = c.aim_point_world(&ctx());
        assert!(now[1] < before[1], "the point went down with the heading");
        let d = |a: [f64; 3], b: [f64; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt();
        assert!((d(now, c.position) - d(before, c.position)).abs() < 1e-6, "at the same distance");
    }

    #[test]
    fn a_camera_aiming_by_its_heading_carries_its_point_along() {
        let mut c = ShotCamera::new("c", "C");
        c.position = [0.0, 0.0, 0.0];
        c.target = [0.0, 0.0, -5.0];
        c.sync_look(&ctx());
        c.aim_weight = 0.0;
        c.position = [3.0, 1.0, 2.0]; // the eye moves, the point stays behind...
        assert!(c.follow_heading(&ctx()));
        // ...until it follows: on the heading ray, at the distance it now has
        let eye = c.position;
        let d = |a: [f64; 3], b: [f64; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt();
        assert!(d(c.target, eye) > 1.0);
        let dir = look_direction(c.look[0], c.look[1]);
        let along = [0, 1, 2].map(|k| eye[k] + dir[k] * d(c.target, eye));
        assert!(d(along, c.target) < 1e-6, "the point is on the ray of the heading");
        assert!(!c.follow_heading(&ctx()), "and stays there");
        c.aim_weight = 0.5;
        c.target = [9.0, 9.0, 9.0];
        assert!(!c.follow_heading(&ctx()), "a point that counts is left alone");
        assert_eq!(c.target, [9.0, 9.0, 9.0]);
    }

    #[test]
    fn an_old_camera_without_a_weight_aims_at_its_target() {
        let c: ShotCamera = serde_json::from_str(r#"{"id":"c","name":"c","position":[0,0,0],"target":[0,0,-1],"fov":35,"space":"world"}"#).unwrap();
        assert_eq!(c.aim_weight, 1.0);
        assert_eq!(c.aim_point_world(&ctx()), [0.0, 0.0, -1.0]);
    }
}
