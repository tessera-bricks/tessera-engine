//! Rendering the animation to a sequence of images.

use super::*;

/// Frames rendered per redraw while a sequence is being made (so the window keeps answering).
pub const FRAMES_PER_REDRAW: usize = 2;

/// A sequence being rendered.
#[derive(Debug, Clone)]
pub struct Job {
    pub next: usize,
    pub total: usize,
    /// The timeline frame the first image is of (the work zone's start, else 0).
    pub first: usize,
    pub dir: String,
    pub stem: String,
    /// Frames per second of the timeline when the job started (for assembling a video).
    pub fps: f64,
}

impl TimelineState {
    /// Asks for the sequence to be rendered (what the panel's button does).
    pub fn request_render(&mut self) {
        self.render_requested = true;
    }

    /// Takes the "Render" request, if any, and starts the job.
    pub fn start_job_if_requested(&mut self, model: &str) {
        if std::mem::take(&mut self.render_requested) && self.job.is_none() {
            let stem = tessera_stage::file_stem(model);
            let (first, total) = self.export_frames(self.export_zone);
            self.job = Some(Job { next: 0, total, first, dir: self.export_dir.take().unwrap_or_else(|| format!("{}/{stem}-sequence", self.shots_dir)), stem, fps: self.tl.fps });
        }
    }

    /// Renders a few frames of the sequence (if one is running): the scene at each time of the
    /// animation, through the camera the cuts choose (else the selected, else the first). Returns
    /// whether the job continues. When it ends the live staging is put back.
    pub fn run_job(
        &mut self,
        shots: &ShotState,
        stage: &Stage,
        renderer: &mut Renderer,
        scenes: &[&Scene],
        backdrop: Option<Backdrop>,
        ctx: &ModelContext,
        model: &str,
        background: [f64; 3],
        save: &mut dyn FnMut(&str, &[u8]) -> Result<(), String>,
    ) -> bool {
        self.start_job_if_requested(model);
        let Some(mut job) = self.job.take() else { return false };
        let mut failed: Option<String> = None;
        for _ in 0..FRAMES_PER_REDRAW {
            if job.next >= job.total {
                break;
            }
            match self.render_frame(&job, shots, stage, renderer, scenes, backdrop, ctx, background, save) {
                Ok(()) => job.next += 1,
                Err(e) => {
                    failed = Some(e);
                    break;
                }
            }
        }
        let done = job.next >= job.total || failed.is_some();
        if done {
            // Back to the live staging and the live placement of the model.
            stage.apply(renderer, ctx);
            self.place(renderer, scenes, model_matrix(&self.extras.model, ctx));
            self.status = match failed {
                Some(e) => Msg::new("timeline.failed", &[&e]),
                None => {
                    self.finished = Some(job.clone());
                    Msg::new("timeline.rendered", &[&job.total.to_string(), &job.dir])
                }
            };
            return false;
        }
        self.job = Some(job);
        true
    }

    /// The picture of the camera `camera` (or the one the cuts choose) at time `t`, `size` pixels: what the export would
    /// give there, without touching the playhead. The renderer's staging is left as of that time (the live frame sets it
    /// again at the next redraw).
    pub fn render_preview(
        &self,
        t: f64,
        camera: usize,
        size: (u32, u32),
        shots: &ShotState,
        stage: &Stage,
        renderer: &mut Renderer,
        scenes: &[&Scene],
        backdrop: Option<Backdrop>,
        ctx: &ModelContext,
        background: [f64; 3],
    ) -> Result<Vec<u8>, String> {
        let t = t.clamp(0.0, self.tl.duration);
        let mut state = stage.state.clone();
        let mut cams = shots.cameras.clone();
        let mut extras = self.extras;
        extras.stage_on = stage.enabled;
        let out = self.tl.apply(t, &mut SceneProps { stage: &mut state, cameras: &mut cams, extras: &mut extras });
        self.tl.soften_gaze(t, self.pivot_smooth, &mut cams);
        let staged = stage.enabled && extras.stage_on;
        renderer.sync_stage_pictures(&stage.pictures);
        renderer.set_stage(if staged { Some((&state, ctx)) } else { None });
        place_scenes(renderer, scenes, model_matrix(&extras.model, ctx), &extras.model, &self.assembly);
        let backdrop = if staged { backdrop } else { None };
        // a composition, or a transition between two pictures, as the export gives it
        if let Some(plan) = crate::compose::picture_at(&state.compositions, &cams, &self.tl, t, true, None) {
            let mut view = Camera::fit(Vec3::ZERO, 1.0);
            apply_pose(&mut view, &extras.view);
            let poses = crate::compose::plan_poses(&plan, &cams, &view, ctx);
            return crate::compose::render_plan(renderer, scenes, backdrop, &plan, &poses, size, background);
        }
        let index = out.camera.and_then(|id| cams.iter().position(|c| c.id == id)).unwrap_or(camera).min(cams.len().saturating_sub(1));
        if cams.is_empty() {
            return Err("no shooting camera".into());
        }
        let mut scratch = ShotState::default();
        scratch.cameras = cams;
        let cam = scratch.camera_of(index, ctx);
        crate::shots::render_camera(renderer, scenes, backdrop, &cam, size, background)
    }

    pub(super) fn render_frame(
        &self,
        job: &Job,
        shots: &ShotState,
        stage: &Stage,
        renderer: &mut Renderer,
        scenes: &[&Scene],
        backdrop: Option<Backdrop>,
        ctx: &ModelContext,
        background: [f64; 3],
        save: &mut dyn FnMut(&str, &[u8]) -> Result<(), String>,
    ) -> Result<(), String> {
        let t = self.tl.frame_time(job.first + job.next);
        let mut state = stage.state.clone();
        let mut cams = shots.cameras.clone();
        let mut extras = self.extras;
        extras.stage_on = stage.enabled;
        let out = self.tl.apply(t, &mut SceneProps { stage: &mut state, cameras: &mut cams, extras: &mut extras });
        self.tl.soften_gaze(t, self.pivot_smooth, &mut cams);
        // The setting may be switched off by the animation; the model has its own placement.
        let staged = stage.enabled && extras.stage_on;
        renderer.sync_stage_pictures(&stage.pictures);
        renderer.set_stage(if staged { Some((&state, ctx)) } else { None });
        place_scenes(renderer, scenes, model_matrix(&extras.model, ctx), &extras.model, &self.assembly);
        let backdrop = if staged { backdrop } else { None };
        let name = format!("{}/{}-{:04}.png", job.dir, job.stem, job.next + 1);
        // A composition, or a transition between two pictures.
        if let Some(plan) = crate::compose::picture_at(&state.compositions, &cams, &self.tl, t, true, None) {
            let mut view = Camera::fit(Vec3::ZERO, 1.0);
            apply_pose(&mut view, &extras.view);
            let poses = crate::compose::plan_poses(&plan, &cams, &view, ctx);
            let px = crate::compose::render_plan(renderer, scenes, backdrop, &plan, &poses, shots.output, background)?;
            let png = crate::shots::encode_png(&px, shots.output.0, shots.output.1)?;
            return save(&name, &png);
        }
        let index = out.camera.and_then(|id| cams.iter().position(|c| c.id == id)).or(shots.selected).filter(|i| *i < cams.len()).or(if cams.is_empty() { None } else { Some(0) }).ok_or("no shooting camera")?;
        let mut scratch = ShotState::default();
        scratch.cameras = cams;
        let cam = scratch.camera_of(index, ctx);
        let px = crate::shots::render_camera(renderer, scenes, backdrop, &cam, shots.output, background)?;
        let png = crate::shots::encode_png(&px, shots.output.0, shots.output.1)?;
        save(&name, &png)?;
        Ok(())
    }
}
