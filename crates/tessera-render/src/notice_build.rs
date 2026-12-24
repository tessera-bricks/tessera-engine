//! Builds the pages of a notice from a model and its [`Notice`] settings, using an existing
//! [`Renderer`]: one picture per step (faded history, added parts in colour, arrows), thumbnails
//! of the parts, then the step pages and the parts list pages.

use crate::notice_page::{compose_custom_page, compose_contents_page, compose_credits_page, ContentsEntry, ContentsInfo, CreditsInfo, PageTextsCredits, chapter_picture_box, compose_parts_table, parts_grid, TableRow, compose_chapter_page, compose_cover_page, cover_model_box, compose_parts_page, compose_step_page, cover_picture_box, gauges_height, header_height, step_layout, step_slots, attach_slots, draw_divider, compose_mount, mount_picture_box, Banner, Canvas, ChapterInfo, CoverInfo, Gauge, Header, PageTexts, PartCell, Picture, StepPage, Turn, MAX_GAUGES};
use crate::notice_render::{direct_code, draw_arrows, draw_outline, MASK_RGB, draw_wrap_arrow, ghost_colors, WrapArrow, overview_model, project, step_picture_model, draw_arrow, draw_line, fade_rgb, SceneArrow};
use crate::{Camera, PendingPicture, Renderer, View};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;
use web_time::Instant;
use glam::Vec3;
use tessera_core::colors::{resolve_color, ResolvedColor};
use tessera_core::model::group_instances;
use tessera_core::notice::{attachment, block_name, chapters, chapters_from_starts, parts_label, parts_list_pages, steps, Chapter, PageBreaks, PageKind, PageMap, StepInfo};
use tessera_core::{bom, ColorTable, GeometryBuilder, ModelData, PartInstance, Source};
use tessera_stage::{CoverLayout, CoverStyle, ModelContext, Notice, Orientation};

mod pictures;
#[cfg(test)]
use pictures::{sights, view_along};
use pictures::{linear, picture, slender, hole_share, crop_part, paper_rgb, start_thumb, THUMB_SIZE};
mod jobs;
pub use jobs::Layered;
use jobs::{MAX_IN_FLIGHT, Job, InFlight};
mod pages;
mod arrows;
pub use arrows::{auto_arrows, default_arrow};

/// Highlight colour of the parts picked out in a step.
pub const HIGHLIGHT_RGB: u32 = 0xFFD400;
/// The contour round the parts a step adds, and the thin darker line outside it.
const OUTLINE: [u8; 4] = [255, 204, 0, 255];
const OUTLINE_EDGE: [u8; 4] = [176, 128, 0, 255];
const ARROW: [u8; 4] = [20, 20, 20, 255];
const TURN_RED: [u8; 4] = [229, 57, 53, 255];

/// Output options.
/// The grey of the cover's clay style.
const CLAY_RGB: u32 = 0xD9D5CC;

/// One reference of the parts list, with what the grid and the table say of it.
struct ListLine {
    part: String,
    color: i32,
    /// `8x · 3001`
    label: String,
    count: usize,
    /// The part's library description, and its colour's name (the table's; empty for the grid).
    name: String,
    color_name: String,
    /// What the part stands for: the lines of the grid's cell, and those of the table's row.
    cell_note: Vec<String>,
    row_note: Vec<String>,
}

/// The references the parts list has: all of the bill, or none when the layout has no parts list.
fn parts_lines(model: &ModelData, notice: &Notice) -> Vec<tessera_core::bom::BomLine> {
    if notice.layout.parts_list { bom(model) } else { vec![] }
}

/// What a line of the parts list says it stands for: in a table's row `2x instead of 3037pr0021 ·
/// 6328203`, under a grid's cell the same on two lines without the count.
fn substitute_notes(subs: &[tessera_core::Substitute], l: &tessera_core::bom::BomLine, words: &PageTexts, row: bool) -> Vec<String> {
    let mut out = Vec::new();
    for (s, n) in tessera_core::substituted(subs, &l.part, l.color, l.count) {
        let original = s.original.trim_end_matches(".dat");
        if row {
            let said = words.replaces_count.replace("{0}", &n.to_string()).replace("{1}", original);
            out.push(if s.element.is_empty() { said } else { format!("{said} · {}", s.element) });
        } else {
            out.push(words.replaces.replace("{0}", original));
            if !s.element.is_empty() {
                out.push(s.element.clone());
            }
        }
    }
    out
}

/// What the cover says: the author's title and subtitle, and the words (translated) of the cover and chapter pages.
#[derive(Debug, Clone, PartialEq)]
pub struct CoverText {
    pub title: String,
    pub subtitle: String,
    pub texts: PageTexts,
}

#[derive(Debug, Clone)]
pub struct BuildOptions {
    /// Paper colour as sRGB 0..1; the pictures are rendered on it.
    pub paper: [f32; 3],
    /// Default camera angles (radians) for steps without their own view.
    pub yaw: f32,
    pub pitch: f32,
    /// A ceiling for the memory the finished pages take (4 bytes a pixel). A notice that would take
    /// more is drawn smaller, all pages alike (see [`NoticeBuild::scale`]). `None`: full size.
    pub max_bytes: Option<usize>,
    /// The logo, name and version in the band at the top of every page when the layout asks for it (`layout.banner`).
    pub banner: Option<Banner>,
    /// The words of the cover and chapter pages; `None`: English ones and a title taken from the model.
    pub cover: Option<CoverText>,
    /// The parts built in the place of others, which the parts list says (see the model's text).
    pub substitutes: Vec<tessera_core::Substitute>,
    /// What the credits page says of the model and of the notice: (label, value) lines of each block. The
    /// authors of the parts are read from the library by the build.
    pub credits: Option<(Vec<(String, String)>, Vec<(String, String)>)>,
    /// The language code (`fr`, `en`) of the words, to pick the text of each page's description.
    pub lang: String,
    /// The pictures of the picture blocks of the custom pages, by (page id, block id): the program draws them (a camera,
    /// a composition) and the build only places them.
    pub custom_pictures: HashMap<(u32, u32), Picture>,
    /// Draw only the pages asked for with [`NoticeBuild::want`], none of the others: for an export that takes the pages one
    /// by one (a window of them at a time) and lets each go.
    pub on_demand: bool,
}

impl Default for BuildOptions {
    fn default() -> Self {
        BuildOptions { paper: [1.0, 1.0, 1.0], yaw: 35f32.to_radians(), pitch: 25f32.to_radians(), max_bytes: None, banner: None, cover: None, substitutes: Vec::new(), credits: None, lang: String::new(), custom_pictures: HashMap::new(), on_demand: false }
    }
}

/// Where each custom page of the notice goes in the plan.
fn custom_anchors(notice: &Notice) -> Vec<tessera_core::notice::CustomAnchor> {
    use tessera_core::notice::CustomAnchor as A;
    use tessera_stage::CustomPlace as P;
    notice
        .custom
        .iter()
        .map(|p| match p.place {
            P::Start => A::Start,
            P::AfterCover => A::AfterCover,
            P::AfterContents => A::AfterContents,
            P::BeforeChapter(s) => A::BeforeChapter(s),
            P::AfterOpener(s) => A::AfterOpener(s),
            P::AfterStep(s) => A::AfterStep(s),
            P::BeforeParts => A::BeforeParts,
            P::End => A::End,
        })
        .collect()
}

/// The chapters and the pages of a notice, as [`NoticeBuild`] will build them, known without building: the
/// author's cuts or the model's blocks (fewer than two is no chapters, and none at all when the layout turns
/// chapters off), and the plan of the pages with their cover and chapter openers.
pub fn plan(model: &ModelData, notice: &Notice) -> (Vec<Chapter>, PageMap) {
    let found = if !notice.layout.chapters {
        vec![]
    } else {
        match &notice.chapter_starts {
            Some(starts) => chapters_from_starts(model, starts),
            None => chapters(model, notice.layout.min_chapter_steps),
        }
    };
    let chapters = if found.len() > 1 { found } else { vec![] };
    let list = parts_list_pages(&parts_lines(model, notice), notice.layout.parts_on_page()).len();
    let (mut attach, mut breaks) = (vec![], PageBreaks::default());
    breaks.pinned = notice.pages.iter().filter(|(_, c)| c.steps.is_some() || c.split.is_some()).map(|(s, c)| (*s, c.steps)).collect();
    for (n, c) in chapters.iter().enumerate().filter(|(_, c)| attachment(model, c).is_some()) {
        if notice.attach_at(c.last_step) {
            attach.push(n);
        } else if notice.choice(c.last_step).attach == Some(false) {
            breaks.alone.push(c.last_step);
        }
    }
    let map = PageMap::new(model.step_count, &chapters, notice.layout.steps_per_page.max(1), list, notice.layout.cover, notice.layout.chapter_pages, &attach, &breaks).with_extras(notice.layout.contents, notice.layout.credits).with_customs(&custom_anchors(notice));
    (chapters, map)
}

/// The authors of the parts of the lists, the most used first: read from the `0 Author:` line of each
/// part's file (a part without one, or not in the library, names nobody).
fn part_authors<S: Source>(builder: &mut GeometryBuilder<S>, list: &[Vec<tessera_core::bom::BomLine>]) -> Vec<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for l in list.iter().flatten() {
        let Some(text) = builder.part_text(&l.part) else { continue };
        let author = text.lines().take(40).find_map(|t| t.trim().strip_prefix("0 Author:").or_else(|| t.trim().strip_prefix("0 !AUTHOR")).map(|a| a.trim().to_string()));
        if let Some(a) = author.filter(|a| !a.is_empty()) {
            *counts.entry(a).or_default() += l.count as usize;
        }
    }
    let mut all: Vec<(String, usize)> = counts.into_iter().collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    all.into_iter().map(|(a, _)| a).collect()
}

/// A step's picture on its way: what [`NoticeBuild::step_render`] starts.
struct StepRender {
    pending: Layered,
    cam: Camera,
    arrows: Vec<SceneArrow>,
    wrap: Option<WrapArrow>,
    size: (u32, u32),
}

/// A picture of a step being drawn to show while the view is turned (see [`NoticeBuild::preview_step`]).
pub struct PreviewJob {
    pending: Layered,
    cam: Camera,
    arrows: Vec<SceneArrow>,
    wrap: Option<WrapArrow>,
    /// The guides and the arrow of a sub-assembly put on the model.
    mount: Option<MountMarks>,
    size: (u32, u32),
}

/// The dotted guides and the arrow drawn over the picture of a sub-assembly put on the model (scene space).
struct MountMarks {
    guides: Vec<(Vec3, Vec3)>,
    arrow: SceneArrow,
}

impl MountMarks {
    fn draw(&self, px: &mut [u8], size: (u32, u32), cam: &Camera) {
        let vp = cam.view_proj(size.0 as f32 / size.1 as f32);
        let unit = (size.0.min(size.1) as f32 / 300.0).max(1.0);
        for &(a, b) in &self.guides {
            if let (Some(a), Some(b)) = (project(&vp, a, size), project(&vp, b, size)) {
                draw_line(px, size, a, b, unit * 1.2, TURN_RED, Some((unit * 5.0, unit * 4.0)));
            }
        }
        if let (Some(a), Some(b)) = (project(&vp, self.arrow.from, size), project(&vp, self.arrow.to, size)) {
            draw_arrow(px, size, a, b, unit * 3.0, TURN_RED);
        }
    }
}

impl PreviewJob {
    /// The picture, arrows included, when the GPU is done; never waits.
    pub fn poll(&self, device: &wgpu::Device) -> Option<Result<Picture, String>> {
        self.pending.poll(device).map(|r| {
            r.map(|mut px| {
                draw_arrows(&mut px, self.size, &self.cam.view_proj(self.size.0 as f32 / self.size.1 as f32), &self.arrows, ARROW);
                if let Some(w) = &self.wrap {
                    draw_wrap_arrow(&mut px, self.size, &self.cam.view_proj(self.size.0 as f32 / self.size.1 as f32), w, TURN_RED);
                }
                if let Some(m) = &self.mount {
                    m.draw(&mut px, self.size, &self.cam);
                }
                picture(px, self.size.0, self.size.1)
            })
        })
    }
}

/// How far a [`NoticeBuild`] is.
pub enum Progress {
    /// Pages finished out of all the pages; collect the new ones with [`NoticeBuild::take_ready`].
    Working { done: usize, total: usize },
    /// Every page has been built (the last ones are still to collect with `take_ready`).
    Done,
}

/// The order pages are drawn in when nobody asked for one: `cursor` first, then outwards, the next
/// page before the previous one (a reader goes forward more than back).
pub fn pages_around(cursor: usize, count: usize) -> Vec<usize> {
    let mut out = Vec::with_capacity(count);
    if count == 0 {
        return out;
    }
    let cursor = cursor.min(count - 1);
    out.push(cursor);
    for d in 1..count {
        if cursor + d < count {
            out.push(cursor + d);
        }
        if cursor >= d {
            out.push(cursor - d);
        }
    }
    out
}

/// The pages of a notice, built **lazily**, one after the other: [`NoticeBuild::want`] says which
/// pages matter now (the one on screen first), [`NoticeBuild::poll`] draws what they need and hands
/// the finished pages over one at a time ([`NoticeBuild::take_ready`]), and with nothing asked it
/// goes on page after page from where the reader is. It never waits for the GPU, so a window (or a
/// browser page, which cannot wait at all) stays alive. A page needs the pictures of its steps and
/// the thumbnails of its parts; thumbnails are drawn once and shared by every page that shows them.
pub struct NoticeBuild {
    model: ModelData,
    colors: ColorTable,
    notice: Notice,
    opts: BuildOptions,
    /// The authors of the parts used, the most used first (read from the library's files).
    authors: Vec<String>,
    infos: Vec<StepInfo>,
    page: (u32, u32),
    /// 1 for full size, less when the memory ceiling made the pages smaller.
    scale: f32,
    /// The size asked for a step's picture, for the stand-in of a picture that drew nothing.
    pic_size: (u32, u32),
    /// For each chapter with an attach page, its sub-assembly on the model.
    mount_pics: HashMap<usize, Picture>,
    base_cam: Camera,
    /// Every page, in order: what it is and which steps it holds.
    map: PageMap,
    /// Height of the band at the top of every page.
    hb: i32,
    /// The words of the cover and chapter pages.
    cover: CoverText,
    /// "3 · front axle" for each chapter: the label in the band.
    chapter_labels: Vec<String>,
    cover_pic: Option<Picture>,
    /// The outline picture of each chapter's opening page, and where its block is in it.
    overview_pics: HashMap<usize, (Picture, Option<(f32, f32)>)>,
    /// For each parts-list page, its lines: part, colour, label.
    list_pages: Vec<Vec<ListLine>>,
    /// Jobs for the pages asked for, drawn first; the rest follow page after page.
    urgent: VecDeque<Job>,
    background: VecDeque<Job>,
    /// Every job ever queued (so none is queued twice).
    queued: HashSet<Job>,
    in_flight: Vec<InFlight>,
    step_pics: Vec<Option<Picture>>,
    thumbs: HashMap<(String, i32), Picture>,
    /// Thumbnails that are finished, or that have nothing to draw.
    thumbs_done: HashSet<(String, i32)>,
    /// The size of each part in LDU (x, y, z of its box), from its thumbnail job: what the real-size bars measure.
    sizes: HashMap<String, Vec3>,
    /// The side picture of each long thin part, cropped and laid horizontally, for the real-size gauges.
    gauges: HashMap<String, Picture>,
    /// Parts whose side picture is being drawn, and parts it was started for.
    gauge_pending: HashMap<String, usize>,
    /// The candidates of a part that are back so far, cropped.
    gauge_candidates: HashMap<String, Vec<Picture>>,
    gauge_started: HashSet<String>,
    /// Jobs that wait for the thumbnails (and gauges) of the parts they show.
    deferred: Vec<Job>,
    /// The chapters, when the notice has more than one: a picture of a step shows only its block.
    chapter_list: Vec<Chapter>,
    /// Where each step's picture sits on its page (x, y, width, height, in page pixels), as pages are composed.
    rects: HashMap<u32, [i32; 4]>,
    scheduled: Vec<bool>,
    composed: Vec<bool>,
    /// Pages whose jobs are queued but that are not composed yet.
    waiting: Vec<usize>,
    ready: Vec<(usize, Canvas)>,
    composed_count: usize,
    /// The pages asked for, the first one being the one on screen.
    wanted: Vec<usize>,
    cursor: usize,
}

impl NoticeBuild {
    pub fn new<S: Source>(r: &mut Renderer, builder: &mut GeometryBuilder<S>, colors: &ColorTable, model: &ModelData, notice: &Notice, o: &BuildOptions) -> Result<NoticeBuild, String> {
        let [page_w, page_h] = notice.layout.size();
        let (full_w, full_h) = (page_w.max(64), page_h.max(64));
        let per = notice.layout.steps_per_page.max(1);
        let list = parts_list_pages(&parts_lines(model, notice), notice.layout.parts_on_page());
        let infos = steps(model);
        let (chapter_list, map) = plan(model, notice);
        // How many pages there will be decides how big each can be within the memory ceiling.
        let page_count = map.len().max(1);
        let full_bytes = page_count * full_w as usize * full_h as usize * 4;
        let scale = match o.max_bytes {
            Some(max) if full_bytes > max => (max as f32 / full_bytes as f32).sqrt(),
            _ => 1.0,
        };
        let (pw, ph) = (((full_w as f32 * scale) as u32).max(64), ((full_h as f32 * scale) as u32).max(64));
        // One camera for the whole notice, fitted on the finished model, so steps stay comparable.
        let full = r.build_scene(builder, colors, model)?;
        let (lo, hi) = full.bounds().ok_or("model has no geometry")?;
        // The band at the top of every page; the steps share what is under it.
        let hb = header_height(pw);
        let slot = step_slots((pw, ph), hb, per, notice.layout.landscape, false)[0];
        let pic_size = ((slot[2] as u32 * 5 / 6).max(32), (slot[3] as u32 * 3 / 5).max(32));
        let aspect = pic_size.0 as f32 / pic_size.1 as f32;
        let mut base_cam = Camera::fit((lo + hi) * 0.5, (hi - lo).length() * 0.5);
        base_cam.yaw = o.yaw;
        base_cam.pitch = o.pitch;
        base_cam.fit_to_points(full.fit_points(), aspect);

        // "3 · front axle": the chapter's number, then its title (the author's, or the block's name)
        let chapter_labels: Vec<String> = chapter_list.iter().enumerate().map(|(n, c)| format!("{} · {}", n + 1, notice.chapter_titles.get(&c.first_step).cloned().unwrap_or_else(|| c.name.clone()))).collect();
        let cover = o.cover.clone().unwrap_or_else(|| CoverText { title: block_name(&model.name), subtitle: String::new(), texts: PageTexts::default() });
        let words = o.cover.as_ref().map_or_else(PageTexts::default, |c| c.texts.clone());
        // the table also says what each part is called: its library description and its colour
        let named = notice.layout.parts_table;
        let list_pages: Vec<Vec<ListLine>> = list
            .iter()
            .map(|chunk| {
                chunk
                    .iter()
                    .map(|l| ListLine {
                        part: l.part.clone(),
                        color: l.color,
                        label: parts_label(l),
                        count: l.count,
                        name: if named { builder.part_description(&l.part).unwrap_or_default() } else { String::new() },
                        color_name: if named { colors.get(&l.color).map(|c| c.name.replace('_', " ")).unwrap_or_default() } else { String::new() },
                        cell_note: substitute_notes(&o.substitutes, l, &words, false),
                        row_note: substitute_notes(&o.substitutes, l, &words, true),
                    })
                    .collect()
            })
            .collect();
        let total_pages = map.len();
        Ok(NoticeBuild {
            model: model.clone(),
            colors: colors.clone(),
            notice: notice.clone(),
            opts: o.clone(),
            authors: part_authors(builder, &list),
            step_pics: vec![None; infos.len()],
            infos,
            page: (pw, ph),
            scale,
            pic_size,
            mount_pics: HashMap::new(),
            base_cam,
            map,
            hb,
            cover,
            chapter_labels,
            cover_pic: None,
            overview_pics: HashMap::new(),
            list_pages,
            urgent: VecDeque::new(),
            background: VecDeque::new(),
            queued: HashSet::new(),
            in_flight: Vec::new(),
            thumbs: HashMap::new(),
            thumbs_done: HashSet::new(),
            sizes: HashMap::new(),
            gauges: HashMap::new(),
            gauge_pending: HashMap::new(),
            gauge_candidates: HashMap::new(),
            gauge_started: HashSet::new(),
            deferred: Vec::new(),
            chapter_list,
            rects: HashMap::new(),
            scheduled: vec![false; total_pages],
            composed: vec![false; total_pages],
            waiting: Vec::new(),
            ready: Vec::new(),
            composed_count: 0,
            wanted: Vec::new(),
            cursor: 0,
        })
    }

    /// 1 when the pages are drawn at the size asked for, less when [`BuildOptions::max_bytes`] made them smaller.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// How many pages the notice has: the step pages, then the parts list.
    pub fn page_count(&self) -> usize {
        self.scheduled.len()
    }

    /// The size of every page, in pixels, after the memory ceiling.
    pub fn page_size(&self) -> (u32, u32) {
        self.page
    }

    /// Says which pages matter now, the most urgent first (the one on screen, then the ones about to
    /// be seen). They are drawn before the others; the others go on from the first of them.
    pub fn want(&mut self, pages: &[usize]) {
        let count = self.page_count();
        let wanted: Vec<usize> = pages.iter().copied().filter(|&p| p < count).collect();
        if wanted.first() != self.wanted.first() {
            // The reader moved: what was urgent for the old place is no longer. It is not dropped (its
            // page is still waiting for it) but goes back with the others, ahead of them.
            for j in self.urgent.drain(..).rev() {
                self.background.push_front(j);
            }
        }
        if let Some(&first) = wanted.first() {
            self.cursor = first;
        }
        self.wanted = wanted;
        for p in self.wanted.clone() {
            self.schedule(p, true);
        }
    }

    /// The pictures page `p` is made of.
    fn page_jobs(&self, p: usize) -> Vec<Job> {
        let mut jobs = vec![];
        match &self.map.pages[p] {
            PageKind::Cover => jobs.push(Job::Cover),
            PageKind::ChapterOpener { chapter, .. } => jobs.push(Job::Overview(*chapter)),
            PageKind::Steps(steps) => {
                for &step in steps {
                    // the thumbnails first: a step waits for the size of its parts (the gauges need them)
                    let index = step as usize - 1;
                    let info = &self.infos[index];
                    if self.notice.spec(info.step).callout || self.notice.layout.scale_bars {
                        for l in info.bom.iter().take(CALLOUT_PARTS) {
                            jobs.push(Job::Thumb(l.part.clone(), l.color));
                        }
                    }
                    jobs.push(Job::Step(index));
                }
            }
            PageKind::Attach { chapter, step } => {
                let index = *step as usize - 1;
                let info = &self.infos[index];
                if self.notice.spec(info.step).callout || self.notice.layout.scale_bars {
                    for l in info.bom.iter().take(CALLOUT_PARTS) {
                        jobs.push(Job::Thumb(l.part.clone(), l.color));
                    }
                }
                jobs.push(Job::Step(index));
                jobs.push(Job::Mount(*chapter));
            }
            PageKind::PartsList(k) => {
                for l in &self.list_pages[*k] {
                    jobs.push(Job::Thumb(l.part.clone(), l.color));
                }
            }
            PageKind::Contents | PageKind::Credits | PageKind::Custom(_) => {}
        }
        jobs
    }

    /// Queues what page `p` needs (once), among the urgent jobs or the others.
    fn schedule(&mut self, p: usize, urgent: bool) {
        if self.composed[p] {
            return;
        }
        if !self.scheduled[p] {
            self.scheduled[p] = true;
            self.waiting.push(p);
        }
        for job in self.page_jobs(p) {
            if self.queued.insert(job.clone()) {
                if urgent { self.urgent.push_back(job) } else { self.background.push_back(job) }
            }
        }
    }

    /// Takes the next page nobody asked for, going outwards from where the reader is. `false` when
    /// every page has been taken.
    fn schedule_next_background(&mut self) -> bool {
        if self.opts.on_demand {
            return false;
        }
        match pages_around(self.cursor, self.page_count()).into_iter().find(|&p| !self.scheduled[p]) {
            Some(p) => {
                self.schedule(p, false);
                true
            }
            None => false,
        }
    }

    fn job_done(&self, job: &Job) -> bool {
        match job {
            Job::Step(i) => self.step_pics[*i].is_some(),
            Job::Thumb(part, color) => self.thumbs_done.contains(&(part.clone(), *color)) && !self.gauge_pending.contains_key(part),
            Job::Cover => self.cover_pic.is_some(),
            Job::Overview(c) => self.overview_pics.contains_key(c),
            Job::Mount(c) => self.mount_pics.contains_key(c),
        }
    }

    /// Whether a job can start: a step needs the thumbnails, so the sizes and the gauges, of the parts it
    /// shows, because the room the gauges take decides how big its picture is.
    fn job_ready(&self, job: &Job) -> bool {
        match job {
            Job::Step(i) if self.notice.layout.scale_bars => self.infos[*i].bom.iter().take(CALLOUT_PARTS).all(|l| self.job_done(&Job::Thumb(l.part.clone(), l.color))),
            _ => true,
        }
    }

    /// Starts and collects pictures and lays out the pages whose pictures are all there; never waits
    /// for the GPU. Call it again (next frame) until it says `Done`, taking the finished pages with
    /// [`NoticeBuild::take_ready`] each time. Stops once `budget` of CPU time is used (building a scene
    /// is the slow part), but always does one thing, so it always moves on.
    pub fn poll<S: Source>(&mut self, r: &mut Renderer, builder: &mut GeometryBuilder<S>, budget: Duration) -> Result<Progress, String> {
        let started = Instant::now();
        // Collect what the GPU has finished.
        let mut i = 0;
        while i < self.in_flight.len() {
            match self.in_flight[i].poll(r.device()) {
                Some(result) => {
                    let flight = self.in_flight.remove(i);
                    self.finish(flight, result?);
                }
                None => i += 1,
            }
        }
        // Lay out the pages that are complete, the ones asked for first.
        self.compose_ready(started, budget);
        // The jobs that waited for their thumbnails go back in front once those are there.
        for job in std::mem::take(&mut self.deferred) {
            if self.job_ready(&job) {
                self.urgent.push_front(job);
            } else {
                self.deferred.push(job);
            }
        }
        // Start more, a few at a time, within the time given.
        while self.in_flight.len() < MAX_IN_FLIGHT {
            let job = match self.urgent.pop_front().or_else(|| self.background.pop_front()) {
                Some(job) => job,
                None => {
                    if self.schedule_next_background() {
                        continue;
                    }
                    break;
                }
            };
            if !self.job_ready(&job) {
                self.deferred.push(job);
                continue;
            }
            self.start(job, r, builder)?;
            if started.elapsed() >= budget {
                break;
            }
        }
        if self.composed_count == self.page_count() {
            return Ok(Progress::Done);
        }
        Ok(Progress::Working { done: self.composed_count, total: self.page_count() })
    }

    /// The pages finished since the last call, with their numbers (from 0).
    pub fn take_ready(&mut self) -> Vec<(usize, Canvas)> {
        std::mem::take(&mut self.ready)
    }

    fn compose_ready(&mut self, started: Instant, budget: Duration) {
        // Wanted pages first, then the others in the order they were taken.
        let mut order: Vec<usize> = self.wanted.iter().copied().filter(|p| self.waiting.contains(p)).collect();
        let rest: Vec<usize> = self.waiting.iter().copied().filter(|p| !order.contains(p)).collect();
        order.extend(rest);
        for p in order {
            if self.page_jobs(p).iter().all(|j| self.job_done(j)) {
                let canvas = self.compose_page(p);
                self.composed[p] = true;
                self.composed_count += 1;
                self.waiting.retain(|&w| w != p);
                self.ready.push((p, canvas));
                if started.elapsed() >= budget {
                    break;
                }
            }
        }
    }

    /// The chapter a step is in, when the notice has chapters.
    fn chapter_of(&self, step: u32) -> Option<&Chapter> {
        self.chapter_list.iter().find(|c| c.first_step <= step && step <= c.last_step)
    }

    /// Where the picture of step `index` goes on its page: it depends on how big the step's callout and gauges are.
    fn picture_place(&self, index: usize) -> [i32; 4] {
        let info = &self.infos[index];
        let callout_len = if self.notice.spec(info.step).callout { info.bom.len().min(CALLOUT_PARTS) } else { 0 };
        let gauges_h = if self.notice.layout.scale_bars { gauges_height(&self.gauges_of(info)) } else { 0 };
        let [_, _, w, h] = self.slot_of(info.step);
        step_layout((w as u32, h as u32), callout_len, gauges_h).picture
    }

    /// The places of the steps of a page of steps, as the page is set.
    fn slots_of(&self, steps: &[u32]) -> Vec<[i32; 4]> {
        let first = steps.first().copied().unwrap_or(1);
        step_slots((self.page.0, self.page.1.saturating_sub(self.note_band(first) as u32)), self.hb, steps.len() as u32, self.notice.side_at(first), self.notice.grid_at(first))
    }

    /// The two places of the attach page of the chapter ending at `step`.
    fn attach_slots_of(&self, step: u32) -> [[i32; 4]; 2] {
        attach_slots((self.page.0, self.page.1.saturating_sub(self.note_band(step) as u32)), self.hb, self.notice.share_at(step).ratio(), self.notice.side_at(step))
    }

    /// The place of a step on its page (x, y, width, height).
    fn slot_of(&self, step: u32) -> [i32; 4] {
        match self.map.page_of_step(step).map(|p| &self.map.pages[p]) {
            Some(PageKind::Attach { .. }) => self.attach_slots_of(step)[0],
            Some(PageKind::Steps(steps)) => self.slots_of(steps)[steps.iter().position(|&s| s == step).unwrap_or(0)],
            _ => self.slots_of(&[step])[0],
        }
    }

    /// Starts the picture of a chapter's sub-assembly put on the model: what is already built faded, the
    /// sub-assembly in colour, pulled straight out of its place, with dotted guides and an arrow back to it.
    fn mount_render<S: Source>(&self, r: &mut Renderer, builder: &mut GeometryBuilder<S>, chapter: usize, orientation: Option<Orientation>) -> Result<(PendingPicture, Camera, MountMarks, (u32, u32)), String> {
        let c = &self.chapter_list[chapter];
        let attached: HashSet<u32> = attachment(&self.model, c).ok_or("nothing to put on the model")?.into_iter().collect();
        let [_, _, sw, sh] = self.attach_slots_of(c.last_step)[1];
        let [_, _, bw, bh] = mount_picture_box((sw as u32, sh as u32));
        let size = (bw.max(32) as u32, bh.max(32) as u32);
        let only = |keep: &dyn Fn(&PartInstance) -> bool| {
            let instances: Vec<PartInstance> = self.model.instances.iter().filter(|i| i.step <= c.last_step && keep(i)).cloned().collect();
            ModelData { groups: group_instances(&instances), instances, ..self.model.clone() }
        };
        let (lo, hi) = r.build_scene(builder, &self.colors, &only(&|i| attached.contains(&i.id)))?.bounds().ok_or("empty sub-assembly")?;
        let (plo, phi) = r.build_scene(builder, &self.colors, &only(&|i| !attached.contains(&i.id)))?.bounds().ok_or("empty model")?;
        // Out upwards, or downwards for what hangs under the model; far enough to clear it, not out of sight.
        let down = hi.y <= (plo.y + phi.y) / 2.0;
        let height = hi.y - lo.y;
        let clear = if down { hi.y - plo.y } else { phi.y - lo.y };
        let lift = (clear.max(0.0) + height * 0.35 + 40.0).min(height * 1.5 + 80.0) * if down { -1.0 } else { 1.0 };
        let mut m = step_picture_model(&self.model, &self.colors, c.last_step, self.notice.fade(), self.opts.paper, &[], HIGHLIGHT_RGB, None);
        let own: HashMap<u32, i32> = self.model.instances.iter().filter(|i| attached.contains(&i.id)).map(|i| (i.id, i.color)).collect();
        let faded = self.notice.fade();
        let paper = self.opts.paper;
        for i in &mut m.instances {
            match own.get(&i.id) {
                Some(&color) => {
                    i.color = color;
                    // LDraw's Y points down
                    i.matrix[7] -= lift as f64;
                }
                // the last step's own parts of the model fade with the rest
                None if i.step == c.last_step => i.color = direct_code(fade_rgb(resolve_color(&self.colors, i.color, ResolvedColor { value: 0x808080, edge: 0x333333, alpha: 1.0, finish: None }).value & 0xFF_FFFF, paper, faded)),
                None => {}
            }
        }
        m.groups = group_instances(&m.instances);
        let scene = r.build_scene(builder, &self.colors, &m)?;
        let mut cam = self.base_cam;
        let given = orientation.or_else(|| self.notice.mount_orientations.get(&c.last_step).copied());
        if let Some(o) = given.or(self.notice.spec(c.last_step).orientation) {
            cam.yaw = o.yaw as f32;
            cam.pitch = o.pitch as f32;
        }
        cam.fit_to_points(scene.fit_points(), size.0 as f32 / size.1 as f32);
        // guides from the four corners of the face that meets the model, and one arrow beside them
        let face = if down { hi.y } else { lo.y };
        let corners = [(lo.x, lo.z), (hi.x, lo.z), (lo.x, hi.z), (hi.x, hi.z)];
        let guides = corners.iter().map(|&(x, z)| (Vec3::new(x, face + lift, z), Vec3::new(x, face, z))).collect();
        let right = cam.right();
        let side = corners.iter().map(|&(x, z)| Vec3::new(x, 0.0, z)).min_by(|a, b| a.dot(right).total_cmp(&b.dot(right))).unwrap_or(Vec3::ZERO) - right * 24.0;
        let middle = face + lift / 2.0;
        let arrow = SceneArrow { from: Vec3::new(side.x, middle + lift * 0.4, side.z), to: Vec3::new(side.x, middle - lift * 0.4, side.z), dashed: false };
        let pending = r.render_to_rgba_start(size, linear(self.opts.paper), &[View { scene: &scene, camera: &cam, rect: None, backdrop: None }]);
        Ok((pending, cam, MountMarks { guides, arrow }, size))
    }

    /// Starts drawing the picture of step `index`: the block of its chapter, built so far, seen from the
    /// step's orientation (or `orientation` when given, to try one out), framed on what it shows.
    fn step_render<S: Source>(&self, r: &mut Renderer, builder: &mut GeometryBuilder<S>, index: usize, orientation: Option<Orientation>) -> Result<StepRender, String> {
        let info = &self.infos[index];
        let spec = self.notice.spec(info.step);
        // The picture is rendered at exactly the size of its place on the page, so it is never stretched.
        let place = self.picture_place(index);
        let size = (place[2].max(32) as u32, place[3].max(32) as u32);
        let aspect = size.0 as f32 / size.1 as f32;
        // Only the chapter's block: fewer parts to draw, and the picture can be bigger.
        let chapter = self.chapter_of(info.step).filter(|_| self.notice.layout.block_only);
        let keep = |i: &PartInstance| chapter.is_none_or(|c| c.shows(&self.model, i));
        let m = step_picture_model(&self.model, &self.colors, info.step, self.notice.fade(), self.opts.paper, &[], HIGHLIGHT_RGB, Some(&keep));
        let scene = r.build_scene(builder, &self.colors, &m)?;
        let mut cam = self.base_cam;
        if let Some(o) = orientation.or(spec.orientation) {
            cam.yaw = o.yaw as f32;
            cam.pitch = o.pitch as f32;
        }
        // Each picture fills its place: framed on what is shown (a custom view keeps its own framing).
        if self.notice.layout.fit_step && spec.view.is_none() {
            cam.fit_to_points(scene.fit_points(), aspect);
        }
        if let Some(v) = spec.view {
            cam.target = Vec3::new(v.target[0] as f32, v.target[1] as f32, v.target[2] as f32);
            cam.distance = v.distance as f32;
            cam.yaw = v.yaw as f32;
            cam.pitch = v.pitch as f32;
        }
        // The arrows the author put, else (unless switched off for the step) one helper arrow on each
        // group of parts the step adds.
        let wanted = if !spec.arrows.is_empty() {
            spec.arrows.clone()
        } else if self.notice.layout.auto_arrows && !spec.no_arrows {
            auto_arrows(&self.model, info.step)
        } else {
            vec![]
        };
        let arrows: Vec<SceneArrow> = wanted
            .iter()
            .map(|a| SceneArrow { from: Vec3::new(a.from[0] as f32, a.from[1] as f32, a.from[2] as f32), to: Vec3::new(a.to[0] as f32, a.to[1] as f32, a.to[2] as f32), dashed: a.dashed })
            .collect();
        // The turn since the step before, wound round the model's foot (a few degrees are not worth an arrow).
        let wrap = (self.notice.layout.wrap_arrow && index > 0)
            .then(|| {
                let (now, before) = (orientation.or(spec.orientation).unwrap_or_else(|| self.orientation_of(info.step)), self.orientation_of(self.infos[index - 1].step));
                let (degrees, pitch) = (now.turn_from(before) as f32, (now.pitch - before.pitch).to_degrees() as f32);
                let pts = scene.fit_points();
                let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
                for p in pts {
                    lo = lo.min(*p);
                    hi = hi.max(*p);
                }
                let arrow = WrapArrow { centre: Vec3::new((lo.x + hi.x) / 2.0, lo.y, (lo.z + hi.z) / 2.0), middle: (lo + hi) / 2.0, radius: 0.5 * ((hi.x - lo.x).hypot(hi.z - lo.z)).max(0.5 * (hi.y - lo.y)) * 1.08, degrees, pitch, right: cam.right() };
                (!pts.is_empty() && arrow.is_visible()).then_some(arrow)
            })
            .flatten();
        let pending = r.render_to_rgba_start(size, linear(self.opts.paper), &[View { scene: &scene, camera: &cam, rect: None, backdrop: None }]);
        // The parts to outline, alone in magenta in front of the paper-coloured rest (so what hides them hides their
        // contour), seen exactly as the picture is: the contour is drawn from this when both are back.
        let mask = if spec.highlight.is_empty() {
            None
        } else {
            let paper = ((self.opts.paper[0] * 255.0) as u32) << 16 | ((self.opts.paper[1] * 255.0) as u32) << 8 | (self.opts.paper[2] * 255.0) as u32;
            let instances: Vec<PartInstance> = m.instances.iter().map(|i| PartInstance { color: direct_code(if i.step == info.step && spec.highlight.contains(&i.id) { MASK_RGB } else { paper }), ..i.clone() }).collect();
            let mask_model = ModelData { groups: group_instances(&instances), instances, ..m.clone() };
            let mut mask_scene = r.build_scene(builder, &self.colors, &mask_model)?;
            mask_scene.set_edges(false);
            mask_scene.set_conditional(false);
            Some(r.render_to_rgba_start(size, linear(self.opts.paper), &[View { scene: &mask_scene, camera: &cam, rect: None, backdrop: None }]))
        };
        Ok(StepRender { pending: Layered::new(pending, mask, size), cam, arrows, wrap, size })
    }

    /// Starts a picture of `step` (1-based) seen from `orientation`, at the size it has on its page, to
    /// show while the user turns the view. Poll it with [`PreviewJob::poll`].
    pub fn preview_step<S: Source>(&self, r: &mut Renderer, builder: &mut GeometryBuilder<S>, step: u32, orientation: Orientation) -> Result<PreviewJob, String> {
        let index = self.infos.iter().position(|i| i.step == step).ok_or("no such step")?;
        let StepRender { pending, cam, arrows, wrap, size } = self.step_render(r, builder, index, Some(orientation))?;
        Ok(PreviewJob { pending, cam, arrows, wrap, mount: None, size })
    }

    /// Where the picture of a chapter's sub-assembly put on the model sits on its page, in page pixels.
    pub fn mount_picture(&self, chapter: usize) -> Option<[i32; 4]> {
        let step = self.chapter_list.get(chapter)?.last_step;
        let [x, y, w, h] = self.attach_slots_of(step)[1];
        let [px, py, pw, ph] = mount_picture_box((w as u32, h as u32));
        Some([x + px, y + py, pw, ph])
    }

    /// Like [`NoticeBuild::preview_step`], for the sub-assembly of `chapter` put on the model.
    pub fn preview_mount<S: Source>(&self, r: &mut Renderer, builder: &mut GeometryBuilder<S>, chapter: usize, orientation: Orientation) -> Result<PreviewJob, String> {
        let (pending, cam, marks, size) = self.mount_render(r, builder, chapter, Some(orientation))?;
        Ok(PreviewJob { pending: Layered::new(pending, None, size), cam, arrows: vec![], wrap: None, mount: Some(marks), size })
    }

    /// Where the picture of each composed step sits on its page, in page pixels (x, y, width, height).
    pub fn picture_rects(&self) -> &HashMap<u32, [i32; 4]> {
        &self.rects
    }

    /// The orientation a step is drawn from.
    fn orientation_of(&self, step: u32) -> Orientation {
        self.notice.spec(step).orientation.unwrap_or(Orientation { yaw: self.opts.yaw as f64, pitch: self.opts.pitch as f64 })
    }

    /// Starts the picture of the cover (the finished model) or of a chapter's opening page (the whole model as a
    /// wireframe, the chapter's block in colour), looked at from `orientation` or else the author's. Gives the
    /// picture's size and, for a chapter, where its block is (in the picture's own pixels).
    fn page_render<S: Source>(&self, r: &mut Renderer, builder: &mut GeometryBuilder<S>, kind: PageKind, orientation: Option<Orientation>) -> Result<(PendingPicture, (u32, u32), Option<(f32, f32)>), String> {
        let mut cam = self.base_cam;
        match kind {
            PageKind::Cover => {
                let full = self.notice.cover_layout == CoverLayout::Full;
                let [_, _, bw, bh] = cover_picture_box(self.page, full);
                let size = (bw.max(32) as u32, bh.max(32) as u32);
                if let Some(o) = orientation.or(self.notice.cover_orientation) {
                    cam.yaw = o.yaw as f32;
                    cam.pitch = o.pitch as f32;
                }
                // the model in the author's style
                let (model, colors) = match self.notice.cover_style {
                    CoverStyle::Ghost => (overview_model(&self.model, &|_| false), ghost_colors(&self.colors)),
                    CoverStyle::Clay => {
                        let instances: Vec<PartInstance> = self.model.instances.iter().map(|i| PartInstance { color: direct_code(CLAY_RGB), ..i.clone() }).collect();
                        (ModelData { groups: group_instances(&instances), instances, ..self.model.clone() }, self.colors.clone())
                    }
                    _ => (self.model.clone(), self.colors.clone()),
                };
                let mut scene = r.build_scene(builder, &colors, &model)?;
                if !self.notice.cover_edges() {
                    scene.set_edges(false);
                }
                if !self.notice.cover_conditional() {
                    scene.set_conditional(false);
                }
                // The picture may be bigger than the place the model is framed in: fit the model to that place and let
                // the picture (the ground, the sky) go on all round it.
                let [px0, py0, _, _] = cover_picture_box(self.page, full);
                let [mx, my, mw, mh] = cover_model_box(self.page, full);
                cam.fit_to_points(scene.fit_points(), mw.max(1) as f32 / mh.max(1) as f32);
                if (mx - px0, my - py0, mw, mh) != (0, 0, size.0 as i32, size.1 as i32) {
                    let (w, h) = (size.0 as f32, size.1 as f32);
                    cam.window = Some([((mx - px0) as f32 + mw as f32 / 2.0) / w * 2.0 - 1.0, 1.0 - ((my - py0) as f32 + mh as f32 / 2.0) / h * 2.0, mw as f32 / w, mh as f32 / h]);
                }
                // the staging behind it: sky, ground, lights and shadows of a preset
                let stage = self.notice.cover_stage.as_deref().and_then(tessera_stage::preset).zip(scene.bounds());
                let backdrop = stage.as_ref().and_then(|_| scene.backdrop());
                if let Some((state, (lo, hi))) = &stage {
                    let c = (*lo + *hi) * 0.5;
                    let ctx = ModelContext { center: [c.x as f64, c.y as f64, c.z as f64], radius: ((*hi - *lo).length() * 0.5).max(1.0) as f64, ground_y: lo.y as f64 };
                    r.set_stage(Some((state, &ctx)));
                }
                let pending = r.render_to_rgba_start(size, linear(self.opts.paper), &[View { scene: &scene, camera: &cam, rect: None, backdrop }]);
                if stage.is_some() {
                    r.set_stage(None);
                }
                Ok((pending, size, None))
            }
            PageKind::ChapterOpener { chapter, .. } => {
                let chapter = self.chapter_list[chapter].clone();
                let [_, _, bw, bh] = chapter_picture_box(self.page);
                let size = (bw.max(32) as u32, bh.max(32) as u32);
                let aspect = size.0 as f32 / size.1 as f32;
                if let Some(o) = orientation.or_else(|| self.notice.chapter_orientations.get(&chapter.first_step).copied()) {
                    cam.yaw = o.yaw as f32;
                    cam.pitch = o.pitch as f32;
                }
                let keep = |i: &PartInstance| chapter.shows(&self.model, i);
                // every part is there; those of the chapter's block keep their colour, the rest is a see-through outline
                let m = overview_model(&self.model, &keep);
                let scene = r.build_scene(builder, &ghost_colors(&self.colors), &m)?;
                cam.fit_to_points(scene.fit_points(), aspect);
                // where the block is: the middle of its parts, as the picture will show it
                let points: Vec<Vec3> = self.model.instances.iter().filter(|i| keep(i)).map(|i| Vec3::new(i.matrix[3] as f32, -(i.matrix[7] as f32), -(i.matrix[11] as f32))).collect();
                let leader = (!points.is_empty()).then(|| points.iter().fold(Vec3::ZERO, |a, p| a + *p) / points.len() as f32).and_then(|centre| project(&cam.view_proj(aspect), centre, size));
                let pending = r.render_to_rgba_start(size, linear(self.opts.paper), &[View { scene: &scene, camera: &cam, rect: None, backdrop: None }]);
                Ok((pending, size, leader))
            }
            _ => Err("this page has no 3D picture".into()),
        }
    }

    /// Starts a picture of the cover or of a chapter's opening page (`page` in the plan) seen from `orientation`,
    /// to show while the user turns the view.
    pub fn preview_page<S: Source>(&self, r: &mut Renderer, builder: &mut GeometryBuilder<S>, page: usize, orientation: Orientation) -> Result<PreviewJob, String> {
        let kind = self.map.pages.get(page).cloned().ok_or("no such page")?;
        let (pending, size, _) = self.page_render(r, builder, kind, Some(orientation))?;
        Ok(PreviewJob { pending: Layered::new(pending, None, size), cam: self.base_cam, arrows: vec![], wrap: None, mount: None, size })
    }

    /// Where the 3D picture of a page sits on it, in page pixels (x, y, width, height): a step's picture, the
    /// cover's model, a chapter opening's model.
    pub fn page_picture(&self, page: usize) -> Option<[i32; 4]> {
        match self.map.pages.get(page)? {
            PageKind::Cover => Some(cover_picture_box(self.page, self.notice.cover_layout == CoverLayout::Full)),
            PageKind::ChapterOpener { .. } => Some(chapter_picture_box(self.page)),
            PageKind::Steps(steps) => steps.iter().find_map(|s| self.rects.get(s).copied()),
            PageKind::Attach { step, .. } => self.rects.get(step).copied(),
            PageKind::PartsList(_) | PageKind::Contents | PageKind::Credits | PageKind::Custom(_) => None,
        }
    }

    fn start<S: Source>(&mut self, job: Job, r: &mut Renderer, builder: &mut GeometryBuilder<S>) -> Result<(), String> {
        match job {
            Job::Step(index) => {
                let StepRender { pending, cam, arrows, wrap, size } = self.step_render(r, builder, index, None)?;
                self.in_flight.push(InFlight::Step { index, cam, arrows, wrap, pending, size });
            }
            Job::Cover => {
                let (pending, size, _) = self.page_render(r, builder, PageKind::Cover, None)?;
                self.in_flight.push(InFlight::Cover { pending, size });
            }
            Job::Overview(c) => {
                let (pending, size, leader) = self.page_render(r, builder, PageKind::ChapterOpener { chapter: c, first_step: self.chapter_list[c].first_step }, None)?;
                self.in_flight.push(InFlight::Overview { chapter: c, pending, size, leader });
            }
            Job::Mount(chapter) => {
                let (pending, cam, marks, size) = self.mount_render(r, builder, chapter, None)?;
                self.in_flight.push(InFlight::Mount { chapter, cam, marks, pending, size });
            }
            Job::Thumb(part, color) => {
                // a long thin part is also drawn from the side, once, for its gauge
                let stud_px = (self.notice.layout.scale_bars && !self.gauge_started.contains(&part)).then(|| 8.0 * self.notice.layout.px_per_mm() * self.scale);
                match start_thumb(r, builder, &self.colors, &self.model, &part, color, &self.opts, stud_px) {
                    Some(job) => {
                        if !job.gauge.is_empty() {
                            self.gauge_started.insert(part.clone());
                            self.gauge_pending.insert(part.clone(), job.gauge.len());
                        }
                        for pending in job.gauge {
                            self.in_flight.push(InFlight::Gauge { part: part.clone(), pending });
                        }
                        self.in_flight.push(InFlight::Thumb { key: (part, color), pending: job.pending, size: job.size });
                    }
                    None => {
                        // nothing to draw: the cell stays empty
                        self.thumbs_done.insert((part, color));
                    }
                }
            }
        }
        Ok(())
    }

}

fn callout_len_of(callout: &[PartCell]) -> usize {
    callout.len()
}

/// Parts shown in a step's callout.
const CALLOUT_PARTS: usize = 8;

/// Renders every page of the notice: the step pages (`layout.steps_per_page` per page)
/// then the parts list. Pages are `layout.page_size` pixels. Waits for the GPU (desktop only): a
/// window or a page uses [`NoticeBuild`] instead.
#[cfg(not(target_arch = "wasm32"))]
pub fn build_notice_pages<S: Source>(
    r: &mut Renderer,
    builder: &mut GeometryBuilder<S>,
    colors: &ColorTable,
    model: &ModelData,
    notice: &Notice,
    o: &BuildOptions,
) -> Result<Vec<Canvas>, String> {
    let mut build = NoticeBuild::new(r, builder, colors, model, notice, o)?;
    let mut pages: Vec<Option<Canvas>> = (0..build.page_count()).map(|_| None).collect();
    loop {
        let progress = build.poll(r, builder, Duration::MAX)?;
        for (i, canvas) in build.take_ready() {
            pages[i] = Some(canvas);
        }
        match progress {
            Progress::Done => return Ok(pages.into_iter().map(|c| c.expect("every page is built when the build is done")).collect()),
            Progress::Working { .. } => {
                r.device().poll(wgpu::PollType::wait_indefinitely()).map_err(|e| format!("{e:?}"))?;
            }
        }
    }
}

#[cfg(test)]
mod order_tests {
    use super::*;

    #[test]
    fn pages_are_taken_from_the_reader_outwards_next_before_previous() {
        assert_eq!(pages_around(2, 5), vec![2, 3, 1, 4, 0]);
        assert_eq!(pages_around(0, 4), vec![0, 1, 2, 3]);
        assert_eq!(pages_around(3, 4), vec![3, 2, 1, 0]);
        // a cursor past the end is clamped, an empty notice has nothing to take
        assert_eq!(pages_around(9, 3), vec![2, 1, 0]);
        assert!(pages_around(0, 0).is_empty());
    }

    #[test]
    fn every_page_is_taken_exactly_once() {
        for count in [1, 2, 7, 40] {
            for cursor in [0, count / 2, count - 1] {
                let mut p = pages_around(cursor, count);
                p.sort_unstable();
                assert_eq!(p, (0..count).collect::<Vec<_>>());
            }
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_core::{ModelData, PartInstance};

    fn instance(id: u32, step: u32, x: f64, y: f64, z: f64) -> PartInstance {
        PartInstance { id, part: "3001.dat".into(), color: 4, matrix: [1., 0., 0., x, 0., 1., 0., y, 0., 0., 1., z], step, mirrored: false, node: 0 }
    }

    fn model_of(instances: Vec<PartInstance>, steps: u32) -> ModelData {
        ModelData { name: "m".into(), groups: group_instances(&instances), instances, nodes: vec![], step_count: steps, missing: vec![], primitives: Default::default() }
    }

    #[test]
    fn auto_arrows_give_one_dotted_arrow_per_group_of_added_parts() {
        // two parts side by side, and one far away: two groups, the bigger first
        let m = model_of(vec![instance(0, 1, 0.0, 0.0, 0.0), instance(1, 2, 0.0, 0.0, 0.0), instance(2, 2, 40.0, 0.0, 0.0), instance(3, 2, 600.0, 0.0, 0.0)], 2);
        let a = auto_arrows(&m, 2);
        assert_eq!(a.len(), 2);
        assert!(a.iter().all(|a| a.dashed && a.from[1] > a.to[1]), "dotted, pointing down");
        assert_eq!(a[0].to[0], 20.0, "the group of two comes first, aimed at its middle (scene X is LDraw's X)");
        assert_eq!(a[1].to[0], 600.0);
        assert!(auto_arrows(&m, 5).is_empty(), "no parts, no arrow");
        // never more than four
        let many = model_of((0..9).map(|i| instance(i, 1, i as f64 * 500.0, 0.0, 0.0)).collect(), 1);
        assert_eq!(auto_arrows(&many, 1).len(), 4);
    }

    #[test]
    fn long_thin_parts_get_a_gauge_and_are_seen_from_their_flat_side() {
        // a 9-stud beam, 20 LDU wide and 8 thick (thin: seen along its thinnest axis, Z here)
        assert_eq!(slender(Vec3::new(180.0, 20.0, 8.0)), Some(9.0));
        assert_eq!(slender(Vec3::new(8.0, 180.0, 20.0)), Some(9.0), "whichever way it lies");
        assert_eq!(slender(Vec3::new(90.0, 20.0, 20.0)), Some(4.5), "half studs are kept");
        // a brick 2x4 is long but not thin, a 2-stud part is thin but short
        assert_eq!(slender(Vec3::new(80.0, 24.0, 40.0)), None);
        assert_eq!(slender(Vec3::new(40.0, 8.0, 8.0)), None);
        // a thin beam (180 x 20 x 8): only its flat side, along the thinnest axis (Z)
        assert_eq!(sights(Vec3::new(180.0, 20.0, 8.0)), vec![2]);
        assert_eq!(sights(Vec3::new(8.0, 180.0, 20.0)), vec![0], "whichever way it lies");
        // a thick beam has a square section: both ways are tried
        assert_eq!(sights(Vec3::new(180.0, 20.0, 20.0)), vec![1, 2]);
        assert_eq!(sights(Vec3::new(20.0, 20.0, 180.0)), vec![0, 1]);
        // looking along X, Y (from above) and Z
        assert_eq!(view_along(2), (0.0, 0.0));
        assert_eq!(view_along(0), (std::f32::consts::FRAC_PI_2, 0.0));
        assert!(view_along(1).1 > 1.5);
    }

    #[test]
    fn the_view_through_the_holes_wins() {
        let pic = |holes: usize| {
            // 20 x 4 picture, dark, with `holes` white pixels
            let mut px: Vec<u8> = (0..20 * 4).flat_map(|_| [20u8, 20, 20, 255]).collect();
            for h in 0..holes {
                px[h * 4..h * 4 + 3].copy_from_slice(&[255, 255, 255]);
            }
            Picture { w: 20, h: 4, px }
        };
        assert_eq!(hole_share(&pic(0)), 0.0, "seen from the edge: no paper through it");
        assert!(hole_share(&pic(12)) > hole_share(&pic(3)));
        assert!(hole_share(&pic(12)) > 0.1);
    }

    #[test]
    fn a_part_is_cut_out_of_its_picture_and_laid_down() {
        let paper = [255u8, 255, 255];
        let mut px = vec![255u8; 10 * 10 * 4];
        let mut put = |x: usize, y: usize, v: u8| px[(y * 10 + x) * 4..(y * 10 + x) * 4 + 3].copy_from_slice(&[v, v, v]);
        // wide: 5 x 2 at (2, 3)
        for x in 2..7 { for y in 3..5 { put(x, y, 20) } }
        let wide = crop_part(&px.clone(), 10, 10, paper).unwrap();
        assert_eq!((wide.w, wide.h), (5, 2));
        // tall: 2 x 5 is turned a quarter, so it lies down
        let mut px2 = vec![255u8; 10 * 10 * 4];
        for x in 4..6 { for y in 1..6 { px2[(y * 10 + x) * 4..(y * 10 + x) * 4 + 3].copy_from_slice(&[20, 20, 20]) } }
        let tall = crop_part(&px2, 10, 10, paper).unwrap();
        assert_eq!((tall.w, tall.h), (5, 2));
        // nothing drawn: nothing to cut out
        assert!(crop_part(&vec![255u8; 10 * 10 * 4], 10, 10, paper).is_none());
    }

    #[test]
    fn default_arrow_points_down_at_the_added_parts() {
        let inst = |id: u32, step: u32, x: f64, y: f64| PartInstance { id, part: "3001.dat".into(), color: 4, matrix: [1., 0., 0., x, 0., 1., 0., y, 0., 0., 1., 0.], step, mirrored: false, node: 0 };
        let instances = vec![inst(0, 1, 100.0, 0.0), inst(1, 2, 0.0, -24.0), inst(2, 2, 40.0, -24.0)];
        let m = ModelData { name: "m".into(), groups: group_instances(&instances), instances, nodes: vec![], step_count: 2, missing: vec![], primitives: Default::default() };
        let a = default_arrow(&m, 2).unwrap();
        assert_eq!(a.to[0], 20.0); // scene X is LDraw's X
        assert!(a.from[1] > a.to[1] && a.to[1] > 24.0); // above the parts (Y up: 24)
        assert!(default_arrow(&m, 3).is_none());
    }
}
