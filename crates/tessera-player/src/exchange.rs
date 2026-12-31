//! Passing parts of a composition from one scene to another: one part written as its own JSON file
//! (`animation.json`, `cameras.json`, `stage.json`, the very texts a `.tsra` holds), any of these (or a scene file, or a
//! `.tsra`) read back, and only the chosen elements of it put in the live scene, replacing what is there or added to it.
//!
//! An animation names what it moves (`cameras/cam1/fov`, `lights/key/intensity`), and another scene has its own
//! cameras, points and lights under names and ids of its own. So each [`Element`] of the source is given a [`Target`]:
//! one of the scene's, a new one, or nothing; keys, cuts, links and formulas follow that choice. What still has nothing
//! to move is told by [`Archive::missing_targets`].

use crate::archive::{AnimationPart, Archive, CamerasPart, Definitions, StagePart};
use crate::assembly::AssemblySettings;
use crate::shots::ShotState;
use crate::stage::Stage;
use crate::timeline::TimelineState;
use std::collections::{BTreeMap, BTreeSet};
use tessera_stage::{LightSpec, PoiSpec, ShotCamera, Space, StageState};
use tessera_timeline::{Animatable, Extras, SceneProps, Timeline, Track};

/// A part of a composition that can travel as a JSON file of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    Stage,
    Cameras,
    Animation,
}

impl PartKind {
    /// Its name inside a `.tsra`, and the end of the name of a loose file.
    pub fn file_name(self) -> &'static str {
        match self {
            PartKind::Stage => "stage.json",
            PartKind::Cameras => "cameras.json",
            PartKind::Animation => "animation.json",
        }
    }
}

/// What happens to the elements of the scene that the import does not name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum How {
    /// They stay; an imported element takes the place of the one with the same name.
    #[default]
    Merge,
    /// They go: the scene has the imported elements only.
    Replace,
}

/// Where a camera, a point of interest or a light of the source goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A new one in the scene.
    Create,
    /// One the scene has (`cameras/cam2`).
    Onto(String),
    /// Nowhere: it is not brought, nor its animation, nor the cuts to it.
    Ignore,
}

/// A camera, point of interest or light the source carries or names.
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    /// `cameras/cam1`, `pois/poi2`, `lights/key`.
    pub object: String,
    /// Its name, or its id when the source does not say.
    pub name: String,
    /// The source holds its definition (else only its id is known).
    pub defined: bool,
    /// Placed in world units: it does not follow the size of another model.
    pub world: bool,
}

impl Element {
    /// `cameras`, `pois` or `lights`.
    pub fn kind(&self) -> &str {
        self.object.split('/').next().unwrap_or_default()
    }

    pub fn id(&self) -> &str {
        self.object.split_once('/').map_or("", |(_, id)| id)
    }

    /// Whether a scene without it can be given one: a light cannot be guessed from its keys.
    pub fn can_create(&self) -> bool {
        self.defined || self.kind() != "lights"
    }
}

/// The elements to take from a source. Nothing is taken from a list left empty, and that list's part of the scene is
/// left as it is, even with [`How::Replace`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Selection {
    /// The setting (sky, ground, backdrops). The scene keeps its points of interest.
    pub stage: bool,
    /// The lights of the source's setting, in place of the scene's.
    pub lights: bool,
    /// Points of interest of the source's setting to bring, by id.
    pub pois: Vec<String>,
    /// Shooting cameras of the source to bring, by id (the cameras the chosen animation uses come along anyway).
    pub cameras: Vec<String>,
    pub cameras_how: How,
    /// Multi-camera compositions of the source's setting to bring, by id. The cameras they show come along, and the
    /// cuts to them. One with the name of a composition of the scene takes its place; else it is added.
    pub compositions: Vec<String>,
    /// A camera of the scene that a source camera goes onto takes its pose and lens (else it keeps its own).
    pub take_settings: bool,
    /// The size of the pictures.
    pub output: bool,
    /// Animated objects of the source (see [`object_of`]).
    pub animation: Vec<String>,
    pub animation_how: How,
    /// The cuts between cameras: all of the source's, in place of the scene's.
    pub cuts: bool,
    /// The choices of the model's assembly.
    pub assembly: bool,
    /// Where elements go, by source object; one left out goes where [`Archive::default_targets`] says.
    pub map: BTreeMap<String, Target>,
}

impl Selection {
    /// What is proposed when a source is opened: its cameras and its animation, added to the scene's; the setting and
    /// the points of interest only when there is nothing else; the cuts and the assembly only where the scene has none
    /// of its own.
    pub fn defaults(source: &Archive, stage: &Stage, shots: &ShotState, timeline: &TimelineState) -> Selection {
        let animation = source.animation.as_ref().map(|a| animated_objects(&a.timeline)).unwrap_or_default();
        // once each: a file may hold two cameras under one id, of which only the first can be named
        let mut cameras: Vec<String> = Vec::new();
        for c in source.cameras.iter().flat_map(|c| &c.cameras) {
            if !cameras.contains(&c.id) {
                cameras.push(c.id.clone());
            }
        }
        Selection {
            compositions: source.stage.iter().flat_map(|s| s.stage.compositions.iter().map(|c| c.id.clone())).collect(),
            stage: source.cameras.is_none() && source.animation.is_none() && source.stage.as_ref().is_some_and(|s| s.scenery),
            lights: source.cameras.is_none() && source.animation.is_none() && source.stage.as_ref().is_some_and(|s| s.lights),
            cameras,
            animation,
            cuts: timeline.tl.cuts.is_empty() && source.animation.as_ref().is_some_and(|a| !a.timeline.cuts.is_empty()),
            assembly: timeline.tl.is_empty() && source.animation.is_some(),
            map: source.default_targets(stage, shots),
            ..Default::default()
        }
    }
}

/// The object a property belongs to: `cameras/cam1` for `cameras/cam1/position/0`, `params/ceiling`, `model`, `sky`.
pub fn object_of(path: &str) -> String {
    let mut parts = path.split('/');
    let first = parts.next().unwrap_or_default();
    match (first, parts.next()) {
        ("cameras" | "lights" | "pois" | "walls" | "solids" | "scatter" | "waterfalls" | "params", Some(id)) => format!("{first}/{id}"),
        _ => first.to_string(),
    }
}

/// The objects a timeline animates (keys, links, formulas), sorted.
pub fn animated_objects(tl: &Timeline) -> Vec<String> {
    let paths = tl.tracks.iter().map(|t| &t.path).chain(tl.links.iter().map(|l| &l.dest)).chain(tl.formulas.iter().map(|f| &f.dest));
    paths.map(|p| object_of(p)).collect::<BTreeSet<_>>().into_iter().collect()
}

/// The paths a formula reads.
fn reads(source: &str) -> Vec<String> {
    tessera_timeline::parse_cached(source).map(|e| e.reads().to_vec()).unwrap_or_default()
}

/// Every object a timeline names: animated, followed, read by a formula or cut to.
pub fn used_objects(tl: &Timeline) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = animated_objects(tl).into_iter().collect();
    out.extend(tl.links.iter().map(|l| object_of(&l.source)));
    out.extend(tl.formulas.iter().flat_map(|f| reads(&f.source)).map(|p| object_of(&p)));
    out.extend(tl.cuts.iter().filter(|c| !c.camera.starts_with("comp")).map(|c| format!("cameras/{}", c.camera)));
    out
}

/// The scene's ids of one kind.
fn scene_ids(kind: &str, stage: &StageState, cameras: &[ShotCamera]) -> Vec<String> {
    match kind {
        "cameras" => cameras.iter().map(|c| c.id.clone()).collect(),
        "pois" => stage.pois.iter().map(|p| p.id.clone()).collect(),
        "lights" => stage.lighting.iter().map(|l| l.id.clone()).collect(),
        _ => Vec::new(),
    }
}

/// An id of `kind` that `taken` does not have: the source's when it is free.
fn free_id(kind: &str, wanted: &str, taken: &BTreeSet<String>) -> String {
    let free = |id: &str| !taken.contains(&format!("{kind}/{id}"));
    if free(wanted) {
        return wanted.to_string();
    }
    let stem = match kind {
        "cameras" => "cam".to_string(),
        "pois" => "poi".to_string(),
        _ => format!("{wanted}-"),
    };
    (2..).map(|n| format!("{stem}{n}")).find(|id| free(id)).expect("some number is free")
}

/// `path` with its object renamed as `map` says.
fn renamed(path: &str, map: &BTreeMap<String, Option<String>>) -> String {
    let object = object_of(path);
    match map.get(&object) {
        Some(Some(new)) => format!("{new}{}", &path[object.len()..]),
        _ => path.to_string(),
    }
}

/// A formula's text with the paths it reads renamed (they are the quoted strings of `get("...")`).
fn renamed_formula(source: &str, map: &BTreeMap<String, Option<String>>) -> String {
    source.split('"').enumerate().map(|(i, s)| if i % 2 == 1 { renamed(s, map) } else { s.to_string() }).collect::<Vec<_>>().join("\"")
}

/// The scene as it would be after an import.
struct Composed {
    stage: StageState,
    cameras: Vec<ShotCamera>,
    timeline: Timeline,
}

impl Archive {
    /// One part as the text of a file of its own; `None` when the archive does not have it.
    pub fn part_json(&self, kind: PartKind) -> Option<String> {
        match kind {
            PartKind::Stage => self.stage.as_ref().map(serde_json::to_string_pretty),
            PartKind::Cameras => self.cameras.as_ref().map(serde_json::to_string_pretty),
            PartKind::Animation => self.animation.as_ref().map(serde_json::to_string_pretty),
        }
        .and_then(Result::ok)
    }

    /// Reads whatever can be imported from: a `.tsra`, a scene file, or one part's JSON file (told apart by what is in
    /// it, not by its name). `name` is what to call it.
    pub fn from_any(name: &str, bytes: &[u8]) -> Result<Archive, String> {
        if bytes.starts_with(b"PK") {
            return Archive::from_bytes(bytes);
        }
        let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| format!("{name}: {e}"))?;
        let has = |key: &str| value.get(key).is_some();
        let fail = |e: serde_json::Error| format!("{name}: {e}");
        let mut out = Archive { name: name.to_string(), model_name: None, model: None, stage: None, cameras: None, animation: None, notice: None, stock: None, stock_links: None, images: Vec::new(), thumbnail: None, thumbnail_pose: None, meta: Default::default() };
        if has("version") && has("stage") {
            let text = std::str::from_utf8(bytes).map_err(|e| format!("{name}: {e}"))?;
            let scene = crate::scene_file::SceneFile::from_json(text).map_err(|e| format!("{name}: {e}"))?;
            out.model_name = scene.model.clone();
            let objects = Definitions::of(&scene.timeline, &scene.cameras, &scene.stage);
            out.stage = Some(StagePart::whole(scene.stage, scene.stage_enabled, scene.preset));
            out.cameras = Some(CamerasPart { cameras: scene.cameras, output: scene.output });
            out.animation = Some(AnimationPart { timeline: scene.timeline, assembly: scene.assembly, objects });
        } else if has("timeline") {
            let part: AnimationPart = serde_json::from_value(value).map_err(fail)?;
            Timeline::from_json(&part.timeline.to_json()).map_err(|e| format!("{name}: {e}"))?;
            out.animation = Some(part);
        } else if has("cameras") {
            out.cameras = Some(serde_json::from_value(value).map_err(fail)?);
        } else if has("stage") {
            out.stage = Some(serde_json::from_value(value).map_err(fail)?);
        } else {
            return Err(format!("{name}: no staging, cameras or animation in this file"));
        }
        Ok(out)
    }

    fn camera_def(&self, id: &str) -> Option<&ShotCamera> {
        let part = self.cameras.iter().flat_map(|c| &c.cameras);
        part.chain(self.animation.iter().flat_map(|a| &a.objects.cameras)).find(|c| c.id == id)
    }

    fn poi_def(&self, id: &str) -> Option<&PoiSpec> {
        let part = self.stage.iter().flat_map(|s| &s.stage.pois);
        part.chain(self.animation.iter().flat_map(|a| &a.objects.pois)).find(|p| p.id == id)
    }

    fn light_def(&self, id: &str) -> Option<&LightSpec> {
        let part = self.stage.iter().flat_map(|s| &s.stage.lighting);
        part.chain(self.animation.iter().flat_map(|a| &a.objects.lights)).find(|l| l.id == id)
    }

    /// The cameras, then the points of interest, then the lights that the source carries (cameras, points) or that its
    /// animation names.
    pub fn elements(&self) -> Vec<Element> {
        let mut objects: Vec<String> = Vec::new();
        objects.extend(self.cameras.iter().flat_map(|c| c.cameras.iter().map(|c| format!("cameras/{}", c.id))));
        objects.extend(self.stage.iter().flat_map(|s| s.stage.pois.iter().map(|p| format!("pois/{}", p.id))));
        objects.extend(self.stage.iter().flat_map(|s| s.stage.compositions.iter().flat_map(|c| c.cameras().map(|id| format!("cameras/{id}")))));
        objects.extend(self.animation.iter().flat_map(|a| used_objects(&a.timeline)));
        let mut seen = BTreeSet::new();
        objects.retain(|o| seen.insert(o.clone()));
        let mut out = Vec::new();
        for kind in ["cameras", "pois", "lights"] {
            for object in &objects {
                let Some((k, id)) = object.split_once('/') else { continue };
                if k != kind {
                    continue;
                }
                let (name, space) = match kind {
                    "cameras" => (self.camera_def(id).map(|c| c.name.clone()), self.camera_def(id).map(|c| c.space)),
                    "pois" => (self.poi_def(id).map(|p| p.name.clone()), self.poi_def(id).map(|p| p.space)),
                    _ => (self.light_def(id).map(|l| l.id.clone()), self.light_def(id).map(|l| l.space)),
                };
                out.push(Element { object: object.clone(), defined: name.is_some(), name: name.unwrap_or_else(|| id.to_string()), world: space == Some(Space::World) });
            }
        }
        out
    }

    /// Where each element is proposed to go: a camera or a point onto the scene's of the same name (never on the id
    /// alone: `cam1` is anybody's), a light onto the one with the same id; else a new one. No target is given twice.
    pub fn default_targets(&self, stage: &Stage, shots: &ShotState) -> BTreeMap<String, Target> {
        let mut taken = BTreeSet::new();
        let mut out = BTreeMap::new();
        for e in self.elements() {
            let same_name: Vec<String> = match e.kind() {
                "cameras" if e.defined => shots.cameras.iter().filter(|c| c.name == e.name).map(|c| c.id.clone()).collect(),
                "pois" if e.defined => stage.state.pois.iter().filter(|p| p.name == e.name).map(|p| p.id.clone()).collect(),
                "lights" => stage.state.lighting.iter().filter(|l| l.id == e.id()).map(|l| l.id.clone()).collect(),
                _ => Vec::new(),
            };
            let free: Vec<String> = same_name.into_iter().map(|id| format!("{}/{id}", e.kind())).filter(|o| !taken.contains(o)).collect();
            let found = free.iter().find(|o| **o == e.object).or(free.first()).cloned();
            let target = match found {
                Some(o) => {
                    taken.insert(o.clone());
                    Target::Onto(o)
                }
                None if e.can_create() => Target::Create,
                None => Target::Ignore,
            };
            out.insert(e.object.clone(), target);
        }
        out
    }

    /// The object each element becomes in the scene with these choices; `None` for one that is not brought.
    pub fn destinations(&self, sel: &Selection, stage: &Stage, shots: &ShotState) -> BTreeMap<String, Option<String>> {
        let elements = self.elements();
        let defaults = self.default_targets(stage, shots);
        // the source's lights, taken as a whole, are the scene's lights: they keep their ids
        let own_lights = self.takes_lights(sel);
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for kind in ["cameras", "pois", "lights"] {
            taken.extend(scene_ids(kind, &stage.state, &shots.cameras).into_iter().map(|id| format!("{kind}/{id}")));
        }
        let mut claimed = BTreeSet::new();
        let mut out = BTreeMap::new();
        let mut to_create = Vec::new();
        for e in &elements {
            if own_lights && e.kind() == "lights" {
                out.insert(e.object.clone(), Some(e.object.clone()));
                continue;
            }
            match sel.map.get(&e.object).or_else(|| defaults.get(&e.object)) {
                Some(Target::Ignore) => {
                    out.insert(e.object.clone(), None);
                }
                Some(Target::Onto(o)) if taken.contains(o) && claimed.insert(o.clone()) => {
                    out.insert(e.object.clone(), Some(o.clone()));
                }
                _ => to_create.push(e),
            }
        }
        // those whose own id is free keep it before another is numbered
        to_create.sort_by_key(|e| taken.contains(&e.object));
        for e in to_create {
            let new = e.can_create().then(|| format!("{}/{}", e.kind(), free_id(e.kind(), e.id(), &taken)));
            if let Some(n) = &new {
                taken.insert(n.clone());
            }
            out.insert(e.object.clone(), new);
        }
        out
    }

    /// The chosen part of the source's animation, with the names it has in the scene.
    fn chosen_timeline(&self, sel: &Selection, map: &BTreeMap<String, Option<String>>) -> Timeline {
        let mut out = Timeline { tracks: Vec::new(), cuts: Vec::new(), ..Default::default() };
        let Some(a) = &self.animation else { return out };
        let from = &a.timeline;
        let chosen = |path: &str| {
            let object = object_of(path);
            sel.animation.contains(&object) && !matches!(map.get(&object), Some(None))
        };
        out.fps = from.fps;
        out.duration = from.duration;
        out.tracks = from.tracks.iter().filter(|t| chosen(&t.path)).map(|t| Track { path: renamed(&t.path, map), keys: t.keys.clone() }).collect();
        out.links = from.links.iter().filter(|l| chosen(&l.dest)).cloned().collect();
        for l in &mut out.links {
            l.dest = renamed(&l.dest, map);
            l.source = renamed(&l.source, map);
        }
        out.formulas = from.formulas.iter().filter(|f| chosen(&f.dest)).cloned().collect();
        for f in &mut out.formulas {
            f.dest = renamed(&f.dest, map);
            f.source = renamed_formula(&f.source, map);
        }
        // `muted` and `motion` name objects, which `renamed` takes as it takes paths
        out.muted = from.muted.iter().filter(|o| chosen(o)).map(|o| renamed(o, map)).collect();
        out.motion = from.motion.iter().filter(|(o, _)| chosen(o)).map(|(o, m)| (renamed(o, map), *m)).collect();
        if sel.cuts {
            for cut in &from.cuts {
                let object = format!("cameras/{}", cut.camera);
                if matches!(map.get(&object), Some(None)) {
                    continue;
                }
                let mut cut = cut.clone();
                cut.camera = renamed(&object, map).trim_start_matches("cameras/").to_string();
                out.cuts.push(cut);
            }
        }
        out
    }

    /// A camera the source only names, standing where its first keys put it.
    fn camera_from_keys(&self, source: &str, id: &str, name: &str) -> ShotCamera {
        let mut cameras = vec![ShotCamera::new(id, name)];
        let tracks: Vec<&Track> = self.animation.iter().flat_map(|a| &a.timeline.tracks).filter(|t| object_of(&t.path) == source).collect();
        if tracks.iter().any(|t| t.path[source.len()..].starts_with("/dof/")) {
            cameras[0].dof = Some(Default::default());
        }
        let (mut stage, mut extras) = (Stage::default().state, Extras::default());
        let mut props = SceneProps { stage: &mut stage, cameras: &mut cameras, extras: &mut extras };
        // the target first: an orbit is read about it
        for family in ["/target/", "/position/", "/orbit/", "/"] {
            for t in &tracks {
                if let (true, Some(k)) = (t.path[source.len()..].starts_with(family), t.keys.first()) {
                    props.set(&format!("cameras/{id}{}", &t.path[source.len()..]), k.value);
                }
            }
        }
        cameras.remove(0)
    }

    fn poi_from_keys(&self, source: &str, id: &str, name: &str) -> PoiSpec {
        let mut position = [0.0; 3];
        for (k, value) in position.iter_mut().enumerate() {
            let path = format!("{source}/position/{k}");
            if let Some(first) = self.animation.as_ref().and_then(|a| a.timeline.track(&path)).and_then(|t| t.keys.first()) {
                *value = first.value;
            }
        }
        PoiSpec::new(id, name, position)
    }

    fn compose(&self, sel: &Selection, stage: &Stage, shots: &ShotState, timeline: &TimelineState) -> Composed {
        let mut out = Composed { stage: stage.state.clone(), cameras: shots.cameras.clone(), timeline: timeline.tl.clone() };
        let map = self.destinations(sel, stage, shots);
        if let Some(s) = self.stage.as_ref().filter(|s| sel.stage && s.scenery) {
            let pois = std::mem::take(&mut out.stage.pois);
            let lights = std::mem::take(&mut out.stage.lighting);
            let compositions = std::mem::take(&mut out.stage.compositions);
            out.stage = s.stage.clone();
            out.stage.pois = pois;
            out.stage.lighting = lights;
            out.stage.compositions = compositions;
        }
        if let Some(s) = self.stage.as_ref().filter(|_| self.takes_lights(sel)) {
            out.stage.lighting = s.stage.lighting.clone();
        }
        let mut from = self.chosen_timeline(sel, &map);
        let comps = self.chosen_compositions(sel);
        let used = used_objects(&from);
        let shown = |e: &Element| e.kind() == "cameras" && comps.iter().any(|c| c.cameras().any(|id| id == e.id()));
        let asked = |e: &Element| match e.kind() {
            "cameras" => sel.cameras.iter().any(|id| id == e.id()),
            "pois" => sel.pois.iter().any(|id| id == e.id()),
            _ => false,
        };
        // what the import needs in the scene, with the object it becomes there
        let needed: Vec<(Element, String)> = self
            .elements()
            .into_iter()
            .filter_map(|e| map.get(&e.object).cloned().flatten().map(|to| (e, to)))
            .filter(|(e, to)| asked(e) || shown(e) || used.contains(to))
            .collect();
        if sel.cameras_how == How::Replace && needed.iter().any(|(e, _)| e.kind() == "cameras" && asked(e)) {
            out.cameras.retain(|c| needed.iter().any(|(_, to)| *to == format!("cameras/{}", c.id)));
        }
        for (e, to) in &needed {
            let id = to.split_once('/').map_or("", |(_, id)| id).to_string();
            match e.kind() {
                "cameras" => {
                    let def = self.camera_def(e.id());
                    match out.cameras.iter_mut().find(|c| c.id == id) {
                        Some(mine) => {
                            if let Some(def) = def.filter(|_| sel.take_settings && asked(e)) {
                                *mine = ShotCamera { id: mine.id.clone(), name: mine.name.clone(), locked: mine.locked, ..def.clone() };
                            }
                        }
                        None => out.cameras.push(match def {
                            Some(def) => ShotCamera { id, ..def.clone() },
                            None => self.camera_from_keys(&e.object, &id, &e.name),
                        }),
                    }
                }
                "pois" => {
                    let def = self.poi_def(e.id());
                    match out.stage.pois.iter_mut().find(|p| p.id == id) {
                        Some(mine) => {
                            if let Some(def) = def.filter(|_| asked(e)) {
                                mine.position = def.position;
                                mine.space = def.space;
                            }
                        }
                        None => out.stage.pois.push(match def {
                            Some(def) => PoiSpec { id, ..def.clone() },
                            None => self.poi_from_keys(&e.object, &id, &e.name),
                        }),
                    }
                }
                _ => {
                    if let Some(def) = self.light_def(e.id()).filter(|_| out.stage.lighting.iter().all(|l| l.id != id)) {
                        out.stage.lighting.push(LightSpec { id, ..def.clone() });
                    }
                }
            }
        }
        // the compositions, with the cameras they show as the scene has them
        let mut renamed_comps = BTreeMap::new();
        for mut comp in comps {
            comp.cells.retain_mut(|cell| match &mut cell.source {
                tessera_stage::CameraSource::Shot(id) => match map.get(&format!("cameras/{id}")) {
                    Some(Some(to)) => {
                        *id = to.trim_start_matches("cameras/").to_string();
                        true
                    }
                    Some(None) => false,
                    None => true,
                },
                tessera_stage::CameraSource::View => true,
            });
            let old = std::mem::take(&mut comp.id);
            let same_name = out.stage.compositions.iter().position(|c| c.name == comp.name);
            match same_name {
                Some(i) => {
                    comp.id = out.stage.compositions[i].id.clone();
                    out.stage.compositions[i] = comp.clone();
                }
                None => {
                    comp.id = tessera_stage::next_composition_id(&out.stage.compositions);
                    out.stage.compositions.push(comp.clone());
                }
            }
            renamed_comps.insert(old, comp.id);
        }
        // a cut to a composition follows it, or goes when the composition is not brought
        let source_comps: BTreeSet<&str> = self.stage.iter().flat_map(|s| s.stage.compositions.iter().map(|c| c.id.as_str())).collect();
        from.cuts.retain_mut(|cut| match renamed_comps.get(&cut.camera) {
            Some(new) => {
                cut.camera = new.clone();
                true
            }
            None => !source_comps.contains(cut.camera.as_str()),
        });
        merge_timeline(&mut out.timeline, &from, sel);
        out
    }

    /// Whether the source's lights replace the scene's.
    pub fn takes_lights(&self, sel: &Selection) -> bool {
        sel.lights && self.stage.as_ref().is_some_and(|s| s.lights)
    }

    /// The compositions of the source that the selection names.
    fn chosen_compositions(&self, sel: &Selection) -> Vec<tessera_stage::Composition> {
        let all = self.stage.iter().flat_map(|s| &s.stage.compositions);
        all.filter(|c| sel.compositions.contains(&c.id)).cloned().collect()
    }

    /// What the animation would name that the scene does not have after this import: property paths that would move
    /// nothing, and `cameras/<id>` for a cut to a camera that is not there. Sorted. Nothing is changed.
    pub fn missing_targets(&self, sel: &Selection, stage: &Stage, shots: &ShotState, timeline: &TimelineState) -> Vec<String> {
        let mut c = self.compose(sel, stage, shots, timeline);
        let mut missing = BTreeSet::new();
        for cut in &c.timeline.cuts {
            if !c.cameras.iter().any(|x| x.id == cut.camera) && !c.stage.compositions.iter().any(|x| x.id == cut.camera) {
                missing.insert(format!("cameras/{}", cut.camera));
            }
        }
        let tl = &c.timeline;
        let mut paths: Vec<String> = tl.tracks.iter().map(|t| t.path.clone()).collect();
        paths.extend(tl.links.iter().flat_map(|l| [l.dest.clone(), l.source.clone()]));
        paths.extend(tl.formulas.iter().map(|f| f.dest.clone()));
        paths.extend(tl.formulas.iter().flat_map(|f| reads(&f.source)));
        let mut extras: Extras = timeline.extras;
        let mut props = SceneProps { stage: &mut c.stage, cameras: &mut c.cameras, extras: &mut extras };
        for p in paths {
            if props.get(&p).is_none() {
                missing.insert(p);
            }
        }
        missing.into_iter().collect()
    }

    /// The objects of the scene whose animation this import takes away without giving another.
    pub fn removed_animation(&self, sel: &Selection, stage: &Stage, shots: &ShotState, timeline: &TimelineState) -> Vec<String> {
        let after = animated_objects(&self.compose(sel, stage, shots, timeline).timeline);
        animated_objects(&timeline.tl).into_iter().filter(|o| !after.contains(o)).collect()
    }

    /// Puts the chosen elements in the live scene and leaves the rest as it is. The playhead goes back to 0 s when the
    /// animation changed.
    pub fn import(&self, sel: &Selection, stage: &mut Stage, shots: &mut ShotState, timeline: &mut TimelineState) {
        let c = self.compose(sel, stage, shots, timeline);
        if let Some(s) = self.stage.as_ref().filter(|s| sel.stage && s.scenery) {
            stage.enabled = s.enabled;
            stage.preset = s.preset.clone();
            stage.pictures = self.images.iter().map(|(n, b)| (n.clone(), std::sync::Arc::new(b.clone()))).collect();
            stage.changed = true;
        }
        if c.stage != stage.state {
            stage.state = c.stage;
            stage.changed = true;
        }
        if c.cameras != shots.cameras {
            shots.leave_in_place();
            shots.cameras = c.cameras;
            shots.selected = None;
        }
        if let Some(cams) = self.cameras.as_ref().filter(|_| sel.output) {
            shots.output = cams.output;
        }
        let mut animation_changed = c.timeline != timeline.tl;
        timeline.tl = c.timeline;
        if let Some(a) = self.animation.as_ref().filter(|_| sel.assembly) {
            if AssemblySettings::of(&timeline.extras.model.assembly) != (AssemblySettings { look: 0, hide_edges: false, hide_conditional: false, ..a.assembly }) {
                a.assembly.write_to(&mut timeline.extras.model.assembly);
                animation_changed = true;
            }
        }
        if animation_changed {
            timeline.time = 0.0;
            timeline.playing = false;
            timeline.selected_track = None;
            timeline.dirty = true;
        }
    }
}

/// The chosen animation `from` (already renamed) and its cuts put in `into`.
fn merge_timeline(into: &mut Timeline, from: &Timeline, sel: &Selection) {
    let objects = animated_objects(from);
    if !objects.is_empty() {
        let replace = sel.animation_how == How::Replace;
        // what goes from the scene: everything, or what the objects coming in had
        let stays = |path: &str| !replace && !objects.contains(&object_of(path));
        into.tracks.retain(|t| stays(&t.path));
        into.links.retain(|l| stays(&l.dest));
        into.formulas.retain(|f| stays(&f.dest));
        into.muted.retain(|o| stays(o));
        into.motion.retain(|o, _| stays(o));
        into.tracks.extend(from.tracks.iter().cloned());
        into.links.extend(from.links.iter().cloned());
        into.formulas.extend(from.formulas.iter().cloned());
        into.muted.extend(from.muted.iter().cloned());
        into.motion.extend(from.motion.iter().map(|(o, m)| (o.clone(), *m)));
        if replace {
            into.fps = from.fps;
            into.duration = from.duration;
        } else {
            into.duration = into.duration.max(from.duration);
        }
    }
    if sel.cuts && !from.cuts.is_empty() {
        into.cuts = from.cuts.clone();
    }
    into.duration = into.duration.max(into.end());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::Include;
    use tessera_timeline::Easing;

    fn camera(id: &str, name: &str, fov: f64) -> ShotCamera {
        let mut c = ShotCamera::new(id, name);
        c.fov = fov;
        c
    }

    fn source() -> Archive {
        let stage = Stage::with_preset("showroom").unwrap();
        let mut shots = ShotState::default();
        shots.cameras.push(camera("cam1", "Wide", 28.0));
        shots.cameras.push(camera("cam2", "Close", 20.0));
        let mut t = TimelineState::default();
        t.tl.set_key("cameras/cam1/fov", 0.0, 28.0, Easing::Smooth);
        t.tl.set_key("cameras/cam1/fov", 4.0, 40.0, Easing::Smooth);
        t.tl.set_key("model/rotation/1", 0.0, 0.0, Easing::Linear);
        t.tl.set_cut(0.0, "cam1");
        t.tl.set_cut(2.0, "cam2");
        Archive::capture("src", None, None, None, &stage, &shots, &t, Include::ALL)
    }

    fn animation_alone(a: &Archive) -> Archive {
        Archive::from_any("animation.json", a.part_json(PartKind::Animation).unwrap().as_bytes()).unwrap()
    }

    /// A scene prepared with a camera of its own that has the id the source uses for another one.
    fn target() -> (Stage, ShotState, TimelineState) {
        let mut stage = Stage::with_preset("desert").unwrap();
        stage.changed = false;
        let mut shots = ShotState::default();
        shots.cameras.push(camera("cam1", "Mine", 50.0));
        let mut t = TimelineState::default();
        t.tl.set_key("cameras/cam1/fov", 1.0, 50.0, Easing::Smooth);
        t.tl.set_key("model/rotation/1", 0.0, 90.0, Easing::Linear);
        t.tl.set_cut(0.0, "cam1");
        (stage, shots, t)
    }

    fn ids(shots: &ShotState) -> Vec<(&str, &str)> {
        shots.cameras.iter().map(|c| (c.id.as_str(), c.name.as_str())).collect()
    }

    fn first(t: &TimelineState, path: &str) -> f64 {
        t.tl.track(path).unwrap_or_else(|| panic!("no track {path}")).keys[0].value
    }

    #[test]
    fn each_part_goes_out_as_a_file_of_its_own_and_comes_back() {
        let a = source();
        for kind in [PartKind::Stage, PartKind::Cameras, PartKind::Animation] {
            let text = a.part_json(kind).unwrap();
            let back = Archive::from_any(kind.file_name(), text.as_bytes()).unwrap();
            assert_eq!(back.part_json(kind).as_deref(), Some(text.as_str()), "{kind:?}");
            assert_eq!([back.stage.is_some(), back.cameras.is_some(), back.animation.is_some()].iter().filter(|b| **b).count(), 1, "{kind:?}");
        }
        let zip = Archive::from_any("x.tsra", &a.to_bytes().unwrap()).unwrap();
        assert_eq!(zip, a);
        assert!(Archive::from_any("n.json", b"{\"hello\": 1}").is_err());
    }

    #[test]
    fn a_scene_file_is_a_source_with_the_three_parts() {
        let (stage, shots, t) = target();
        let text = crate::scene_file::SceneFile::capture(&stage, &shots, &t, Some("m.mpd")).to_json();
        let a = Archive::from_any("s.scene.json", text.as_bytes()).unwrap();
        assert!(a.stage.is_some() && a.cameras.is_some() && a.animation.is_some());
    }

    #[test]
    fn an_animation_file_says_what_it_moves_and_a_scene_creates_what_it_lacks() {
        let only = animation_alone(&source());
        let names: Vec<(String, bool)> = only.elements().into_iter().map(|e| (e.name, e.defined)).collect();
        assert_eq!(names, [("Wide".to_string(), true), ("Close".to_string(), true)]);
        let (mut stage, mut shots, mut t) = target();
        let mut sel = Selection::defaults(&only, &stage, &shots, &t);
        assert!(!sel.cuts, "the scene has cuts of its own");
        sel.cuts = true;
        assert!(only.missing_targets(&sel, &stage, &shots, &t).is_empty());
        only.import(&sel, &mut stage, &mut shots, &mut t);
        // `cam1` is taken by a camera of another name: the source's cameras get free ids
        assert_eq!(ids(&shots), [("cam1", "Mine"), ("cam3", "Wide"), ("cam2", "Close")]);
        assert_eq!((first(&t, "cameras/cam3/fov"), first(&t, "cameras/cam1/fov")), (28.0, 50.0));
        assert_eq!(t.tl.cuts.iter().map(|c| c.camera.as_str()).collect::<Vec<_>>(), ["cam3", "cam2"]);
    }

    #[test]
    fn a_camera_goes_onto_the_scenes_and_keeps_its_settings_unless_asked() {
        let a = source();
        for take in [false, true] {
            let (mut stage, mut shots, mut t) = target();
            let mut sel = Selection::defaults(&a, &stage, &shots, &t);
            sel.map.insert("cameras/cam1".into(), Target::Onto("cameras/cam1".into()));
            sel.map.insert("cameras/cam2".into(), Target::Ignore);
            sel.cuts = true;
            sel.take_settings = take;
            a.import(&sel, &mut stage, &mut shots, &mut t);
            assert_eq!(ids(&shots), [("cam1", "Mine")]);
            assert_eq!(shots.cameras[0].fov, if take { 28.0 } else { 50.0 });
            assert_eq!(first(&t, "cameras/cam1/fov"), 28.0, "the animation is the source's either way");
            assert_eq!(t.tl.cuts.len(), 1, "no cut to the ignored camera");
        }
    }

    #[test]
    fn two_cameras_under_one_id_are_taken_once() {
        let mut a = source();
        a.cameras.as_mut().unwrap().cameras.push(camera("cam1", "Thumbnail", 10.0));
        let (stage, shots, t) = target();
        assert_eq!(Selection::defaults(&a, &stage, &shots, &t).cameras, ["cam1", "cam2"]);
        assert_eq!(a.elements().len(), 2);
    }

    #[test]
    fn cameras_of_the_same_name_are_proposed_to_each_other() {
        let a = source();
        let (stage, mut shots, _) = target();
        shots.cameras.push(camera("c9", "Close", 33.0));
        let map = a.default_targets(&stage, &shots);
        assert_eq!(map["cameras/cam1"], Target::Create);
        assert_eq!(map["cameras/cam2"], Target::Onto("cameras/c9".into()));
    }

    #[test]
    fn an_old_animation_file_makes_a_camera_from_its_first_keys() {
        let mut old = animation_alone(&source());
        old.animation.as_mut().unwrap().objects = Definitions::default();
        assert!(!old.part_json(PartKind::Animation).unwrap().contains("\"objects\""));
        let (mut stage, mut shots, mut t) = target();
        let sel = Selection::defaults(&old, &stage, &shots, &t);
        old.import(&sel, &mut stage, &mut shots, &mut t);
        assert_eq!(ids(&shots), [("cam1", "Mine"), ("cam3", "cam1")]);
        assert_eq!(shots.cameras[1].fov, 28.0);
        assert_eq!(first(&t, "cameras/cam3/fov"), 28.0);
    }

    #[test]
    fn points_and_lights_are_created_and_formulas_follow_the_new_names() {
        let mut stage = Stage::with_preset("showroom").unwrap();
        stage.state.pois.push(PoiSpec::new("poi1", "Door", [1.0, 2.0, 3.0]));
        stage.state.lighting.push(LightSpec::new("extra", tessera_stage::LightKind::Ambient));
        let shots = ShotState::default();
        let mut t = TimelineState::default();
        t.tl.set_key("pois/poi1/position/0", 0.0, 1.0, Easing::Linear);
        t.tl.set_key("lights/extra/intensity", 0.0, 3.0, Easing::Linear);
        t.tl.set_formula("model/rotation/1", "get(\"pois/poi1/position/0\") * 2").unwrap();
        let a = animation_alone(&Archive::capture("src", None, None, None, &stage, &shots, &t, Include::ALL));
        let (mut s2, mut c2, mut t2) = target();
        s2.state.pois.push(PoiSpec::new("poi1", "Window", [0.0; 3]));
        let sel = Selection::defaults(&a, &s2, &c2, &t2);
        assert!(a.missing_targets(&sel, &s2, &c2, &t2).is_empty());
        a.import(&sel, &mut s2, &mut c2, &mut t2);
        assert_eq!(s2.state.pois.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect::<Vec<_>>(), [("poi1", "Window"), ("poi2", "Door")]);
        assert!(s2.state.lighting.iter().any(|l| l.id == "extra") && s2.changed);
        assert!(t2.tl.track("pois/poi2/position/0").is_some());
        assert!(t2.tl.formulas[0].source.contains("\"pois/poi2/position/0\""), "{}", t2.tl.formulas[0].source);
        // a light left out is not created, and its keys are not brought
        let (mut s3, mut c3, mut t3) = target();
        let mut sel = Selection::defaults(&a, &s3, &c3, &t3);
        sel.map.insert("lights/extra".into(), Target::Ignore);
        a.import(&sel, &mut s3, &mut c3, &mut t3);
        assert!(s3.state.lighting.iter().all(|l| l.id != "extra") && t3.tl.track("lights/extra/intensity").is_none());
    }

    #[test]
    fn merging_takes_the_chosen_elements_and_keeps_the_others() {
        let a = source();
        let (mut stage, mut shots, mut t) = target();
        let sel = Selection { cameras: vec!["cam2".into()], animation: vec!["cameras/cam1".into()], map: [("cameras/cam1".to_string(), Target::Create)].into(), ..Default::default() };
        let preset = stage.preset.clone();
        a.import(&sel, &mut stage, &mut shots, &mut t);
        assert_eq!(shots.cameras.len(), 3);
        assert_eq!(stage.preset, preset);
        assert!(!stage.changed && t.dirty);
        assert_eq!(first(&t, "model/rotation/1"), 90.0, "not chosen: the scene's stays");
        assert_eq!(t.tl.cuts.len(), 1, "the cuts were not asked for");
        assert!(t.tl.duration >= 4.0);
    }

    #[test]
    fn replacing_leaves_only_what_was_taken_and_says_what_goes() {
        let a = source();
        let (mut stage, mut shots, mut t) = target();
        let sel = Selection { cameras: vec!["cam2".into()], cameras_how: How::Replace, animation: vec!["model".into()], animation_how: How::Replace, cuts: true, map: [("cameras/cam1".to_string(), Target::Ignore)].into(), ..Default::default() };
        assert_eq!(a.removed_animation(&sel, &stage, &shots, &t), ["cameras/cam1"]);
        a.import(&sel, &mut stage, &mut shots, &mut t);
        assert_eq!(ids(&shots), [("cam2", "Close")]);
        assert_eq!(t.tl.tracks.len(), 1);
        assert_eq!(first(&t, "model/rotation/1"), 0.0);
        assert_eq!(t.tl.cuts.len(), 1);
    }

    #[test]
    fn nothing_chosen_changes_nothing() {
        let a = source();
        let (mut stage, mut shots, mut t) = target();
        let before = (stage.state.clone(), shots.cameras.clone(), t.tl.clone());
        let sel = Selection { animation_how: How::Replace, cameras_how: How::Replace, ..Default::default() };
        a.import(&sel, &mut stage, &mut shots, &mut t);
        assert_eq!((stage.state.clone(), shots.cameras.clone(), t.tl.clone()), before);
        assert!(!stage.changed && !t.dirty);
    }

    #[test]
    fn a_new_setting_keeps_the_points_of_interest_of_the_scene() {
        let a = source();
        let (mut stage, mut shots, mut t) = target();
        stage.state.pois.push(PoiSpec::new("poi1", "Door", [1.0, 0.0, 0.0]));
        a.import(&Selection { stage: true, ..Default::default() }, &mut stage, &mut shots, &mut t);
        assert_eq!(stage.preset, "showroom");
        assert_eq!(stage.state.pois.len(), 1);
        assert!(stage.changed && !t.dirty);
    }
    #[test]
    fn a_composition_comes_with_its_cameras_and_its_cuts() {
        let mut stage = Stage::with_preset("showroom").unwrap();
        let mut shots = ShotState::default();
        shots.cameras.push(camera("cam1", "Wide", 28.0));
        shots.cameras.push(camera("cam2", "Close", 20.0));
        let comp = tessera_stage::Composition::new("comp1", "Duo", tessera_stage::LayoutPreset::SideBySide, &["cam1".to_string(), "cam2".to_string()]);
        stage.state.compositions.push(comp);
        let mut t = TimelineState::default();
        t.tl.set_cut(0.0, "comp1");
        let a = Archive::capture("src", None, None, None, &stage, &shots, &t, Include::ALL);
        // into a scene with nothing: the composition, its two cameras and the cut
        let (mut s2, mut c2, mut t2) = (Stage::with_preset("desert").unwrap(), ShotState::default(), TimelineState::default());
        let mut sel = Selection::defaults(&a, &s2, &c2, &t2);
        assert_eq!(sel.compositions, ["comp1"]);
        sel.cameras.clear();
        a.import(&sel, &mut s2, &mut c2, &mut t2);
        assert_eq!(s2.state.compositions.len(), 1);
        assert_eq!(c2.cameras.len(), 2, "the cameras it shows come along");
        assert_eq!(t2.tl.cuts.len(), 1);
        assert_eq!(t2.tl.cuts[0].camera, s2.state.compositions[0].id);
        let shown: Vec<&str> = s2.state.compositions[0].cameras().collect();
        assert!(shown.iter().all(|id| c2.cameras.iter().any(|c| c.id == *id)));
        // not ticked: nothing comes, and no cut is left to nowhere
        let (mut s3, mut c3, mut t3) = (Stage::with_preset("desert").unwrap(), ShotState::default(), TimelineState::default());
        let mut sel = Selection::defaults(&a, &s3, &c3, &t3);
        sel.compositions.clear();
        sel.cameras.clear();
        a.import(&sel, &mut s3, &mut c3, &mut t3);
        assert!(s3.state.compositions.is_empty() && c3.cameras.is_empty() && t3.tl.cuts.is_empty());
    }
}
