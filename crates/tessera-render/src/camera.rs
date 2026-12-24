use glam::camera::rh::{proj::directx, view};
use glam::{Mat4, Vec3};

/// Orbit camera around a target, Y up (the renderer turns LDraw's Y-down model half a turn about X).
#[derive(Debug, Clone, Copy)]
pub struct Camera {
    pub target: Vec3,
    pub distance: f32,
    /// Radians, around the Y axis.
    pub yaw: f32,
    /// Radians, above the horizon (clamped just short of the poles).
    pub pitch: f32,
    /// Vertical field of view, radians.
    pub fov: f32,
    /// Sideways shift of the eye (world units, along [`Camera::right`]), for the two eyes of a stereo
    /// picture: the camera moves with its target and the frustum is sheared so that the target plane
    /// has no parallax. Zero for an ordinary camera.
    pub eye_offset: f32,
    /// Where the natural picture goes in the image, `[centre x, centre y, scale x, scale y]` in normalised device
    /// coordinates (y up): the camera is fitted as if the image were that smaller window, and what lies outside it
    /// is still drawn. `None`: the picture is the whole image.
    pub window: Option<[f32; 4]>,
}

impl Camera {
    pub fn fit(center: Vec3, radius: f32) -> Camera {
        let fov = 45f32.to_radians();
        Camera {
            target: center,
            distance: radius / (fov * 0.5).sin() * 0.8,
            yaw: 0.6,
            pitch: 0.45,
            fov,
            eye_offset: 0.0,
            window: None,
        }
    }

    /// Re-centres and re-distances the camera so `points` fill the view (keeping yaw/pitch/fov).
    /// A few iterations are enough: the perspective makes the exact solution implicit.
    pub fn fit_to_points(&mut self, points: &[Vec3], aspect: f32) {
        if points.is_empty() {
            return;
        }
        let ty = (self.fov * 0.5).tan();
        let tx = ty * aspect;
        // Start from the bounding sphere: every point is then in front of the camera, which the
        // refinement below relies on (a point behind it has no meaningful screen position).
        let (lo, hi) = points.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(l, h), p| (l.min(*p), h.max(*p)));
        let radius = ((hi - lo).length() * 0.5).max(1e-3);
        self.target = (lo + hi) * 0.5;
        self.distance = radius / (self.fov * 0.5).sin().min((tx / (1.0 + tx * tx).sqrt()).max(1e-3)) * 1.05;
        let (box_lo, box_hi) = (lo, hi);
        for _ in 0..40 {
            let v = view::look_at_mat4(self.eye(), self.target, Vec3::Y);
            let (mut lo, mut hi) = (glam::Vec2::splat(f32::MAX), glam::Vec2::splat(f32::MIN));
            let mut depth = 0.0;
            for p in points {
                let c = v.transform_point3(*p);
                let d = (-c.z).max(1e-3);
                let n = glam::Vec2::new(c.x / d / tx, c.y / d / ty);
                lo = lo.min(n);
                hi = hi.max(n);
                depth += d;
            }
            depth /= points.len() as f32;
            let (centre, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
            let fwd = (self.target - self.eye()).normalize();
            let right = fwd.cross(Vec3::Y).normalize();
            let up = right.cross(fwd);
            // half a step: a long part close to the camera overshoots with whole ones, and the loop then runs away
            self.target += (right * centre.x * tx * depth + up * centre.y * ty * depth) * 0.5;
            // never far from the part: a runaway loop would leave it behind
            self.target = self.target.clamp(box_lo - Vec3::splat(radius), box_hi + Vec3::splat(radius));
            // 0.92: leave a small margin around the model.
            // and never inside the sphere of the part: a point passing behind the eye has no place on the screen
            self.distance = (self.distance * (half.x.max(half.y) / 0.92).clamp(0.5, 2.0).sqrt()).max(radius * 1.05);
        }
    }

    /// Ray through a point of the view, in the renderer's Y-up space. `ndc` is in [-1, 1] with
    /// y pointing up (screen y runs down, so flip it when converting from pixels).
    pub fn ray(&self, ndc: (f32, f32), aspect: f32) -> (Vec3, Vec3) {
        let inv = self.view_proj(aspect).inverse();
        let near = inv.project_point3(Vec3::new(ndc.0, ndc.1, 0.0));
        let far = inv.project_point3(Vec3::new(ndc.0, ndc.1, 1.0));
        (near, (far - near).normalize())
    }

    pub fn eye(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + self.distance * Vec3::new(sy * cp, sp, cy * cp) + self.right() * self.eye_offset
    }

    /// The camera's right, horizontal, from the yaw alone (so it is defined looking straight down).
    pub fn right(&self) -> Vec3 {
        let (s, c) = self.yaw.sin_cos();
        Vec3::new(c, 0.0, -s)
    }

    pub fn orbit(&mut self, dyaw: f32, dpitch: f32) {
        self.yaw += dyaw;
        let lim = 89f32.to_radians();
        self.pitch = (self.pitch + dpitch).clamp(-lim, lim);
    }

    /// Turns the camera on the spot: the eye stays where it is and the target moves around it
    /// (the look of a VR headset). The angles are those of `orbit`, applied to the view direction.
    pub fn look_around(&mut self, dyaw: f32, dpitch: f32) {
        let eye = self.target + self.distance * Vec3::new(self.yaw.sin() * self.pitch.cos(), self.pitch.sin(), self.yaw.cos() * self.pitch.cos());
        self.orbit(dyaw, dpitch);
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target = eye - self.distance * Vec3::new(sy * cp, sp, cy * cp);
    }

    /// Keeps the eye (and what it looks at) above a floor: a camera that went under the ground would
    /// see nothing. The target is lifted to the floor if it is below it, then the camera tips up
    /// (raising its pitch) just enough that the eye stands `margin` above the floor.
    pub fn keep_above(&mut self, floor_y: f32, margin: f32) {
        self.target.y = self.target.y.max(floor_y);
        let needed = (floor_y + margin - self.target.y) / self.distance.max(1e-3);
        if needed > self.pitch.sin() {
            self.pitch = needed.min(89f32.to_radians().sin()).asin();
        }
    }

    /// Aims the camera at `point` without moving the eye: the target becomes that point and the
    /// distance, yaw and pitch are recomputed from the eye. (The eye and the focal length stay: only
    /// what it looks at, and so what it turns about, changes.)
    pub fn aim_at(&mut self, point: Vec3) {
        let eye = self.eye() - self.right() * self.eye_offset;
        let d = eye - point;
        let distance = d.length();
        if !(distance.is_finite() && distance > 1e-3) {
            return;
        }
        self.target = point;
        self.distance = distance;
        self.yaw = d.x.atan2(d.z);
        self.pitch = (d.y / distance).clamp(-1.0, 1.0).asin().clamp(-89f32.to_radians(), 89f32.to_radians());
    }

    /// Lifts the whole camera (the eye and what it looks at) so that the eye stands `margin` above `floor`: a camera
    /// that went into the relief comes out of it, keeping its direction. Nothing moves when it is above.
    pub fn lift_eye_above(&mut self, floor: f32, margin: f32) {
        let low = floor + margin - self.eye().y;
        if low > 0.0 {
            self.target.y += low;
        }
    }

    /// Pan along one axis only (`horizontal` or vertical) in a drag of `dx`, `dy` view heights:
    /// what Shift does to a pan, so a camera slides level or plumb.
    pub fn pan_axis(&mut self, dx: f32, dy: f32, horizontal: bool) {
        if horizontal {
            self.pan(dx, 0.0);
        } else {
            self.pan(0.0, dy);
        }
    }

    /// [`Camera::orbit`] about any point: it stays where it is on the screen while the view turns.
    pub fn orbit_about(&mut self, pivot: Vec3, dyaw: f32, dpitch: f32) {
        let basis = |c: &Camera| {
            let (sy, cy) = c.yaw.sin_cos();
            let (sp, cp) = c.pitch.sin_cos();
            let back = Vec3::new(sy * cp, sp, cy * cp);
            let right = c.right();
            (right, back.cross(right), back)
        };
        let offset = self.target - pivot;
        let (r, u, b) = basis(self);
        let local = Vec3::new(offset.dot(r), offset.dot(u), offset.dot(b));
        self.orbit(dyaw, dpitch);
        let (r, u, b) = basis(self);
        self.target = pivot + r * local.x + u * local.y + b * local.z;
    }

    /// [`Camera::zoom`] toward any point: it stays where it is on the screen.
    pub fn zoom_toward(&mut self, point: Vec3, factor: f32) {
        let factor = factor.max(1.0 / self.distance.max(1.0));
        self.target = point + (self.target - point) * factor;
        self.distance *= factor;
    }

    pub fn zoom(&mut self, factor: f32) {
        self.distance = (self.distance * factor).max(1.0);
    }

    /// Moves the camera and its target together along the view direction (fly forward when `amount` > 0, back when < 0),
    /// `amount` in world units. The distance to the target stays: what the camera turns about is the new point.
    pub fn advance(&mut self, amount: f32) {
        let fwd = (self.target - self.eye()).normalize_or_zero();
        self.target += fwd * amount;
    }

    /// Pan in the screen plane; `dx`, `dy` are fractions of the view height.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let fwd = (self.target - self.eye()).normalize();
        let right = fwd.cross(Vec3::Y).normalize();
        let up = right.cross(fwd);
        let h = 2.0 * self.distance * (self.fov * 0.5).tan();
        self.target += (-dx * right + dy * up) * h;
    }

    /// The near and far planes: they follow the distance so a tiny part and a huge model both keep
    /// depth precision.
    pub fn near_far(&self) -> (f32, f32) {
        self.near_far_covering(0.0)
    }

    /// Like [`Camera::near_far`], with the far plane pushed out to `reach` (world units from the
    /// eye) when the scene goes further than the distance to the target says: a ground that is
    /// tens of radii wide, or an eye that has flown far from the model, must not be cut off.
    pub fn near_far_covering(&self, reach: f32) -> (f32, f32) {
        ((self.distance * 0.02).max(0.5), (self.distance * 20.0 + 1000.0).max(reach * 1.05))
    }

    /// The camera of one eye: `side` is -1 (left) or 1 (right), `separation` the distance between
    /// the eyes as a fraction of the distance to the target. Both eyes look the same way and are
    /// moved sideways (no turning toward the target, so nothing degenerates looking straight down);
    /// the frustum is sheared so that the target plane shows no parallax.
    pub fn eye_camera(&self, side: f32, separation: f32) -> Camera {
        Camera { eye_offset: self.eye_offset + side * 0.5 * separation * self.distance, ..*self }
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.view_proj_covering(aspect, 0.0)
    }

    /// [`Camera::view_proj`] with the far plane reaching at least `reach` (see [`Camera::near_far_covering`]).
    pub fn view_proj_covering(&self, aspect: f32, reach: f32) -> Mat4 {
        let (near, far) = self.near_far_covering(reach);
        // with a window the natural picture has the window's own proportions
        let natural = self.window.map_or(aspect, |[_, _, sx, sy]| aspect * sx / sy);
        let mut p = directx::perspective(self.fov, natural, near, far);
        if self.eye_offset != 0.0 {
            // x' = x - (offset / distance) * z: the target plane (z = -distance) is shifted back
            p.z_axis.x -= p.x_axis.x * self.eye_offset / self.distance.max(1e-3);
        }
        if let Some([cx, cy, sx, sy]) = self.window {
            p = Mat4::from_cols(glam::Vec4::new(sx, 0.0, 0.0, 0.0), glam::Vec4::new(0.0, sy, 0.0, 0.0), glam::Vec4::new(0.0, 0.0, 1.0, 0.0), glam::Vec4::new(cx, cy, 0.0, 1.0)) * p;
        }
        p * view::look_at_mat4(self.eye(), self.target + self.right() * self.eye_offset, Vec3::Y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ndc(cam: &Camera, aspect: f32, p: Vec3) -> glam::Vec2 {
        let c = cam.view_proj(aspect) * p.extend(1.0);
        glam::Vec2::new(c.x / c.w, c.y / c.w)
    }

    #[test]
    fn the_far_plane_follows_the_scene_not_only_the_distance() {
        let cam = Camera::fit(Vec3::ZERO, 100.0);
        let (_, far) = cam.near_far();
        assert!(far < 50_000.0);
        let (near, far_wide) = cam.near_far_covering(80_000.0);
        assert!(far_wide >= 80_000.0, "a 80 000 unit ground is inside the far plane");
        assert_eq!(cam.near_far_covering(10.0).1, far, "a small scene keeps the distance-based plane");
        assert!(near > 0.0 && far_wide / near < 1.0e6, "depth precision stays usable");
    }

    #[test]
    fn aiming_at_a_point_turns_the_camera_without_moving_the_eye() {
        let mut cam = Camera::fit(Vec3::ZERO, 100.0);
        let eye = cam.eye();
        let fov = cam.fov;
        let p = Vec3::new(40.0, 10.0, -30.0);
        cam.aim_at(p);
        assert!((cam.eye() - eye).length() < 1e-3, "the eye stays");
        assert_eq!((cam.target, cam.fov), (p, fov));
        assert!((cam.distance - (eye - p).length()).abs() < 1e-3);
        // the centre of the view now goes through the point
        let (o, d) = cam.ray((0.0, 0.0), 1.0);
        let along = (p - o).dot(d);
        assert!((o + d * along - p).length() < 0.5, "the centre ray hits the point");
    }

    #[test]
    fn a_pan_along_one_axis_moves_only_that_way() {
        let mut cam = Camera::fit(Vec3::ZERO, 100.0);
        let start = cam.target;
        cam.pan_axis(0.1, 0.5, true);
        let moved = cam.target - start;
        assert!(moved.y.abs() < 1e-3, "horizontal pan stays level: {moved:?}");
        let mut cam = Camera::fit(Vec3::ZERO, 100.0);
        cam.pan_axis(0.5, 0.1, false);
        let moved = cam.target - start;
        assert!(moved.x.abs() < 1e-3 && moved.z.abs() < 1e-3 || moved.y.abs() > 1e-3, "vertical pan moves up");
    }

    #[test]
    fn advancing_moves_the_eye_and_the_target_along_the_view_and_keeps_the_distance() {
        let mut cam = Camera::fit(Vec3::new(0.0, 50.0, 0.0), 100.0);
        cam.orbit(0.7, 0.3);
        let (eye, target, dist) = (cam.eye(), cam.target, cam.distance);
        let fwd = (target - eye).normalize();
        cam.advance(40.0);
        assert!((cam.eye() - (eye + fwd * 40.0)).length() < 1e-2);
        assert!((cam.target - (target + fwd * 40.0)).length() < 1e-2);
        assert_eq!(cam.distance, dist);
        cam.advance(-40.0);
        assert!((cam.eye() - eye).length() < 1e-2, "back where it was");
    }

    #[test]
    fn turning_and_zooming_about_a_point_keeps_it_in_its_place_on_screen() {
        let mut cam = Camera::fit(Vec3::new(0.0, 50.0, 0.0), 100.0);
        let p = Vec3::new(40.0, 10.0, -30.0);
        let before = ndc(&cam, 1.5, p);
        let (distance, reach) = (cam.distance, (cam.eye() - p).length());
        cam.orbit_about(p, 0.7, 0.3);
        assert!((ndc(&cam, 1.5, p) - before).length() < 1e-3, "{:?} {before:?}", ndc(&cam, 1.5, p));
        assert!((cam.distance - distance).abs() < 1e-3 && ((cam.eye() - p).length() - reach).abs() < 1e-2);
        let before = ndc(&cam, 1.5, p);
        cam.zoom_toward(p, 0.5);
        assert!((ndc(&cam, 1.5, p) - before).length() < 1e-3);
        assert!(((cam.eye() - p).length() - reach * 0.5).abs() < 1e-2);
        cam.zoom_toward(p, 0.0);
        assert!(cam.distance >= 0.99, "never inside out: {}", cam.distance);
    }

    #[test]
    fn looking_around_keeps_the_eye_and_moves_the_target() {
        let mut cam = Camera::fit(Vec3::new(0.0, 50.0, 0.0), 100.0);
        let (eye, target) = (cam.eye(), cam.target);
        cam.look_around(0.4, -0.2);
        assert!((cam.eye() - eye).length() < 1e-2, "{:?} {:?}", cam.eye(), eye);
        assert!((cam.target - target).length() > 1.0);
    }

    #[test]
    fn the_camera_cannot_go_under_the_floor() {
        let mut cam = Camera::fit(Vec3::new(0.0, 50.0, 0.0), 100.0);
        cam.distance = 400.0;
        // Orbit down below the horizon: the eye would be at y = 50 + 400 * sin(-60 deg) < 0.
        cam.pitch = (-60f32).to_radians();
        assert!(cam.eye().y < 0.0);
        cam.keep_above(0.0, 5.0);
        assert!(cam.eye().y >= 5.0 - 1e-3, "{}", cam.eye().y);
        // The target did not move, and the distance is kept.
        assert_eq!((cam.target, cam.distance), (Vec3::new(0.0, 50.0, 0.0), 400.0));
        // A camera already above is left alone.
        let mut high = Camera::fit(Vec3::new(0.0, 50.0, 0.0), 100.0);
        high.pitch = 0.5;
        let before = high.pitch;
        high.keep_above(0.0, 5.0);
        assert_eq!(high.pitch, before);
        // A target below the floor is lifted to it.
        let mut low = Camera::fit(Vec3::new(0.0, -80.0, 0.0), 100.0);
        low.keep_above(0.0, 5.0);
        assert!(low.target.y >= 0.0 && low.eye().y >= 5.0 - 1e-3);
    }

    #[test]
    fn the_centre_ray_goes_through_the_target() {
        let cam = Camera::fit(Vec3::new(10.0, 20.0, 30.0), 50.0);
        let (o, d) = cam.ray((0.0, 0.0), 1.6);
        let t = (cam.target - o).dot(d);
        assert!((o + d * t - cam.target).length() < 0.01);
        assert!((o - cam.eye()).length() < cam.distance); // starts in front of the eye
    }

    #[test]
    fn fit_centres_an_off_centre_cloud_and_keeps_it_in_view() {
        let pts: Vec<Vec3> = [(-10., 0., 0.), (300., 0., 0.), (300., 80., 40.), (-10., 80., 40.)]
            .iter()
            .map(|&(x, y, z)| Vec3::new(x, y, z))
            .collect();
        let mut cam = Camera::fit(Vec3::ZERO, 10.0); // deliberately far off
        cam.fit_to_points(&pts, 1.6);
        let n: Vec<_> = pts.iter().map(|p| ndc(&cam, 1.6, *p)).collect();
        let (lo, hi) = n.iter().fold((glam::Vec2::splat(9.), glam::Vec2::splat(-9.)), |(l, h), p| (l.min(*p), h.max(*p)));
        assert!(lo.x >= -1.0 && lo.y >= -1.0 && hi.x <= 1.0 && hi.y <= 1.0, "{lo:?} {hi:?}");
        let c = (lo + hi) * 0.5;
        assert!(c.length() < 0.05, "centre {c:?}");
    }
}

#[cfg(test)]
mod fit_tests {
    use super::*;

    /// A long beam seen from the default angle in a wide view: the fit must stay on the beam.
    #[test]
    fn a_camera_in_the_relief_is_lifted_with_its_aim() {
        let mut cam = Camera::fit(Vec3::ZERO, 10.0);
        let (eye, target) = (cam.eye(), cam.target);
        cam.lift_eye_above(eye.y - 50.0, 5.0);
        assert_eq!(cam.target, target, "above: nothing moves");
        cam.lift_eye_above(eye.y + 20.0, 5.0);
        assert!((cam.eye().y - (eye.y + 25.0)).abs() < 1e-3);
        assert!((cam.target.y - target.y - 25.0).abs() < 1e-3);
    }

    #[test]
    fn a_long_part_is_framed_on_its_own_middle() {
        let pts: Vec<Vec3> = (0..8).map(|i| Vec3::new(if i & 1 == 0 { -9.0 } else { 9.0 }, if i & 2 == 0 { -10.0 } else { 10.0 }, if i & 4 == 0 { -69.0 } else { 69.0 })).collect();
        for aspect in [0.6f32, 0.9, 1.0, 1.5, 2.0] {
            let mut cam = Camera::fit(Vec3::ZERO, 40.0);
            cam.fit_to_points(&pts, aspect);
            // the target stays on the part, and the whole part is in the picture
            assert!(cam.target.abs().cmple(Vec3::new(9.0, 10.0, 69.0) + Vec3::splat(40.0)).all(), "aspect {aspect}: target {:?}", cam.target);
            let m = cam.view_proj(aspect);
            for p in &pts {
                let c = m.project_point3(*p);
                assert!(c.x.abs() <= 1.0 && c.y.abs() <= 1.0, "aspect {aspect}: {p:?} is off the picture at {c:?}");
            }
        }
    }
}
