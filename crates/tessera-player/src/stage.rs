//! The staging of a model: sky, ground, lights, objects. A [`Stage`] wraps the data of
//! `tessera-stage` with the on/off switch, the name of the preset and a "changed" flag, so any
//! front end (panels, a JavaScript call) can edit it and the window hands it to
//! `Renderer::set_stage` only when something changed.

use glam::Vec3;
use tessera_stage::{preset, Follow, LightKind, ModelContext, SkySpec, StageState};

pub struct Stage {
    /// Draw the staging (sky, ground, lights) instead of the plain backdrop.
    pub enabled: bool,
    pub state: StageState,
    /// Something changed since the last [`Stage::take_changed`]. Editors set it directly.
    pub changed: bool,
    /// Name of the preset last applied.
    pub preset: String,
    /// The picture files the backdrops name (`WallImage::file`), as PNG or JPEG bytes: from the `.tsra` archive, or read next to the
    /// scene file. Shared, so handing them to the renderer each frame costs a pointer comparison.
    pub pictures: std::collections::HashMap<String, std::sync::Arc<Vec<u8>>>,
}

impl Stage {
    /// Puts the staging on the renderer, with the pictures its backdrops use (`None` goes back to the plain backdrop).
    pub fn apply(&self, renderer: &mut tessera_render::Renderer, ctx: &ModelContext) {
        renderer.sync_stage_pictures(&self.pictures);
        renderer.set_stage(if self.enabled { Some((&self.state, ctx)) } else { None });
    }
}

impl Default for Stage {
    fn default() -> Self {
        Stage { enabled: false, state: preset("desert").expect("the desert preset exists"), changed: false, preset: "desert".into(), pictures: Default::default() }
    }
}

/// Where the staging goes around a model whose box is `lo..hi` (renderer space, Y up).
pub fn stage_context(lo: Vec3, hi: Vec3) -> ModelContext {
    // an empty model has no box: the staging is built around a small model's (the size the view frames it at), not around a point
    let (lo, hi) = if (hi - lo).length() < 1.0 { (Vec3::new(-40.0, 0.0, -40.0), Vec3::new(40.0, 80.0, 40.0)) } else { (lo, hi) };
    let c = (lo + hi) * 0.5;
    ModelContext { center: [c.x as f64, c.y as f64, c.z as f64], radius: ((hi - lo).length() * 0.5).max(1.0) as f64, ground_y: lo.y as f64 }
}

/// The height of the floor of a staging (the platform's foot when there is one), if there is a ground.
pub fn floor_y(state: &StageState, ctx: &ModelContext) -> Option<f32> {
    state.ground.as_ref()?;
    let ctx = &state.placed(ctx);
    let drop = state.platform.as_ref().map_or(0.0, |p| p.height * ctx.radius);
    Some((ctx.ground_y - 0.2 - drop) as f32)
}

impl Stage {
    /// Starts with a named preset on.
    pub fn with_preset(name: &str) -> Option<Stage> {
        let state = preset(name)?;
        Some(Stage { enabled: true, state, changed: true, preset: name.to_string(), pictures: Default::default() })
    }

    /// Starts with a preset, or with a scene file: `name` is a preset, a path to a `.json`, a
    /// folder holding a `scene.json`, or the name of a folder in the engine's `scenes/`.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_scene(name: &str) -> Result<Stage, String> {
        if let Some(s) = Stage::with_preset(name) {
            return Ok(s);
        }
        let bundled = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenes");
        let bundled = std::env::var_os("TESSERA_SCENES").map(std::path::PathBuf::from).unwrap_or(bundled);
        let direct = std::path::PathBuf::from(name);
        let file = [direct.clone(), direct.join("scene.json"), bundled.join(name).join("scene.json"), bundled.join(format!("{name}.json"))]
            .into_iter()
            .find(|p| p.is_file())
            .ok_or_else(|| format!("unknown stage `{name}` (presets: {}; or a scene .json / folder)", tessera_stage::PRESET_NAMES.join(", ")))?;
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut stage = Stage { enabled: true, ..Stage::default() };
        stage.use_json(name, &text).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(stage)
    }

    /// In the browser there are no scene files to read: only the presets.
    #[cfg(target_arch = "wasm32")]
    pub fn with_scene(name: &str) -> Result<Stage, String> {
        Stage::with_preset(name).ok_or_else(|| format!("unknown stage `{name}` (presets: {})", tessera_stage::PRESET_NAMES.join(", ")))
    }

    /// Replaces the setting by a named preset. False for an unknown name.
    pub fn use_preset(&mut self, name: &str) -> bool {
        match preset(name) {
            Some(s) => {
                // the points of interest belong to the shot, not to the look of the setting
                let pois = std::mem::take(&mut self.state.pois);
                let compositions = std::mem::take(&mut self.state.compositions);
                let left = std::mem::replace(&mut self.state, s);
                // what was added to the sky follows to another setting (going back to the same one takes it away)
                if self.preset != name {
                    self.state.carry_bodies(&left);
                    self.state.carry_sky(&left, tessera_stage::preset(&self.preset).as_ref());
                }
                self.state.pois = pois;
                self.state.compositions = compositions;
                self.preset = name.to_string();
                self.changed = true;
                true
            }
            None => false,
        }
    }

    /// Replaces the setting by one read from JSON (`StageState::to_json` writes the format). The
    /// current setting is kept when the text is invalid.
    pub fn use_json(&mut self, name: &str, json: &str) -> Result<(), String> {
        let mut new = StageState::from_json(json)?;
        if new.pois.is_empty() {
            new.pois = std::mem::take(&mut self.state.pois);
        }
        if new.compositions.is_empty() {
            new.compositions = std::mem::take(&mut self.state.compositions);
        }
        self.state = new;
        self.preset = name.to_string();
        self.changed = true;
        Ok(())
    }

    /// Did anything change since the last call? (Also true right after `with_preset`.)
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Asks for the staging to be applied again (e.g. the model changed size).
    pub fn mark_changed(&mut self) {
        self.changed = true;
    }

    /// Keeps the sky's own sun where the first casting (else first) directional light is.
    pub fn sync_sky_sun(&mut self) {
        let sun = self
            .state
            .lighting
            .iter()
            .filter(|l| l.enabled && l.id != "sun2" && l.id != "sun3")
            .filter_map(|l| match l.kind {
                LightKind::Directional { azimuth, elevation } => Some((l.cast_shadow, azimuth, elevation)),
                _ => None,
            })
            .max_by_key(|(casts, _, _)| *casts)
            .map(|(_, az, el)| (az, el));
        if let (Some((az, el)), SkySpec::Clouds(c)) = (sun, &mut self.state.sky) {
            c.sun_azimuth = az;
            c.sun_elevation = el;
        }
    }

    /// The list of lights was edited: a lamp whose light was removed goes with it, the sky's sun
    /// follows the lights, and the staging is applied again.
    pub fn lights_edited(&mut self) {
        let ids: Vec<String> = self.state.lighting.iter().map(|l| l.id.clone()).collect();
        self.state.solids.retain(|s| match &s.follow {
            Some(Follow::Beam { light, .. } | Follow::Rod { light, .. }) => ids.contains(light),
            None => true,
        });
        self.sync_sky_sun();
        self.changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_model_gets_a_staging_of_a_small_models_size() {
        let ctx = stage_context(Vec3::ZERO, Vec3::ZERO);
        assert!(ctx.radius > 50.0 && ctx.ground_y == 0.0, "{ctx:?}");
    }

    #[test]
    fn presets_switch_the_setting_and_flag_the_change() {
        let mut s = Stage::default();
        assert!(!s.take_changed());
        assert!(!s.use_preset("no-such-preset"));
        assert!(!s.take_changed());
        assert!(s.use_preset("desert"));
        assert!(s.take_changed() && !s.take_changed());
        assert!(Stage::with_preset("desert").is_some_and(|s| s.enabled && s.changed));
        assert!(Stage::with_preset("nope").is_none());
    }

    #[test]
    fn the_floor_is_just_under_the_model_and_absent_without_ground() {
        let ctx = stage_context(Vec3::new(-10.0, 0.0, -10.0), Vec3::new(10.0, 20.0, 10.0));
        assert_eq!(ctx.ground_y, 0.0);
        let mut st = preset("desert").unwrap();
        st.platform = None;
        assert!(st.ground.is_some());
        assert!((floor_y(&st, &ctx).unwrap() + 0.2).abs() < 1e-6);
        st.ground = None;
        assert_eq!(floor_y(&st, &ctx), None);
    }

    #[test]
    fn editing_the_lights_flags_the_change_and_drops_orphan_lamps() {
        let mut s = Stage::default();
        s.state.lighting.clear();
        s.lights_edited();
        assert!(s.take_changed());
        assert!(s.state.solids.iter().all(|x| x.follow.is_none()), "no lamp can outlive its light");
    }
}
