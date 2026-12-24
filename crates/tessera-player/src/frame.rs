//! What happens to the live scene before each picture is drawn, the same for every viewer.
//!
//! In this order: the view camera is kept above the floor of the staging; the shooting cameras are
//! looked through / added / asked to take pictures; the animation advances and writes its time into
//! the staging, the cameras, the view and the build step; the model gets the placement the
//! animation gives it; a sequence being rendered gets its next frames; the live split screen is laid
//! out; and the staging is handed to the renderer if anything changed it.
//!
//! The caller then draws (it knows its windows and its scenes) and acts on [`FrameOutput`].

use crate::shots::{CaptureRequest, ShotState};
use crate::stage::{floor_y, Stage};
use crate::timeline::TimelineState;
use tessera_render::{Backdrop, Camera, Renderer, Scene};
use tessera_stage::ModelContext;

/// What the viewer tells the player about this frame.
pub struct FrameInput<'a> {
    /// Where the staging goes around the model (see `stage::stage_context`).
    pub ctx: ModelContext,
    /// The scenes drawn together (the editor has the model and the selection as two).
    pub scenes: &'a [&'a Scene],
    /// Sky and ground behind the first scene.
    pub backdrop: Option<Backdrop>,
    /// The 3D area in physical pixels: x, y, width, height.
    pub view_rect: [f32; 4],
    /// Names the files of a sequence.
    pub model: &'a str,
    pub background: [f64; 3],
}

/// What the viewer has left to do.
pub struct FrameOutput {
    /// Pictures asked for by the panel, to be taken now.
    pub capture: Option<CaptureRequest>,
    /// The cells of the live split screen (camera index, physical-pixel rectangle); empty when the
    /// view camera is shown alone.
    pub cells: Vec<(usize, [f32; 4])>,
    /// A composition or a transition to draw instead of the view camera, with the pose of each of its cameras.
    pub picture: Option<Picture>,
}

/// A multi-camera picture for this frame (see [`crate::compose`]).
pub struct Picture {
    pub plan: tessera_render::PicturePlan,
    pub poses: Vec<(Camera, Option<tessera_render::Dof>)>,
    /// The rectangle of the 3D view it takes: the output's aspect, in physical pixels.
    pub frame: [f32; 4],
}

/// Where a sequence's images go: path and PNG bytes.
pub type Save<'a> = &'a mut dyn FnMut(&str, &[u8]) -> Result<(), String>;

/// Prepares one frame. `step` is the build step shown and the last step, when the viewer has steps.
pub fn frame(
    stage: &mut Stage,
    shots: &mut ShotState,
    timeline: &mut TimelineState,
    renderer: &mut Renderer,
    camera: &mut Camera,
    input: &FrameInput,
    step: Option<(&mut u32, u32)>,
    save: Save,
) -> FrameOutput {
    let ctx = &input.ctx;
    // The view camera stays above the floor of a staging: under it there is nothing to see.
    if stage.enabled && shots.looking.is_none() {
        let margin = (ctx.radius * 0.02) as f32;
        let eye = camera.eye();
        // the relief under the eye (a hill, a canyon wall), else the flat floor: the camera is lifted out of it, not turned
        match renderer.stage_height_at(eye.x, eye.z).or_else(|| floor_y(&stage.state, ctx)) {
            Some(y) => camera.lift_eye_above(y, margin),
            None => {}
        }
    }
    // the cameras that stay above the relief read it from here
    crate::shots::set_relief(if stage.enabled { renderer.relief() } else { None });
    // Shooting cameras: looking through one, adding one from the view.
    let capture = shots.process(camera, ctx);
    // The animation: advance the playhead and show its time.
    timeline.tick(web_time::Instant::now());
    timeline.update(stage, shots, camera, step, ctx);
    timeline.place(renderer, input.scenes, timeline.model_matrix(ctx));
    // A sequence being rendered.
    timeline.run_job(shots, stage, renderer, input.scenes, input.backdrop, ctx, input.model, input.background, save);
    // A composition, or a transition along a cut.
    let plan = crate::compose::picture_at(&stage.state.compositions, &shots.cameras, &timeline.tl, timeline.time, timeline.following(), shots.looking_comp.as_deref());
    if shots.looking_comp.as_deref().is_some_and(|id| !stage.state.compositions.iter().any(|c| c.id == id)) {
        shots.looking_comp = None;
    }
    let picture = plan.map(|plan| {
        let poses = crate::compose::plan_poses(&plan, &shots.cameras, camera, ctx);
        Picture { plan, poses, frame: crate::compose::fit_frame(input.view_rect, shots.aspect()) }
    });
    // The live split screen: the shooting cameras side by side.
    let cells = if picture.is_some() { Vec::new() } else { shots.split_cells(input.view_rect) };
    shots.cell_labels = cells.iter().map(|(i, r)| (shots.cameras[*i].name.clone(), *r)).collect();
    // The staging, when something changed it.
    // A ground built light while a setting is dragged is built in full once the pointer is released.
    if renderer.stage_draft_stale() {
        stage.changed = true;
    }
    if stage.take_changed() {
        stage.apply(renderer, ctx);
    }
    FrameOutput { capture, cells, picture }
}
