//! The preparation of a frame that every viewer shares, and what it asks to be drawn, checked on
//! real pixels. These tests need a GPU adapter and are skipped without one.
#![cfg(not(target_arch = "wasm32"))]

use glam::Vec3;
use tessera_core::{build_model_from_text, FileResolver, GeometryBuilder, MemSource};
use tessera_player::compose::{picture_plan, plan_poses, render_plan};
use tessera_player::frame::{frame, FrameInput, FrameOutput};
use tessera_player::shots::ShotState;
use tessera_player::stage::{floor_y, stage_context, Stage};
use tessera_player::timeline::TimelineState;
use tessera_render::{headless_device, wgpu, Camera, Outline, Renderer, Scene, View};
use tessera_stage::{Composition, LayoutPreset, ModelContext, ShotCamera};
use tessera_timeline::{CutMix, Transition};

const SIZE: (u32, u32) = (96, 54);
const BLACK: [f64; 3] = [0.0; 3];

/// A red cube of 40 LDU standing on the ground.
fn cube(renderer: &mut Renderer) -> Scene {
    let library = MemSource::new();
    let corner = |i: usize| format!("{} {} {}", if i & 1 == 0 { -20 } else { 20 }, if i & 2 == 0 { -40 } else { 0 }, if i & 4 == 0 { -20 } else { 20 });
    let faces = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
    let part: String = faces.iter().map(|f| format!("4 16 {} {} {} {}\n", corner(f[0]), corner(f[1]), corner(f[2]), corner(f[3]))).collect();
    library.add("parts/cube.dat", &part);
    let colors = tessera_core::parse_ldconfig("0 !COLOUR Red CODE 4 VALUE #C91A09 EDGE #333333\n");
    let mut resolver = FileResolver::new(library);
    let model = build_model_from_text(&mut resolver, "1 4 0 0 0 1 0 0 0 1 0 0 0 1 cube.dat\n", Default::default()).unwrap();
    renderer.build_scene(&mut GeometryBuilder::new(resolver, colors.clone()), &colors, &model).unwrap()
}

struct Live {
    renderer: Renderer,
    scene: Scene,
    ctx: ModelContext,
    stage: Stage,
    shots: ShotState,
    timeline: TimelineState,
    camera: Camera,
    saved: Vec<String>,
}

impl Live {
    fn new() -> Option<Live> {
        let (device, queue) = headless_device().ok()?;
        let mut renderer = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        let scene = cube(&mut renderer);
        let (lo, hi) = scene.bounds().unwrap();
        let camera = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
        Some(Live { renderer, scene, ctx: stage_context(lo, hi), stage: Stage::default(), shots: ShotState::default(), timeline: TimelineState::default(), camera, saved: Vec::new() })
    }

    fn two_cameras(&mut self) {
        self.shots.cameras = vec![ShotCamera::new("cam1", "Front"), ShotCamera::new("cam2", "Side")];
    }

    /// One camera on the left half over a green background.
    fn half_picture() -> Composition {
        let mut comp = Composition::new("comp1", "Half", LayoutPreset::Diagonal, &["cam1".into()]);
        comp.background = 0x00ff00;
        comp.cells.truncate(1);
        let cell = &mut comp.cells[0];
        cell.corners = [[0.0, 0.0], [0.5, 0.0], [0.5, 1.0], [0.0, 1.0]];
        cell.border = 0.0;
        comp
    }

    fn frame(&mut self) -> FrameOutput {
        let input = FrameInput { ctx: self.ctx, scenes: &[&self.scene], backdrop: None, view_rect: [0.0, 0.0, 800.0, 600.0], model: "cube", background: BLACK };
        let saved = &mut self.saved;
        frame(&mut self.stage, &mut self.shots, &mut self.timeline, &mut self.renderer, &mut self.camera, &input, None, &mut |name, _| {
            saved.push(name.to_string());
            Ok(())
        })
    }
}

fn pixel(rgba: &[u8], x: u32, y: u32) -> [u8; 3] {
    let at = ((y * SIZE.0 + x) * 4) as usize;
    [rgba[at], rgba[at + 1], rgba[at + 2]]
}

fn is_green(p: [u8; 3]) -> bool {
    p[1] > 200 && p[0] < 60 && p[2] < 60
}

#[test]
fn a_still_scene_asks_for_nothing_more_than_the_view() {
    let Some(mut live) = Live::new() else { return };
    assert!(live.stage.use_preset("plateau"));
    live.stage.enabled = true;
    let out = live.frame();
    assert!(out.capture.is_none() && out.cells.is_empty() && out.picture.is_none());
    assert!(live.renderer.has_stage(), "a changed setting is handed to the renderer");
    assert!(!live.stage.changed);
}

#[test]
fn the_view_camera_stays_above_the_floor_of_a_setting() {
    let Some(mut live) = Live::new() else { return };
    assert!(live.stage.use_preset("plateau"));
    live.camera.pitch = -1.0;
    let before = live.camera.eye();
    live.frame();
    assert_eq!(live.camera.eye(), before, "no floor while the setting is off");
    live.stage.enabled = true;
    live.frame();
    let floor = floor_y(&live.stage.state, &live.ctx).expect("a floor");
    assert!(live.camera.eye().y >= floor, "the eye is lifted out of the floor: {} < {floor}", live.camera.eye().y);
    assert_eq!(live.camera.pitch, -1.0, "lifted, not turned");
}

#[test]
fn the_split_screen_has_a_cell_per_camera_and_a_composition_replaces_it() {
    let Some(mut live) = Live::new() else { return };
    live.two_cameras();
    live.shots.split = true;
    let out = live.frame();
    assert_eq!(out.cells.iter().map(|c| c.0).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(live.shots.cell_labels.len(), 2);

    live.stage.state.compositions = vec![Live::half_picture()];
    live.shots.look_composition(Some("comp1"));
    let out = live.frame();
    let picture = out.picture.expect("the composition is the picture");
    assert!(out.cells.is_empty() && live.shots.cell_labels.is_empty());
    assert_eq!(picture.poses.len(), 1);
    assert_eq!(picture.frame, [0.0, 75.0, 800.0, 450.0], "the shape of the output, inside the view");

    live.stage.state.compositions.clear();
    assert!(live.frame().picture.is_none());
    assert_eq!(live.shots.looking_comp, None);
}

#[test]
fn a_sequence_saves_each_of_its_images_once() {
    let Some(mut live) = Live::new() else { return };
    live.shots.output = (64, 36);
    live.timeline.tl.duration = 0.1;
    live.timeline.tl.fps = 20.0;
    // without a camera there is nothing to shoot: the job gives up
    live.timeline.render_requested = true;
    live.frame();
    assert!(live.timeline.job.is_none() && live.timeline.finished.is_none() && live.saved.is_empty());

    live.two_cameras();
    live.timeline.render_requested = true;
    live.timeline.start_job_if_requested("cube");
    for _ in 0..50 {
        live.frame();
        if live.timeline.job.is_none() {
            break;
        }
    }
    assert!(live.timeline.job.is_none(), "the sequence ends");
    assert_eq!(live.saved.len(), live.timeline.tl.frame_count(), "{:?}", live.saved);
    let mut names = live.saved.clone();
    names.dedup();
    assert_eq!(names.len(), live.saved.len());
}

#[test]
fn a_composition_draws_its_layers_over_its_background() {
    let Some(mut live) = Live::new() else { return };
    live.two_cameras();
    let comps = [Live::half_picture()];
    let plan = picture_plan(&comps, &live.shots.cameras, "comp1", None).unwrap();
    let poses = plan_poses(&plan, &live.shots.cameras, &live.camera, &live.ctx);
    let rgba = render_plan(&mut live.renderer, &[&live.scene], None, &plan, &poses, SIZE, BLACK).unwrap();
    assert!(is_green(pixel(&rgba, 80, 27)), "the background where no layer is: {:?}", pixel(&rgba, 80, 27));
    assert!(!is_green(pixel(&rgba, 24, 27)), "the camera on the left half: {:?}", pixel(&rgba, 24, 27));
}

#[test]
fn a_fade_goes_from_one_picture_to_the_other() {
    let Some(mut live) = Live::new() else { return };
    live.two_cameras();
    let comps = [Live::half_picture()];
    let transition = Transition::default();
    let mut right_side = |progress: f64| {
        let mix = CutMix { from: "cam1", to: "comp1", progress, transition: &transition };
        let plan = picture_plan(&comps, &live.shots.cameras, "comp1", Some(mix)).unwrap();
        let poses = plan_poses(&plan, &live.shots.cameras, &live.camera, &live.ctx);
        let rgba = render_plan(&mut live.renderer, &[&live.scene], None, &plan, &poses, SIZE, BLACK).unwrap();
        pixel(&rgba, 92, 4)
    };
    let (start, middle, end) = (right_side(0.0), right_side(0.5), right_side(1.0));
    assert!(!is_green(start) && is_green(end), "{start:?} {end:?}");
    assert!(middle[1] > start[1] && middle[1] < end[1], "{start:?} {middle:?} {end:?}");
}

#[test]
fn the_outline_draws_an_amber_line_round_the_selection() {
    let Some(mut live) = Live::new() else { return };
    live.camera = Camera::fit(Vec3::new(0.0, 20.0, 0.0), 60.0);
    let amber = |rgba: &[u8]| rgba.as_chunks::<4>().0.iter().filter(|p| p[0] > 220 && p[1] > 140 && p[1] < 210 && p[2] < 80).count();
    let (scene, camera) = (&live.scene, &live.camera);
    let view = [View { scene, camera, rect: None, backdrop: None }];
    let plain = live.renderer.render_to_rgba(SIZE, BLACK, &view).unwrap();
    let outlined = live
        .renderer
        .picture_start(SIZE, |r, target, size| {
            r.render(target, size, BLACK, &view);
            r.outline(target, size, &Outline { occluders: &[scene], selected: scene, primary: scene, camera, rect: None, scale: 1.0 });
        })
        .wait(live.renderer.device())
        .unwrap();
    assert_eq!(amber(&plain), 0);
    assert!(amber(&outlined) > 20, "{}", amber(&outlined));
}

/// An empty model (a new one) shows its setting: a ground under the horizon, not one flat colour.
#[test]
fn an_empty_model_shows_the_setting() {
    let Some((device, queue)) = headless_device().ok() else { return };
    let mut renderer = Renderer::new(device.clone(), queue, wgpu::TextureFormat::Rgba8UnormSrgb);
    let library = MemSource::new();
    let colors = tessera_core::parse_ldconfig("0 !COLOUR Red CODE 4 VALUE #C91A09 EDGE #333333\n");
    let mut resolver = FileResolver::new(library);
    let model = build_model_from_text(&mut resolver, "0 Untitled\n", Default::default()).unwrap();
    let scene = renderer.build_scene(&mut GeometryBuilder::new(resolver, colors.clone()), &colors, &model).unwrap();
    assert!(scene.bounds().is_none());
    let (lo, hi) = scene.bounds().unwrap_or_default();
    let ctx = stage_context(lo, hi);
    let mut stage = Stage::default();
    stage.enabled = true;
    renderer.set_stage(Some((&stage.state, &ctx)));
    let (clo, chi) = (Vec3::splat(-40.0), Vec3::splat(40.0));
    let mut camera = Camera::fit((clo + chi) * 0.5, (chi - clo).length() * 0.5);
    camera.yaw = 0.6;
    camera.pitch = 0.3;
    let pending = renderer.render_to_rgba_start((96, 54), BLACK, &[View { scene: &scene, camera: &camera, rect: None, backdrop: scene.backdrop() }]);
    let rgba = pending.wait(&device).unwrap();
    let (top, bottom) = (pixel(&rgba, 48, 2), pixel(&rgba, 48, 51));
    assert_ne!(top, bottom, "sky {top:?} and ground {bottom:?} look alike: nothing is drawn");
}

/// The demo's stages page loads a bare `scenes/<theme>/scene.json` through `loadScene()`, wrapped as a scene file:
/// `{ version, model, stage, stage_enabled, preset }`. Every scene of the folder must read that way.
#[test]
fn every_bare_scene_loads_as_a_scene_file() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenes");
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        let file = entry.path().join("scene.json");
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let stage: serde_json::Value = serde_json::from_str(&text).unwrap();
        let wrapped = serde_json::json!({ "version": 1, "model": null, "stage": stage, "stage_enabled": true, "preset": "x" });
        tessera_player::scene_file::SceneFile::from_json(&wrapped.to_string()).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        count += 1;
    }
    assert!(count >= 3, "found {count} scenes");
}
