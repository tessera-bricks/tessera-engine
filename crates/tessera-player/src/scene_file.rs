//! A whole scene as one JSON file: the staging (sky, ground, lights), the shooting cameras, the
//! timeline, the size of the pictures. Saved and loaded by the desktop app and its MCP server;
//! the model itself is named, not embedded.

use crate::assembly::AssemblySettings;
use crate::shots::ShotState;
use crate::stage::Stage;
use crate::timeline::TimelineState;
use serde::{Deserialize, Serialize};
use tessera_stage::{ShotCamera, StageState};
use tessera_timeline::Timeline;

/// The version of the file format. Older files stay readable: every field added later has a default.
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneFile {
    pub version: u32,
    /// The model the scene was made for (a path or a name), informational.
    #[serde(default)]
    pub model: Option<String>,
    pub stage: StageState,
    /// Is the staging drawn (else the plain backdrop)?
    #[serde(default)]
    pub stage_enabled: bool,
    /// The preset the staging started from, for the panel.
    #[serde(default)]
    pub preset: String,
    #[serde(default)]
    pub cameras: Vec<ShotCamera>,
    /// Output size of the pictures, in pixels.
    #[serde(default = "default_output")]
    pub output: (u32, u32),
    #[serde(default)]
    pub timeline: Timeline,
    /// The choices of the model's assembly when the scene starts (the animation, `model/assembly/*` tracks of the timeline, can change them).
    #[serde(default)]
    pub assembly: AssemblySettings,
}

fn default_output() -> (u32, u32) {
    (1920, 1080)
}

impl SceneFile {
    /// What the live scene is now.
    pub fn capture(stage: &Stage, shots: &ShotState, timeline: &TimelineState, model: Option<&str>) -> SceneFile {
        SceneFile {
            version: VERSION,
            model: model.map(str::to_string),
            stage: stage.state.clone(),
            stage_enabled: stage.enabled,
            preset: stage.preset.clone(),
            cameras: shots.cameras.clone(),
            output: shots.output,
            timeline: timeline.tl.clone(),
            assembly: AssemblySettings::of_model(&timeline.extras.model),
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Result<SceneFile, String> {
        let mut file: SceneFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if file.version > VERSION {
            return Err(format!("this scene is version {}, this program reads up to {VERSION}", file.version));
        }
        // the timeline is checked and put in order as when it is loaded alone
        file.timeline.normalize()?;
        Ok(file)
    }

    /// Puts the scene in the live state: the staging, the cameras (the view goes back to its own
    /// camera), the timeline (at 0 s).
    pub fn apply(self, stage: &mut Stage, shots: &mut ShotState, timeline: &mut TimelineState) {
        stage.state = self.stage;
        stage.enabled = self.stage_enabled;
        stage.preset = self.preset;
        stage.changed = true;
        shots.leave_in_place();
        shots.cameras = self.cameras;
        shots.selected = None;
        shots.output = self.output;
        timeline.tl = self.timeline;
        // the choices of the file are where the assembly starts; the animation changes them from there
        timeline.extras.model.assembly = Default::default();
        self.assembly.write_to_model(&mut timeline.extras.model);
        timeline.time = 0.0;
        timeline.playing = false;
        timeline.selected_track = None;
        timeline.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_timeline::Easing;

    #[test]
    fn a_scene_survives_a_round_trip_through_json() {
        let mut stage = Stage::with_preset("showroom").unwrap();
        stage.enabled = true;
        let mut shots = ShotState::default();
        let mut cam = ShotCamera::new("cam1", "Plan large");
        cam.fov = 28.0;
        cam.dof = Some(Default::default());
        cam.locked = true;
        shots.cameras.push(cam);
        shots.output = (1280, 720);
        let mut tl = TimelineState::default();
        tl.tl.set_key("cameras/cam1/fov", 0.0, 28.0, Easing::Smooth);
        tl.tl.set_formula("cameras/cam1/target/0", "t * 2").unwrap();
        tl.tl.muted.push("lights/key".into());
        let file = SceneFile::capture(&stage, &shots, &tl, Some("42110.mpd"));
        let again = SceneFile::from_json(&file.to_json()).unwrap();
        assert_eq!(again, file);
        // applied to a fresh scene it makes the same one
        let (mut stage2, mut shots2, mut tl2) = (Stage::default(), ShotState::default(), TimelineState::default());
        again.apply(&mut stage2, &mut shots2, &mut tl2);
        assert_eq!(SceneFile::capture(&stage2, &shots2, &tl2, Some("42110.mpd")), file);
        assert!(stage2.changed && tl2.dirty);
    }

    #[test]
    fn a_scene_from_the_future_or_with_a_broken_timeline_is_refused() {
        let file = SceneFile::capture(&Stage::default(), &ShotState::default(), &TimelineState::default(), None);
        let future = file.to_json().replace("\"version\": 1", "\"version\": 99");
        assert!(SceneFile::from_json(&future).unwrap_err().contains("version 99"));
        assert!(SceneFile::from_json("{").is_err());
    }

    #[test]
    fn an_old_file_with_only_a_stage_is_readable() {
        let stage = tessera_stage::preset("plateau").unwrap().to_json();
        let text = format!("{{\"version\": 1, \"stage\": {stage}}}");
        let file = SceneFile::from_json(&text).unwrap();
        assert!(file.cameras.is_empty() && file.output == (1920, 1080) && file.timeline.tracks.is_empty());
        assert_eq!(file.assembly, AssemblySettings::default());
    }

    #[test]
    fn the_assembly_choices_are_saved_with_the_scene() {
        use crate::assembly::{Order, Scatter};
        let mut tl = TimelineState::default();
        AssemblySettings { scatter: Scatter::Sky, order: Order::Height, ..Default::default() }.write_to(&mut tl.extras.model.assembly);
        tl.tl.set_key("model/assembly/progress", 0.0, 0.0, Easing::Smooth);
        tl.tl.set_key("model/assembly/progress", 3.0, 1.0, Easing::Smooth);
        let file = SceneFile::capture(&Stage::default(), &ShotState::default(), &tl, None);
        let again = SceneFile::from_json(&file.to_json()).unwrap();
        let (mut stage, mut shots, mut tl2) = (Stage::default(), ShotState::default(), TimelineState::default());
        again.apply(&mut stage, &mut shots, &mut tl2);
        let kept = AssemblySettings::of(&tl2.extras.model.assembly);
        assert_eq!((kept.scatter, kept.order), (Scatter::Sky, Order::Height));
        assert_eq!(tl2.tl.tracks.len(), 1);
    }
}

#[cfg(test)]
mod look_tests {
    use super::*;

    #[test]
    fn how_the_model_is_drawn_is_kept_with_the_scene() {
        let mut tl = TimelineState::default();
        tl.extras.model.edges = 0.0;
        tl.extras.model.conditional = 0.0;
        tl.extras.model.look = 1.0;
        let json = SceneFile::capture(&Stage::default(), &ShotState::default(), &tl, None).to_json();
        let mut back = TimelineState::default();
        SceneFile::from_json(&json).unwrap().apply(&mut Stage::default(), &mut ShotState::default(), &mut back);
        assert_eq!((back.extras.model.edges, back.extras.model.conditional, back.extras.model.look), (0.0, 0.0, 1.0));
        // a model drawn by default adds nothing to the file
        let plain = SceneFile::capture(&Stage::default(), &ShotState::default(), &TimelineState::default(), None).to_json();
        assert!(!plain.contains("hide_edges") && !plain.contains("look"));
    }
}
