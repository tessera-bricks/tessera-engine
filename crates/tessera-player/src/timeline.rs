//! The animation of a live scene: the playhead, playing and looping, showing a time in the staging,
//! the shooting cameras, the view camera and the model's placement, keying what is framed, spins, and
//! rendering the animation as a numbered image sequence.
//!
//! The animation itself is the `tessera-timeline` crate (plain data, no drawing); this is the glue
//! that applies a time to the live scene. Everything the user reads is a [`Msg`] (key + arguments).

use crate::assembly::{part_transforms, ModelAssembly};
use crate::shots::ShotState;
use crate::stage::Stage;
use glam::{Mat4, Quat, Vec3};
use tessera_render::{Backdrop, Camera, Renderer, Scene};
use tessera_stage::ModelContext;
use tessera_timeline::{Animatable, Easing, Extras, ModelState, PropKind, SceneProps, Timeline, ViewPose};

mod keys;
mod sequence;
pub use sequence::{FRAMES_PER_REDRAW, Job};

/// A message for the user as data: a key and its arguments. The window turns it into text in the
/// current language (this crate has no texts).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Msg {
    pub key: &'static str,
    pub args: Vec<String>,
}

impl Msg {
    pub fn new(key: &'static str, args: &[&str]) -> Msg {
        Msg { key, args: args.iter().map(|a| a.to_string()).collect() }
    }

    pub fn key(key: &'static str) -> Msg {
        Msg { key, args: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.key.is_empty()
    }
}

pub struct TimelineState {
    pub tl: Timeline,
    /// What the author says of the composition (kept here because it goes in and out of archives with the animation).
    pub meta: crate::archive::ArchiveMeta,
    /// The playhead, in seconds.
    pub time: f64,
    pub playing: bool,
    pub looping: bool,
    /// While playing, look through the camera the cuts choose.
    pub follow_cuts: bool,
    /// The montage: the view always looks through the camera the cuts choose at the playhead, playing or not (seeking shows the
    /// final edit). Set by the window from the View menu.
    pub montage: bool,
    /// The easing new keys get.
    pub easing: Easing,
    pub selected_track: Option<String>,
    pub status: Msg,
    /// Where sequences go: `<shots_dir>/<model>-sequence/`.
    pub shots_dir: String,
    /// Where the next sequence goes instead of `<shots_dir>/<model>-sequence` (taken by the job when it starts).
    pub export_dir: Option<String>,
    /// The next sequence covers only the work zone (else the whole duration).
    pub export_zone: bool,
    /// The user moved the playhead or changed the timeline: show that time.
    pub dirty: bool,
    pub last: Option<web_time::Instant>,
    /// "Render" was pressed.
    pub render_requested: bool,
    pub job: Option<Job>,
    /// The last sequence that rendered without error, until the application takes it (to make a
    /// video of it: that needs a process, so it is not done here, the crate also runs in the browser).
    pub finished: Option<Job>,
    /// What is not in the staging or the cameras: the model's placement, the view, the setting on/off.
    pub extras: Extras,
    /// The object whose properties the panel lists (`lights/key`, `model`...).
    pub object: Option<String>,
    /// Reframing an animated camera while looking through it records a key at the playhead.
    pub auto_key: bool,
    /// Seconds over which the turn of a camera's gaze is softened while playing and rendering (0 = exactly as keyed): what
    /// keeps a camera that travels past the point it looks at from spinning round in a few frames. Editing and scrubbing
    /// always show the exact aim.
    pub pivot_smooth: f64,
    /// The last frame showed the softened aim: the exact one is put back when playing stops.
    smoothed: bool,
    /// The framing of the camera being looked through as of the last frame, to tell the user's
    /// changes from the animation's.
    pub cam_snapshot: Option<(String, [f64; 12])>,
    /// The aim weight of each camera (`cameras/<id>`) as it is now, for the panel to tell which of its keys count.
    pub aim_weights: std::collections::HashMap<String, f64>,
    /// What the properties of the animated objects held after the last frame (by path): a difference at the next one is the
    /// user's edit, which the auto-key records.
    applied: std::collections::HashMap<String, f64>,
    /// The spin generator: how many turns (any number, negative = the other way), over how long, of what.
    pub spin_turns: f64,
    pub spin_seconds: f64,
    pub spin_path: Option<String>,
    /// The formulas that gave no value at the last frame: (destination, what is wrong).
    pub formula_errors: Vec<(String, String)>,
    /// The part of the timeline that plays and loops (`None`: all of it).
    pub work: Option<(f64, f64)>,
    /// The assembly of the model: where its parts are (the numbers and the choices are
    /// `extras.model.assembly`, animated). One per model once a scene holds several.
    pub assembly: ModelAssembly,
}

impl Default for TimelineState {
    fn default() -> Self {
        TimelineState {
            meta: Default::default(),
            tl: Timeline::default(),
            time: 0.0,
            playing: false,
            looping: true,
            follow_cuts: true,
            montage: false,
            easing: Easing::Smooth,
            selected_track: None,
            status: Msg::default(),
            shots_dir: "tessera-shots".into(),
            export_dir: None,
            export_zone: false,
            dirty: false,
            last: None,
            render_requested: false,
            job: None,
            finished: None,
            extras: Extras::default(),
            object: None,
            auto_key: true,
            pivot_smooth: 0.0,
            smoothed: false,
            cam_snapshot: None,
            aim_weights: Default::default(),
            applied: Default::default(),
            spin_turns: 1.0,
            spin_seconds: 4.0,
            spin_path: None,
            formula_errors: Vec::new(),
            work: None,
            assembly: ModelAssembly::default(),
        }
    }
}

/// The easing a new key gets for a property: a switch or a choice holds, the rest use the chosen one.
pub fn easing_for(path: &str, chosen: Easing) -> Easing {
    if matches!(PropKind::of(path), PropKind::Switch | PropKind::Choice) {
        Easing::Step
    } else {
        chosen
    }
}

/// What frames a shooting camera: position, target, field of view, and its depth of field (focus,
/// aperture; zero when it has none).
pub fn framing(c: &tessera_stage::ShotCamera) -> [f64; 12] {
    let (focus, aperture) = c.dof.map_or((0.0, 0.0), |d| (d.focus, d.aperture));
    [c.position[0], c.position[1], c.position[2], c.target[0], c.target[1], c.target[2], c.fov, focus, aperture, c.look[0], c.look[1], c.aim_weight]
}

pub fn pose_of(c: &Camera) -> ViewPose {
    ViewPose { target: [c.target.x as f64, c.target.y as f64, c.target.z as f64], distance: c.distance as f64, yaw: (c.yaw as f64).to_degrees(), pitch: (c.pitch as f64).to_degrees(), fov: (c.fov as f64).to_degrees() }
}

pub fn apply_pose(c: &mut Camera, p: &ViewPose) {
    c.target = Vec3::new(p.target[0] as f32, p.target[1] as f32, p.target[2] as f32);
    c.distance = (p.distance as f32).max(1e-3);
    c.yaw = (p.yaw as f32).to_radians();
    c.pitch = (p.pitch as f32).to_radians().clamp(-89f32.to_radians(), 89f32.to_radians());
    c.fov = (p.fov as f32).to_radians().clamp(5f32.to_radians(), 120f32.to_radians());
}

/// Puts a model on its scenes: `world` for the whole, and the transform of each part its assembly displaces.
pub fn place_scenes(renderer: &Renderer, scenes: &[&Scene], world: Mat4, model: &ModelState, assembly: &ModelAssembly) {
    renderer.set_look(tessera_render::Look::from_number(model.look));
    let parts = match &assembly.layout {
        Some(l) if !model.assembly.is_identity() => part_transforms(l, &model.assembly),
        _ => Vec::new(),
    };
    for sc in scenes {
        sc.set_parts(renderer.queue(), world, &parts);
    }
}

/// The world transform of the model: scaled and turned about its centre, then lifted by `position`
/// (in model radii). Y-up world, as the renderer's `Scene::set_transform` wants.
pub fn model_matrix(m: &tessera_timeline::ModelState, ctx: &ModelContext) -> Mat4 {
    if m.is_identity() {
        return Mat4::IDENTITY;
    }
    let c = Vec3::new(ctx.center[0] as f32, ctx.center[1] as f32, ctx.center[2] as f32);
    let q = Quat::from_euler(glam::EulerRot::YXZ, (m.rotation[1] as f32).to_radians(), (m.rotation[0] as f32).to_radians(), (m.rotation[2] as f32).to_radians());
    let shift = Vec3::new(m.position[0] as f32, m.position[1] as f32, m.position[2] as f32) * ctx.radius as f32;
    Mat4::from_translation(c + shift) * Mat4::from_quat(q) * Mat4::from_scale(Vec3::splat(m.scale as f32)) * Mat4::from_translation(-c)
}

impl TimelineState {
    /// Advances the playhead by the real time since the last call while playing. Returns whether the
    /// window must keep redrawing (playing, or a sequence is being rendered).
    pub fn tick(&mut self, now: web_time::Instant) -> bool {
        let dt = self.last.map_or(0.0, |l| now.duration_since(l).as_secs_f64().min(0.25));
        self.last = Some(now);
        if self.playing {
            self.time += dt;
            self.dirty = true;
            let (a, b) = self.work_zone();
            if self.time >= b {
                if self.looping {
                    self.time = a + (self.time - a) % (b - a).max(0.05);
                } else {
                    self.time = b;
                    self.playing = false;
                }
            }
        }
        self.playing || self.job.is_some()
    }

    /// Whether the cuts drive the view.
    pub fn following(&self) -> bool {
        (self.follow_cuts && self.playing) || self.montage
    }

    /// The part of the timeline that plays: the work zone, clamped inside the duration, else all of it.
    pub fn work_zone(&self) -> (f64, f64) {
        match self.work {
            Some((a, b)) if b > a => (a.clamp(0.0, self.tl.duration), b.clamp(0.0, self.tl.duration)),
            _ => (0.0, self.tl.duration),
        }
    }

    /// The first frame and the number of frames a sequence renders: the work zone when `zone`, else all of it.
    pub fn export_frames(&self, zone: bool) -> (usize, usize) {
        if !zone {
            return (0, self.tl.frame_count());
        }
        let (a, b) = self.work_zone();
        let first = (a * self.tl.fps).round().max(0.0) as usize;
        let last = ((b * self.tl.fps).round() as usize).min(self.tl.frame_count() - 1).max(first);
        (first, last - first + 1)
    }

    /// The world transform the model should have now.
    pub fn model_matrix(&self, ctx: &ModelContext) -> Mat4 {
        model_matrix(&self.extras.model, ctx)
    }

    /// Puts the model on `scenes`: its placement, and the parts that fly in or apart (when there is a layout and
    /// the assembly is not at rest).
    pub fn place(&self, renderer: &Renderer, scenes: &[&Scene], world: Mat4) {
        place_scenes(renderer, scenes, world, &self.extras.model, &self.assembly);
    }

    /// Shows the playhead's time in the live scene (when it moved or the timeline changed): the
    /// staging, the shooting cameras, the view camera, the build step, the setting on/off. The
    /// model's transform is kept in `extras` for the window to put on its scenes.
    ///
    /// While looking through a shooting camera the view *is* that camera (the mouse moves it), so
    /// after the animation moves the camera the view is put back on it, and a reframing by the user
    /// is recorded as a key when that camera is already animated (auto-key).
    pub fn update(&mut self, stage: &mut Stage, shots: &mut ShotState, view: &mut Camera, step: Option<(&mut u32, u32)>, ctx: &ModelContext) {
        // What the user can also change by hand is read first, so a key records it and an
        // untouched property keeps following the user.
        self.extras.stage_on = stage.enabled;
        if shots.looking.is_none() {
            self.extras.view = pose_of(view);
        }
        if let Some((s, _)) = &step {
            self.extras.model.step = **s as f64;
        }
        self.auto_key_framing(shots);
        // Anything else the user moved on an object that is already animated (a light, a solid, the model...) is keyed too.
        self.auto_key_edits(stage, shots);
        // Playing stopped on a softened aim: show the exact one again.
        let soften = self.playing && self.pivot_smooth > 0.0;
        if self.smoothed && !soften {
            self.smoothed = false;
            self.dirty = true;
        }
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        let out = if self.tl.is_empty() {
            Default::default()
        } else {
            let out = self.tl.apply(self.time, &mut SceneProps { stage: &mut stage.state, cameras: &mut shots.cameras, extras: &mut self.extras });
            if soften {
                self.tl.soften_gaze(self.time, self.pivot_smooth, &mut shots.cameras);
                self.smoothed = true;
            }
            out
        };
        self.formula_errors = out.errors.clone();
        self.remember_applied(stage, shots);
        if (out.written > 0 || !self.tl.is_empty()) && stage.enabled {
            stage.mark_changed();
        }
        // Writing back what lives outside the staging.
        if self.extras.stage_on != stage.enabled {
            stage.enabled = self.extras.stage_on;
            stage.mark_changed();
        }
        if self.following() {
            if let Some(id) = out.camera.as_deref() {
                if let Some(i) = shots.cameras.iter().position(|c| c.id == id) {
                    if shots.looking != Some(i) || shots.looking_comp.is_some() {
                        shots.look(Some(i));
                    }
                } else if stage.state.compositions.iter().any(|c| c.id == id) && shots.looking_comp.as_deref() != Some(id) {
                    shots.look(None);
                    shots.looking_comp = Some(id.to_string());
                }
            }
        }
        // the animation wrote the points of the cameras too: those aiming by their heading take it back
        for c in &mut shots.cameras {
            c.follow_heading(ctx);
        }
        match shots.looking {
            // The animation moved this camera: the view goes with it (else the next frame would copy
            // the old view back over the camera).
            Some(i) if i < shots.cameras.len() => {
                *view = shots.camera_of(i, ctx);
                shots.view_shows(view);
                self.cam_snapshot = Some((shots.cameras[i].id.clone(), framing(&shots.cameras[i])));
            }
            _ => apply_pose(view, &self.extras.view),
        }
        if let Some((s, last)) = step {
            *s = (self.extras.model.step.round() as i64).clamp(1, last.max(1) as i64) as u32;
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_stage::LightKind;

    const CTX: ModelContext = ModelContext { center: [0.0, 50.0, 0.0], radius: 100.0, ground_y: 0.0 };

    #[test]
    fn a_sequence_covers_the_work_zone_or_everything() {
        let mut s = TimelineState::default();
        s.tl.duration = 10.0;
        s.tl.fps = 30.0;
        assert_eq!(s.export_frames(false), (0, 301));
        assert_eq!(s.export_frames(true), (0, 301));
        s.work = Some((2.0, 4.0));
        assert_eq!(s.export_frames(true), (60, 61));
        assert_eq!(s.export_frames(false), (0, 301));
    }

    fn stage() -> Stage {
        Stage::with_preset("plateau").unwrap()
    }

    #[test]
    fn keying_the_selection_keys_every_property_of_the_object_at_the_playhead() {
        let mut tu = TimelineState::default();
        let mut st = stage();
        let mut shots = ShotState::default();
        tu.time = 1.5;
        let n = tu.key_object(&mut st, &mut shots, "lights/key");
        assert!(n >= 8, "intensity, position, target, angle, penumbra, colour: {n}");
        let tr = tu.tl.track("lights/key/intensity").unwrap();
        assert_eq!((tr.keys.len(), tr.keys[0].t), (1, 1.5));
        assert_eq!(tr.keys[0].value, st.state.lighting.iter().find(|l| l.id == "key").unwrap().intensity);
        assert!(tu.tl.track("lights/key/azimuth").is_none(), "a spot has no azimuth");
    }

    #[test]
    fn playing_advances_by_real_time_stops_or_loops_at_the_end() {
        let mut tu = TimelineState::default();
        tu.tl.set_duration(2.0);
        tu.playing = true;
        let t0 = web_time::Instant::now();
        tu.tick(t0);
        tu.tick(t0 + std::time::Duration::from_millis(200));
        assert!((tu.time - 0.2).abs() < 1e-6);
        // A long stall counts as a quarter second at most (a dragged window must not jump the show).
        tu.tick(t0 + std::time::Duration::from_secs(30));
        assert!((tu.time - 0.45).abs() < 1e-6);
        // Looping wraps; not looping stops at the end.
        tu.time = 1.9;
        tu.tick(t0 + std::time::Duration::from_millis(30_200));
        assert!(tu.time < 0.5 && tu.playing);
        tu.looping = false;
        tu.time = 1.95;
        tu.tick(t0 + std::time::Duration::from_millis(30_400));
        assert_eq!((tu.time, tu.playing), (2.0, false));
    }

    #[test]
    fn the_montage_follows_the_cuts_at_the_playhead_even_when_paused() {
        let mut tu = TimelineState::default();
        let mut st = stage();
        let mut shots = ShotState::default();
        let mut cam = Camera::fit(Vec3::ZERO, 100.0);
        shots.cameras.push(tessera_stage::ShotCamera::new("front", "Front"));
        shots.cameras.push(tessera_stage::ShotCamera::new("side", "Side"));
        tu.tl.set_cut(0.0, "front");
        tu.tl.set_cut(1.0, "side");
        tu.tl.set_key("lights/key/intensity", 0.0, 1.0, Easing::Linear);
        tu.tl.set_key("lights/key/intensity", 2.0, 5.0, Easing::Linear);
        // paused, seeking: without the montage the view stays free
        tu.playing = false;
        tu.time = 1.5;
        tu.dirty = true;
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        assert_eq!(shots.looking, None);
        // with it, the view looks through the camera of the cut at the playhead, wherever it goes
        tu.montage = true;
        tu.dirty = true;
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        assert_eq!(shots.looking, Some(1));
        tu.time = 0.5;
        tu.dirty = true;
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        assert_eq!(shots.looking, Some(0), "seeking back shows the first cut's camera");
    }

    fn key_light(st: &mut Stage) -> &mut tessera_stage::LightSpec {
        st.state.lighting.iter_mut().find(|l| l.id == "key").unwrap()
    }

    #[test]
    fn editing_an_animated_light_keys_the_change_at_the_playhead() {
        let mut tu = TimelineState::default();
        let mut st = stage();
        let mut shots = ShotState::default();
        let mut cam = Camera::fit(Vec3::ZERO, 100.0);
        tu.tl.set_key("lights/key/intensity", 0.0, 1.0, Easing::Linear);
        tu.tl.set_key("lights/key/intensity", 2.0, 5.0, Easing::Linear);
        tu.time = 1.0;
        tu.dirty = true;
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        assert_eq!(key_light(&mut st).intensity, 3.0);
        // an untouched frame keys nothing
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        assert_eq!(tu.tl.track("lights/key/intensity").unwrap().keys.len(), 2);
        // the user edits the intensity: a key at the playhead holds it
        key_light(&mut st).intensity = 9.0;
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        let keys = &tu.tl.track("lights/key/intensity").unwrap().keys;
        assert_eq!(keys.len(), 3);
        assert!(keys.iter().any(|k| (k.t - 1.0).abs() < 1e-9 && k.value == 9.0));
        // and the next frame does not key it again
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        assert_eq!(tu.tl.track("lights/key/intensity").unwrap().keys.len(), 3);
    }

    #[test]
    fn moving_an_animated_light_keys_its_position_as_an_orbit_and_other_cases_key_nothing() {
        let mut tu = TimelineState::default();
        let mut st = stage();
        let mut shots = ShotState::default();
        let mut cam = Camera::fit(Vec3::ZERO, 100.0);
        tu.tl.set_key("lights/key/intensity", 0.0, 1.0, Easing::Linear);
        tu.time = 0.5;
        tu.dirty = true;
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        let move_light = |st: &mut Stage| match &mut key_light(st).kind {
            tessera_stage::LightKind::Spot { position, .. } | tessera_stage::LightKind::Point { position } | tessera_stage::LightKind::Area { position, .. } | tessera_stage::LightKind::Ring { position, .. } => position[0] += 25.0,
            _ => panic!("the key light has a position"),
        };
        // this light is moved by orbit (the default is a straight position): its move keys the orbit
        tu.tl.motion.insert("lights/key".into(), true);
        // playing: the animation owns the scene, nothing is keyed
        tu.playing = true;
        move_light(&mut st);
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        tu.playing = false;
        assert!(tu.tl.track("lights/key/orbit/yaw").is_none());
        // auto-key off: the edit is taken as the new reference, not keyed, and not keyed later either
        tu.auto_key = false;
        move_light(&mut st);
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        tu.auto_key = true;
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        assert!(tu.tl.track("lights/key/orbit/yaw").is_none());
        // otherwise a move keys the position as the orbit the light is in, not as a position
        move_light(&mut st);
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        assert!(tu.tl.track("lights/key/orbit/yaw").is_some(), "{:?}", tu.tl.tracks.iter().map(|t| &t.path).collect::<Vec<_>>());
        assert!(tu.tl.track("lights/key/position/0").is_none());
        // an object that has no track at all is left alone
        let mut tu = TimelineState::default();
        tu.tl.set_key("lights/other/intensity", 0.0, 1.0, Easing::Linear);
        tu.dirty = true;
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        move_light(&mut st);
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        assert!(tu.tl.tracks.iter().all(|t| t.path.starts_with("lights/other/")));
    }

    #[test]
    fn showing_a_time_writes_the_scene_and_follows_the_cuts() {
        let mut tu = TimelineState::default();
        let mut st = stage();
        let mut shots = ShotState::default();
        let mut cam = Camera::fit(Vec3::ZERO, 100.0);
        shots.cameras.push(tessera_stage::ShotCamera::new("front", "Front"));
        shots.cameras.push(tessera_stage::ShotCamera::new("side", "Side"));
        tu.tl.set_key("lights/key/intensity", 0.0, 1.0, Easing::Linear);
        tu.tl.set_key("lights/key/intensity", 2.0, 5.0, Easing::Linear);
        tu.tl.set_cut(0.0, "front");
        tu.tl.set_cut(1.0, "side");
        let _ = st.take_changed();
        tu.time = 1.0;
        tu.dirty = true;
        tu.playing = true;
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        assert_eq!(st.state.lighting.iter().find(|l| l.id == "key").unwrap().intensity, 3.0);
        assert!(st.take_changed(), "the renderer is told");
        assert_eq!(shots.looking, Some(1), "looking through the camera of the cut");
        // Nothing to do when the time did not move.
        st.state.lighting.iter_mut().find(|l| l.id == "key").unwrap().intensity = 9.0;
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        assert_eq!(st.state.lighting.iter().find(|l| l.id == "key").unwrap().intensity, 9.0);
        let _ = LightKind::Ambient;
    }

    #[test]
    fn a_render_request_becomes_a_job_of_one_image_per_frame() {
        let mut tu = TimelineState::default();
        tu.tl.set_duration(2.0);
        tu.tl.fps = 10.0;
        tu.render_requested = true;
        tu.start_job_if_requested("Red Car.ldr");
        let j = tu.job.clone().unwrap();
        assert_eq!((j.next, j.total), (0, 21));
        assert_eq!(j.fps, 10.0);
        assert!(j.dir.starts_with("tessera-shots/") && j.dir.ends_with("-sequence"));
        // Pressing it again while one runs does nothing.
        tu.render_requested = true;
        tu.start_job_if_requested("x");
        assert_eq!(tu.job.unwrap().total, 21);
    }

    #[test]
    fn the_model_matrix_turns_about_the_centre_and_lifts_in_radii() {
        let ctx = ModelContext { center: [10.0, 50.0, 0.0], radius: 100.0, ground_y: 0.0 };
        let mut m = tessera_timeline::ModelState::default();
        assert_eq!(model_matrix(&m, &ctx), Mat4::IDENTITY);
        // The centre itself does not move when turning.
        m.rotation = [0.0, 90.0, 0.0];
        let w = model_matrix(&m, &ctx);
        assert!((w.transform_point3(Vec3::new(10.0, 50.0, 0.0)) - Vec3::new(10.0, 50.0, 0.0)).length() < 1e-4);
        // A point 20 to the +X of the centre goes round to -Z (quarter turn about Y).
        assert!((w.transform_point3(Vec3::new(30.0, 50.0, 0.0)) - Vec3::new(10.0, 50.0, -20.0)).length() < 1e-3);
        // Position is in radii: 0.5 up is 50 units.
        m = tessera_timeline::ModelState { position: [0.0, 0.5, 0.0], ..Default::default() };
        assert!((model_matrix(&m, &ctx).transform_point3(Vec3::new(10.0, 50.0, 0.0)) - Vec3::new(10.0, 100.0, 0.0)).length() < 1e-4);
        // Scale is about the centre too.
        m = tessera_timeline::ModelState { scale: 2.0, ..Default::default() };
        assert!((model_matrix(&m, &ctx).transform_point3(Vec3::new(30.0, 50.0, 0.0)) - Vec3::new(50.0, 50.0, 0.0)).length() < 1e-4);
    }

    #[test]
    fn the_view_the_step_and_the_setting_switch_are_animated_through_the_live_values() {
        let mut tu = TimelineState::default();
        let mut st = stage();
        let mut shots = ShotState::default();
        let mut cam = Camera::fit(Vec3::ZERO, 100.0);
        let mut step = 3u32;
        tu.tl.set_key("view/yaw", 0.0, 0.0, Easing::Linear);
        tu.tl.set_key("view/yaw", 2.0, 90.0, Easing::Linear);
        tu.tl.set_key("model/step", 0.0, 1.0, Easing::Linear);
        tu.tl.set_key("model/step", 2.0, 5.0, Easing::Linear);
        tu.tl.set_key("stage/enabled", 1.0, 1.0, Easing::Step);
        tu.tl.set_key("stage/enabled", 1.5, 0.0, Easing::Step);
        tu.time = 1.0;
        tu.dirty = true;
        tu.update(&mut st, &mut shots, &mut cam, Some((&mut step, 6)), &CTX);
        assert!((cam.yaw.to_degrees() - 45.0).abs() < 1e-3);
        assert_eq!(step, 3);
        assert!(st.enabled);
        tu.time = 1.5;
        tu.dirty = true;
        tu.update(&mut st, &mut shots, &mut cam, Some((&mut step, 6)), &CTX);
        assert!(!st.enabled, "the animation turned the setting off");
        assert_eq!(step, 4);
        // The step is kept inside the model's steps.
        tu.tl.set_key("model/step", 3.0, 50.0, Easing::Linear);
        tu.time = 3.0;
        tu.dirty = true;
        tu.update(&mut st, &mut shots, &mut cam, Some((&mut step, 6)), &CTX);
        assert_eq!(step, 6);
        // With no tracks on the view, the user's orbit is left alone.
        let mut free = TimelineState::default();
        let mut cam2 = Camera::fit(Vec3::ZERO, 100.0);
        cam2.yaw = 0.7;
        free.dirty = true;
        free.update(&mut st, &mut shots, &mut cam2, None, &CTX);
        assert!((cam2.yaw - 0.7).abs() < 1e-5);
    }

    #[test]
    fn a_property_edited_by_hand_is_keyed_when_it_is_already_animated() {
        // The rows' logic: an animated property is keyed at the playhead when it changes.
        assert_eq!(easing_for("lights/key/enabled", Easing::Smooth), Easing::Step);
        assert_eq!(easing_for("lights/key/intensity", Easing::BackOut), Easing::BackOut);
        let mut tu = TimelineState::default();
        let mut st = stage();
        let mut shots = ShotState::default();
        tu.easing = Easing::Linear;
        tu.time = 2.0;
        let n = tu.key_object(&mut st, &mut shots, "lights/key");
        assert!(n >= 10);
        assert_eq!(tu.tl.track("lights/key/enabled").unwrap().keys[0].easing, Easing::Step, "a switch is held");
        assert_eq!(tu.tl.track("lights/key/intensity").unwrap().keys[0].easing, Easing::Linear);
        let mut p = SceneProps { stage: &mut st.state, cameras: &mut shots.cameras, extras: &mut tu.extras };
        let objects = p.objects();
        assert!(objects.iter().any(|o| o == "model") && objects.iter().any(|o| o == "lights/ring"));
    }

    /// One frame of the window, in the order the windows run it: the shooting cameras follow the
    /// view, then the timeline shows its time.
    fn frame(tu: &mut TimelineState, st: &mut Stage, shots: &mut ShotState, view: &mut Camera) {
        shots.process(view, &CTX);
        tu.update(st, shots, view, None, &CTX);
    }

    #[test]
    fn moving_the_camera_keys_only_what_moved_and_in_the_way_the_camera_moves() {
        let mut tu = TimelineState { easing: Easing::Linear, ..Default::default() };
        let mut st = stage();
        let mut shots = ShotState::default();
        let mut view = Camera::fit(Vec3::new(0.0, 50.0, 0.0), 100.0);
        shots.request_add();
        frame(&mut tu, &mut st, &mut shots, &mut view);
        shots.look(Some(0));
        frame(&mut tu, &mut st, &mut shots, &mut view);
        tu.add_key(&mut st, &mut shots); // 0 s: eye, aim and lens keyed
        let id = shots.cameras[0].id.clone();
        let keys = |tu: &TimelineState, p: &str| tu.tl.track(&format!("cameras/{id}/{p}")).map_or(0, |t| t.keys.len());
        tu.time = 2.0;
        tu.dirty = true;
        frame(&mut tu, &mut st, &mut shots, &mut view);

        // the eye moves (an orbit of the view): the position is keyed, the aim and the lens are not
        view.yaw += 0.5;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        assert_eq!(keys(&tu, "position/0"), 2, "the eye got a key");
        assert_eq!((keys(&tu, "target/0"), keys(&tu, "fov")), (1, 1), "the aim and the lens did not");
        assert_eq!(keys(&tu, "orbit/yaw"), 0, "no key in a family the camera does not use");

        // the aim moves (a pan): its keys, not the lens
        tu.time = 3.0;
        tu.dirty = true;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        view.target.x += 30.0;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        assert_eq!(keys(&tu, "target/0"), 2);
        assert_eq!(keys(&tu, "fov"), 1);

        // the lens moves: its key alone
        tu.time = 4.0;
        tu.dirty = true;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        let before = (keys(&tu, "position/0"), keys(&tu, "target/0"));
        shots.cameras[0].fov += 10.0;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        assert_eq!(keys(&tu, "fov"), 2);
        assert_eq!((keys(&tu, "position/0"), keys(&tu, "target/0")), before, "the eye and the aim keep their keys");
    }

    #[test]
    fn a_camera_aiming_by_its_heading_keys_the_heading_not_the_point() {
        let mut tu = TimelineState { easing: Easing::Linear, ..Default::default() };
        let mut st = stage();
        let mut shots = ShotState::default();
        let mut view = Camera::fit(Vec3::new(0.0, 50.0, 0.0), 100.0);
        shots.request_add();
        frame(&mut tu, &mut st, &mut shots, &mut view);
        shots.look(Some(0));
        frame(&mut tu, &mut st, &mut shots, &mut view);
        // aims along its heading from now on
        shots.cameras[0].sync_look(&CTX);
        shots.cameras[0].aim_weight = 0.0;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        tu.add_key(&mut st, &mut shots);
        let id = shots.cameras[0].id.clone();
        let keys = |tu: &TimelineState, p: &str| tu.tl.track(&format!("cameras/{id}/{p}")).map_or(0, |t| t.keys.len());
        assert_eq!((keys(&tu, "heading/yaw"), keys(&tu, "heading/pitch")), (1, 1), "the heading is keyed");
        assert_eq!(keys(&tu, "target/0"), 0, "the point is not: nothing looks at it");
        assert_eq!(keys(&tu, "aim/weight"), 0, "nor is the weight: it stays as set until it is animated");
        tu.time = 2.0;
        tu.dirty = true;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        // turning on the spot (the eye stays): the heading gets a key, the eye and the point do not
        view.look_around(0.4, -0.2);
        frame(&mut tu, &mut st, &mut shots, &mut view);
        assert_eq!((keys(&tu, "heading/yaw"), keys(&tu, "heading/pitch")), (2, 2));
        assert_eq!((keys(&tu, "target/0"), keys(&tu, "position/0")), (0, 1));
    }

    #[test]
    fn seeking_through_a_camera_aiming_by_its_heading_records_nothing() {
        let mut tu = TimelineState { easing: Easing::Linear, ..Default::default() };
        let mut st = stage();
        let mut shots = ShotState::default();
        let mut view = Camera::fit(Vec3::new(0.0, 50.0, 0.0), 100.0);
        shots.request_add();
        frame(&mut tu, &mut st, &mut shots, &mut view);
        shots.look(Some(0));
        frame(&mut tu, &mut st, &mut shots, &mut view);
        shots.cameras[0].sync_look(&CTX);
        shots.cameras[0].aim_weight = 0.0;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        tu.add_key(&mut st, &mut shots);
        tu.time = 2.0;
        tu.dirty = true;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        view.look_around(0.7, -0.3);
        frame(&mut tu, &mut st, &mut shots, &mut view);
        let id = shots.cameras[0].id.clone();
        let count = |tu: &TimelineState| tu.tl.tracks.iter().filter(|t| t.path.starts_with(&format!("cameras/{id}/"))).map(|t| t.keys.len()).sum::<usize>();
        let before = count(&tu);
        for t in [0.0, 0.5, 1.3, 2.0, 0.7, 1.9] {
            tu.time = t;
            tu.dirty = true;
            for _ in 0..3 {
                frame(&mut tu, &mut st, &mut shots, &mut view);
            }
        }
        assert_eq!(count(&tu), before, "moving the playhead keys nothing");
    }

    #[test]
    fn seeking_through_a_camera_whose_aim_weight_is_animated_keys_nothing() {
        let mut tu = TimelineState { easing: Easing::Linear, ..Default::default() };
        let mut st = stage();
        let mut shots = ShotState::default();
        let mut view = Camera::fit(Vec3::new(0.0, 50.0, 0.0), 100.0);
        shots.request_add();
        frame(&mut tu, &mut st, &mut shots, &mut view);
        shots.look(Some(0));
        frame(&mut tu, &mut st, &mut shots, &mut view);
        shots.cameras[0].sync_look(&CTX);
        shots.cameras[0].aim_weight = 0.0;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        tu.add_key(&mut st, &mut shots);
        let id = shots.cameras[0].id.clone();
        tu.time = 4.0;
        tu.dirty = true;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        shots.cameras[0].aim_weight = 1.0;
        shots.cameras[0].target[0] += 30.0;
        shots.pose_edited = true;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        frame(&mut tu, &mut st, &mut shots, &mut view);
        let count = |tu: &TimelineState, p: &str| tu.tl.track(&format!("cameras/{id}/{p}")).map_or(0, |t| t.keys.len());
        let before = (count(&tu, "aim/weight"), count(&tu, "heading/yaw"), count(&tu, "target/0"));
        for t in [0.0, 1.0, 2.5, 4.0, 3.0, 0.5, 1.7] {
            tu.time = t;
            tu.dirty = true;
            for _ in 0..3 {
                frame(&mut tu, &mut st, &mut shots, &mut view);
            }
        }
        assert_eq!((count(&tu, "aim/weight"), count(&tu, "heading/yaw"), count(&tu, "target/0")), before);
    }

    #[test]
    fn a_weight_animated_from_0_to_1_is_not_keyed_again_by_seeking_or_moving_the_eye() {
        let mut tu = TimelineState { easing: Easing::Linear, ..Default::default() };
        let mut st = stage();
        let mut shots = ShotState::default();
        let mut view = Camera::fit(Vec3::new(0.0, 50.0, 0.0), 100.0);
        shots.request_add();
        frame(&mut tu, &mut st, &mut shots, &mut view);
        shots.look(Some(0));
        frame(&mut tu, &mut st, &mut shots, &mut view);
        tu.add_key(&mut st, &mut shots);
        let id = shots.cameras[0].id.clone();
        let w = format!("cameras/{id}/aim/weight");
        tu.tl.set_key(&w, 0.0, 0.0, Easing::Linear);
        tu.tl.set_key(&w, 4.0, 1.0, Easing::Linear);
        let count = |tu: &TimelineState, p: &str| tu.tl.track(&format!("cameras/{id}/{p}")).map_or(0, |t| t.keys.len());
        let before = count(&tu, "aim/weight");
        for (n, t) in [0.0, 1.0, 2.5, 4.0, 3.0, 0.5, 1.7].into_iter().enumerate() {
            tu.time = t;
            tu.dirty = true;
            frame(&mut tu, &mut st, &mut shots, &mut view);
            frame(&mut tu, &mut st, &mut shots, &mut view);
            if n % 2 == 1 {
                view.yaw += 0.1; // the eye moves
                frame(&mut tu, &mut st, &mut shots, &mut view);
            }
            assert_eq!(count(&tu, "aim/weight"), before, "after seeking to {t}");
        }
    }

    #[test]
    fn a_camera_is_moved_in_a_straight_line_unless_told_to_orbit() {
        let mut tu = TimelineState { easing: Easing::Linear, ..Default::default() };
        let mut st = stage();
        let mut shots = ShotState::default();
        let mut view = Camera::fit(Vec3::new(0.0, 50.0, 0.0), 100.0);
        shots.request_add();
        frame(&mut tu, &mut st, &mut shots, &mut view);
        shots.look(Some(0));
        frame(&mut tu, &mut st, &mut shots, &mut view);
        tu.add_key(&mut st, &mut shots);
        let id = shots.cameras[0].id.clone();
        assert!(tu.tl.track(&format!("cameras/{id}/position/0")).is_some(), "the eye has its own keys");
        assert!(tu.tl.track(&format!("cameras/{id}/target/0")).is_some(), "and so has what it looks at");
        assert!(tu.tl.track(&format!("cameras/{id}/orbit/yaw")).is_none());
    }

    #[test]
    fn framing_through_a_camera_records_keys_and_scrubbing_moves_the_view_without_snapping_back() {
        let mut tu = TimelineState { easing: Easing::Linear, ..Default::default() };
        let mut st = stage();
        let mut shots = ShotState::default();
        let mut view = Camera::fit(Vec3::new(0.0, 50.0, 0.0), 100.0);
        view.yaw = 0.2;
        shots.request_add();
        frame(&mut tu, &mut st, &mut shots, &mut view);
        assert_eq!(shots.cameras.len(), 1, "a camera was made from the view");
        // moved by orbit, for this test of the interpolation of the turn (the default is a straight position)
        tu.tl.motion.insert(format!("cameras/{}", shots.cameras[0].id), true);
        shots.look(Some(0));
        frame(&mut tu, &mut st, &mut shots, &mut view);
        let yaw_at = |shots: &ShotState| shots.camera_of(0, &CTX).yaw;

        // 1. At 0 s: Add a key. Nothing is animated yet, so reframing alone records nothing.
        let first = yaw_at(&shots);
        assert!(tu.tl.tracks.is_empty());
        view.yaw += 0.3;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        assert!(tu.tl.tracks.is_empty(), "auto-key only follows cameras that already have keys");
        let reframed = yaw_at(&shots);
        let msg = tu.add_key(&mut st, &mut shots);
        assert!(msg.args.iter().any(|a| a.contains("Cam 1")) || !msg.is_empty());
        assert!(!tu.tl.tracks.is_empty());
        let id = shots.cameras[0].id.clone();
        assert!(tu.tl.track(&format!("cameras/{id}/orbit/yaw")).is_some() && tu.tl.track(&format!("cameras/{id}/fov")).is_some());
        assert!(tu.tl.track(&format!("cameras/{id}/position/0")).is_none(), "an orbit replaces the straight-line position keys");
        assert_eq!(tu.tl.track(&format!("cameras/{id}/orbit/yaw")).unwrap().keys.len(), 1);

        // 2. Move the playhead to 2 s (the animation holds the first framing there), reframe: a key.
        tu.time = 2.0;
        tu.dirty = true;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        assert!((yaw_at(&shots) - reframed).abs() < 1e-3, "the view went to what the animation says");
        view.yaw += 0.8;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        let second = yaw_at(&shots);
        assert!((second - reframed - 0.8).abs() < 1e-3);
        assert_eq!(tu.tl.track(&format!("cameras/{id}/orbit/yaw")).unwrap().keys.len(), 2, "auto-key added a key at 2 s");
        assert!(tu.status.args.iter().any(|a| a.contains("2.00")), "{:?}", tu.status);

        // 3. Scrub to 1 s: half way between the two framings, and it stays there on the next frames
        // (before the fix the view copied itself back over the camera and nothing moved).
        tu.time = 1.0;
        tu.dirty = true;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        let mid = yaw_at(&shots);
        assert!((mid - (reframed + second) / 2.0).abs() < 0.05, "{mid} vs {}", (reframed + second) / 2.0);
        assert!((view.yaw - mid).abs() < 1e-3, "the view is on the camera");
        for _ in 0..3 {
            frame(&mut tu, &mut st, &mut shots, &mut view);
        }
        assert!((yaw_at(&shots) - mid).abs() < 1e-3, "no snapping back");
        assert_eq!(tu.tl.track(&format!("cameras/{id}/orbit/yaw")).unwrap().keys.len(), 2, "no key from the animation's own movement");

        // 4. Editing a key: go to 2 s, reframe again, the key there is replaced, not duplicated.
        tu.time = 2.0;
        tu.dirty = true;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        view.yaw -= 0.4;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        assert_eq!(tu.tl.track(&format!("cameras/{id}/orbit/yaw")).unwrap().keys.len(), 2);
        assert!((yaw_at(&shots) - (second - 0.4)).abs() < 1e-3);
        let _ = first;

        // 5. Auto-key off: reframing records nothing.
        tu.auto_key = false;
        let before = tu.tl.clone();
        view.yaw += 0.5;
        frame(&mut tu, &mut st, &mut shots, &mut view);
        assert_eq!(tu.tl, before);
    }

    #[test]
    fn adding_a_key_without_a_camera_or_object_says_what_to_do() {
        let mut tu = TimelineState::default();
        let mut st = stage();
        let mut shots = ShotState::default();
        let msg = tu.add_key(&mut st, &mut shots);
        assert!(!msg.is_empty() && tu.tl.is_empty());
        tu.object = Some("lights/key".into());
        tu.add_key(&mut st, &mut shots);
        assert!(tu.tl.track("lights/key/intensity").is_some(), "with an object chosen it keys that object");
    }

    #[test]
    fn typing_a_number_of_turns_makes_a_constant_speed_rotation_from_the_playhead() {
        let mut tu = TimelineState::default();
        let mut st = stage();
        let mut shots = ShotState::default();
        shots.cameras.push(tessera_stage::ShotCamera::new("cam1", "Cam 1"));
        shots.look(Some(0));
        let targets = tu.spin_targets(&mut st, &mut shots);
        assert_eq!(targets[0], "cameras/cam1/orbit/yaw", "the camera looked through comes first");
        assert!(targets.contains(&"model/rotation/1".to_string()) && targets.contains(&"view/yaw".to_string()));
        tu.spin_path = Some(targets[0].clone());
        tu.spin_turns = 2.5;
        tu.spin_seconds = 5.0;
        tu.time = 1.0;
        let start = shots.cameras[0].position;
        tu.make_spin(&mut st, &mut shots);
        let keys = &tu.tl.track("cameras/cam1/orbit/yaw").unwrap().keys;
        assert_eq!((keys[0].t, keys[1].t), (1.0, 6.0));
        assert!((keys[1].value - keys[0].value - 900.0).abs() < 1e-9, "2.5 turns = 900 degrees");
        assert!(tu.tl.duration >= 6.0, "the timeline grew to hold it");
        // Half way (3.5 s) the camera is on the other side of its target, the same height and distance.
        tu.time = 3.5;
        tu.dirty = true;
        let mut cam = Camera::fit(Vec3::ZERO, 100.0);
        tu.update(&mut st, &mut shots, &mut cam, None, &CTX);
        let (p, tg) = (shots.cameras[0].position, shots.cameras[0].target);
        let d = |a: [f64; 3]| ((a[0] - tg[0]).powi(2) + (a[2] - tg[2]).powi(2)).sqrt();
        assert!((d(p) - d(start)).abs() < 1e-6 && (p[1] - start[1]).abs() < 1e-6);
        // 1.25 turns = 450 degrees = a quarter turn from the start.
        let dot = (p[0] - tg[0]) * (start[0] - tg[0]) + (p[2] - tg[2]) * (start[2] - tg[2]);
        assert!(dot.abs() < 1e-6, "a quarter turn from the start");
        // A bad request says so and changes nothing.
        let before = tu.tl.clone();
        tu.spin_turns = 0.0;
        tu.make_spin(&mut st, &mut shots);
        assert_eq!(tu.tl, before);
        assert!(!tu.status.is_empty());
    }

    #[test]
    fn a_framing_across_the_180_degree_seam_goes_the_short_way_round() {
        let mut tu = TimelineState::default();
        tu.tl.set_key("cameras/c/orbit/yaw", 0.0, 170.0, Easing::Linear);
        // The camera is now at -170 degrees: 20 degrees on, not 340 back.
        assert_eq!(tu.tl.unwrapped("cameras/c/orbit/yaw", 1.0, -170.0), 190.0);
        // After a spin of two turns, the next framing continues from where the spin ended.
        tu.tl.spin("cameras/c/orbit/yaw", 170.0, 2.0, 0.0, 4.0).unwrap();
        assert_eq!(tu.tl.unwrapped("cameras/c/orbit/yaw", 4.0, 170.0), 890.0);
        // Other properties are never touched.
        assert_eq!(tu.tl.unwrapped("cameras/c/fov", 1.0, 400.0), 400.0);
    }
}
