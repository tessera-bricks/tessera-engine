//! Shooting cameras: the list, looking through one, the live split screen, and taking pictures
//! (one camera, every camera, or all of them on one sheet).
//!
//! The *view* camera (the one you orbit while working) stays separate: looking through a shooting
//! camera parks it, and leaving gives it back untouched.

use tessera_render::{Backdrop, Camera, Renderer, Scene, View};
use tessera_stage::{file_stem, sheet_cell, ModelContext, SheetLayout, ShotCamera};

/// What was asked to be shot (the window carries it out: it has the renderer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureRequest {
    /// One camera, one file.
    One(usize),
    /// Every camera, one file each.
    Each,
    /// Every camera on one image.
    Sheet,
    /// One composition (index in the staging's list), one file.
    Composition(usize),
    /// Every composition, one file each.
    Compositions,
}

pub struct ShotState {
    pub cameras: Vec<ShotCamera>,
    pub selected: Option<usize>,
    /// The camera the view is looking through, if any.
    pub looking: Option<usize>,
    /// The composition the view shows, if any (never together with `looking`).
    pub looking_comp: Option<String>,
    /// The composition the panels edit, and its layer.
    pub selected_comp: Option<String>,
    pub selected_layer: Option<String>,
    /// A new composition, asked by a panel that does not hold the staging.
    pub new_comp: bool,
    /// What "Photograph" takes: a camera or a composition id (`None`: what is looked at or selected).
    pub take: Option<String>,
    /// The view camera while a shooting camera is being looked through.
    parked: Option<Camera>,
    /// The eye or the aim of the camera looked through was typed in its panel: the view takes that pose
    /// (it would otherwise write its own over it).
    pub pose_edited: bool,
    /// The camera whose pose the view currently shows while looking through one.
    shown: Option<usize>,
    /// The view as `process` last left it while looking: still the same, it is the camera that was moved.
    synced: Option<Camera>,
    /// While looking through a camera the mouse does not move it: the camera drives the view, so the
    /// framing only changes through the camera's own fields and handles. Off, the mouse reframes the
    /// camera (an embedding page may want that).
    pub frame_locked: bool,
    /// Aim mode: the next click on a part, a light, a point of interest or the ground sends the aim of the
    /// camera selected (or of the view) there.
    pub aiming: bool,
    /// Output size in pixels, and how several cameras share one image.
    pub output: (u32, u32),
    pub layout: SheetLayout,
    /// Show the shooting cameras side by side in the 3D view instead of the view camera.
    pub split: bool,
    /// What the last frame showed in each cell (name, physical-pixel rectangle), for labels.
    pub cell_labels: Vec<(String, [f32; 4])>,
    /// A request from the panel, taken by the window.
    pub request: Option<CaptureRequest>,
    add_from_view: bool,
    /// What the last capture did, for the panel.
    pub status: String,
    /// A small picture of a shooting camera asked for by the export window: the camera and the size. The window that owns
    /// the renderer takes it and puts the picture in `preview` (RGBA and its size).
    /// The time of the animation the preview shows (none: the live scene as it is).
    pub preview_time: Option<f64>,
    pub preview_wanted: Option<(usize, (u32, u32))>,
    pub preview: Option<(Vec<u8>, u32, u32)>,
    counter: usize,
}

impl Default for ShotState {
    fn default() -> Self {
        ShotState { cameras: Vec::new(), selected: None, looking: None, looking_comp: None, selected_comp: None, selected_layer: None, new_comp: false, take: None, parked: None, pose_edited: false, shown: None, synced: None, frame_locked: false, aiming: false, output: (1920, 1080), layout: SheetLayout::Grid, split: false, cell_labels: Vec::new(), request: None, add_from_view: false, status: String::new(), preview_time: None, preview_wanted: None, preview: None, counter: 0 }
    }
}

impl ShotState {
    /// A camera that stands where the view camera stands.
    pub fn add_from_view(&mut self, view: &Camera, ctx: &ModelContext) -> usize {
        // a number no camera has as id yet (the scene may come with `cam1`, or a camera was deleted): two cameras
        // with one id would be one layer shown twice on the timeline, and keys that move both
        loop {
            self.counter += 1;
            if !self.cameras.iter().any(|c| c.id == format!("cam{}", self.counter)) {
                break;
            }
        }
        let mut c = ShotCamera::new(&format!("cam{}", self.counter), &format!("Cam {}", self.counter));
        let t = view.target;
        c.set_orbit([t.x as f64, t.y as f64, t.z as f64], view.distance as f64, view.yaw as f64, view.pitch as f64, ctx);
        c.fov = view.fov.to_degrees() as f64;
        self.cameras.push(c);
        self.selected = Some(self.cameras.len() - 1);
        self.cameras.len() - 1
    }

    pub fn delete(&mut self, i: usize) {
        if i >= self.cameras.len() {
            return;
        }
        self.cameras.remove(i);
        match self.looking {
            Some(l) if l == i => self.looking = None,
            Some(l) if l > i => self.looking = Some(l - 1),
            _ => {}
        }
        self.selected = match self.selected {
            Some(s) if s == i => None,
            Some(s) if s > i => Some(s - 1),
            other => other,
        };
    }

    /// Stops looking through a camera and keeps the view where it is (the pose of that camera),
    /// instead of giving back the view camera parked when the look began.
    pub fn leave_in_place(&mut self) {
        self.looking = None;
        self.looking_comp = None;
        self.parked = None;
        self.shown = None;
    }

    /// Shows the composition `id` in the view (or `None` to go back to the view camera).
    pub fn look_composition(&mut self, id: Option<&str>) {
        if id.is_some() {
            self.look(None);
            self.selected_comp = id.map(str::to_string);
        }
        self.looking_comp = id.map(str::to_string);
    }

    /// Puts the view back on the camera being looked through at the next frame (after the camera
    /// was changed from outside, such as an undo).
    pub fn reload_view(&mut self) {
        self.shown = None;
    }

    /// Asks for a camera at the view's pose, made at the next frame (what the panel's button does).
    pub fn request_add(&mut self) {
        self.add_from_view = true;
    }

    /// The depth of field to render camera `i` with (`None`: infinite depth).
    pub fn dof_of(&self, i: usize) -> Option<tessera_render::Dof> {
        self.cameras.get(i).and_then(|c| c.dof).map(|d| tessera_render::Dof { focus: d.focus as f32, aperture: d.aperture as f32 })
    }

    /// Looks through camera `i` (or `None` to go back to the view camera).
    pub fn look(&mut self, i: Option<usize>) {
        self.looking = i.filter(|i| *i < self.cameras.len());
        self.looking_comp = None;
        if let Some(i) = self.looking {
            self.selected = Some(i);
        }
    }

    /// Per frame, with the view camera of the window: carries out "add from view" and "look
    /// through", keeps the camera being looked through in step with the view, and hands back what
    /// to shoot.
    pub fn process(&mut self, view: &mut Camera, ctx: &ModelContext) -> Option<CaptureRequest> {
        if std::mem::take(&mut self.add_from_view) {
            self.add_from_view(view, ctx);
        }
        // A camera aiming by its heading carries its (unused) point along with it, so the point is where the aim would be.
        for c in &mut self.cameras {
            c.follow_heading(ctx);
        }
        match (self.looking, self.parked.is_some()) {
            (Some(i), false) => {
                // Going in: park the view camera and take the shooting camera's pose.
                self.parked = Some(*view);
                *view = self.camera_of(i, ctx);
                self.shown = Some(i);
                self.synced = Some(*view);
            }
            (None, true) => {
                self.synced = None;
                *view = self.parked.take().unwrap();
                self.shown = None;
            }
            // Another camera than the one the view shows: take its pose first. Without this the
            // pose of the previous camera would be written into the new one.
            (Some(i), true) if self.shown != Some(i) => {
                *view = self.camera_of(i, ctx);
                self.shown = Some(i);
                self.synced = Some(*view);
            }
            // Locked: the camera is what changes (the panel, its handles, the animation) and the view follows.
            (Some(i), true) if self.frame_locked => *view = self.camera_of(i, ctx),
            (Some(i), true) if std::mem::take(&mut self.pose_edited) => *view = self.camera_of(i, ctx),
            (Some(i), true) => {
                // Looking: the panel owns the field of view, the mouse moves the camera.
                view.fov = (self.cameras[i].fov as f32).to_radians();
                // Untouched since the camera last gave it: leave the camera as it is. Writing the view back would round the pose
                // through f32 and, aiming by heading, rebuild the heading from a point nothing drives: a "move" the timeline would key.
                let shown = self.camera_of(i, ctx);
                let same = |a: f32, b: f32| (a - b).abs() <= 1e-4 * a.abs().max(b.abs()).max(1.0);
                let alike = |a: &Camera, b: &Camera| same(a.target.x, b.target.x) && same(a.target.y, b.target.y) && same(a.target.z, b.target.z) && same(a.distance, b.distance) && same(a.yaw, b.yaw) && same(a.pitch, b.pitch);
                if alike(&shown, view) {
                    self.synced = Some(*view);
                    return self.request.take();
                }
                // The mouse left the view alone, so the camera was moved (a value of the timeline, a script): the view
                // follows, else the old pose would be written back over it and the two would take turns.
                if self.synced.is_some_and(|last| alike(&last, view)) {
                    *view = shown;
                    self.synced = Some(shown);
                    return self.request.take();
                }
                let t = view.target;
                let fov = self.cameras[i].fov;
                self.cameras[i].set_orbit([t.x as f64, t.y as f64, t.z as f64], view.distance as f64, view.yaw as f64, view.pitch as f64, ctx);
                self.cameras[i].fov = fov;
                self.synced = Some(*view);
            }
            (None, false) => self.pose_edited = false,
        }
        self.request.take()
    }

    /// The view was put on the camera looked through by someone else (the animation): that is its pose now.
    pub fn view_shows(&mut self, view: &Camera) {
        self.synced = Some(*view);
    }

    /// The orbit camera that sees what shooting camera `i` sees.
    pub fn camera_of(&self, i: usize, ctx: &ModelContext) -> Camera {
        orbit_camera(&self.cameras[i], ctx)
    }

    /// The cells of the live split screen inside the 3D view `vp` (physical pixels): camera index and
    /// rectangle, at most four cameras. Empty when the split is off, there is no camera, or the view is
    /// looking through one.
    pub fn split_cells(&self, vp: [f32; 4]) -> Vec<(usize, [f32; 4])> {
        if !self.split || self.cameras.is_empty() || self.looking.is_some() {
            return Vec::new();
        }
        let n = self.cameras.len().min(4);
        (0..n)
            .map(|i| {
                let (x, y, w, h) = tessera_stage::sheet_cell((vp[2] as u32, vp[3] as u32), n, self.layout, 4, i);
                (i, [vp[0] + x as f32, vp[1] + y as f32, w as f32, h as f32])
            })
            .collect()
    }

    /// The aspect ratio of the output.
    pub fn aspect(&self) -> f32 {
        self.output.0 as f32 / self.output.1.max(1) as f32
    }
}

/// The orbit camera that sees what the shooting camera `c` sees.
pub fn orbit_camera(c: &ShotCamera, ctx: &ModelContext) -> Camera {
    let (target, distance, yaw, pitch) = c.orbit(ctx);
    let mut cam = Camera { target: glam::Vec3::new(target[0] as f32, target[1] as f32, target[2] as f32), distance: distance as f32, yaw: yaw as f32, pitch: pitch as f32, fov: (c.fov as f32).to_radians(), eye_offset: 0.0, window: None };
    // A camera asked to stay above the setting is lifted out of its relief, in what is drawn (its keys are left as they are).
    if c.above_ground {
        RELIEF.with(|r| {
            if let Some(relief) = r.borrow().as_ref() {
                let eye = cam.eye();
                if let Some(y) = relief.height_at(eye.x, eye.z) {
                    cam.lift_eye_above(y, (ctx.radius * 0.02) as f32);
                }
            }
        });
    }
    cam
}

thread_local! {
    static RELIEF: std::cell::RefCell<Option<tessera_render::Relief>> = const { std::cell::RefCell::new(None) };
}

/// Hands the relief of the setting in place to [`orbit_camera`], which keeps the cameras that ask for it out of the ground
/// (set each frame by [`crate::frame::frame`]; the poses are read on the same thread).
pub fn set_relief(relief: Option<tessera_render::Relief>) {
    RELIEF.with(|r| *r.borrow_mut() = relief);
}

/// Renders what the camera `cam` sees, at `size`, as RGBA pixels. `scenes` are drawn together (the
/// editor has the model and the selection as two); the first one gets the setting's backdrop.
pub fn render_camera(renderer: &mut Renderer, scenes: &[&Scene], backdrop: Option<Backdrop>, cam: &Camera, size: (u32, u32), background: [f64; 3]) -> Result<Vec<u8>, String> {
    let views: Vec<View> = scenes.iter().enumerate().map(|(k, s)| View { scene: s, camera: cam, rect: None, backdrop: if k == 0 { backdrop } else { None } }).collect();
    renderer.render_to_rgba(size, background, &views)
}

/// Copies `cell` (`w` x `h` RGBA) into `sheet` (`sheet_w` wide) at `(x, y)`.
pub fn blit(sheet: &mut [u8], sheet_w: u32, cell: &[u8], x: u32, y: u32, w: u32, h: u32) {
    for row in 0..h as usize {
        let dst = ((y as usize + row) * sheet_w as usize + x as usize) * 4;
        let src = row * w as usize * 4;
        sheet[dst..dst + w as usize * 4].copy_from_slice(&cell[src..src + w as usize * 4]);
    }
}

pub fn encode_png(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out).write_image(rgba, w, h, image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())?;
    Ok(out)
}

/// One picture, PNG-encoded, and the name it should be saved under (`<camera>` or `sheet`).
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    pub name: String,
    pub png: Vec<u8>,
}

/// Carries out a capture request and returns the pictures (the caller saves or sends them).
pub fn capture(
    shots: &ShotState,
    request: CaptureRequest,
    renderer: &mut Renderer,
    scenes: &[&Scene],
    backdrop: Option<Backdrop>,
    ctx: &ModelContext,
    background: [f64; 3],
    compositions: &[tessera_stage::Composition],
    view: &Camera,
) -> Result<Vec<Shot>, String> {
    let mut out = Vec::new();
    let mut push = |name: String, rgba: &[u8], w: u32, h: u32| -> Result<(), String> {
        out.push(Shot { name, png: encode_png(rgba, w, h)? });
        Ok(())
    };
    // Each picture has its camera's depth of field; the view's own setting is given back after.
    let before = renderer.dof();
    match request {
        CaptureRequest::One(i) => {
            let cam = shots.camera_of(i, ctx);
            renderer.set_dof(shots.dof_of(i));
            let px = render_camera(renderer, scenes, backdrop, &cam, shots.output, background)?;
            push(file_stem(&shots.cameras[i].name), &px, shots.output.0, shots.output.1)?;
        }
        CaptureRequest::Each => {
            for (i, c) in shots.cameras.iter().enumerate() {
                renderer.set_dof(shots.dof_of(i));
                let px = render_camera(renderer, scenes, backdrop, &shots.camera_of(i, ctx), shots.output, background)?;
                push(file_stem(&c.name), &px, shots.output.0, shots.output.1)?;
            }
        }
        CaptureRequest::Sheet => {
            let (w, h) = shots.output;
            let mut sheet = vec![0u8; (w * h * 4) as usize];
            // Each cell is shot on its own at its own size (a reflective floor is drawn for one view at
            // a time), then copied in.
            for i in 0..shots.cameras.len() {
                let (x, y, cw, ch) = sheet_cell(shots.output, shots.cameras.len(), shots.layout, 8, i);
                renderer.set_dof(shots.dof_of(i));
                let px = render_camera(renderer, scenes, backdrop, &shots.camera_of(i, ctx), (cw, ch), background)?;
                blit(&mut sheet, w, &px, x, y, cw, ch);
            }
            push("sheet".into(), &sheet, w, h)?;
        }
        CaptureRequest::Composition(_) | CaptureRequest::Compositions => {
            let which = match request {
                CaptureRequest::Composition(i) => compositions.get(i..=i).unwrap_or_default(),
                _ => compositions,
            };
            for c in which {
                let plan = crate::compose::picture_plan(compositions, &shots.cameras, &c.id, None).ok_or("no such composition")?;
                let poses = crate::compose::plan_poses(&plan, &shots.cameras, view, ctx);
                let px = crate::compose::render_plan(renderer, scenes, backdrop, &plan, &poses, shots.output, background)?;
                push(file_stem(&c.name), &px, shots.output.0, shots.output.1)?;
            }
        }
    }
    renderer.set_dof(before);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> ModelContext {
        ModelContext { center: [0.0, 100.0, 0.0], radius: 200.0, ground_y: 0.0 }
    }

    #[test]
    fn a_camera_from_the_view_sees_what_the_view_sees_and_looking_through_it_parks_the_view() {
        let mut ui = ShotState::default();
        let ctx = ctx();
        let mut view = Camera { target: glam::Vec3::new(0.0, 100.0, 0.0), distance: 800.0, yaw: 0.6, pitch: 0.4, fov: 40f32.to_radians(), eye_offset: 0.0, window: None };
        let original = view;
        let i = ui.add_from_view(&view, &ctx);
        let cam = ui.camera_of(i, &ctx);
        assert!((cam.distance - 800.0).abs() < 1e-2 && (cam.yaw - 0.6).abs() < 1e-5 && (cam.pitch - 0.4).abs() < 1e-5);
        assert!((cam.fov.to_degrees() - 40.0).abs() < 1e-3);
        // Looking through it: the view moves to the camera, the camera's fov wins.
        ui.cameras[i].fov = 25.0;
        ui.look(Some(i));
        view.yaw = 2.0; // the user had moved the view meanwhile
        ui.process(&mut view, &ctx);
        assert!((view.fov.to_degrees() - 25.0).abs() < 1e-3, "{}", view.fov.to_degrees());
        // Orbiting while looking edits the camera, not the parked view.
        view.yaw += 0.5;
        ui.process(&mut view, &ctx);
        assert!((ui.camera_of(i, &ctx).yaw - view.yaw).abs() < 1e-4);
        // Leaving gives the view camera back exactly as it was parked.
        ui.look(None);
        ui.process(&mut view, &ctx);
        assert_eq!(view.target, original.target);
        assert!((view.distance, view.fov) == (original.distance, original.fov));
    }

    #[test]
    fn a_camera_moved_while_looked_through_takes_the_view_with_it() {
        let ctx = ctx();
        let mut ui = ShotState::default();
        let mut view = Camera::fit(glam::Vec3::ZERO, 100.0);
        let i = ui.add_from_view(&view, &ctx);
        ui.look(Some(i));
        ui.process(&mut view, &ctx);
        // moved by a value typed in the timeline: the old view must not come back over it
        ui.cameras[i].position[0] += 50.0;
        let moved = ui.cameras[i].position;
        ui.process(&mut view, &ctx);
        assert_eq!(ui.cameras[i].position, moved);
        assert!((view.yaw - ui.camera_of(i, &ctx).yaw).abs() < 1e-4);
    }

    #[test]
    fn switching_from_one_camera_to_another_does_not_copy_the_first_into_the_second() {
        let ctx = ctx();
        for locked in [false, true] {
            let mut ui = ShotState { frame_locked: locked, ..Default::default() };
            let mut view = Camera::fit(glam::Vec3::ZERO, 100.0);
            ui.add_from_view(&view, &ctx);
            view.yaw += 1.0;
            ui.add_from_view(&view, &ctx);
            let (a, b) = (ui.camera_of(0, &ctx).yaw, ui.camera_of(1, &ctx).yaw);
            assert!((a - b).abs() > 0.5);
            ui.look(Some(0));
            ui.process(&mut view, &ctx);
            ui.look(Some(1));
            ui.process(&mut view, &ctx);
            assert!((ui.camera_of(0, &ctx).yaw - a).abs() < 1e-4, "camera 1 untouched (locked: {locked})");
            assert!((ui.camera_of(1, &ctx).yaw - b).abs() < 1e-4, "camera 2 untouched (locked: {locked})");
            assert!((view.yaw - b).abs() < 1e-4, "the view shows camera 2");
        }
    }

    #[test]
    fn leaving_a_camera_in_place_keeps_the_view_where_it_was() {
        let ctx = ctx();
        let mut ui = ShotState::default();
        let mut view = Camera::fit(glam::Vec3::ZERO, 100.0);
        let parked = view;
        ui.add_from_view(&view, &ctx);
        view.yaw += 1.0;
        ui.add_from_view(&view, &ctx);
        view = parked;
        ui.look(Some(1));
        ui.process(&mut view, &ctx);
        let at_camera = view;
        assert!((at_camera.yaw - parked.yaw).abs() > 0.5);
        ui.leave_in_place();
        ui.process(&mut view, &ctx);
        assert_eq!((view.yaw, view.distance), (at_camera.yaw, at_camera.distance), "the view stays at the camera's pose");
        assert!(ui.looking.is_none());
        // and the next camera look parks the current pose, not an old one
        ui.look(Some(0));
        ui.process(&mut view, &ctx);
        ui.look(None);
        ui.process(&mut view, &ctx);
        assert!((view.yaw - at_camera.yaw).abs() < 1e-5);
    }

    #[test]
    fn a_locked_view_ignores_the_mouse_and_follows_the_camera() {
        let ctx = ctx();
        let mut ui = ShotState { frame_locked: true, ..Default::default() };
        let mut view = Camera::fit(glam::Vec3::ZERO, 100.0);
        let i = ui.add_from_view(&view, &ctx);
        ui.look(Some(i));
        ui.process(&mut view, &ctx);
        let framed = ui.camera_of(i, &ctx);
        view.yaw += 0.7; // the mouse
        ui.process(&mut view, &ctx);
        assert!((ui.camera_of(i, &ctx).yaw - framed.yaw).abs() < 1e-5, "the camera did not move");
        assert!((view.yaw - framed.yaw).abs() < 1e-5, "the view went back to the camera's framing");
        // an edit of the camera itself shows in the view
        ui.cameras[i].fov = 20.0;
        ui.process(&mut view, &ctx);
        assert!((view.fov.to_degrees() - 20.0).abs() < 1e-3);
    }

    #[test]
    fn deleting_cameras_keeps_the_selection_and_the_look_pointing_at_the_right_one() {
        let mut ui = ShotState::default();
        let ctx = ctx();
        let view = Camera::fit(glam::Vec3::ZERO, 100.0);
        for _ in 0..3 {
            ui.add_from_view(&view, &ctx);
        }
        ui.look(Some(2));
        ui.selected = Some(2);
        ui.delete(0);
        assert_eq!((ui.looking, ui.selected, ui.cameras.len()), (Some(1), Some(1), 2));
        ui.delete(1);
        assert_eq!((ui.looking, ui.selected), (None, None));
        ui.delete(9); // out of range: nothing
        assert_eq!(ui.cameras.len(), 1);
    }

    #[test]
    fn cells_are_copied_into_the_sheet_where_they_belong() {
        let mut sheet = vec![0u8; 4 * 4 * 4];
        let cell = vec![255u8; 2 * 2 * 4];
        blit(&mut sheet, 4, &cell, 2, 2, 2, 2);
        let px = |x: usize, y: usize| sheet[(y * 4 + x) * 4];
        assert_eq!((px(2, 2), px(3, 3), px(1, 2), px(2, 1)), (255, 255, 0, 0));
        let png = encode_png(&[10u8; 3 * 2 * 4], 3, 2).unwrap();
        assert_eq!(&png[..4], &[0x89, b'P', b'N', b'G']);
    }
}

#[cfg(test)]
mod id_tests {
    use super::*;

    #[test]
    fn a_camera_that_asks_stays_out_of_the_relief() {
        let ctx = ModelContext { center: [0.0, 0.0, 0.0], radius: 100.0, ground_y: 0.0 };
        let mut c = ShotCamera::new("c", "c");
        c.space = tessera_stage::Space::World;
        c.position = [0.0, -50.0, 300.0];
        c.target = [0.0, 0.0, 0.0];
        c.above_ground = true;
        // with no relief given nothing happens
        set_relief(None);
        assert_eq!(orbit_camera(&c, &ctx).eye().y.round(), -50.0);
    }

    #[test]
    fn a_new_camera_never_takes_the_id_of_one_that_is_there() {
        let ctx = ModelContext::default();
        let view = Camera::fit(glam::Vec3::ZERO, 1.0);
        let mut s = ShotState::default();
        // a scene that comes with `cam1` and `cam2`, the counter knows nothing of them
        s.cameras.push(ShotCamera::new("cam1", "Cam 1"));
        s.cameras.push(ShotCamera::new("cam2", "Renamed"));
        let i = s.add_from_view(&view, &ctx);
        assert_eq!(s.cameras[i].id, "cam3");
        let j = s.add_from_view(&view, &ctx);
        assert_eq!(s.cameras[j].id, "cam4");
        let ids: std::collections::HashSet<_> = s.cameras.iter().map(|c| &c.id).collect();
        assert_eq!(ids.len(), s.cameras.len());
    }
}
