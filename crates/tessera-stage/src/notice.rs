//! Building-instruction settings as plain data: per-step camera, arrows, highlight, callout and
//! the page layout. What each step *adds* comes from `tessera_core::notice`; this only holds what
//! the author decides. No GPU and no UI; serialisable so it can be saved with a project.

use serde::{Deserialize, Serialize};

/// An arrow (or dotted guide) drawn in the step picture, in world units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Arrow {
    pub from: [f64; 3],
    pub to: [f64; 3],
    /// Dotted guide line instead of a solid arrow.
    pub dashed: bool,
}

/// Where the step picture is taken from, as an orbit around `target`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StepView {
    pub target: [f64; 3],
    pub distance: f64,
    /// Radians, `yaw` around +Y, `pitch` above the horizon (same convention as `ShotCamera::orbit`).
    pub yaw: f64,
    pub pitch: f64,
}

/// Which way the step picture looks, without its framing (which stays automatic, so the same
/// orientation can be given to every step of a chapter whatever it holds).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Orientation {
    /// Radians around +Y.
    pub yaw: f64,
    /// Radians above the horizon.
    pub pitch: f64,
}

impl Orientation {
    /// The view a step has when the author has not turned it: 35 degrees round, 25 degrees up.
    pub const DEFAULT: Orientation = Orientation { yaw: 0.610_865_238_198_015_3, pitch: 0.436_332_312_998_582_4 };

    /// This orientation after the user dragged by (`dx`, `dy`) pixels: turned round, tilted, kept short of the poles.
    pub fn dragged(self, dx: f64, dy: f64) -> Orientation {
        let limit = 85f64.to_radians();
        Orientation { yaw: (self.yaw - dx * 0.01).rem_euclid(std::f64::consts::TAU), pitch: (self.pitch + dy * 0.01).clamp(-limit, limit) }
    }

    /// The turn from `other` to `self` about the vertical axis, in degrees, between -180 and 180.
    pub fn turn_from(self, other: Orientation) -> f64 {
        let d = (self.yaw - other.yaw).to_degrees().rem_euclid(360.0);
        if d > 180.0 { d - 360.0 } else { d }
    }
}

/// The steps an action reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Only the step on screen.
    Step,
    /// The steps after it, to the end of its chapter.
    Following,
    /// Every step of its chapter.
    Chapter,
}

/// The steps (1-based, both ends included) `scope` reaches from `step`, in a chapter that runs over
/// `chapter` (first, last) steps, or in the whole notice of `total` steps when there are no chapters.
pub fn scope_steps(scope: Scope, step: u32, chapter: Option<(u32, u32)>, total: u32) -> std::ops::RangeInclusive<u32> {
    let (first, last) = chapter.unwrap_or((1, total.max(1)));
    match scope {
        Scope::Step => step..=step,
        Scope::Following => step.min(last) + 1..=last,
        Scope::Chapter => first..=last,
    }
}

/// The author's choices for one build step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepSpec {
    /// 1-based, as in `tessera_core::model::PartInstance::step`.
    pub step: u32,
    /// `None` = follow the 3D view ("aligned on the 3D").
    pub view: Option<StepView>,
    /// Which way the picture looks (`None`: [`Orientation::DEFAULT`]); the framing is automatic.
    #[serde(default)]
    pub orientation: Option<Orientation>,
    /// Draw the callout box of the parts added by this step.
    pub callout: bool,
    /// Parts (ids) drawn with a highlight on top of the added colour.
    pub highlight: Vec<u32>,
    pub arrows: Vec<Arrow>,
    /// No arrow on this step, not even the automatic ones (`layout.auto_arrows`).
    #[serde(default)]
    pub no_arrows: bool,
    /// Sub-assembly multiplier shown as "xN" (`None` or 1 = none).
    pub multiplier: Option<u32>,
}

impl StepSpec {
    pub fn new(step: u32) -> StepSpec {
        StepSpec { step, view: None, orientation: None, callout: true, highlight: vec![], arrows: vec![], no_arrows: false, multiplier: None }
    }
}

/// Page layout and look.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoticeLayout {
    /// Steps per page.
    pub steps_per_page: u32,
    /// Opacity of the parts placed in earlier steps (0.3 by default), 0..=1.
    pub fade: f32,
    /// References per page of the parts list (a 4x3 grid = 12).
    pub parts_per_page: u32,
    /// A parts list at the end of the notice.
    #[serde(default = "yes")]
    pub parts_list: bool,
    /// The parts list as a compact table (picture, number, name, quantity), one row per reference, instead of a grid.
    #[serde(default)]
    pub parts_table: bool,
    /// Rows per page of the table: the density of the list.
    #[serde(default = "default_parts_rows")]
    pub parts_rows: u32,
    /// Columns of the table: 0 = automatic (2 on a portrait page, 3 on a landscape one), else 1 to 3.
    #[serde(default)]
    pub parts_columns: u32,
    /// Page size in pixels for PNG export.
    pub page_size: [u32; 2],
    /// Frame each picture on what is built so far (the model grows from page to page and always
    /// fills the picture), instead of on the finished model for every step.
    #[serde(default = "yes")]
    pub fit_step: bool,
    /// An arrow on each step that has none, pointing at the parts it adds.
    #[serde(default = "yes")]
    pub auto_arrows: bool,
    /// Landscape pages: `page_size` stays the portrait size and is swapped by [`NoticeLayout::size`].
    #[serde(default)]
    pub landscape: bool,
    /// The margin of the pages laid out by hand, in millimetres: what "align to the margins" and "fill the margins" use.
    #[serde(default = "default_margin_mm")]
    pub margin_mm: f32,
    /// The columns of the layout grid of the pages laid out by hand (the rows have the same pitch).
    #[serde(default = "default_grid_columns")]
    pub grid_columns: u32,
    /// The space between the grid's columns and rows, in millimetres.
    #[serde(default = "default_gutter_mm")]
    pub gutter_mm: f32,
    /// The printing safe zone, in millimetres from the paper's edge: nothing important is placed in it.
    #[serde(default = "default_safe_mm")]
    pub safe_mm: f32,
    /// Group the steps into chapters (the blocks of the model) and print the chapter on each page.
    #[serde(default = "yes")]
    pub chapters: bool,
    /// A block of fewer steps than this is not a chapter of its own (see `tessera_core::notice::chapters`).
    #[serde(default = "default_min_chapter_steps")]
    pub min_chapter_steps: u32,
    /// Under the picture, a bar at real size (1:1) for each long, thin part the step adds, to tell
    /// which one to pick (axles, beams...).
    #[serde(default = "yes")]
    pub scale_bars: bool,
    /// A small credit line at the foot of every page: the logo, the name and the version.
    #[serde(default = "yes")]
    pub banner: bool,
    /// Draw only the block of the chapter (its sub-assembly), not the rest of the model: fewer parts,
    /// bigger pictures.
    #[serde(default = "yes")]
    pub block_only: bool,
    /// A cover page: the finished model.
    #[serde(default = "yes")]
    pub cover: bool,
    /// An opening page at the start of each chapter: the whole model in outline, the chapter's block in colour.
    #[serde(default = "yes")]
    pub chapter_pages: bool,
    /// A table of contents after the cover, on a single page however many chapters there are.
    #[serde(default = "yes")]
    pub contents: bool,
    /// A credits page at the end: the model, the notice and the authors of the parts.
    #[serde(default = "yes")]
    pub credits: bool,
    /// A red arrow wound round the model in the picture when the view turned since the step before.
    #[serde(default = "yes")]
    pub wrap_arrow: bool,
    /// How a page is cut in two: two steps to a page, or a sub-assembly and its place on the model.
    #[serde(default)]
    pub split: PageSplit,
    /// At the end of a chapter, show its sub-assembly put on the model, beside the chapter's last step.
    #[serde(default = "yes")]
    pub attach: bool,
    /// The share of that page the last step takes.
    #[serde(default)]
    pub attach_share: AttachShare,
}

/// Which way a page is cut in two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PageSplit {
    /// One above the other on a portrait page, side by side on a landscape one.
    #[default]
    Auto,
    /// One above the other.
    Stacked,
    /// Side by side.
    Side,
    /// A grid, for three or four steps.
    Grid,
}

/// What the author set for one page, in place of the general settings (`None`: follow them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PageChoice {
    /// Steps on the page that begins at this step.
    #[serde(default)]
    pub steps: Option<u32>,
    /// How that page is cut.
    #[serde(default)]
    pub split: Option<PageSplit>,
    /// On a chapter's last step: show its sub-assembly put on the model.
    #[serde(default)]
    pub attach: Option<bool>,
    #[serde(default)]
    pub attach_share: Option<AttachShare>,
}

/// The share of an attach page given to the last step; the picture on the model has the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AttachShare {
    #[default]
    Third,
    Half,
}

impl AttachShare {
    pub fn ratio(self) -> f32 {
        match self {
            AttachShare::Third => 1.0 / 3.0,
            AttachShare::Half => 0.5,
        }
    }
}

fn yes() -> bool {
    true
}

fn default_min_chapter_steps() -> u32 {
    4
}

/// A4's width: what `page_size[0]` pixels stand for, to put things at real size on the page.
pub const PAGE_WIDTH_MM: f32 = 210.0;

impl NoticeLayout {
    /// Pixels per millimetre of paper: a bar drawn this many pixels per mm is at real size.
    pub fn px_per_mm(&self) -> f32 {
        self.page_size[0] as f32 / PAGE_WIDTH_MM
    }

    /// The page size in millimetres: A4, turned when `landscape`.
    pub fn size_mm(&self) -> [f32; 2] {
        let [w, h] = self.size();
        let k = 1.0 / self.px_per_mm();
        [w as f32 * k, h as f32 * k]
    }

    /// The page size in pixels as drawn: `page_size`, width and height swapped when `landscape`.
    pub fn size(&self) -> [u32; 2] {
        let [w, h] = self.page_size;
        if self.landscape { [h, w] } else { [w, h] }
    }
}

fn default_margin_mm() -> f32 {
    8.0
}

fn default_grid_columns() -> u32 {
    12
}

fn default_gutter_mm() -> f32 {
    4.0
}

fn default_safe_mm() -> f32 {
    5.0
}

fn default_parts_rows() -> u32 {
    36
}

impl NoticeLayout {
    /// References on a page of the parts list: the grid's cells or the table's rows.
    pub fn parts_on_page(&self) -> usize {
        if self.parts_table { (self.parts_rows.max(1) * self.table_columns()) as usize } else { self.parts_per_page.max(1) as usize }
    }

    /// The columns the parts table has on this page: the author's, or 2 (portrait) / 3 (landscape).
    pub fn table_columns(&self) -> u32 {
        match self.parts_columns {
            0 => if self.landscape { 3 } else { 2 },
            n => n.min(3),
        }
    }
}

impl Default for NoticeLayout {
    fn default() -> Self {
        NoticeLayout { steps_per_page: 1, fade: 0.3, parts_per_page: 12, parts_list: true, parts_table: false, parts_rows: default_parts_rows(), parts_columns: 0, page_size: [1240, 1754], fit_step: true, auto_arrows: true, landscape: false, margin_mm: default_margin_mm(), safe_mm: default_safe_mm(), grid_columns: default_grid_columns(), gutter_mm: default_gutter_mm(), chapters: true, min_chapter_steps: default_min_chapter_steps(), scale_bars: true, banner: true, block_only: true, cover: true, chapter_pages: true, contents: true, credits: true, wrap_arrow: true, split: PageSplit::Auto, attach: true, attach_share: AttachShare::Third }
    }
}

/// How the cover's model is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CoverStyle {
    /// The colours of the parts, with their edge lines.
    #[default]
    Color,
    /// The colours, without edge lines.
    NoEdges,
    /// Every part in the same light grey, like a clay model.
    Clay,
    /// A see-through outline: only the edge lines and a faint tint.
    Ghost,
}

impl CoverStyle {
    /// The styles to choose from (the edge lines have their own switches; `NoEdges` is what older files say).
    pub const ALL: [CoverStyle; 3] = [CoverStyle::Color, CoverStyle::Clay, CoverStyle::Ghost];
}

/// Where words are missing in some language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingPlace {
    /// A text block of a custom page (page id, block id).
    Block { page: u32, block: u32 },
    /// The free text under the page that begins at a step.
    Note { step: u32 },
}

/// Words written in some languages and missing in `langs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingWords {
    pub place: MissingPlace,
    pub langs: Vec<String>,
}

/// How the cover is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CoverLayout {
    /// The picture in a frame, the words round it.
    #[default]
    Framed,
    /// The picture (and its setting) covers the page under the band; the words sit on cards over it.
    Full,
}

/// The whole notice of a model.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Notice {
    pub layout: NoticeLayout,
    /// Sparse: a step without an entry uses the defaults.
    pub steps: Vec<StepSpec>,
    /// Titles the author gave to chapters, by the chapter's first step; a chapter without one is
    /// called after its block.
    #[serde(default)]
    pub chapter_titles: std::collections::BTreeMap<u32, String>,
    /// The first steps of the chapters when the author chose them; `None`: the chapters follow the model's blocks.
    #[serde(default)]
    pub chapter_starts: Option<Vec<u32>>,
    /// The way the cover's model is looked at (`None`: the default view).
    #[serde(default)]
    pub cover_orientation: Option<Orientation>,
    /// How the cover's model is drawn.
    #[serde(default)]
    pub cover_style: CoverStyle,
    /// The cover's model is drawn without its edge lines (`CoverStyle::NoEdges` of older files does the same).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cover_hide_edges: bool,
    /// The cover's model is drawn without its conditional lines (the soft edges of curves).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cover_hide_conditional: bool,
    /// How the cover is laid out.
    #[serde(default)]
    pub cover_layout: CoverLayout,
    /// The staging (a preset of `presets::PRESET_NAMES`: sky, ground, lights) behind the cover's model; `None`: the plain paper.
    #[serde(default)]
    pub cover_stage: Option<String>,
    /// The way each chapter's opening page looks at the model, by the chapter's first step.
    #[serde(default)]
    pub chapter_orientations: std::collections::BTreeMap<u32, Orientation>,
    /// The way the sub-assembly put on the model is looked at, by the chapter's last step (none: as that step).
    #[serde(default)]
    pub mount_orientations: std::collections::BTreeMap<u32, Orientation>,
    /// The pages the author set by hand, by step (see [`PageChoice`]).
    #[serde(default)]
    pub pages: std::collections::BTreeMap<u32, PageChoice>,
    /// A free text under a page, by the step the page begins at, then by language code (`fr`, `en`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub notes: std::collections::BTreeMap<u32, std::collections::BTreeMap<String, String>>,
    /// The pages laid out by hand, in the order of their list (their place in the plan is each one's own).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom: Vec<crate::notice_custom::CustomPage>,
}

impl Notice {
    /// Whether the cover's model shows its edge lines.
    pub fn cover_edges(&self) -> bool {
        !self.cover_hide_edges && self.cover_style != CoverStyle::NoEdges
    }

    /// Whether the cover's model shows its conditional lines.
    pub fn cover_conditional(&self) -> bool {
        !self.cover_hide_conditional && self.cover_style != CoverStyle::NoEdges
    }

    /// Starts a new chapter at `step`. `now` are the chapters' first steps in effect now (the author's or the
    /// automatic ones): from here on the author's list is what counts.
    pub fn split_chapter_at(&mut self, step: u32, now: &[u32]) {
        let mut starts = self.chapter_starts.clone().unwrap_or_else(|| now.to_vec());
        if step > 1 && !starts.contains(&step) {
            starts.push(step);
            starts.sort_unstable();
        }
        self.chapter_starts = Some(starts);
    }

    /// Joins the chapter that starts at `first` to the one before it (the first chapter has none before it).
    pub fn merge_chapter_at(&mut self, first: u32, now: &[u32]) {
        let mut starts = self.chapter_starts.clone().unwrap_or_else(|| now.to_vec());
        if first > 1 {
            starts.retain(|&s| s != first);
            self.chapter_titles.remove(&first);
        }
        self.chapter_starts = Some(starts);
    }

    /// The chapters follow the model's blocks again; the titles the author gave to chapters that no longer
    /// start where they did are dropped.
    pub fn reset_chapters(&mut self) {
        self.chapter_starts = None;
    }

    /// What was set at `step`.
    pub fn choice(&self, step: u32) -> PageChoice {
        self.pages.get(&step).copied().unwrap_or_default()
    }

    /// Changes what is set at `step`; an entry with nothing left in it is dropped.
    pub fn choose(&mut self, step: u32, change: impl FnOnce(&mut PageChoice)) {
        let mut c = self.choice(step);
        change(&mut c);
        if c == PageChoice::default() {
            self.pages.remove(&step);
        } else {
            self.pages.insert(step, c);
        }
    }

    /// Whether the halves of the page beginning at `step` are side by side.
    pub fn side_at(&self, step: u32) -> bool {
        match self.choice(step).split.unwrap_or(self.layout.split) {
            PageSplit::Auto | PageSplit::Grid => self.layout.landscape,
            PageSplit::Stacked => false,
            PageSplit::Side => true,
        }
    }

    /// Whether the page beginning at `step` is a grid (three or four steps).
    pub fn grid_at(&self, step: u32) -> bool {
        self.choice(step).split == Some(PageSplit::Grid)
    }

    /// Whether the chapter ending at `step` shows its sub-assembly put on the model.
    pub fn attach_at(&self, step: u32) -> bool {
        self.choice(step).attach.unwrap_or(self.layout.attach)
    }

    /// The share of that page the step takes.
    pub fn share_at(&self, step: u32) -> AttachShare {
        self.choice(step).attach_share.unwrap_or(self.layout.attach_share)
    }

    /// The spec of `step` (the defaults when the author has not touched it).
    pub fn spec(&self, step: u32) -> StepSpec {
        self.steps.iter().find(|s| s.step == step).cloned().unwrap_or_else(|| StepSpec::new(step))
    }

    /// Mutable access, creating the entry on first use.
    pub fn spec_mut(&mut self, step: u32) -> &mut StepSpec {
        if let Some(i) = self.steps.iter().position(|s| s.step == step) {
            return &mut self.steps[i];
        }
        self.steps.push(StepSpec::new(step));
        self.steps.sort_by_key(|s| s.step);
        let i = self.steps.iter().position(|s| s.step == step).unwrap();
        &mut self.steps[i]
    }

    /// Drops the specs of steps that no longer exist (after steps were merged or removed).
    pub fn prune(&mut self, step_count: u32) {
        self.steps.retain(|s| s.step >= 1 && s.step <= step_count);
        self.notes.retain(|&s, _| s >= 1 && s <= step_count);
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("notice serialises")
    }

    pub fn from_json(s: &str) -> Result<Notice, String> {
        serde_json::from_str(s).map_err(|e| e.to_string())
    }

    /// The text under the page that begins at `step`, in `lang`; a language without one takes the first written.
    pub fn note_at(&self, step: u32, lang: &str) -> Option<&str> {
        let by = self.notes.get(&step)?;
        by.get(lang).or_else(|| by.values().find(|t| !t.trim().is_empty())).map(String::as_str).filter(|t| !t.trim().is_empty())
    }

    /// The words written in some of `langs` and missing in the others: the text blocks of the custom pages and the
    /// free texts under the pages. A text written in no language at all is not listed (it is empty, not untranslated).
    pub fn missing_words(&self, langs: &[&str]) -> Vec<MissingWords> {
        let missing = |by: &dyn Fn(&str) -> bool| -> Vec<String> {
            let any = langs.iter().any(|l| by(l));
            if any { langs.iter().filter(|l| !by(l)).map(|l| l.to_string()).collect() } else { Vec::new() }
        };
        let mut out = Vec::new();
        for page in &self.custom {
            for b in &page.blocks {
                if let crate::notice_custom::BlockKind::Text(t) = &b.kind {
                    let langs = missing(&|l| t.text.get(l).is_some_and(|s| !s.trim().is_empty()));
                    if !langs.is_empty() {
                        out.push(MissingWords { place: MissingPlace::Block { page: page.id, block: b.id }, langs });
                    }
                }
            }
        }
        for (step, by) in &self.notes {
            let langs = missing(&|l| by.get(l).is_some_and(|s| !s.trim().is_empty()));
            if !langs.is_empty() {
                out.push(MissingWords { place: MissingPlace::Note { step: *step }, langs });
            }
        }
        out
    }

    /// Writes the text under the page that begins at `step` in `lang`; an empty text removes it.
    pub fn set_note(&mut self, step: u32, lang: &str, text: &str) {
        let by = self.notes.entry(step).or_default();
        if text.is_empty() {
            by.remove(lang);
        } else {
            by.insert(lang.to_string(), text.to_string());
        }
        if by.is_empty() {
            self.notes.remove(&step);
        }
    }

    /// A new custom page at `place`; gives its index.
    pub fn add_custom(&mut self, name: &str, place: crate::notice_custom::CustomPlace) -> usize {
        let id = self.custom.iter().map(|p| p.id).max().map_or(1, |m| m + 1);
        self.custom.push(crate::notice_custom::CustomPage::new(id, name, place));
        self.custom.len() - 1
    }

    /// Faded opacity clamped to 0..=1.
    pub fn fade(&self) -> f32 {
        self.layout.fade.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landscape_swaps_the_page_size_and_old_json_stays_portrait() {
        let mut l = NoticeLayout::default();
        assert_eq!(l.size(), [1240, 1754]);
        l.landscape = true;
        assert_eq!(l.size(), [1754, 1240]);
        assert_eq!(l.page_size, [1240, 1754], "page_size stays the portrait base");
        // a layout saved before the field existed has no `landscape`: it must load as portrait
        let old = r#"{"steps_per_page":1,"fade":0.3,"parts_per_page":12,"page_size":[1240,1754]}"#;
        let l: NoticeLayout = serde_json::from_str(old).unwrap();
        assert!(!l.landscape);
        assert_eq!(l.size(), [1240, 1754]);
    }

    #[test]
    fn the_author_cuts_and_joins_chapters_and_can_go_back_to_the_automatic_ones() {
        let auto = [1, 10, 30];
        let mut n = Notice::default();
        assert_eq!(n.chapter_starts, None, "automatic until the author acts");
        // a cut inside a chapter: the automatic starts are kept, the new one added in order
        n.split_chapter_at(20, &auto);
        assert_eq!(n.chapter_starts, Some(vec![1, 10, 20, 30]));
        // a cut where there already is one, or at the very first step, changes nothing
        n.split_chapter_at(20, &auto);
        n.split_chapter_at(1, &auto);
        assert_eq!(n.chapter_starts, Some(vec![1, 10, 20, 30]));
        // a join removes the start (and the title the author gave it); the first chapter cannot be joined to anything
        n.chapter_titles.insert(20, "cabin".into());
        n.merge_chapter_at(20, &auto);
        assert_eq!(n.chapter_starts, Some(vec![1, 10, 30]));
        assert!(n.chapter_titles.is_empty());
        n.merge_chapter_at(1, &auto);
        assert_eq!(n.chapter_starts, Some(vec![1, 10, 30]));
        // the author's list wins over what the model says now
        n.split_chapter_at(5, &[1, 99]);
        assert_eq!(n.chapter_starts, Some(vec![1, 5, 10, 30]));
        n.reset_chapters();
        assert_eq!(n.chapter_starts, None);
        // saved files from before have no such field
        let old: Notice = serde_json::from_str(r#"{"layout":{"steps_per_page":1,"fade":0.3,"parts_per_page":12,"page_size":[1240,1754]},"steps":[]}"#).unwrap();
        assert_eq!(old.chapter_starts, None);
        assert!(old.layout.cover && old.layout.chapter_pages);
    }

    #[test]
    fn dragging_turns_the_view_and_stays_short_of_the_poles() {
        let o = Orientation::DEFAULT.dragged(100.0, 50.0);
        assert!((o.yaw - (Orientation::DEFAULT.yaw - 1.0).rem_euclid(std::f64::consts::TAU)).abs() < 1e-9);
        assert!((o.pitch - (Orientation::DEFAULT.pitch + 0.5)).abs() < 1e-9);
        // far up or down: kept at 85 degrees
        assert!((Orientation::DEFAULT.dragged(0.0, 1e6).pitch.to_degrees() - 85.0).abs() < 1e-9);
        assert!((Orientation::DEFAULT.dragged(0.0, -1e6).pitch.to_degrees() + 85.0).abs() < 1e-9);
        // yaw wraps round, never negative
        assert!(Orientation::DEFAULT.dragged(1e5, 0.0).yaw >= 0.0);
    }

    #[test]
    fn the_turn_between_two_orientations_is_the_short_way_in_degrees() {
        let at = |deg: f64| Orientation { yaw: deg.to_radians(), pitch: 0.4 };
        assert!((at(125.0).turn_from(at(35.0)) - 90.0).abs() < 1e-9);
        assert!((at(35.0).turn_from(at(125.0)) + 90.0).abs() < 1e-9);
        assert!((at(10.0).turn_from(at(350.0)) - 20.0).abs() < 1e-9, "through north, not the long way");
        assert_eq!(at(35.0).turn_from(at(35.0)), 0.0);
    }

    #[test]
    fn a_scope_reaches_the_step_the_following_ones_or_the_whole_chapter() {
        // a chapter over steps 10..=20, the reader on 14
        let ch = Some((10, 20));
        assert_eq!(scope_steps(Scope::Step, 14, ch, 100), 14..=14);
        assert_eq!(scope_steps(Scope::Following, 14, ch, 100), 15..=20, "the steps after, to the end of the chapter");
        assert_eq!(scope_steps(Scope::Chapter, 14, ch, 100), 10..=20);
        // on the last step of a chapter there is nothing after it
        assert!(scope_steps(Scope::Following, 20, ch, 100).is_empty());
        // without chapters: the whole notice
        assert_eq!(scope_steps(Scope::Chapter, 14, None, 100), 1..=100);
        assert_eq!(scope_steps(Scope::Following, 14, None, 100), 15..=100);
    }

    #[test]
    fn defaults_and_sparse_specs() {
        let mut n = Notice::default();
        assert_eq!(n.layout.fade, 0.3);
        assert_eq!(n.layout.parts_per_page, 12);
        assert_eq!(n.spec(3), StepSpec::new(3));
        n.spec_mut(3).multiplier = Some(2);
        n.spec_mut(1).callout = false;
        assert_eq!(n.steps.iter().map(|s| s.step).collect::<Vec<_>>(), vec![1, 3]);
        assert_eq!(n.spec(3).multiplier, Some(2));
        n.prune(2);
        assert_eq!(n.steps.len(), 1);
    }

    #[test]
    fn json_roundtrip() {
        let mut n = Notice::default();
        n.spec_mut(2).arrows.push(Arrow { from: [0.0, 0.0, 0.0], to: [0.0, -40.0, 0.0], dashed: true });
        n.spec_mut(2).view = Some(StepView { target: [1.0, 2.0, 3.0], distance: 400.0, yaw: 0.5, pitch: 0.4 });
        let back = Notice::from_json(&n.to_json()).unwrap();
        assert_eq!(back, n);
        assert!(Notice::from_json("nope").is_err());
    }

    #[test]
    fn fade_is_clamped() {
        let mut n = Notice::default();
        n.layout.fade = 2.0;
        assert_eq!(n.fade(), 1.0);
    }

    #[test]
    fn a_page_note_follows_its_language_and_falls_back_on_the_first_written() {
        let mut n = Notice::default();
        n.set_note(3, "fr", "Clipsez");
        assert_eq!(n.note_at(3, "fr"), Some("Clipsez"));
        assert_eq!(n.note_at(3, "en"), Some("Clipsez"), "a language without text takes the first written");
        n.set_note(3, "en", "Clip it");
        assert_eq!(n.note_at(3, "en"), Some("Clip it"));
        n.set_note(3, "fr", "");
        n.set_note(3, "en", "");
        assert!(n.notes.is_empty() && n.note_at(3, "fr").is_none());
        let back = Notice::from_json(&n.to_json()).unwrap();
        assert!(back.notes.is_empty());
    }
}

#[cfg(test)]
mod missing_tests {
    use super::*;
    use crate::notice_custom::{BlockKind, CustomPlace, TextBlock};

    #[test]
    fn words_written_in_one_language_only_are_reported_for_the_others() {
        let mut n = Notice::default();
        let p = n.add_custom("p", CustomPlace::End);
        let mut both = TextBlock::default();
        both.text.insert("en".into(), "hello".into());
        both.text.insert("fr".into(), "bonjour".into());
        let mut one = TextBlock::default();
        one.text.insert("en".into(), "only".into());
        n.custom[p].add(BlockKind::Text(both), [0.0, 0.0, 0.5, 0.1]);
        let b = n.custom[p].add(BlockKind::Text(one), [0.0, 0.2, 0.5, 0.1]);
        n.custom[p].add(BlockKind::Text(TextBlock::default()), [0.0, 0.4, 0.5, 0.1]);
        n.set_note(3, "fr", "une note");
        let m = n.missing_words(&["en", "fr"]);
        assert_eq!(m.len(), 2, "{m:?}");
        let id = n.custom[p].blocks[b].id;
        assert!(m.contains(&MissingWords { place: MissingPlace::Block { page: n.custom[p].id, block: id }, langs: vec!["fr".into()] }));
        assert!(m.contains(&MissingWords { place: MissingPlace::Note { step: 3 }, langs: vec!["en".into()] }));
    }
}
