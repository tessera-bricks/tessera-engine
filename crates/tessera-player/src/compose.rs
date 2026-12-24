//! The compositions of a live scene: what picture an instant shows (a camera, a composition, or one giving way to the
//! other along a cut), and drawing it with the cameras of the scene. The data is `tessera_stage::Composition` and the
//! timeline's transitions; the drawing is `tessera_render::compose`.

use std::cell::RefCell;
use std::collections::HashMap;
use tessera_render::{Backdrop, Camera, Dof, LayerShape, MaskPlane, PicturePlan, PlanLayer, PlanSide, PlanTransition, Renderer, Scene, View};
use tessera_stage::{builtin_mask, CameraSource, Composition, Framing, MaskImage, ModelContext, Shape, ShotCamera};
use tessera_timeline::{CutMix, Timeline, TransitionKind};

/// The size the built-in masks are made at.
const MASK_SIZE: (u32, u32) = (256, 144);

/// The grey levels of a mask: the imported picture, else the built-in one of that name.
pub fn mask_plane(name: &str, image: Option<&MaskImage>) -> MaskPlane {
    if let Some((m, pixels)) = image.and_then(|m| m.pixels().map(|p| (m, p))) {
        return MaskPlane { width: m.width, height: m.height, pixels };
    }
    thread_local! {
        static MADE: RefCell<HashMap<String, MaskPlane>> = RefCell::new(HashMap::new());
    }
    MADE.with(|m| m.borrow_mut().entry(name.to_string()).or_insert_with(|| MaskPlane { width: MASK_SIZE.0, height: MASK_SIZE.1, pixels: builtin_mask(name, MASK_SIZE.0, MASK_SIZE.1) }).clone())
}

struct Plan<'a> {
    compositions: &'a [Composition],
    cameras: &'a [ShotCamera],
    ids: Vec<String>,
}

impl Plan<'_> {
    fn camera(&mut self, id: &str) -> usize {
        match self.ids.iter().position(|c| c == id) {
            Some(i) => i,
            None => {
                self.ids.push(id.to_string());
                self.ids.len() - 1
            }
        }
    }

    fn has_camera(&self, id: &str) -> bool {
        self.cameras.iter().any(|c| c.id == id)
    }

    /// The picture of a camera or a composition; `None` when the scene has neither by that id.
    fn side(&mut self, id: &str) -> Option<PlanSide> {
        if self.has_camera(id) {
            return Some(PlanSide::Camera(self.camera(id)));
        }
        let comp = self.compositions.iter().find(|c| c.id == id)?;
        let mut layers = Vec::new();
        for c in comp.cells.iter().filter(|c| c.visible && c.opacity > 0.0) {
            let camera = match &c.source {
                CameraSource::View => String::new(),
                CameraSource::Shot(id) if self.has_camera(id) => id.clone(),
                // a camera that was deleted: the layer shows nothing
                CameraSource::Shot(_) => continue,
            };
            layers.push(PlanLayer {
                camera: self.camera(&camera),
                corners: c.corners.map(|p| [p[0] as f32, p[1] as f32]),
                shape: match c.shape {
                    Shape::Quad => LayerShape::Quad,
                    Shape::Rect => LayerShape::Rect,
                    Shape::Ellipse => LayerShape::Ellipse,
                    Shape::Image => LayerShape::Image,
                },
                fill: c.framing == Framing::Fill,
                opacity: c.opacity as f32,
                border: c.border as f32,
                border_color: c.border_color,
                feather: c.feather as f32,
                mask: (c.shape == Shape::Image).then(|| mask_plane(&c.mask, c.mask_image.as_ref())),
                progress: c.progress as f32,
                mask_soft: c.mask_soft as f32,
                invert: c.invert,
            });
        }
        Some(PlanSide::Layers { background: comp.background, layers })
    }
}

/// The picture of `source` (a camera or composition id), mixed with another one while a transition runs.
pub fn picture_plan(compositions: &[Composition], cameras: &[ShotCamera], source: &str, mix: Option<CutMix>) -> Option<PicturePlan> {
    let mut p = Plan { compositions, cameras, ids: Vec::new() };
    if let Some(mix) = mix {
        let (from, to) = (p.side(mix.from), p.side(mix.to));
        if let (Some(from), Some(to)) = (from.clone(), to.clone()) {
            let tr = mix.transition;
            let transition = PlanTransition {
                kind: TransitionKind::ALL.iter().position(|k| *k == tr.kind).unwrap_or(0) as u32,
                progress: mix.progress as f32,
                angle: tr.angle as f32,
                softness: tr.softness as f32,
                edge: tr.edge as f32,
                edge_color: tr.edge_color,
                mask: (tr.kind == TransitionKind::Image).then(|| mask_plane(&tr.mask, tr.mask_image.as_ref())),
                invert: tr.invert,
            };
            return Some(PicturePlan { cameras: p.ids, to, from: Some((from, transition)) });
        }
    }
    let to = p.side(source)?;
    Some(PicturePlan { cameras: p.ids, to, from: None })
}

/// What the instant `t` shows when it is not simply one camera: with `following` (the cuts drive the view) the transition
/// under way or the composition cut to; else the composition being looked at.
pub fn picture_at(compositions: &[Composition], cameras: &[ShotCamera], tl: &Timeline, t: f64, following: bool, looking: Option<&str>) -> Option<PicturePlan> {
    let is_composition = |id: &str| compositions.iter().any(|c| c.id == id);
    if following && !tl.cuts.is_empty() {
        let mix = tl.transition_at(t);
        let source = tl.camera_at(t)?;
        return if mix.is_some() || is_composition(source) { picture_plan(compositions, cameras, source, mix) } else { None };
    }
    let id = looking.filter(|id| is_composition(id))?;
    picture_plan(compositions, cameras, id, None)
}

/// The largest rectangle of aspect `aspect` (width over height) in the middle of `area` (x, y, w, h).
pub fn fit_frame(area: [f32; 4], aspect: f32) -> [f32; 4] {
    let (w, h) = (area[2].max(1.0), area[3].max(1.0));
    let (fw, fh) = if w / h > aspect { (h * aspect, h) } else { (w, w / aspect) };
    [(area[0] + (w - fw) / 2.0).floor(), (area[1] + (h - fh) / 2.0).floor(), fw.floor().max(1.0), fh.floor().max(1.0)]
}

/// The camera and depth of field of each camera of the plan. An empty id is the view camera.
pub fn plan_poses(plan: &PicturePlan, cameras: &[ShotCamera], view: &Camera, ctx: &ModelContext) -> Vec<(Camera, Option<Dof>)> {
    plan.cameras
        .iter()
        .map(|id| match cameras.iter().find(|c| c.id == *id) {
            Some(c) => (crate::shots::orbit_camera(c, ctx), c.dof.map(|d| Dof { focus: d.focus as f32, aperture: d.aperture as f32 })),
            None => (*view, None),
        })
        .collect()
}

/// Draws `plan` into the `frame` rectangle of `target`. `scenes` are drawn together, the first with the backdrop.
pub fn draw_plan(
    renderer: &mut Renderer,
    scenes: &[&Scene],
    backdrop: Option<Backdrop>,
    plan: &PicturePlan,
    poses: &[(Camera, Option<Dof>)],
    background: [f64; 3],
    target: &tessera_render::wgpu::TextureView,
    frame: [f32; 4],
    clear: Option<[f64; 3]>,
) {
    let before = renderer.dof();
    renderer.render_picture(target, frame, plan, clear, &mut |r, i, view, size| {
        let (camera, dof) = &poses[i];
        r.set_dof(*dof);
        let views: Vec<View> = scenes.iter().enumerate().map(|(k, s)| View { scene: s, camera, rect: None, backdrop: if k == 0 { backdrop } else { None } }).collect();
        r.render(view, size, background, &views);
    });
    renderer.set_dof(before);
}

/// Starts drawing `plan` into a picture of `size`: read it back with [`tessera_render::PendingPicture::poll`]
/// (the way in the browser, which cannot wait for the GPU).
pub fn start_plan(renderer: &mut Renderer, scenes: &[&Scene], backdrop: Option<Backdrop>, plan: &PicturePlan, poses: &[(Camera, Option<Dof>)], size: (u32, u32), background: [f64; 3]) -> tessera_render::PendingPicture {
    renderer.picture_start(size, |r, target, size| draw_plan(r, scenes, backdrop, plan, poses, background, target, [0.0, 0.0, size.0 as f32, size.1 as f32], None))
}

/// The picture of `plan` as RGBA pixels of `size` (desktop only: it waits for the GPU).
#[cfg(not(target_arch = "wasm32"))]
pub fn render_plan(renderer: &mut Renderer, scenes: &[&Scene], backdrop: Option<Backdrop>, plan: &PicturePlan, poses: &[(Camera, Option<Dof>)], size: (u32, u32), background: [f64; 3]) -> Result<Vec<u8>, String> {
    start_plan(renderer, scenes, backdrop, plan, poses, size, background).wait(renderer.device())
}

#[cfg(target_arch = "wasm32")]
pub fn render_plan(_: &mut Renderer, _: &[&Scene], _: Option<Backdrop>, _: &PicturePlan, _: &[(Camera, Option<Dof>)], _: (u32, u32), _: [f64; 3]) -> Result<Vec<u8>, String> {
    Err("the browser cannot wait for the GPU".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_stage::LayoutPreset;
    use tessera_timeline::Transition;

    fn scene() -> (Vec<Composition>, Vec<ShotCamera>) {
        let cameras = vec![ShotCamera::new("cam1", "A"), ShotCamera::new("cam2", "B")];
        let comp = Composition::new("comp1", "Duel", LayoutPreset::Diagonal, &["cam1".into(), "cam2".into()]);
        (vec![comp], cameras)
    }

    #[test]
    fn a_camera_used_twice_is_drawn_once() {
        let (comps, cams) = scene();
        let tr = Transition { duration: 2.0, ..Transition::default() };
        let mix = CutMix { from: "cam1", to: "comp1", progress: 0.5, transition: &tr };
        let p = picture_plan(&comps, &cams, "comp1", Some(mix)).unwrap();
        assert_eq!(p.cameras, ["cam1", "cam2"]);
        assert!(matches!(p.from, Some((PlanSide::Camera(0), _))));
        assert!(matches!(&p.to, PlanSide::Layers { layers, .. } if layers.len() == 2));
    }

    #[test]
    fn a_plain_camera_takes_the_normal_path_and_a_deleted_camera_empties_its_layer() {
        let (comps, mut cams) = scene();
        let mut tl = Timeline::default();
        tl.set_cut(0.0, "cam1");
        tl.set_cut(4.0, "comp1");
        tl.set_transition(4.0, Some(Transition::default()));
        assert!(picture_at(&comps, &cams, &tl, 1.0, true, None).is_none());
        assert!(picture_at(&comps, &cams, &tl, 4.0, true, None).unwrap().from.is_some());
        assert!(picture_at(&comps, &cams, &tl, 6.0, true, None).unwrap().from.is_none());
        assert!(picture_at(&comps, &cams, &tl, 1.0, false, None).is_none());
        assert!(picture_at(&comps, &cams, &tl, 1.0, false, Some("comp1")).is_some());
        cams.pop();
        let p = picture_plan(&comps, &cams, "comp1", None).unwrap();
        assert!(matches!(&p.to, PlanSide::Layers { layers, .. } if layers.len() == 1));
        assert!(picture_plan(&comps, &cams, "gone", None).is_none());
    }

    #[test]
    fn the_frame_is_letterboxed_in_the_view() {
        assert_eq!(fit_frame([10.0, 20.0, 1000.0, 1000.0], 2.0), [10.0, 270.0, 1000.0, 500.0]);
        assert_eq!(fit_frame([0.0, 0.0, 400.0, 100.0], 1.0), [150.0, 0.0, 100.0, 100.0]);
    }
}
