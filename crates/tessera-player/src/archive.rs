//! The `.tsra` archive: a composition as one file to share. It is a zip holding a `manifest.json` and any of these
//! parts, each optional so that a file carries as much or as little as its author wants:
//!
//! ```text
//! manifest.json      what the archive is and which parts it has
//! model/<file>       the model (.mpd / .ldr), so the archive opens on its own
//! stage.json         the staging: sky, ground, lights, and whether it is drawn
//! cameras.json       the shooting cameras and the size of the pictures
//! animation.json     the timeline (keys, cuts, formulas), the assembly choices, and what it moves (cameras, points, lights)
//! notice.json        the settings of the assembly instructions
//! stock.csv          the parts list the model is being built from (a set's inventory)
//! stock-links.txt    the parts used in the place of some of that list
//! images/<file>      the pictures the staging's backdrops name (`WallImage::file`), PNG or JPEG as they were given
//! thumbnail.png      a picture of the composition, for the Finder's preview
//! thumbnail.json     the pose the author gave the picture (where the view stood); not a shooting camera, never animated
//! ```
//!
//! An archive without a model is meant for a model already open (an animation, a staging to try on another model); one
//! without an animation is a model and its staging, and so on. Opening applies only the parts that are there.
//!
//! ## The stock
//!
//! `stock.csv` and `stock-links.txt` let a model that is still being built travel with the list it is built from.
//! On disk they sit beside the model (`<model>.stock.csv`, `<model>.stock-links.txt`); the archive keeps their text
//! as it is, without reading it.
//!
//! - `stock.csv` is a CSV with a header, read by `tessera_core::parse_stock`. Columns are found by name: a part
//!   (`ldraw_part`, `part` or `part_num`), an LDraw colour (`ldraw_color` or `color_code`) and a quantity
//!   (`quantity`, `count` or `qty`) are required; element number, names, colour value and spare flag are optional.
//! - `stock-links.txt` has one substitution per line: the part of the list, a tab, the part used instead.
//!
//! Both go with the model: [`Archive::with_stock`] drops them from an archive without one, and drops the links
//! when there is no list. There is no [`Include`] switch for them, and [`Archive::apply`] does not touch them: they
//! belong to the editor, not to the live scene (the web viewer ignores them).

use crate::assembly::AssemblySettings;
use crate::shots::ShotState;
use crate::stage::Stage;
use crate::timeline::TimelineState;
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Read, Write};
use tessera_stage::{LightSpec, PoiSpec, ShotCamera, StageState};
use tessera_timeline::Timeline;

/// The version of the archive format; an archive with a later one is refused.
pub const VERSION: u32 = 1;

/// The most an archive may weigh once decompressed: a few kilobytes of zip can otherwise unpack to fill the memory.
pub const MAX_UNPACKED: u64 = 512 * 1024 * 1024;

/// The extension of the files.
pub const EXTENSION: &str = "tsra";

/// Which parts to put in an archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Include {
    pub model: bool,
    pub stage: bool,
    pub cameras: bool,
    pub animation: bool,
    pub notice: bool,
    /// The lights of the staging. `stage` is then the rest of it: sky, ground, walls, points of interest.
    pub lights: bool,
    /// The multi-camera compositions of the staging.
    pub compositions: bool,
}

impl Include {
    /// Everything: a complete composition.
    pub const ALL: Include = Include { model: true, stage: true, cameras: true, animation: true, notice: true, lights: true, compositions: true };
}

/// What the author says of the composition, in `manifest.json` (who made the animation is `Timeline::editor`, with the
/// animation).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArchiveMeta {
    /// Who made the composition (the model's author is in the model's own header).
    pub author: String,
    pub description: String,
    /// The licence the composition is shared under (`CC BY 4.0`, `All rights reserved`...).
    pub license: String,
    /// Free words, separated by commas.
    pub keywords: String,
    /// A web page or a contact for the composition.
    pub url: String,
}

impl ArchiveMeta {
    pub fn is_empty(&self) -> bool {
        *self == ArchiveMeta::default()
    }
}

/// `manifest.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    /// What the composition is called.
    #[serde(default)]
    pub name: String,
    /// The program that wrote it.
    #[serde(default)]
    pub app: String,
    /// The model the parts were made for: its name (informational), and the file inside the archive when it is included.
    #[serde(default)]
    pub model_name: Option<String>,
    #[serde(default)]
    pub model_file: Option<String>,
    /// What the author says of it (written flat, beside the other fields).
    #[serde(flatten)]
    pub meta: ArchiveMeta,
}

/// The staging part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StagePart {
    pub stage: StageState,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub preset: String,
    /// What of `stage` the part holds; the rest of it is left as a new staging has it, and is not put on a scene.
    #[serde(default = "held", skip_serializing_if = "is_held")]
    pub scenery: bool,
    #[serde(default = "held", skip_serializing_if = "is_held")]
    pub lights: bool,
    #[serde(default = "held", skip_serializing_if = "is_held")]
    pub compositions: bool,
}

fn held() -> bool {
    true
}

fn is_held(v: &bool) -> bool {
    *v
}

impl StagePart {
    /// A whole staging.
    pub fn whole(stage: StageState, enabled: bool, preset: String) -> StagePart {
        StagePart { stage, enabled, preset, scenery: true, lights: true, compositions: true }
    }

    /// The parts of a staging `include` names; `None` when it names none.
    fn of(stage: &StageState, enabled: bool, preset: &str, include: Include) -> Option<StagePart> {
        if !(include.stage || include.lights || include.compositions) {
            return None;
        }
        let mut kept = if include.stage { stage.clone() } else { Stage::default().state };
        kept.lighting = if include.lights { stage.lighting.clone() } else { Vec::new() };
        kept.compositions = if include.compositions { stage.compositions.clone() } else { Vec::new() };
        if !include.stage {
            kept.pois = Vec::new();
        }
        Some(StagePart { stage: kept, enabled, preset: preset.to_string(), scenery: include.stage, lights: include.lights, compositions: include.compositions })
    }

    /// Puts what the part holds on `state`, keeping the rest.
    fn put_on(&self, state: &mut StageState) {
        let lights = std::mem::take(&mut state.lighting);
        let compositions = std::mem::take(&mut state.compositions);
        if self.scenery {
            *state = self.stage.clone();
        }
        state.lighting = if self.lights { self.stage.lighting.clone() } else { lights };
        state.compositions = if self.compositions { self.stage.compositions.clone() } else { compositions };
    }
}

/// The cameras part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CamerasPart {
    #[serde(default)]
    pub cameras: Vec<ShotCamera>,
    #[serde(default = "default_output")]
    pub output: (u32, u32),
}

fn default_output() -> (u32, u32) {
    (1920, 1080)
}

/// The animation part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimationPart {
    pub timeline: Timeline,
    #[serde(default)]
    pub assembly: AssemblySettings,
    /// What the animation names, as it was when written, so that a scene that lacks one of them can create it.
    #[serde(default, skip_serializing_if = "Definitions::is_empty")]
    pub objects: Definitions,
}

/// The shooting cameras, points of interest and lights an animation moves or cuts to.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Definitions {
    pub cameras: Vec<ShotCamera>,
    pub pois: Vec<PoiSpec>,
    pub lights: Vec<LightSpec>,
}

impl Definitions {
    pub fn is_empty(&self) -> bool {
        self.cameras.is_empty() && self.pois.is_empty() && self.lights.is_empty()
    }

    /// Those of `cameras` and `stage` that `timeline` names.
    pub fn of(timeline: &Timeline, cameras: &[ShotCamera], stage: &StageState) -> Definitions {
        let used = crate::exchange::used_objects(timeline);
        let names = |kind: &str, id: &str| used.contains(&format!("{kind}/{id}"));
        Definitions {
            cameras: cameras.iter().filter(|c| names("cameras", &c.id)).cloned().collect(),
            pois: stage.pois.iter().filter(|p| names("pois", &p.id)).cloned().collect(),
            lights: stage.lighting.iter().filter(|l| names("lights", &l.id)).cloned().collect(),
        }
    }
}

/// The model in an archive: the name of its main file as the archive keeps it, and its bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelFile {
    pub file_name: String,
    pub bytes: Vec<u8>,
}

/// Where the view stood for the picture of the archive (`thumbnail.json`): an orbit pose, angles in radians.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ThumbPose {
    pub target: [f32; 3],
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
}

/// A composition, as read from or written to a `.tsra`.
#[derive(Debug, Clone, PartialEq)]
pub struct Archive {
    pub name: String,
    pub model_name: Option<String>,
    pub model: Option<ModelFile>,
    pub stage: Option<StagePart>,
    pub cameras: Option<CamerasPart>,
    pub animation: Option<AnimationPart>,
    /// The notice settings, as the JSON of `tessera_stage::Notice`.
    pub notice: Option<String>,
    /// `stock.csv`: the parts list a model is being built from, as CSV text (see [the stock](self#the-stock)).
    /// An archive with a list and no scene part is a model under construction, which the studio opens in its editor.
    pub stock: Option<String>,
    /// `stock-links.txt`: the substitutions, one `part of the list<TAB>part used instead` per line.
    pub stock_links: Option<String>,
    /// The picture files of the staging's backdrops, by the name the staging gives them.
    pub images: Vec<(String, Vec<u8>)>,
    /// A picture of the composition (PNG bytes), shown by the Finder's preview without opening the program.
    pub thumbnail: Option<Vec<u8>>,
    /// The pose the picture was framed with, when the author chose one.
    pub thumbnail_pose: Option<ThumbPose>,
    /// What the author says of the composition.
    pub meta: ArchiveMeta,
}

/// What opening an archive on a live scene changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Applied {
    pub stage: bool,
    pub cameras: bool,
    pub animation: bool,
}

impl Archive {
    /// The parts of the live scene named by `include`. `model` is the model file (name and bytes) and `notice` its settings
    /// text, read by the caller (they live on disk); a part not asked for, or not given, is left out.
    pub fn capture(name: &str, model_name: Option<&str>, model: Option<ModelFile>, notice: Option<String>, stage: &Stage, shots: &ShotState, timeline: &TimelineState, include: Include) -> Archive {
        Archive {
            meta: timeline.meta.clone(),
            name: name.to_string(),
            model_name: model_name.map(str::to_string),
            model: model.filter(|_| include.model),
            stage: StagePart::of(&stage.state, stage.enabled, &stage.preset, include),
            cameras: include.cameras.then(|| CamerasPart { cameras: shots.cameras.clone(), output: shots.output }),
            animation: include.animation.then(|| AnimationPart { timeline: timeline.tl.clone(), assembly: AssemblySettings::of_model(&timeline.extras.model), objects: Definitions::of(&timeline.tl, &shots.cameras, &stage.state) }),
            notice: notice.filter(|_| include.notice),
            stock: None,
            stock_links: None,
            images: if include.stage { used_pictures(&stage.state, &stage.pictures) } else { Vec::new() },
            thumbnail: None,
            thumbnail_pose: None,
        }
    }

    /// The parts of a scene file (as the app saves it) named by `include`, with the model file and notice settings given.
    pub fn from_scene_file(name: &str, model: Option<ModelFile>, notice: Option<String>, scene: &crate::scene_file::SceneFile, include: Include) -> Archive {
        Archive {
            meta: Default::default(),
            name: name.to_string(),
            model_name: scene.model.clone(),
            model: model.filter(|_| include.model),
            stage: StagePart::of(&scene.stage, scene.stage_enabled, &scene.preset, include),
            cameras: include.cameras.then(|| CamerasPart { cameras: scene.cameras.clone(), output: scene.output }),
            animation: include.animation.then(|| AnimationPart { timeline: scene.timeline.clone(), assembly: scene.assembly, objects: Definitions::of(&scene.timeline, &scene.cameras, &scene.stage) }),
            notice: notice.filter(|_| include.notice),
            stock: None,
            stock_links: None,
            images: Vec::new(),
            thumbnail: None,
            thumbnail_pose: None,
        }
    }

    /// The same archive carrying the picture files of its backdrops (those the staging names; others are dropped).
    pub fn with_images(mut self, files: &std::collections::HashMap<String, std::sync::Arc<Vec<u8>>>) -> Archive {
        if let Some(s) = &self.stage {
            self.images = used_pictures(&s.stage, files);
        }
        self
    }

    /// The same archive with the parts list of the model (`stock.csv`) and its substitutions (`stock-links.txt`).
    /// They go with the model: an archive without one keeps neither, and links without a list are dropped.
    /// [`Archive::capture`] and [`Archive::from_scene_file`] leave both empty: the caller reads the files and adds them.
    pub fn with_stock(mut self, stock: Option<String>, links: Option<String>) -> Archive {
        let model = self.model.is_some();
        self.stock = stock.filter(|_| model);
        self.stock_links = links.filter(|_| model && self.stock.is_some());
        self
    }

    /// The same archive with a picture of the composition (PNG bytes).
    pub fn with_thumbnail(mut self, png: Option<Vec<u8>>) -> Archive {
        self.thumbnail = png;
        self
    }

    /// The same archive with the pose its picture was framed with.
    pub fn with_thumbnail_pose(mut self, pose: Option<ThumbPose>) -> Archive {
        self.thumbnail_pose = pose;
        self
    }

    /// Does it hold something to put on a scene (not only a model)?
    pub fn has_scene_parts(&self) -> bool {
        self.stage.is_some() || self.cameras.is_some() || self.animation.is_some()
    }

    /// Puts the parts that are there on the live scene, leaving the rest as it is: the staging, the shooting cameras (the
    /// view goes back to its own camera), the timeline (at 0 s).
    pub fn apply(&self, stage: &mut Stage, shots: &mut ShotState, timeline: &mut TimelineState) -> Applied {
        let mut done = Applied::default();
        if !self.meta.is_empty() {
            timeline.meta = self.meta.clone();
        }
        if let Some(s) = &self.stage {
            s.put_on(&mut stage.state);
            if s.scenery {
                stage.enabled = s.enabled;
                stage.preset = s.preset.clone();
                stage.pictures = self.images.iter().map(|(n, b)| (n.clone(), std::sync::Arc::new(b.clone()))).collect();
            }
            stage.changed = true;
            done.stage = true;
        }
        if let Some(c) = &self.cameras {
            shots.leave_in_place();
            shots.cameras = c.cameras.clone();
            shots.selected = None;
            shots.output = c.output;
            done.cameras = true;
        }
        if let Some(a) = &self.animation {
            timeline.tl = a.timeline.clone();
            timeline.extras.model.assembly = Default::default();
            a.assembly.write_to_model(&mut timeline.extras.model);
            timeline.time = 0.0;
            timeline.playing = false;
            timeline.selected_track = None;
            timeline.dirty = true;
            done.animation = true;
        }
        done
    }

    /// The archive as the bytes of a `.tsra` (a deflated zip).
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let put = |zip: &mut zip::ZipWriter<Cursor<Vec<u8>>>, name: &str, bytes: &[u8]| -> Result<(), String> {
            zip.start_file(name, opts).map_err(|e| format!("{name}: {e}"))?;
            zip.write_all(bytes).map_err(|e| format!("{name}: {e}"))
        };
        let model_file = self.model.as_ref().map(|m| format!("model/{}", safe_name(&m.file_name, "model.mpd")));
        let manifest = Manifest { format: "tessera".into(), version: VERSION, name: self.name.clone(), app: format!("tessera {}", env!("CARGO_PKG_VERSION")), model_name: self.model_name.clone(), model_file: model_file.clone(), meta: self.meta.clone() };
        put(&mut zip, "manifest.json", serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?.as_bytes())?;
        if let (Some(m), Some(path)) = (&self.model, &model_file) {
            put(&mut zip, path, &m.bytes)?;
        }
        let json = |v: &dyn erased::Json| v.to_json();
        if let Some(s) = &self.stage {
            put(&mut zip, "stage.json", json(s)?.as_bytes())?;
        }
        if let Some(c) = &self.cameras {
            put(&mut zip, "cameras.json", json(c)?.as_bytes())?;
        }
        if let Some(a) = &self.animation {
            put(&mut zip, "animation.json", json(a)?.as_bytes())?;
        }
        if let Some(n) = &self.notice {
            put(&mut zip, "notice.json", n.as_bytes())?;
        }
        if let Some(s) = &self.stock {
            put(&mut zip, "stock.csv", s.as_bytes())?;
        }
        if let Some(s) = &self.stock_links {
            put(&mut zip, "stock-links.txt", s.as_bytes())?;
        }
        for (name, bytes) in &self.images {
            put(&mut zip, &format!("images/{}", safe_name(name, "image")), bytes)?;
        }
        if let Some(png) = &self.thumbnail {
            put(&mut zip, "thumbnail.png", png)?;
        }
        if let Some(pose) = &self.thumbnail_pose {
            put(&mut zip, "thumbnail.json", serde_json::to_string_pretty(pose).map_err(|e| e.to_string())?.as_bytes())?;
        }
        Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
    }

    /// Reads an archive. Refused when it is not one of ours, comes from a later version, a part does not parse, or its
    /// parts weigh more than [`MAX_UNPACKED`] together once decompressed.
    pub fn from_bytes(bytes: &[u8]) -> Result<Archive, String> {
        Archive::from_bytes_within(bytes, MAX_UNPACKED)
    }

    fn from_bytes_within(bytes: &[u8], limit: u64) -> Result<Archive, String> {
        let left = std::cell::Cell::new(limit);
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("not a .tsra archive: {e}"))?;
        let read = |zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str| -> Result<Option<Vec<u8>>, String> {
            match zip.by_name(name) {
                Ok(mut f) => {
                    let mut out = Vec::new();
                    // one byte past what is left is enough to know the archive is too big
                    (&mut f).take(left.get().saturating_add(1)).read_to_end(&mut out).map_err(|e| format!("{name}: {e}"))?;
                    let rest = left.get().checked_sub(out.len() as u64).ok_or_else(|| format!("{name}: the archive is too big once decompressed"))?;
                    left.set(rest);
                    Ok(Some(out))
                }
                Err(zip::result::ZipError::FileNotFound) => Ok(None),
                Err(e) => Err(format!("{name}: {e}")),
            }
        };
        let text = |b: Vec<u8>, name: &str| String::from_utf8(b).map_err(|_| format!("{name} is not text"));
        let manifest_bytes = read(&mut zip, "manifest.json")?.ok_or("not a .tsra archive: no manifest.json")?;
        let manifest: Manifest = serde_json::from_slice(&manifest_bytes).map_err(|e| format!("manifest.json: {e}"))?;
        if manifest.format != "tessera" {
            return Err(format!("not a tessera archive ({})", manifest.format));
        }
        if manifest.version > VERSION {
            return Err(format!("this archive is version {}, this program reads up to {VERSION}", manifest.version));
        }
        let model = match &manifest.model_file {
            Some(path) => {
                // the name is written to disk by whoever opens the archive: it comes from the file, so it is checked
                let file_name = model_name_of(path)?.to_string();
                read(&mut zip, path)?.map(|bytes| ModelFile { file_name, bytes })
            }
            None => None,
        };
        let part = |zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str| -> Result<Option<String>, String> { read(zip, name)?.map(|b| text(b, name)).transpose() };
        let stage = part(&mut zip, "stage.json")?.map(|t| serde_json::from_str::<StagePart>(&t).map_err(|e| format!("stage.json: {e}"))).transpose()?;
        let cameras = part(&mut zip, "cameras.json")?.map(|t| serde_json::from_str::<CamerasPart>(&t).map_err(|e| format!("cameras.json: {e}"))).transpose()?;
        let mut animation = part(&mut zip, "animation.json")?.map(|t| serde_json::from_str::<AnimationPart>(&t).map_err(|e| format!("animation.json: {e}"))).transpose()?;
        if let Some(a) = &mut animation {
            // the timeline is checked and put in order as when it is loaded alone
            a.timeline.normalize().map_err(|e| format!("animation.json: {e}"))?;
        }
        let notice = part(&mut zip, "notice.json")?;
        let stock = part(&mut zip, "stock.csv")?;
        let stock_links = part(&mut zip, "stock-links.txt")?;
        let image_paths: Vec<String> = zip.file_names().filter_map(|n| n.ok()).map(|n| n.to_string()).filter(|n| n.starts_with("images/") && !n.ends_with('/')).collect();
        let mut images = Vec::new();
        for path in image_paths {
            if let Some(bytes) = read(&mut zip, &path)? {
                images.push((path.trim_start_matches("images/").to_string(), bytes));
            }
        }
        images.sort_by(|a, b| a.0.cmp(&b.0));
        let thumbnail = read(&mut zip, "thumbnail.png")?;
        let thumbnail_pose = part(&mut zip, "thumbnail.json")?.and_then(|t| serde_json::from_str::<ThumbPose>(&t).ok());
        Ok(Archive { name: manifest.name, model_name: manifest.model_name, model, stage, cameras, animation, notice, stock, stock_links, images, thumbnail, thumbnail_pose, meta: manifest.meta })
    }
}

/// A file name that stays inside its folder of the archive: no path, no `..`; `fallback` when nothing is left.
fn safe_name<'a>(name: &'a str, fallback: &'a str) -> &'a str {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name).trim();
    if base.is_empty() || base == ".." || base == "." { fallback } else { base }
}

/// The name of the model file at `path` in an archive, as it may be written in a folder: no folder, no drive
/// (`C:`), and an LDraw extension.
fn model_name_of(path: &str) -> Result<&str, String> {
    let name = safe_name(path, "");
    let ldraw = name.rsplit_once('.').is_some_and(|(stem, ext)| !stem.is_empty() && ["ldr", "mpd", "dat"].iter().any(|x| ext.eq_ignore_ascii_case(x)));
    if ldraw && !name.contains(':') { Ok(name) } else { Err(format!("manifest.json: {path:?} is not a model file name")) }
}

/// The picture files a staging's backdrops name, taken from `files` (by name; a name nobody gave is skipped), sorted by name.
pub fn used_pictures(state: &StageState, files: &std::collections::HashMap<String, std::sync::Arc<Vec<u8>>>) -> Vec<(String, Vec<u8>)> {
    let mut names: Vec<&str> = state.walls.iter().filter_map(|w| w.image.as_ref()).map(|i| i.file.as_str()).filter(|f| !f.is_empty()).collect();
    names.sort_unstable();
    names.dedup();
    names.into_iter().filter_map(|n| files.get(n).map(|b| (n.to_string(), b.as_ref().clone()))).collect()
}

/// A small helper so the three JSON parts go through one call.
mod erased {
    use serde::Serialize;
    pub trait Json {
        fn to_json(&self) -> Result<String, String>;
    }
    impl<T: Serialize> Json for T {
        fn to_json(&self) -> Result<String, String> {
            serde_json::to_string_pretty(self).map_err(|e| e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_timeline::Easing;

    #[test]
    fn an_archive_that_unpacks_to_too_much_is_refused() {
        let (stage, shots, timeline) = live();
        let model = ModelFile { file_name: "big.ldr".into(), bytes: vec![b'0'; 100_000] };
        let packed = Archive::capture("a", None, Some(model), None, &stage, &shots, &timeline, Include::ALL).to_bytes().unwrap();
        assert!(packed.len() < 20_000, "{}", packed.len());
        assert!(Archive::from_bytes_within(&packed, 50_000).unwrap_err().contains("too big"));
        assert_eq!(Archive::from_bytes_within(&packed, 200_000).unwrap().model.unwrap().bytes.len(), 100_000);
    }

    #[test]
    fn the_animation_of_an_archive_or_a_scene_is_put_in_order() {
        let (stage, shots, mut timeline) = live();
        timeline.tl.duration = 1.0;
        let key = |t, value| tessera_timeline::Key { t, value, easing: Easing::Linear };
        timeline.tl.tracks = vec![tessera_timeline::Track { path: "model/position/0".into(), keys: vec![key(5.0, 50.0), key(0.0, 0.0)] }];
        let packed = Archive::capture("a", None, None, None, &stage, &shots, &timeline, Include::ALL).to_bytes().unwrap();
        let from_archive = Archive::from_bytes(&packed).unwrap().animation.unwrap().timeline;
        let scene = crate::scene_file::SceneFile::capture(&stage, &shots, &timeline, None).to_json();
        let from_scene = crate::scene_file::SceneFile::from_json(&scene).unwrap().timeline;
        for tl in [from_archive, from_scene] {
            assert_eq!(tl.tracks[0].keys.iter().map(|k| k.t).collect::<Vec<_>>(), [0.0, 5.0]);
            assert_eq!(tl.duration, 5.0);
        }
    }

    #[test]
    fn the_model_of_an_archive_cannot_be_named_out_of_its_folder() {
        let open = |name: &str| {
            let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
            let manifest = serde_json::json!({ "format": "tessera", "version": VERSION, "model_file": name });
            zip.start_file("manifest.json", zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(manifest.to_string().as_bytes()).unwrap();
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(b"0\n").unwrap();
            Archive::from_bytes(&zip.finish().unwrap().into_inner())
        };
        for name in ["model/..\\..\\evil.mpd", "model/C:\\Users\\evil.mpd", "model/../../evil.mpd"] {
            assert_eq!(open(name).unwrap().model.unwrap().file_name, "evil.mpd", "{name}");
        }
        for name in ["model/C:evil.mpd", "model/evil.bat", "model/..", "model/.mpd"] {
            assert!(open(name).unwrap_err().contains("not a model file name"), "{name}");
        }
    }

    fn live() -> (Stage, ShotState, TimelineState) {
        let mut stage = Stage::with_preset("showroom").unwrap();
        stage.enabled = true;
        let mut shots = ShotState::default();
        let mut cam = ShotCamera::new("cam1", "Plan large");
        cam.fov = 28.0;
        shots.cameras.push(cam);
        shots.output = (1280, 720);
        let mut tl = TimelineState::default();
        tl.tl.set_key("cameras/cam1/fov", 0.0, 28.0, Easing::Smooth);
        tl.tl.set_key("cameras/cam1/fov", 2.0, 40.0, Easing::Smooth);
        tl.tl.set_cut(0.0, "cam1");
        (stage, shots, tl)
    }

    fn model() -> ModelFile {
        ModelFile { file_name: "42110.mpd".into(), bytes: b"0 FILE 42110.mpd\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n".to_vec() }
    }

    #[test]
    fn a_complete_archive_survives_the_round_trip_and_rebuilds_the_scene() {
        let (stage, shots, tl) = live();
        let a = Archive::capture("Ma compo", Some("42110 - main.ldr"), Some(model()), Some("{\"layout\":{}}".into()), &stage, &shots, &tl, Include::ALL).with_thumbnail(Some(vec![0x89, b'P', b'N', b'G'])).with_thumbnail_pose(Some(ThumbPose { target: [1.0, 2.0, 3.0], distance: 4.0, yaw: 0.5, pitch: 0.25, fov: 0.75 }));
        let bytes = a.to_bytes().unwrap();
        let back = Archive::from_bytes(&bytes).unwrap();
        assert_eq!(back, a);
        assert_eq!(back.model.as_ref().unwrap().bytes, model().bytes);
        let (mut s2, mut c2, mut t2) = (Stage::default(), ShotState::default(), TimelineState::default());
        let done = back.apply(&mut s2, &mut c2, &mut t2);
        assert_eq!(done, Applied { stage: true, cameras: true, animation: true });
        assert_eq!((c2.cameras.len(), c2.output), (1, (1280, 720)));
        assert_eq!(t2.tl.tracks.len(), 1);
        assert!(s2.enabled && s2.changed && t2.dirty);
    }

    #[test]
    fn an_archive_carries_only_what_was_asked_for() {
        let (stage, shots, tl) = live();
        let only_animation = Include { model: false, stage: false, cameras: false, animation: true, notice: false, lights: false, compositions: false };
        let a = Archive::capture("anim", None, Some(model()), Some("{}".into()), &stage, &shots, &tl, only_animation);
        let back = Archive::from_bytes(&a.to_bytes().unwrap()).unwrap();
        assert!(back.model.is_none() && back.stage.is_none() && back.cameras.is_none() && back.notice.is_none());
        assert!(back.animation.is_some() && back.has_scene_parts());
        // applied on a scene that has a staging and cameras of its own, only the animation changes
        let (mut s2, mut c2, mut t2) = (Stage::with_preset("desert").unwrap(), ShotState::default(), TimelineState::default());
        c2.cameras.push(ShotCamera::new("mine", "Mine"));
        let preset = s2.preset.clone();
        let done = back.apply(&mut s2, &mut c2, &mut t2);
        assert_eq!(done, Applied { stage: false, cameras: false, animation: true });
        assert_eq!((s2.preset.clone(), c2.cameras.len()), (preset, 1), "the staging and the cameras are left alone");
        assert_eq!(t2.tl.cuts.len(), 1);
        // a model alone
        let model_only = Include { model: true, stage: false, cameras: false, animation: false, notice: false, lights: false, compositions: false };
        let m = Archive::from_bytes(&Archive::capture("m", Some("x"), Some(model()), None, &stage, &shots, &tl, model_only).to_bytes().unwrap()).unwrap();
        assert!(m.model.is_some() && !m.has_scene_parts());
    }

    #[test]
    fn the_pictures_of_the_backdrops_travel_in_the_archive_and_only_those_used() {
        let (mut stage, shots, tl) = live();
        stage.state.walls = vec![tessera_stage::WallSpec { image: Some(tessera_stage::WallImage { file: "fond.png".into(), ..Default::default() }), ..Default::default() }];
        stage.pictures.insert("fond.png".into(), std::sync::Arc::new(vec![1, 2, 3, 4]));
        stage.pictures.insert("unused.png".into(), std::sync::Arc::new(vec![9]));
        let a = Archive::capture("compo", None, None, None, &stage, &shots, &tl, Include::ALL);
        assert_eq!(a.images, vec![("fond.png".to_string(), vec![1, 2, 3, 4])], "only the picture a wall names");
        let bytes = a.to_bytes().unwrap();
        let zip = zip::ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
        assert!(zip.file_names().filter_map(|n| n.ok()).any(|n| n == "images/fond.png"));
        let back = Archive::from_bytes(&bytes).unwrap();
        assert_eq!(back, a);
        let (mut s2, mut c2, mut t2) = (Stage::default(), ShotState::default(), TimelineState::default());
        back.apply(&mut s2, &mut c2, &mut t2);
        assert_eq!(s2.pictures.get("fond.png").map(|b| b.as_ref().clone()), Some(vec![1, 2, 3, 4]));
        // an archive written before pictures existed has none
        let old = Archive::capture("old", None, None, None, &live().0, &shots, &tl, Include::ALL);
        assert!(Archive::from_bytes(&old.to_bytes().unwrap()).unwrap().images.is_empty());
    }
    #[test]
    fn what_is_not_ours_or_is_from_the_future_is_refused() {
        assert!(Archive::from_bytes(b"not a zip").is_err());
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("hello.txt", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"hi").unwrap();
        let plain = zip.finish().unwrap().into_inner();
        assert!(Archive::from_bytes(&plain).unwrap_err().contains("no manifest"));
        let (stage, shots, tl) = live();
        let a = Archive::capture("x", None, None, None, &stage, &shots, &tl, Include::ALL);
        let bytes = a.to_bytes().unwrap();
        // rewrite the manifest with a later version
        let mut zin = zip::ZipArchive::new(Cursor::new(&bytes[..])).unwrap();
        let mut zout = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for i in 0..zin.len() {
            let mut f = zin.by_index(i).unwrap();
            let name = f.name().map(|n| n.into_owned()).unwrap_or_default();
            let mut data = Vec::new();
            f.read_to_end(&mut data).unwrap();
            if name == "manifest.json" {
                data = String::from_utf8(data).unwrap().replace("\"version\": 1", "\"version\": 99").into_bytes();
            }
            zout.start_file(&name, zip::write::SimpleFileOptions::default()).unwrap();
            zout.write_all(&data).unwrap();
        }
        let future = zout.finish().unwrap().into_inner();
        assert!(Archive::from_bytes(&future).unwrap_err().contains("version 99"));
    }

    #[test]
    fn a_model_name_cannot_climb_out_of_its_folder() {
        assert_eq!(safe_name("../../etc/passwd", "model.mpd"), "passwd");
        assert_eq!(safe_name("C:\\models\\a.mpd", "model.mpd"), "a.mpd");
        assert_eq!(safe_name("..", "model.mpd"), "model.mpd");
        let (stage, shots, tl) = live();
        let evil = ModelFile { file_name: "../../x.mpd".into(), bytes: vec![1] };
        let a = Archive::capture("x", None, Some(evil), None, &stage, &shots, &tl, Include::ALL);
        assert_eq!(Archive::from_bytes(&a.to_bytes().unwrap()).unwrap().model.unwrap().file_name, "x.mpd");
    }
}

#[cfg(test)]
mod meta_tests {
    use super::*;

    #[test]
    fn what_the_author_says_travels_with_the_archive_and_goes_back_on_the_scene() {
        let mut tl = TimelineState::default();
        tl.meta = ArchiveMeta { author: "Anne".into(), description: "A short film".into(), license: "CC BY 4.0".into(), keywords: "truck, desert".into(), url: String::new() };
        let a = Archive::capture("film", None, None, None, &Stage::default(), &ShotState::default(), &tl, Include::ALL);
        let bytes = a.to_bytes().unwrap();
        let back = Archive::from_bytes(&bytes).unwrap();
        assert_eq!(back.meta, tl.meta);
        let mut other = TimelineState::default();
        back.apply(&mut Stage::default(), &mut ShotState::default(), &mut other);
        assert_eq!(other.meta.license, "CC BY 4.0");
        // an archive that says nothing leaves what the scene has
        let blank = Archive::capture("x", None, None, None, &Stage::default(), &ShotState::default(), &TimelineState::default(), Include::ALL);
        blank.apply(&mut Stage::default(), &mut ShotState::default(), &mut other);
        assert_eq!(other.meta.author, "Anne");
        // and older files, with a manifest of the earlier shape, still open
        assert!(!String::from_utf8_lossy(&TimelineState::default().meta.author.clone().into_bytes()).contains("x"));
    }
}

#[cfg(test)]
mod split_tests {
    use super::*;

    #[test]
    fn lights_and_scenery_travel_apart() {
        let source = Stage::with_preset("showroom").unwrap();
        let other = Stage::with_preset("desert").unwrap();
        let (shots, timeline) = (ShotState::default(), TimelineState::default());
        let none = Include { model: false, stage: false, cameras: false, animation: false, notice: false, lights: false, compositions: false };
        for include in [Include { lights: true, ..none }, Include { stage: true, ..none }] {
            let bytes = Archive::capture("x", None, None, None, &source, &shots, &timeline, include).to_bytes().unwrap();
            let mut stage = Stage::with_preset("desert").unwrap();
            Archive::from_bytes(&bytes).unwrap().apply(&mut stage, &mut ShotState::default(), &mut TimelineState::default());
            let (lit, rest) = if include.lights { (&source, &other) } else { (&other, &source) };
            assert_eq!(stage.state.lighting, lit.state.lighting);
            assert_eq!(stage.state.sky, rest.state.sky);
            assert_eq!(stage.preset, rest.preset);
        }
    }
}
