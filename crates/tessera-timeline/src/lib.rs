//! Animation of a staged scene, kept apart from the viewer: the viewer shows *a state*, this crate
//! says *which state at which time*.
//!
//! A [`Timeline`] is plain data (and JSON): **tracks** of keyframes on **named properties**
//! (`lights/key/intensity`, `cameras/cam1/position/0`, `stage/exposure`...), **cuts** between
//! shooting cameras, and **links** that make one property follow another. `Timeline::apply(t, scene)`
//! writes the state at time `t` into anything that is [`Animatable`]; nothing here draws.
//!
//! Every property is one number (a position is three tracks), as in a compositing program: each curve
//! can be keyed, eased and linked on its own.

mod ec;
mod expr;
mod props;

pub use expr::{floatify, parse_cached, Expr};
pub use props::{orbit_of, AssemblyState, Extras, ModelState, PropKind, SceneProps, ViewPose, set_stage_param, shuffle_stage_colors, align_stage_ring};
use serde::{Deserialize, Serialize};

/// How a value travels *into* a keyframe from the one before it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Easing {
    Linear,
    /// Slow at both ends (smoothstep).
    #[default]
    Smooth,
    /// Slow start (quadratic).
    In,
    /// Slow arrival (quadratic).
    Out,
    /// Stronger slow-in slow-out (cubic).
    InOut,
    /// Gentle slow-in slow-out (sine).
    SineInOut,
    /// Slower start (cubic).
    CubicIn,
    /// Slower arrival (cubic).
    CubicOut,
    /// Almost nothing, then a rush, then a soft stop.
    ExpoInOut,
    /// Overshoots the target a little and settles back.
    BackOut,
    /// Arrives and wobbles like a spring.
    ElasticOut,
    /// Arrives and bounces.
    BounceOut,
    /// Holds the previous value until the key's time, then jumps (also what on/off switches want).
    Step,
    /// A cubic Bézier curve through (0,0), (x1,y1), (x2,y2), (1,1), as in CSS and compositing programs.
    Bezier { x1: f64, y1: f64, x2: f64, y2: f64 },
}

impl Easing {
    /// Every named easing (the Bézier one has numbers to choose: see [`Easing::bezier`]).
    pub const ALL: [Easing; 13] = [
        Easing::Linear,
        Easing::Smooth,
        Easing::In,
        Easing::Out,
        Easing::InOut,
        Easing::SineInOut,
        Easing::CubicIn,
        Easing::CubicOut,
        Easing::ExpoInOut,
        Easing::BackOut,
        Easing::ElasticOut,
        Easing::BounceOut,
        Easing::Step,
    ];

    /// CSS's `ease-in-out` curve, a starting point for a custom one.
    pub fn bezier() -> Easing {
        Easing::Bezier { x1: 0.42, y1: 0.0, x2: 0.58, y2: 1.0 }
    }

    /// Whether the curve can go past 0..1 in between (an overshoot).
    pub fn overshoots(self) -> bool {
        matches!(self, Easing::BackOut | Easing::ElasticOut | Easing::Bezier { .. })
    }

    /// The shape of the move over `s` in 0..1: 0 at 0 and 1 at 1.
    pub fn at(self, s: f64) -> f64 {
        use std::f64::consts::PI;
        let s = s.clamp(0.0, 1.0);
        if s == 0.0 || s == 1.0 {
            // Every easing starts and ends exactly there (a step stays at 0 until it arrives).
            return s;
        }
        match self {
            Easing::Linear => s,
            Easing::Smooth => s * s * (3.0 - 2.0 * s),
            Easing::In => s * s,
            Easing::Out => 1.0 - (1.0 - s) * (1.0 - s),
            Easing::InOut => {
                if s < 0.5 {
                    4.0 * s * s * s
                } else {
                    1.0 - (-2.0 * s + 2.0).powi(3) / 2.0
                }
            }
            Easing::SineInOut => -((PI * s).cos() - 1.0) / 2.0,
            Easing::CubicIn => s * s * s,
            Easing::CubicOut => 1.0 - (1.0 - s).powi(3),
            Easing::ExpoInOut => {
                if s < 0.5 {
                    2f64.powf(20.0 * s - 10.0) / 2.0
                } else {
                    (2.0 - 2f64.powf(-20.0 * s + 10.0)) / 2.0
                }
            }
            Easing::BackOut => {
                let (c1, c3) = (1.70158, 2.70158);
                1.0 + c3 * (s - 1.0).powi(3) + c1 * (s - 1.0).powi(2)
            }
            Easing::ElasticOut => 2f64.powf(-10.0 * s) * ((10.0 * s - 0.75) * (2.0 * PI / 3.0)).sin() + 1.0,
            Easing::BounceOut => {
                let (n1, d1) = (7.5625, 2.75);
                if s < 1.0 / d1 {
                    n1 * s * s
                } else if s < 2.0 / d1 {
                    let s = s - 1.5 / d1;
                    n1 * s * s + 0.75
                } else if s < 2.5 / d1 {
                    let s = s - 2.25 / d1;
                    n1 * s * s + 0.9375
                } else {
                    let s = s - 2.625 / d1;
                    n1 * s * s + 0.984375
                }
            }
            Easing::Step => 0.0,
            Easing::Bezier { x1, y1, x2, y2 } => {
                // x(u) is monotonic for x1, x2 in 0..1: find the u where x(u) = s, then read y(u).
                let (x1, x2) = (x1.clamp(0.0, 1.0), x2.clamp(0.0, 1.0));
                let bez = |a: f64, b: f64, u: f64| 3.0 * a * u * (1.0 - u) * (1.0 - u) + 3.0 * b * u * u * (1.0 - u) + u * u * u;
                let (mut lo, mut hi) = (0.0f64, 1.0f64);
                for _ in 0..40 {
                    let mid = (lo + hi) / 2.0;
                    if bez(x1, x2, mid) < s {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                bez(y1, y2, (lo + hi) / 2.0)
            }
        }
    }
}

/// A value at a time (seconds), with the easing of the move that arrives at it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Key {
    pub t: f64,
    pub value: f64,
    #[serde(default)]
    pub easing: Easing,
}

/// The keyframes of one property, in time order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub path: String,
    pub keys: Vec<Key>,
}

impl Track {
    /// The value at `t`: the first key's before it, the last key's after, eased in between.
    pub fn value_at(&self, t: f64) -> Option<f64> {
        let (first, last) = (self.keys.first()?, self.keys.last()?);
        if t <= first.t {
            return Some(first.value);
        }
        if t >= last.t {
            return Some(last.value);
        }
        let i = self.keys.partition_point(|k| k.t <= t);
        let (a, b) = (self.keys[i - 1], self.keys[i]);
        if let Some(v) = ec::segment_value(&a, &b, t) {
            return Some(v);
        }
        let s = (t - a.t) / (b.t - a.t).max(1e-12);
        Some(a.value + (b.value - a.value) * b.easing.at(s))
    }
}

/// From time `t` on, pictures are taken through this shooting camera (until the next cut).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cut {
    pub t: f64,
    /// A shooting camera or a composition, by id.
    pub camera: String,
    /// How the picture of the cut before gives way to this one; `None`: a straight cut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<Transition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionKind {
    #[default]
    Fade,
    /// An edge sweeps across, heading `angle`.
    Wipe,
    /// A circle opens from the middle.
    Iris,
    /// The new picture pushes the old one out, heading `angle`.
    Push,
    /// Stripes that widen, across `angle`.
    Bands,
    /// A hand that turns about the middle.
    Clock,
    /// A grey-level picture: dark changes first.
    Image,
}

impl TransitionKind {
    pub const ALL: [TransitionKind; 7] = [TransitionKind::Fade, TransitionKind::Wipe, TransitionKind::Iris, TransitionKind::Push, TransitionKind::Bands, TransitionKind::Clock, TransitionKind::Image];
}

/// Where the transition sits around the time of its cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionPlace {
    /// It ends at the cut.
    Before,
    #[default]
    Center,
    /// It starts at the cut.
    After,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transition {
    pub kind: TransitionKind,
    /// Seconds.
    pub duration: f64,
    /// Degrees, clockwise from "up": where a wipe or a push heads, how stripes lean.
    pub angle: f64,
    /// Softness of the edge, 0 to 1.
    pub softness: f64,
    /// A line along the edge, in pixels of a 1080-pixel-high picture (0 = none).
    pub edge: f64,
    pub edge_color: u32,
    pub easing: Easing,
    pub place: TransitionPlace,
    /// Kind [`TransitionKind::Image`]: a built-in mask, when there is no `mask_image`.
    pub mask: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mask_image: Option<tessera_stage::MaskImage>,
    pub invert: bool,
}

impl Default for Transition {
    fn default() -> Self {
        Transition { kind: TransitionKind::Fade, duration: 1.0, angle: 90.0, softness: 0.05, edge: 0.0, edge_color: 0xffffff, easing: Easing::Smooth, place: TransitionPlace::Center, mask: "brush".into(), mask_image: None, invert: false }
    }
}

impl Transition {
    /// When it starts and ends for a cut at `t`.
    pub fn window(&self, t: f64) -> (f64, f64) {
        let d = self.duration.max(0.0);
        let start = t - match self.place {
            TransitionPlace::Before => d,
            TransitionPlace::Center => d / 2.0,
            TransitionPlace::After => 0.0,
        };
        (start, start + d)
    }
}

/// A transition under way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutMix<'a> {
    pub from: &'a str,
    pub to: &'a str,
    /// 0 (all `from`) to 1 (all `to`), already eased.
    pub progress: f64,
    pub transition: &'a Transition,
}

/// `dest = source * scale + offset`, computed after the tracks, in list order. Lets a light follow
/// what a camera looks at, a lamp's glow follow its intensity...
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub dest: String,
    pub source: String,
    pub scale: f64,
    pub offset: f64,
}

/// `dest = <expression>`, computed after the tracks and the links, in an order where what an
/// expression reads is settled first. The expression is `35 + 10 * sin(t)`,
/// `get("model/position/0") * 0.5`... (see [`Expr`]). A link is the case `get("source") * scale + offset`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Formula {
    pub dest: String,
    pub source: String,
}

/// Something whose numeric properties can be read and written by path.
pub trait Animatable {
    fn get(&mut self, path: &str) -> Option<f64>;
    /// Returns whether the property exists (and was set).
    fn set(&mut self, path: &str, value: f64) -> bool;
}

/// What a timeline says at one time besides property values.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sampled {
    /// The shooting camera of the latest cut, if there is one.
    pub camera: Option<String>,
    /// How many properties were written (tracks, links and formulas whose path exists).
    pub written: usize,
    /// The formulas that gave no value: (destination, what is wrong).
    pub errors: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    /// Length in seconds. Never shorter than the last key or cut.
    pub duration: f64,
    pub fps: f64,
    pub tracks: Vec<Track>,
    pub cuts: Vec<Cut>,
    pub links: Vec<Link>,
    /// Parameters driven by an expression.
    #[serde(default)]
    pub formulas: Vec<Formula>,
    /// Objects (`lights/key`, `model`...) whose animation is switched off: nothing under them is applied.
    #[serde(default)]
    pub muted: Vec<String>,
    /// How a camera or a light is moved, by object (`cameras/cam1`): `true` = turning about its target
    /// (`orbit/*`), `false` = by its position (`position/*`). Only one family of tracks plays; an object
    /// not listed is in position mode when it has keys on `position/*`, else in orbit mode if it is a camera or a light (and for
    /// any object with keys on `orbit/*`), else in position mode.
    #[serde(default)]
    pub motion: std::collections::BTreeMap<String, bool>,
    /// Who edited this animation (credited in the video's metadata); empty = nobody named.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub editor: String,
}

impl Default for Timeline {
    fn default() -> Self {
        Timeline { duration: 10.0, fps: 30.0, tracks: Vec::new(), cuts: Vec::new(), links: Vec::new(), formulas: Vec::new(), muted: Vec::new(), motion: Default::default(), editor: String::new() }
    }
}

/// What a cleaning took out of a timeline (or would).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CleanReport {
    /// Keys that changed nothing (on the line between their neighbours, or repeating a held value).
    pub keys: usize,
    /// Tracks whose keys all hold the same value: not an animation.
    pub constant_tracks: usize,
}

/// Two times closer than this are the same instant (a key set "at the playhead" replaces the one there).
pub const SAME_TIME: f64 = 1e-6;

impl Timeline {
    /// Takes out the keys that change nothing: a key in the middle of a track is useless when the track plays the same
    /// without it (a straight line between its neighbours, a value repeated); a track whose keys all hold one value is not an
    /// animation and goes. The first and last key of a track stay (they set where it begins and ends).
    pub fn clean(&mut self) -> CleanReport {
        let mut report = CleanReport::default();
        for track in &mut self.tracks {
            let mut i = 1;
            while i + 1 < track.keys.len() {
                let mut trial = track.clone();
                trial.keys.remove(i);
                let (a, b) = (track.keys[i - 1].t, track.keys[i + 1].t);
                let scale = track.keys.iter().fold(1.0f64, |m, k| m.max(k.value.abs()));
                let same = (0..=16).all(|n| {
                    let t = a + (b - a) * n as f64 / 16.0;
                    match (track.value_at(t), trial.value_at(t)) {
                        (Some(x), Some(y)) => (x - y).abs() <= 1e-6 * scale,
                        _ => false,
                    }
                });
                if same {
                    *track = trial;
                    report.keys += 1;
                } else {
                    i += 1;
                }
            }
        }
        let before = self.tracks.len();
        self.tracks.retain(|t| t.keys.len() < 2 || t.keys.windows(2).any(|w| (w[0].value - w[1].value).abs() > 1e-9));
        // a constant track of a single key is a value set, not removed here: it may be the only trace of it
        report.constant_tracks = before - self.tracks.len();
        report
    }

    /// Whether a shooting camera is used by the cuts: one of them looks through it.
    pub fn is_cut_to(&self, camera: &str) -> bool {
        self.cuts.iter().any(|c| c.camera == camera)
    }

    /// The tracks nothing plays: those of a shooting camera that no cut looks through and that is not in `keep` (the one the
    /// view looks through, those of the split screen...), and those of the family (position or orbit) an object is not moved by.
    pub fn unused_tracks(&self, keep: &[String]) -> Vec<String> {
        self.tracks
            .iter()
            .filter(|t| {
                let off_camera = t.path.strip_prefix("cameras/").and_then(|r| r.split('/').next()).is_some_and(|id| !keep.iter().any(|k| k == id) && !self.is_cut_to(id));
                off_camera || self.is_inactive_motion(&t.path)
            })
            .map(|t| t.path.clone())
            .collect()
    }

    /// Removes `paths` (see [`Timeline::unused_tracks`]) and the links and formulas that write to them; returns how many tracks went.
    pub fn remove_tracks(&mut self, paths: &[String]) -> usize {
        let before = self.tracks.len();
        self.tracks.retain(|t| !paths.contains(&t.path));
        self.links.retain(|l| !paths.contains(&l.dest));
        self.formulas.retain(|f| !paths.contains(&f.dest));
        before - self.tracks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty() && self.cuts.is_empty() && self.formulas.is_empty()
    }

    /// The time of the last key or cut.
    pub fn end(&self) -> f64 {
        self.tracks.iter().filter_map(|t| t.keys.last()).map(|k| k.t).chain(self.cuts.iter().map(|c| c.t)).fold(0.0, f64::max)
    }

    fn grow(&mut self) {
        self.duration = self.duration.max(self.end());
    }

    /// Sets the duration (at least the last key's time) and returns it.
    pub fn set_duration(&mut self, seconds: f64) -> f64 {
        self.duration = seconds.max(self.end()).max(0.1);
        self.duration
    }

    pub fn frame_count(&self) -> usize {
        (self.duration * self.fps).round().max(1.0) as usize + 1
    }

    /// The time of frame `n`.
    pub fn frame_time(&self, n: usize) -> f64 {
        (n as f64 / self.fps.max(1.0)).min(self.duration)
    }

    pub fn track(&self, path: &str) -> Option<&Track> {
        self.tracks.iter().find(|t| t.path == path)
    }

    /// Puts a key on the property's track (made if needed), replacing a key at the same time.
    pub fn set_key(&mut self, path: &str, t: f64, value: f64, easing: Easing) {
        let t = t.max(0.0);
        // a key never holds a value outside the bounds of its property
        let value = match PropKind::range(path) {
            Some((lo, hi)) => value.clamp(lo, hi),
            None => value,
        };
        let i = match self.tracks.iter().position(|x| x.path == path) {
            Some(i) => i,
            None => {
                self.tracks.push(Track { path: path.to_string(), keys: Vec::new() });
                self.tracks.len() - 1
            }
        };
        let keys = &mut self.tracks[i].keys;
        match keys.iter().position(|k| (k.t - t).abs() < SAME_TIME) {
            Some(j) => keys[j] = Key { t: keys[j].t, value, easing },
            None => {
                keys.push(Key { t, value, easing });
                keys.sort_by(|a, b| a.t.total_cmp(&b.t));
            }
        }
        self.grow();
    }

    /// The value to key for an angle: the same angle as `value` (a whole number of turns apart) that
    /// is closest to what the track has at `t`, so a key from 170 to -170 degrees is a 20 degree
    /// move the short way round, not 340 the long way. Other properties are returned as they are.
    pub fn unwrapped(&self, path: &str, t: f64, value: f64) -> f64 {
        if !(path.ends_with("/yaw") || path.ends_with("/azimuth")) {
            return value;
        }
        match self.track(path).and_then(|tr| tr.value_at(t)) {
            Some(reference) => value + 360.0 * ((reference - value) / 360.0).round(),
            None => value,
        }
    }

    /// A constant-speed turn: `turns` full turns (negative = the other way, 0.5 = a half turn) of an
    /// angle property, between `from` and `to` seconds, from `start` degrees. Two keys with a linear
    /// move, so any number of turns is one number to type; edit the keys to ease it.
    pub fn spin(&mut self, path: &str, start: f64, turns: f64, from: f64, to: f64) -> Result<(), String> {
        if !(turns.is_finite() && start.is_finite() && from.is_finite() && to.is_finite()) {
            return Err("the turn needs numbers".into());
        }
        if to <= from {
            return Err("the turn must end after it starts".into());
        }
        if turns == 0.0 {
            return Err("zero turns".into());
        }
        self.set_key(path, from, start, Easing::Linear);
        self.set_key(path, to, start + 360.0 * turns, Easing::Linear);
        Ok(())
    }

    /// Removes the key at `t` (an empty track goes with it). Returns whether there was one.
    pub fn remove_key(&mut self, path: &str, t: f64) -> bool {
        let Some(i) = self.tracks.iter().position(|x| x.path == path) else { return false };
        let before = self.tracks[i].keys.len();
        self.tracks[i].keys.retain(|k| (k.t - t).abs() >= SAME_TIME);
        let removed = self.tracks[i].keys.len() != before;
        if self.tracks[i].keys.is_empty() {
            self.tracks.remove(i);
        }
        removed
    }

    /// Moves the key at `from` to `to` (replacing one already there). Returns whether it moved.
    pub fn move_key(&mut self, path: &str, from: f64, to: f64) -> bool {
        let Some(track) = self.tracks.iter_mut().find(|x| x.path == path) else { return false };
        let Some(j) = track.keys.iter().position(|k| (k.t - from).abs() < SAME_TIME) else { return false };
        let key = track.keys.remove(j);
        let to = to.max(0.0);
        track.keys.retain(|k| (k.t - to).abs() >= SAME_TIME);
        track.keys.push(Key { t: to, ..key });
        track.keys.sort_by(|a, b| a.t.total_cmp(&b.t));
        self.grow();
        true
    }

    pub fn remove_track(&mut self, path: &str) {
        self.tracks.retain(|t| t.path != path);
    }

    /// Cuts to a shooting camera from `t` on (replacing a cut at the same time).
    pub fn set_cut(&mut self, t: f64, camera: &str) {
        let t = t.max(0.0);
        let transition = self.cuts.iter().find(|c| (c.t - t).abs() < SAME_TIME).and_then(|c| c.transition.clone());
        self.cuts.retain(|c| (c.t - t).abs() >= SAME_TIME);
        self.cuts.push(Cut { t, camera: camera.to_string(), transition });
        self.cuts.sort_by(|a, b| a.t.total_cmp(&b.t));
        self.grow();
    }

    /// Moves the cut at `from` to `to` (replacing one already there). Returns whether there was one at `from`.
    pub fn move_cut(&mut self, from: f64, to: f64) -> bool {
        let Some(cut) = self.cuts.iter().find(|c| (c.t - from).abs() < SAME_TIME).cloned() else { return false };
        let to = to.max(0.0);
        self.cuts.retain(|c| (c.t - from).abs() >= SAME_TIME && (c.t - to).abs() >= SAME_TIME);
        self.cuts.push(Cut { t: to, camera: cut.camera, transition: cut.transition });
        self.cuts.sort_by(|a, b| a.t.total_cmp(&b.t));
        self.grow();
        true
    }

    /// Makes the cut at `t` look through `camera`. Returns whether there was a cut there.
    pub fn set_cut_camera(&mut self, t: f64, camera: &str) -> bool {
        match self.cuts.iter_mut().find(|c| (c.t - t).abs() < SAME_TIME) {
            Some(c) => {
                c.camera = camera.to_string();
                true
            }
            None => false,
        }
    }

    pub fn remove_cut(&mut self, t: f64) {
        self.cuts.retain(|c| (c.t - t).abs() >= SAME_TIME);
    }

    /// The shooting camera in charge at `t`.
    pub fn camera_at(&self, t: f64) -> Option<&str> {
        self.cuts.iter().rev().find(|c| c.t <= t + SAME_TIME).map(|c| c.camera.as_str())
    }

    /// Gives the cut at `t` a transition (or takes it away). Returns whether there was a cut there.
    pub fn set_transition(&mut self, t: f64, transition: Option<Transition>) -> bool {
        match self.cuts.iter_mut().find(|c| (c.t - t).abs() < SAME_TIME) {
            Some(c) => {
                c.transition = transition;
                true
            }
            None => false,
        }
    }

    /// The transition under way at `t`, if one is (the first cut has nothing to come from). Where two overlap, the later cut wins.
    pub fn transition_at(&self, t: f64) -> Option<CutMix<'_>> {
        self.cuts.windows(2).rev().find_map(|pair| {
            let tr = pair[1].transition.as_ref()?;
            let (start, end) = tr.window(pair[1].t);
            (t >= start && t < end).then(|| CutMix { from: &pair[0].camera, to: &pair[1].camera, progress: tr.easing.at((t - start) / (end - start)).clamp(0.0, 1.0), transition: tr })
        })
    }

    /// Makes `dest` follow `source` (`dest = source * scale + offset`). A property has one link.
    pub fn link(&mut self, dest: &str, source: &str, scale: f64, offset: f64) -> Result<(), String> {
        if dest == source {
            return Err("a property cannot follow itself".into());
        }
        // A cycle (a follows b, b follows a) would depend on the order links are listed in.
        let mut at = source;
        for _ in 0..=self.links.len() {
            match self.links.iter().find(|l| l.dest == at) {
                Some(l) if l.source == dest => return Err(format!("{dest} and {source} would follow each other")),
                Some(l) => at = &l.source,
                None => break,
            }
        }
        self.links.retain(|l| l.dest != dest);
        self.links.push(Link { dest: dest.to_string(), source: source.to_string(), scale, offset });
        Ok(())
    }

    pub fn unlink(&mut self, dest: &str) {
        self.links.retain(|l| l.dest != dest);
    }

    /// The value every track has at `t`.
    pub fn sample(&self, t: f64) -> Vec<(&str, f64)> {
        self.tracks.iter().filter_map(|tr| tr.value_at(t).map(|v| (tr.path.as_str(), v))).collect()
    }

    /// Writes the state at `t` into `scene`: tracks first, then links (in an order where a source is
    /// settled before what follows it).
    /// Is the animation of `path` switched off, because of its object?
    pub fn is_muted(&self, path: &str) -> bool {
        self.muted.iter().any(|m| path == m || path.strip_prefix(m.as_str()).is_some_and(|rest| rest.starts_with('/')))
    }

    /// The object a position or orbit path belongs to, and whether it is an orbit path (`cameras/cam1/orbit/yaw`).
    fn motion_path(path: &str) -> Option<(&str, bool)> {
        let (rest, last) = path.rsplit_once('/')?;
        let _ = last;
        let (object, family) = rest.rsplit_once('/')?;
        match family {
            "orbit" => Some((object, true)),
            "position" => Some((object, false)),
            _ => None,
        }
    }

    /// Is `object` (`cameras/cam1`, `lights/key`) moved by orbit rather than by position?
    pub fn is_orbit(&self, object: &str) -> bool {
        if let Some(&o) = self.motion.get(object) {
            return o;
        }
        let has = |family: &str| self.tracks.iter().any(|t| t.path.strip_prefix(object).and_then(|r| r.strip_prefix('/')).is_some_and(|r| r.starts_with(family)));
        if has("position/") {
            return false;
        }
        // no keys yet: the position moves in a straight line between two keys, like a travelling; the arc about the
        // target is something to ask for (or what keys on `orbit/` already say)
        has("orbit/")
    }

    /// The times of the keys of `object` that play: those of the family it does not move by (the orbit of a camera
    /// on a straight position, or the reverse) are not counted, so the summary line of an object shows what the
    /// rows below show.
    pub fn active_key_times(&self, object: &str) -> Vec<f64> {
        let prefix = format!("{object}/");
        let mut times: Vec<f64> = self.tracks.iter().filter(|t| t.path.starts_with(&prefix) && !self.is_inactive_motion(&t.path)).flat_map(|t| t.keys.iter().map(|k| k.t)).collect();
        times.sort_by(f64::total_cmp);
        times.dedup_by(|a, b| (*a - *b).abs() < SAME_TIME);
        times
    }

    /// Is `path` in the family of tracks that its object does not use (the position of an orbiting camera, or the orbit of
    /// another)? Such a path is neither shown nor played.
    pub fn is_inactive_motion(&self, path: &str) -> bool {
        Self::motion_path(path).is_some_and(|(object, orbit)| self.is_orbit(object) != orbit)
    }

    /// Changes how `object` is moved, converting its keys: at every time where the old family has a key, the position the
    /// object has is read (through `scene`, the old mode playing) and keyed in the other family, with the same easing; the
    /// old keys, and the links and formulas that wrote to them, go. Yaw is unwrapped so that it keeps turning the same way.
    /// Between two keys the movement differs (a straight line, or an arc). Returns whether anything changed.
    pub fn set_orbit_mode(&mut self, object: &str, orbit: bool, scene: &mut dyn Animatable) -> bool {
        if self.is_orbit(object) == orbit {
            return false;
        }
        let (old, new) = if orbit { ("position", "orbit") } else { ("orbit", "position") };
        let old_prefix = format!("{object}/{old}/");
        let mut times: Vec<(f64, Easing)> = Vec::new();
        for tr in self.tracks.iter().filter(|t| t.path.starts_with(&old_prefix)) {
            for k in &tr.keys {
                if !times.iter().any(|(t, _)| (t - k.t).abs() < SAME_TIME) {
                    times.push((k.t, k.easing));
                }
            }
        }
        times.sort_by(|a, b| a.0.total_cmp(&b.0));
        let names: [&str; 3] = if orbit { ["yaw", "pitch", "distance"] } else { ["0", "1", "2"] };
        let mut baked: Vec<(f64, Easing, [f64; 3])> = Vec::new();
        for (t, e) in &times {
            self.apply(*t, scene);
            let mut v = [0.0; 3];
            for (i, n) in names.iter().enumerate() {
                v[i] = scene.get(&format!("{object}/{new}/{n}")).unwrap_or(0.0);
            }
            if orbit {
                if let Some((_, _, prev)) = baked.last() {
                    v[0] += ((prev[0] - v[0]) / 360.0).round() * 360.0;
                }
            }
            baked.push((*t, *e, v));
        }
        self.tracks.retain(|t| !t.path.starts_with(&old_prefix));
        self.links.retain(|l| !l.dest.starts_with(&old_prefix));
        self.formulas.retain(|f| !f.dest.starts_with(&old_prefix));
        self.motion.insert(object.to_string(), orbit);
        for (t, e, v) in baked {
            for (i, n) in names.iter().enumerate() {
                self.set_key(&format!("{object}/{new}/{n}"), t, v[i], e);
            }
        }
        true
    }

    /// Softens the turn of the gaze of every camera at time `t`: the direction each looks in is averaged (a Hann window,
    /// `window` seconds either side) from the animation as it plays around `t`, and the aim of the camera put on that
    /// direction at its own distance. A camera that keeps looking at a point while it travels past it turns half a
    /// round in a few frames at the crossing (the nearer it passes, the faster); the average spreads that pivot over
    /// the window and leaves a steady movement exactly as it was. It depends on `t` alone, so it is the same when
    /// playing, scrubbing to the same time or rendering. The eye, the lens and the keys are untouched; only the
    /// camera's aim is moved, so this is for showing and rendering, not for editing.
    pub fn soften_gaze(&self, t: f64, window: f64, cameras: &mut [tessera_stage::ShotCamera]) {
        const HALF: usize = 8; // samples either side of `t`
        if window <= 0.0 || cameras.is_empty() || self.tracks.is_empty() {
            return;
        }
        let mut stage = match tessera_stage::preset("plateau") {
            Some(s) => s,
            None => return,
        };
        let mut scratch: Vec<tessera_stage::ShotCamera> = cameras.to_vec();
        let mut extras = crate::props::Extras::default();
        // per camera: the gaze of every sample as (yaw, pitch)
        let mut yaws: Vec<Vec<f64>> = vec![vec![0.0; 2 * HALF + 1]; cameras.len()];
        let mut pitches = yaws.clone();
        let mut lens_at_t = vec![0.0f64; cameras.len()];
        let mut centre: Vec<tessera_stage::ShotCamera> = Vec::new();
        let weights: Vec<f64> = (0..=2 * HALF).map(|k| 0.5 * (1.0 + (std::f64::consts::PI * (k as f64 - HALF as f64) / HALF as f64).cos())).collect();
        // the middle first (the exact pose at `t`: its eye and its length are kept), then the others
        for k in std::iter::once(HALF).chain((0..=2 * HALF).filter(|k| *k != HALF)) {
            let tau = (k as f64 - HALF as f64) / HALF as f64 * window;
            self.apply((t + tau).clamp(0.0, self.duration), &mut crate::props::SceneProps { stage: &mut stage, cameras: &mut scratch, extras: &mut extras });
            for (i, c) in scratch.iter().enumerate() {
                let d = [c.target[0] - c.position[0], c.target[1] - c.position[1], c.target[2] - c.position[2]];
                let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                yaws[i][k] = d[0].atan2(d[2]);
                pitches[i][k] = if len > 1e-12 { (d[1] / len).clamp(-1.0, 1.0).asin() } else { 0.0 };
                if k == HALF {
                    lens_at_t[i] = len;
                }
            }
            if k == HALF {
                centre = scratch.clone();
            }
        }
        let wrap = |a: f64| a - (a / std::f64::consts::TAU).round() * std::f64::consts::TAU;
        for (i, cam) in cameras.iter_mut().enumerate() {
            if lens_at_t[i] <= 1e-9 {
                continue;
            }
            // unwrap the yaw outwards from the middle, each sample near the one before it
            let y = &mut yaws[i];
            for k in (HALF + 1)..=2 * HALF {
                y[k] = y[k - 1] + wrap(y[k] - y[k - 1]);
            }
            for k in (0..HALF).rev() {
                y[k] = y[k + 1] + wrap(y[k] - y[k + 1]);
            }
            let total: f64 = weights.iter().sum();
            let yaw = y.iter().zip(&weights).map(|(a, w)| a * w).sum::<f64>() / total;
            let pitch = pitches[i].iter().zip(&weights).map(|(a, w)| a * w).sum::<f64>() / total;
            let dir = [pitch.cos() * yaw.sin(), pitch.sin(), pitch.cos() * yaw.cos()];
            let eye = centre[i].position;
            cam.target = [eye[0] + dir[0] * lens_at_t[i], eye[1] + dir[1] * lens_at_t[i], eye[2] + dir[2] * lens_at_t[i]];
        }
    }

    pub fn apply(&self, t: f64, scene: &mut dyn Animatable) -> Sampled {
        let mut out = Sampled::default();
        // An orbit is a turn about the target, so it is written last: whichever track was keyed
        // first, the position is then built about the target of this very instant, not the
        // previous one (which sent the eye astray when the aim moves, above all after a seek).
        let (orbits, others): (Vec<_>, Vec<_>) = self.sample(t).into_iter().partition(|(path, _)| Self::motion_path(path).is_some_and(|(_, orbit)| orbit));
        for (path, v) in others.into_iter().chain(orbits) {
            if self.is_muted(path) || self.is_inactive_motion(path) {
                continue;
            }
            if scene.set(path, v) {
                out.written += 1;
            }
        }
        // Links in dependency order: repeatedly take those whose source is not itself a pending dest.
        let mut pending: Vec<&Link> = self.links.iter().collect();
        while !pending.is_empty() {
            let ready = pending.iter().position(|l| !pending.iter().any(|o| o.dest == l.source)).unwrap_or(0);
            let l = pending.remove(ready);
            if self.is_muted(&l.dest) || self.is_inactive_motion(&l.dest) {
                continue;
            }
            if let Some(v) = scene.get(&l.source) {
                if scene.set(&l.dest, v * l.scale + l.offset) {
                    out.written += 1;
                }
            }
        }
        self.apply_formulas(t, scene, &mut out);
        out.camera = self.camera_at(t).map(str::to_string);
        out
    }

    /// The formula that drives `dest`, if any.
    pub fn formula_of(&self, dest: &str) -> Option<&str> {
        self.formulas.iter().find(|f| f.dest == dest).map(|f| f.source.as_str())
    }

    /// Makes `dest` follow the expression `source` (an empty text removes it). Refused, with a
    /// message, when the expression does not parse, reads its own destination, or closes a loop
    /// through the other formulas and links.
    pub fn set_formula(&mut self, dest: &str, source: &str) -> Result<(), String> {
        if source.trim().is_empty() {
            self.formulas.retain(|f| f.dest != dest);
            return Ok(());
        }
        let expr = parse_cached(source)?;
        for read in expr.reads() {
            if read == dest || self.depends_on(read, dest, 0) {
                return Err(format!("{dest} would depend on itself through {read}"));
            }
        }
        match self.formulas.iter_mut().find(|f| f.dest == dest) {
            Some(f) => f.source = source.to_string(),
            None => self.formulas.push(Formula { dest: dest.to_string(), source: source.to_string() }),
        }
        Ok(())
    }

    /// Does `path` depend, through formulas and links, on `target`?
    fn depends_on(&self, path: &str, target: &str, depth: usize) -> bool {
        if depth > 64 {
            return true;
        }
        let mut sources: Vec<String> = self.links.iter().filter(|l| l.dest == path).map(|l| l.source.clone()).collect();
        if let Some(f) = self.formulas.iter().find(|f| f.dest == path) {
            if let Ok(e) = parse_cached(&f.source) {
                sources.extend(e.reads().iter().cloned());
            }
        }
        sources.iter().any(|s| s == target || self.depends_on(s, target, depth + 1))
    }

    fn apply_formulas(&self, t: f64, scene: &mut dyn Animatable, out: &mut Sampled) {
        let dt = 1.0 / self.fps.max(1.0);
        let mut pending: Vec<(&Formula, Result<std::rc::Rc<Expr>, String>)> = self.formulas.iter().map(|f| (f, parse_cached(&f.source))).collect();
        while !pending.is_empty() {
            // one whose reads are not the destination of another pending formula
            let ready = pending.iter().position(|(_, e)| match e {
                Ok(e) => !e.reads().iter().any(|r| pending.iter().any(|(o, _)| &o.dest == r)),
                Err(_) => true,
            });
            let Some(k) = ready else {
                for (f, _) in &pending {
                    out.errors.push((f.dest.clone(), "the formulas depend on each other in a loop".into()));
                }
                return;
            };
            let (f, expr) = pending.remove(k);
            if self.is_muted(&f.dest) {
                continue;
            }
            let result = expr.and_then(|e| {
                let values: std::collections::HashMap<String, f64> = e.reads().iter().filter_map(|r| scene.get(r).map(|v| (r.clone(), v))).collect();
                e.eval(t, dt, &values)
            });
            match result {
                Ok(v) if scene.set(&f.dest, v) => out.written += 1,
                Ok(_) => out.errors.push((f.dest.clone(), format!("no parameter {}", f.dest))),
                Err(e) => out.errors.push((f.dest.clone(), e)),
            }
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Result<Timeline, String> {
        let mut tl: Timeline = serde_json::from_str(text).map_err(|e| e.to_string())?;
        tl.normalize()?;
        Ok(tl)
    }

    /// Checks a timeline read from a file and puts it in order: keys and cuts sorted by time, a
    /// duration long enough for all of them. Every reader of a timeline goes through here.
    pub fn normalize(&mut self) -> Result<(), String> {
        let tl = self;
        if !(tl.fps.is_finite() && tl.fps >= 1.0 && tl.fps <= 240.0) {
            return Err(format!("fps must be between 1 and 240, not {}", tl.fps));
        }
        if !tl.duration.is_finite() || tl.duration <= 0.0 {
            return Err("duration must be positive".into());
        }
        for t in &mut tl.tracks {
            if t.keys.iter().any(|k| !k.t.is_finite() || !k.value.is_finite()) {
                return Err(format!("track {} has a key that is not a number", t.path));
            }
            t.keys.sort_by(|a, b| a.t.total_cmp(&b.t));
        }
        tl.cuts.sort_by(|a, b| a.t.total_cmp(&b.t));
        tl.grow();
        Ok(())
    }
}

#[cfg(test)]
mod tests;

// The examples of the README and of docs/ are compiled and run with the tests.
#[cfg(doctest)]
mod guides {
    #[doc = include_str!("../README.md")]
    pub struct Readme;
    #[doc = include_str!("../../../README.md")]
    pub struct RootReadme;
    #[doc = include_str!("../../../docs/ANIMATION.md")]
    pub struct Animation;
}
