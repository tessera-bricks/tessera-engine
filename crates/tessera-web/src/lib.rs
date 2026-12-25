//! JavaScript API of the viewer.
//!
//! ```js
//! import init, { Viewer } from './pkg/tessera_web.js';
//! await init();
//! const v = await Viewer.create(canvas);
//! v.load_ldconfig(await (await fetch('/ldraw/LDConfig.ldr')).text());
//! for (;;) {                                   // the library is fetched as the model asks for it
//!   const need = v.load_model(modelText);
//!   if (need.length === 0) break;
//!   await Promise.all(need.map(async (name) => { /* fetch parts/, p/, models/ then v.add_file / v.mark_absent */ }));
//! }
//! v.render();
//! ```
//!
//! The scene is the one every Tessera viewer shares (`tessera-player`): call `render()` once per
//! animation frame and the timeline advances, the shooting cameras and the staging apply, and the
//! split screen is laid out. Beyond the model: `set_stage` (sky, ground, lights), `add_shot_camera`
//! / `look_through` / `set_split` (shooting cameras), `load_timeline` / `play` / `seek` (animation),
//! `camera` / `set_camera` (the view). To save a picture, `render()` then `canvas.toBlob(...)`.
//! A `.tsra` archive opens in two calls: `open_archive` (gives its model, to load as above), then
//! `apply_archive` (its setting, cameras and animation).
#![cfg(target_arch = "wasm32")]

use tessera_core::{parse_ldconfig, try_load, ColorTable, MemSource};
use glam::Vec3;
use tessera_player::archive::Archive;
use tessera_player::frame::{frame as prepare_frame, FrameInput};
use tessera_player::performance::Performance;
use tessera_player::shots::ShotState;
use tessera_player::stage::{stage_context, Stage};
use tessera_player::timeline::TimelineState;
use tessera_render::{Camera, Renderer, Scene, Stereo, StereoMode, View};
use tessera_stage::PRESET_NAMES;
use tessera_timeline::Timeline;
use wasm_bindgen::prelude::*;

/// Sky-ish blue, in linear light (the renderer encodes it for the target).
const BACKGROUND: [f64; 3] = [0.45 * 0.45, 0.55 * 0.55, 0.75 * 0.75];

fn err(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

#[wasm_bindgen]
pub struct Viewer {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    renderer: Renderer,
    backend: String,
    src: MemSource,
    colors: ColorTable,
    scene: Option<Scene>,
    camera: Camera,
    home: Camera,
    step_count: u32,
    parts: usize,
    sky: bool,
    stereo: Stereo,
    /// The scene state shared with every viewer (see `tessera-player`).
    stage: Stage,
    shots: ShotState,
    timeline: TimelineState,
    /// The build step shown, `1..=step_count` (`step_count` = the whole model).
    step: u32,
    /// `None`: automatic (drawn on the plain backdrop, left out in a setting, whose realistic look
    /// has no outlines); `Some`: what the page asked for.
    edges: Option<bool>,
    conditional: Option<bool>,
    /// An archive opened and not yet applied (its model loads in between).
    archive: Option<Archive>,
    performance: Performance,
    /// The model as loaded and what is needed to pick in it (the index is made at the first pick).
    picking: Option<Picking>,
}

struct Picking {
    builder: tessera_core::GeometryBuilder<MemSource>,
    model: tessera_core::ModelData,
    index: Option<tessera_core::PickIndex>,
}

#[wasm_bindgen]
impl Viewer {
    /// Creates the viewer on a canvas (WebGPU when the browser has it, WebGL2 otherwise).
    pub async fn create(canvas: web_sys::HtmlCanvasElement) -> Result<Viewer, JsError> {
        console_error_panic_hook::set_once();
        let (w, h) = (canvas.width().max(1), canvas.height().max(1));
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas)).map_err(err)?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() })
            .await
            .map_err(|e| err(format!("no GPU adapter: {e}")))?;
        let info = adapter.get_info();
        // Ask for what the adapter offers: WebGL2 cannot meet wgpu's default limits.
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() })
            .await
            .map_err(err)?;
        let config = surface.get_default_config(&adapter, w, h).ok_or_else(|| err("surface not supported"))?;
        surface.configure(&device, &config);
        let renderer = Renderer::new(device.clone(), queue, config.format);
        let camera = Camera::fit(Vec3::ZERO, 100.0);
        Ok(Viewer {
            surface,
            config,
            device,
            renderer,
            backend: format!("{:?} - {}", info.backend, info.name),
            src: MemSource::new(),
            colors: ColorTable::new(),
            scene: None,
            camera,
            home: camera,
            step_count: 0,
            parts: 0,
            sky: true,
            stereo: Stereo::default(),
            stage: Stage::default(),
            shots: ShotState::default(),
            timeline: TimelineState::default(),
            step: 1,
            edges: None,
            conditional: None,
            archive: None,
            performance: Performance::default(),
            picking: None,
        })
    }

    /// Which graphics API was picked, e.g. `BrowserWebGpu - ...` or `Gl - ...`.
    pub fn backend(&self) -> String {
        self.backend.clone()
    }

    pub fn load_ldconfig(&mut self, text: &str) {
        self.colors = parse_ldconfig(text);
    }

    /// Adds a library file under its library path (`parts/3001.dat`, `p/stud.dat`).
    pub fn add_file(&self, path: &str, text: &str) {
        self.src.add(path, text);
    }

    /// Declares that a file asked for by `load_model` exists in no library folder.
    pub fn mark_absent(&self, name: &str) {
        self.src.mark_absent(name);
    }

    /// Loads a model. Returns the names of library files it still needs (fetch them, add them,
    /// call again); an empty array means the model is loaded.
    pub fn load_model(&mut self, text: &str) -> Result<Vec<String>, JsError> {
        match try_load(&self.src, &self.colors, text) {
            Err(needed) => {
                if let Some(e) = needed.iter().find(|n| n.starts_with("error:")) {
                    return Err(err(e));
                }
                Ok(needed)
            }
            Ok((mut builder, model)) => {
                let scene = self.renderer.build_scene(&mut builder, &self.colors, &model).map_err(err)?;
                self.step_count = model.step_count;
                self.step = model.step_count.max(1);
                self.parts = model.piece_count();
                self.camera = Camera::fit(Vec3::ZERO, 100.0);
                if let Some((lo, hi)) = scene.bounds() {
                    self.camera = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
                    self.camera.fit_to_points(scene.fit_points(), self.config.width as f32 / self.config.height as f32);
                }
                self.home = self.camera;
                self.scene = Some(scene);
                self.picking = Some(Picking { builder, model: model.clone(), index: None });
                // where the parts are, for the assembly tracks of a timeline (`model/assembly/*`)
                self.timeline.assembly.layout = Some(tessera_player::assembly::AssemblyLayout::build(&model, Some(&self.renderer.instance_extents(&model))));
                // the setting and the animation are placed around the model: do it again for this one
                self.stage.mark_changed();
                self.timeline.dirty = true;
                Ok(Vec::new())
            }
        }
    }

    /// Opens a `.tsra` archive (its bytes). Returns the text of the model it carries, to be loaded
    /// with `load_model`, or `undefined` when it has none; then `apply_archive` puts the rest on the
    /// scene. An invalid archive is an error and changes nothing.
    pub fn open_archive(&mut self, bytes: &[u8]) -> Result<Option<String>, JsError> {
        let archive = Archive::from_bytes(bytes).map_err(err)?;
        let model = archive.model.as_ref().map(|m| String::from_utf8_lossy(&m.bytes).into_owned());
        self.archive = Some(archive);
        Ok(model)
    }

    /// Applies the setting, shooting cameras and animation of the archive last opened. False when
    /// no archive is waiting.
    pub fn apply_archive(&mut self) -> bool {
        let Some(archive) = self.archive.take() else { return false };
        archive.apply(&mut self.stage, &mut self.shots, &mut self.timeline);
        true
    }

    pub fn parts(&self) -> usize {
        self.parts
    }

    pub fn step_count(&self) -> u32 {
        self.step_count
    }

    /// Shows the model after build step `step`; a negative value shows all of it.
    pub fn set_step(&mut self, step: i32) {
        self.step = if step < 0 { self.step_count.max(1) } else { (step as u32).clamp(1, self.step_count.max(1)) };
    }

    /// The build step shown now (the timeline can animate it).
    pub fn step(&self) -> u32 {
        self.step
    }

    /// Edge lines on or off, whatever the setting. Until this is called they follow the setting:
    /// drawn on the plain backdrop, left out in a setting.
    pub fn set_edges(&mut self, on: bool) {
        self.edges = Some(on);
    }

    /// Conditional lines on or off, whatever the setting (same rule as `set_edges`).
    pub fn set_conditional(&mut self, on: bool) {
        self.conditional = Some(on);
    }

    /// Sky, ground and shadow behind the model (on by default).
    pub fn set_sky(&mut self, on: bool) {
        self.sky = on;
    }

    /// How the surfaces of the model are drawn: `"color"` (default), `"clay"`, `"bfc"` (green front, red back) or `"facets"`.
    /// False for another name. An animation can drive it too (`model/look`).
    pub fn set_look(&mut self, name: &str) -> bool {
        let Some(look) = tessera_render::Look::ALL.iter().find(|l| look_name(**l) == name) else { return false };
        self.timeline.extras.model.look = *look as u32 as f64;
        self.timeline.dirty = true;
        true
    }

    /// The look in use (`"color"`, `"clay"`, `"bfc"`, `"facets"`).
    pub fn look(&self) -> String {
        look_name(tessera_render::Look::from_number(self.timeline.extras.model.look)).to_string()
    }

    /// The colour of the clay look, 0xRRGGBB.
    pub fn set_clay_color(&mut self, rgb: u32) {
        self.renderer.set_clay_color(rgb);
    }

    pub fn clay_color(&self) -> u32 {
        self.renderer.clay_color()
    }

    // ------------------------------------------------------------ setting (sky, ground, lights)

    /// The names of the ready-made settings (`set_stage` takes one).
    pub fn stage_presets(&self) -> Vec<String> {
        PRESET_NAMES.iter().map(|s| s.to_string()).collect()
    }

    /// Puts the model in a named setting (sky, ground, lights). An empty name or `none` goes back to
    /// the plain backdrop. False for an unknown name.
    pub fn set_stage(&mut self, name: &str) -> bool {
        if name.is_empty() || name == "none" {
            self.stage.enabled = false;
            self.stage.mark_changed();
            return true;
        }
        if self.stage.use_preset(name) {
            self.stage.enabled = true;
            true
        } else {
            false
        }
    }

    /// Gives the viewer an HDRI panorama (the bytes of a Radiance `.hdr` file, equirectangular): it
    /// becomes the sky of the current setting (the plateau when there is none), and lights and
    /// is reflected by the model. A new setting (`set_stage`) takes it away again.
    pub fn set_environment(&mut self, hdr: &[u8]) -> Result<(), JsError> {
        let (w, h, px) = tessera_render::decode_hdr(hdr).map_err(err)?;
        self.renderer.set_environment(w, h, &px);
        // The panorama setting: no ground, the panorama as the sky, lit and reflected by it.
        self.stage.state = tessera_stage::environment();
        self.stage.enabled = true;
        self.stage.mark_changed();
        Ok(())
    }

    /// Puts the model in a setting described by JSON (the format of `stage_json`), fetched on demand
    /// instead of built in. `name` labels it. The current setting is kept if the JSON is invalid.
    pub fn load_stage(&mut self, name: &str, json: &str) -> Result<(), JsError> {
        self.stage.use_json(name, json).map_err(err)?;
        self.stage.enabled = true;
        Ok(())
    }

    /// Loads a scene file saved by the Studio: the setting, the shooting cameras and the animation
    /// (at 0 s, paused). Errors leave the current state untouched.
    pub fn load_scene(&mut self, json: &str) -> Result<(), JsError> {
        let scene = tessera_player::scene_file::SceneFile::from_json(json).map_err(err)?;
        scene.apply(&mut self.stage, &mut self.shots, &mut self.timeline);
        Ok(())
    }

    /// The current setting as JSON: a starting point for a scene file.
    pub fn stage_json(&self) -> String {
        self.stage.state.to_json()
    }

    /// Sets one of the parameters the current setting declares (`stage_json().params`): the number is kept
    /// and every property it drives is written. False when the setting has no such parameter or the number
    /// is not finite.
    pub fn set_stage_param(&mut self, id: &str, value: f64) -> bool {
        if !value.is_finite() {
            return false;
        }
        let done = tessera_timeline::set_stage_param(&mut self.stage.state, id, value);
        if done {
            self.stage.mark_changed();
        }
        done
    }

    // ------------------------------------------------------------ the view camera

    /// The view camera: `[target x, y, z, distance, yaw, pitch, field of view]`, angles in degrees.
    pub fn camera(&self) -> Vec<f32> {
        let c = &self.camera;
        vec![c.target.x, c.target.y, c.target.z, c.distance, c.yaw.to_degrees(), c.pitch.to_degrees(), c.fov.to_degrees()]
    }

    /// Places the view camera (angles in degrees).
    #[allow(clippy::too_many_arguments)] // the JavaScript side passes plain numbers
    pub fn set_camera(&mut self, x: f32, y: f32, z: f32, distance: f32, yaw: f32, pitch: f32, fov: f32) {
        // a missing argument in JavaScript arrives as NaN, which would blank the view for good
        if ![x, y, z, distance, yaw, pitch, fov].iter().all(|v| v.is_finite()) {
            return;
        }
        self.camera.target = Vec3::new(x, y, z);
        self.camera.distance = distance.max(1e-3);
        self.camera.yaw = yaw.to_radians();
        self.camera.pitch = pitch.to_radians().clamp(-89f32.to_radians(), 89f32.to_radians());
        self.camera.fov = fov.to_radians().clamp(5f32.to_radians(), 120f32.to_radians());
    }

    // ------------------------------------------------------------ shooting cameras

    /// Adds a shooting camera where the view camera stands; returns its index.
    pub fn add_shot_camera(&mut self) -> usize {
        let ctx = self.context();
        self.shots.add_from_view(&self.camera, &ctx)
    }

    /// The shooting cameras as JSON: `[{"id", "name", "fov"}]`.
    pub fn shot_cameras(&self) -> String {
        let list: Vec<serde_json::Value> = self.shots.cameras.iter().map(|c| serde_json::to_value(c).unwrap_or_default()).collect();
        serde_json::Value::Array(list).to_string()
    }

    /// Changes fields of shooting camera `index` from a JSON object (`name`, `position`, `target`, `fov`, `space`, `dof`
    /// (`{focus, aperture}` or null), `locked`); the fields it leaves out stay. The `id` cannot change. The camera is
    /// left as it was when the result is not a camera.
    pub fn update_shot_camera(&mut self, index: usize, patch: &str) -> Result<(), JsError> {
        let camera = self.shots.cameras.get(index).ok_or_else(|| err("no such shooting camera"))?;
        let mut value = serde_json::to_value(camera).map_err(err)?;
        let patch: serde_json::Value = serde_json::from_str(patch).map_err(err)?;
        let (Some(fields), Some(patch)) = (value.as_object_mut(), patch.as_object()) else { return Err(err("a JSON object is expected")) };
        for (k, v) in patch {
            if k != "id" {
                fields.insert(k.clone(), v.clone());
            }
        }
        let updated: tessera_stage::ShotCamera = serde_json::from_value(value).map_err(err)?;
        self.shots.cameras[index] = updated;
        self.shots.pose_edited = true;
        Ok(())
    }

    /// Puts shooting camera `index` where the view camera stands (what a person does by orbiting, then pressing "aim here").
    pub fn aim_shot_camera(&mut self, index: usize) -> Result<(), JsError> {
        let ctx = self.context();
        let view = self.camera;
        let camera = self.shots.cameras.get_mut(index).ok_or_else(|| err("no such shooting camera"))?;
        let t = view.target;
        camera.set_orbit([t.x as f64, t.y as f64, t.z as f64], view.distance as f64, view.yaw as f64, view.pitch as f64, &ctx);
        camera.fov = view.fov.to_degrees() as f64;
        self.shots.pose_edited = true;
        Ok(())
    }

    // ------------------------------------------------------------ picking

    /// The parts of the model as JSON: `[{"id", "part", "color", "step"}]`.
    pub fn parts_json(&self) -> String {
        let list: Vec<serde_json::Value> = self.picking.iter().flat_map(|p| p.model.instances.iter()).map(|i| serde_json::json!({ "id": i.id, "part": i.part, "color": i.color, "step": i.step })).collect();
        serde_json::Value::Array(list).to_string()
    }

    /// The part under a point of the canvas (pixels, from the top left), as JSON: `{"id", "part", "color", "step",
    /// "distance", "point": [x, y, z]}` (the point in the model's LDraw space, Y down), or `null` when there is none.
    /// Only the parts of the build step shown count. The view camera is the one that looks: not a shooting camera.
    pub fn pick(&mut self, x: f32, y: f32) -> String {
        let (w, h) = (self.config.width.max(1) as f32, self.config.height.max(1) as f32);
        let (o, d) = self.camera.ray((x / w * 2.0 - 1.0, 1.0 - y / h * 2.0), w / h);
        // the renderer's space is the file's turned half a turn about X
        let (origin, dir) = ([o.x as f64, -o.y as f64, -o.z as f64], [d.x as f64, -d.y as f64, -d.z as f64]);
        let max_step = (self.step < self.step_count).then_some(self.step);
        let Some(p) = &mut self.picking else { return "null".into() };
        let index = p.index.get_or_insert_with(|| tessera_core::PickIndex::build(&mut p.builder, &p.model));
        let Some((id, t)) = index.pick(&mut p.builder, origin, dir, max_step) else { return "null".into() };
        let Some(inst) = p.model.instances.iter().find(|i| i.id == id) else { return "null".into() };
        serde_json::json!({
            "id": inst.id, "part": inst.part, "color": inst.color, "step": inst.step, "distance": t,
            "point": [origin[0] + dir[0] * t, origin[1] + dir[1] * t, origin[2] + dir[2] * t],
        })
        .to_string()
    }

    pub fn delete_shot_camera(&mut self, index: usize) {
        self.shots.delete(index);
    }

    /// Looks through shooting camera `index`; a negative value goes back to the view camera.
    pub fn look_through(&mut self, index: i32) {
        self.shots.look((index >= 0).then_some(index as usize));
    }

    /// The shooting camera looked through, or -1 for the view camera.
    pub fn looking(&self) -> i32 {
        self.shots.looking.map_or(-1, |i| i as i32)
    }

    /// The compositions (multi-camera pictures) of the scene as JSON: `[{"id", "name"}]`.
    pub fn compositions(&self) -> String {
        let list: Vec<serde_json::Value> = self.stage.state.compositions.iter().map(|c| serde_json::json!({ "id": c.id, "name": c.name })).collect();
        serde_json::Value::Array(list).to_string()
    }

    /// Shows the composition `id`; an empty string goes back to the view camera.
    pub fn look_composition(&mut self, id: &str) {
        let known = self.stage.state.compositions.iter().any(|c| c.id == id);
        self.shots.look_composition(known.then_some(id));
    }

    /// Shows the shooting cameras side by side (up to four) instead of the view camera.
    pub fn set_split(&mut self, on: bool) {
        self.shots.split = on;
    }

    // ------------------------------------------------------------ animation

    /// Loads an animation (the JSON the Studio saves). Errors leave the current one untouched.
    pub fn load_timeline(&mut self, json: &str) -> Result<(), JsError> {
        self.timeline.tl = Timeline::from_json(json).map_err(err)?;
        self.timeline.time = 0.0;
        self.timeline.dirty = true;
        Ok(())
    }

    /// The current animation as JSON.
    pub fn timeline_json(&self) -> String {
        self.timeline.tl.to_json()
    }

    pub fn play(&mut self) {
        if self.timeline.time >= self.timeline.tl.duration {
            self.timeline.time = 0.0;
        }
        self.timeline.playing = true;
        self.timeline.last = None;
        self.timeline.dirty = true;
    }

    pub fn pause(&mut self) {
        self.timeline.playing = false;
    }

    /// Moves the playhead to `seconds` and shows that time.
    pub fn seek(&mut self, seconds: f64) {
        if seconds.is_nan() {
            return;
        }
        self.timeline.time = seconds.clamp(0.0, self.timeline.tl.duration);
        self.timeline.dirty = true;
    }

    pub fn set_loop(&mut self, on: bool) {
        self.timeline.looping = on;
    }

    pub fn playing(&self) -> bool {
        self.timeline.playing
    }

    /// The playhead, in seconds.
    pub fn time(&self) -> f64 {
        self.timeline.time
    }

    /// Length of the animation, in seconds.
    pub fn duration(&self) -> f64 {
        self.timeline.tl.duration
    }

    /// Size of the canvas in device pixels.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
    }

    /// The view camera seen by two eyes: `"side-by-side"`, `"crossed"` (the halves swapped),
    /// `"anaglyph"` (red / cyan glasses), anything else for one eye. `separation` is the distance
    /// between the eyes as a fraction of the distance to what is looked at (0.035 is comfortable).
    pub fn set_stereo(&mut self, mode: &str, separation: f32) {
        self.stereo.mode = match mode {
            "side-by-side" => StereoMode::SideBySide,
            "crossed" => StereoMode::Crossed,
            "anaglyph" => StereoMode::Anaglyph,
            _ => StereoMode::Off,
        };
        if separation.is_finite() {
            self.stereo.separation = separation.clamp(0.0, 0.2);
        }
    }

    /// Radians.
    pub fn orbit(&mut self, dyaw: f32, dpitch: f32) {
        self.camera.orbit(dyaw, dpitch);
    }

    /// `dx`, `dy` as fractions of the view height.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.camera.pan(dx, dy);
    }

    pub fn zoom(&mut self, factor: f32) {
        self.camera.zoom(factor);
    }

    pub fn reset_view(&mut self) {
        self.camera = self.home;
    }

    /// Makes the radial explosion of the current model start from the floor instead of its middle, so
    /// that no part piles up on the ground. Call it after `load_model`.
    pub fn explode_from_ground(&mut self) {
        if let Some(layout) = &mut self.timeline.assembly.layout {
            layout.anchor_on_ground();
            self.timeline.dirty = true;
        }
    }

    fn context(&self) -> tessera_stage::ModelContext {
        let (lo, hi) = self.scene.as_ref().and_then(|s| s.bounds()).unwrap_or_default();
        stage_context(lo, hi)
    }

    /// How fast against how fine the canvas is drawn: `"quality"` (default), `"balanced"` or `"eco"`. False for another
    /// name. A picture saved from the canvas is as it is drawn: go back to `"quality"` and `render()` before saving one.
    pub fn set_quality(&mut self, name: &str) -> bool {
        let Some(performance) = Performance::named(name) else { return false };
        self.performance = performance;
        self.renderer.set_picture_quality(performance.picture());
        true
    }

    /// The most frames per second the quality asks for, 0 for no limit: the page's loop keeps to it.
    pub fn frame_rate(&self) -> u32 {
        self.performance.fps.unwrap_or(0)
    }

    /// The canvas shows the light picture of a moving view: keep calling `render()` until this is false.
    pub fn needs_frame(&self) -> bool {
        self.renderer.picture_settles_in().is_some()
    }

    /// Draws one frame.
    pub fn render(&mut self) {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            _ => return,
        };
        let view = frame.texture.create_view(&Default::default());
        let size = (self.config.width, self.config.height);
        match &mut self.scene {
            Some(scene) => {
                let ctx = {
                    let (lo, hi) = scene.bounds().unwrap_or_default();
                    stage_context(lo, hi)
                };
                let backdrop = if self.sky { scene.backdrop() } else { None };
                let rect = [0.0, 0.0, size.0 as f32, size.1 as f32];
                // What every viewer does before drawing: floor, cameras, animation, split, setting.
                let input = FrameInput { ctx, scenes: &[&*scene], backdrop, view_rect: rect, model: "model", background: BACKGROUND };
                let last = self.step_count.max(1);
                // Sequences cannot be written from here: the browser has no file to save to.
                let out = prepare_frame(&mut self.stage, &mut self.shots, &mut self.timeline, &mut self.renderer, &mut self.camera, &input, Some((&mut self.step, last)), &mut |_, _| Ok(()));
                let staged = self.stage.enabled;
                scene.set_step((self.step < self.step_count).then_some(self.step));
                scene.set_edges(self.edges.unwrap_or(!staged));
                scene.set_conditional(self.conditional.unwrap_or(!staged));
                if let Some(p) = &out.picture {
                    // a composition or a transition: the whole canvas is cleared, the picture takes the output's frame
                    tessera_player::compose::draw_plan(&mut self.renderer, &[&*scene], backdrop, &p.plan, &p.poses, BACKGROUND, &view, p.frame, Some([0.0; 3]));
                } else if out.cells.is_empty() {
                    self.renderer.render_kept(&view, size, BACKGROUND, &[View { scene: &*scene, camera: &self.camera, rect: None, backdrop }], &self.stereo);
                } else {
                    let cams: Vec<Camera> = out.cells.iter().map(|(i, _)| self.shots.camera_of(*i, &ctx)).collect();
                    let views: Vec<View> = out.cells.iter().zip(&cams).map(|((_, r), c)| View { scene: &*scene, camera: c, rect: Some(*r), backdrop }).collect();
                    self.renderer.render_kept(&view, size, BACKGROUND, &views, &Default::default());
                }
            }
            None => {
                self.renderer.render_kept(&view, size, BACKGROUND, &[], &Default::default());
            }
        }
        self.renderer.queue().present(frame);
    }
}

fn look_name(look: tessera_render::Look) -> &'static str {
    match look {
        tessera_render::Look::Color => "color",
        tessera_render::Look::Clay => "clay",
        tessera_render::Look::Bfc => "bfc",
        tessera_render::Look::Facets => "facets",
    }
}
