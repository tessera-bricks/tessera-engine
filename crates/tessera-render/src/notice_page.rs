//! Instruction pages composed on the CPU (so the same code runs on desktop and in the browser):
//! a step page (callout of the parts, the picture, the big step number, the page number), a parts
//! list page (grid of "8x · 3001"), and PNG / PDF encoding. Pictures come from the renderer.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};

mod canvas;
pub use canvas::{Canvas, PageLink, Picture, TextRun};
mod custom;
pub use custom::compose_custom_page;
mod contents;
pub use contents::{compose_contents_page, compose_credits_page, ContentsEntry, ContentsInfo, CreditsInfo, PageTextsCredits};
mod step;
pub use step::{PartCell, Banner, Header, header_height, Turn, Gauge, gauges_height, MAX_GAUGES, StepPage, StepLayout, step_layout, compose_step_page, step_slots, attach_slots, draw_divider, compose_mount, mount_picture_box};
use step::logo;
mod cover;
#[cfg(test)]
use cover::{chapter_geom, cover_geom};
pub use cover::{CoverInfo, cover_model_box, cover_picture_box, compose_cover_page, ChapterInfo, chapter_picture_box, compose_chapter_page};
mod parts;
pub use parts::{parts_grid, TableRow, compose_parts_table, compose_parts_page};
mod export;
pub use export::{encode_png, PdfWriter, encode_pdf};

/// The bundled font (Hack, MIT/Bitstream licence, see `assets/Hack-Regular.txt`).
pub const FONT_BYTES: &[u8] = include_bytes!("../assets/Hack-Regular.ttf");

pub type Rgba = [u8; 4];
pub const INK: Rgba = [30, 30, 30, 255];
pub const PAPER: Rgba = [255, 255, 255, 255];

const GREY: Rgba = [120, 120, 120, 255];
/// The cards under the words of a full-page cover: white, a little see-through, with a hairline.
const CARD: Rgba = [255, 255, 255, 235];
const CARD_LINE: Rgba = [0, 0, 0, 24];
/// The accent of the title card (the program's yellow).
const AMBER: Rgba = [255, 179, 0, 255];
const GREY_LIGHT: Rgba = [154, 154, 154, 255];

/// The words on the cover and on the chapter pages, already translated: `{0}`, `{1}`, `{2}` in a template are
/// filled in. The drawing code knows no language; the program that asks for the pages gives them.
#[derive(Debug, Clone, PartialEq)]
pub struct PageTexts {
    /// Written on the cover's band: "Building instructions".
    pub manual: String,
    pub steps: String,
    pub chapters: String,
    pub parts: String,
    /// "steps {0} to {1}  ·  {2} steps"
    pub chapter_range: String,
    /// "This chapter builds"
    pub chapter_builds: String,
    /// "instead of {0}", under a part of the parts list built in the place of another
    pub replaces: String,
    /// "{0}x instead of {1}", the same in the table
    pub replaces_count: String,
    /// "First step of the chapter"
    pub chapter_first: String,
    /// "Sub-assembly finished", under the last step of a chapter
    pub sub_done: String,
    /// "Fit: {0}", over the picture of a sub-assembly put on the model
    pub mount: String,
    /// "Parts: LDraw library, CC BY 2.0 licence, release 2026-10": left out when there is none.
    pub library: Option<String>,
    pub lego: String,
    /// "Instructions made with Tessera v0.1.0, on 23/11/2026."
    pub generated: String,
    /// The table of contents: its title, and the words for the cover, the parts list and the credits in it.
    pub contents: String,
    pub cover_page: String,
    pub parts_list: String,
    pub credits: String,
    /// "steps {0} to {1}", after a chapter in the table of contents.
    pub steps_range: String,
    /// The credits' blocks and their lines.
    pub credit_model: String,
    pub credit_notice: String,
    pub credit_parts: String,
    pub credit_parts_intro: String,
    pub credit_title: String,
    pub credit_author: String,
    pub credit_license: String,
    pub credit_editor: String,
    pub credit_layout: String,
}

impl Default for PageTexts {
    fn default() -> Self {
        PageTexts {
            manual: "Building instructions".into(),
            steps: "steps".into(),
            chapters: "chapters".into(),
            parts: "parts".into(),
            chapter_range: "steps {0} to {1}  ·  {2} steps".into(),
            chapter_builds: "This chapter builds".into(),
            replaces: "instead of {0}".into(),
            replaces_count: "{0}x instead of {1}".into(),
            chapter_first: "First step of the chapter".into(),
            sub_done: "Sub-assembly finished".into(),
            mount: "Fit: {0}".into(),
            library: None,
            lego: "LEGO® is a trademark of the LEGO Group, which does not sponsor or endorse this document.".into(),
            generated: String::new(),
            contents: "Contents".into(),
            cover_page: "Cover".into(),
            parts_list: "Parts list".into(),
            credits: "Credits".into(),
            steps_range: "steps {0} to {1}".into(),
            credit_model: "MODEL".into(),
            credit_notice: "NOTICE".into(),
            credit_parts: "PARTS".into(),
            credit_parts_intro: "The parts come from the LDraw library. Authors of the parts of this model:".into(),
            credit_title: "Title".into(),
            credit_author: "Model author".into(),
            credit_license: "Licence".into(),
            credit_editor: "Editor".into(),
            credit_layout: "Layout".into(),
        }
    }
}

fn fill(template: &str, args: &[String]) -> String {
    args.iter().enumerate().fold(template.to_string(), |t, (i, a)| t.replace(&format!("{{{i}}}"), a))
}

/// The text `t` at `size`, made smaller when it would be wider than `max_w`.
fn fitted(t: &str, size: f32, max_w: f32) -> f32 {
    let w = Canvas::text_width(t, size);
    if w > max_w && w > 0.0 { size * max_w / w } else { size }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pic(w: u32, h: u32, c: Rgba) -> Picture {
        Picture { w, h, px: (0..w * h).flat_map(|_| c).collect() }
    }

    fn dark(c: &Canvas, x0: i32, y0: i32, x1: i32, y1: i32) -> usize {
        let mut n = 0;
        for y in y0.max(0)..y1.min(c.h as i32) {
            for x in x0.max(0)..x1.min(c.w as i32) {
                if c.px[((y as u32 * c.w + x as u32) * 4) as usize] < 128 {
                    n += 1;
                }
            }
        }
        n
    }

    fn red(c: &Canvas) -> usize {
        (0..c.w * c.h).filter(|i| { let p = &c.px[*i as usize * 4..*i as usize * 4 + 3]; p[0] > 180 && p[1] < 110 && p[2] < 110 }).count()
    }

    fn step_page(rotation: Option<Turn>, gauges: Vec<Gauge>) -> StepPage {
        StepPage { step: 212, page: 2, total_steps: 407, chapter_step: Some((3, 13)), picture: pic(40, 30, [255, 255, 255, 255]), callout: vec![], multiplier: None, gauges, rotation }
    }

    fn banner() -> Banner {
        Banner { name: "Tessera", version: "0.1.0" }
    }

    #[test]
    fn text_draws_ink() {
        let mut c = Canvas::new(200, 60, PAPER);
        c.text("8x · 3001", 4.0, 4.0, 32.0, INK);
        assert!(dark(&c, 0, 0, 200, 60) > 100);
        assert!(Canvas::text_width("ab", 20.0) > 0.0);
    }

    #[test]
    fn the_header_is_a_dark_band_with_the_logo_the_name_and_the_chapters_as_chevrons() {
        let crumbs: Vec<String> = ["8 · backbottom", "9 · cabinside1", "10 · cabinside2", "11 · backpilar", "12 · backdoor", "13 · backwindows"].iter().map(|s| s.to_string()).collect();
        let mut c = Canvas::new(620, 877, PAPER);
        c.draw_header(&Header { banner: Some(banner()), crumbs: crumbs.clone(), crumb_pages: vec![], right: None });
        let hb = header_height(620);
        // the band is dark across the page and nothing is drawn under it
        assert!(c.px[((5 * 620 + 300) * 4) as usize] < 80, "dark band");
        assert!((hb + 1..877).all(|y| c.px[((y * 620 + 300) * 4) as usize] == 255), "nothing below the band");
        // the logo's colours, the lit chapter (amber), and the grey chevrons after it
        let at = |x: i32, y: i32| { let i = ((y * 620 + x) * 4) as usize; [c.px[i], c.px[i + 1], c.px[i + 2]] };
        let row: Vec<[u8; 3]> = (0..620).map(|x| at(x, hb / 2 - hb / 4)).collect();
        assert!(row.iter().any(|p| p[0] > 240 && p[1] > 150 && p[2] < 40), "the current chapter is amber");
        assert!(row.contains(&[58, 61, 71]), "the next chapters are grey");
        // the chevrons nest: the amber one has a pointed right end, so its top row is shorter than its middle row
        let amber_right = |y: i32| (0..620).rev().find(|&x| { let p = at(x, y); p[0] > 240 && p[1] > 150 && p[2] < 40 }).unwrap_or(0);
        assert!(amber_right(hb / 2) > amber_right(hb / 2 - hb / 4 - 2) + 3, "a point, not a rectangle: it reaches further right half way down");
        // not all six fit: some are left out, and the page's right edge stays clear of chevrons
        let grey_right = (600..620).any(|x| at(x, hb / 2) == [58, 61, 71]);
        assert!(!grey_right, "a chevron never runs off the page");
        // a wide page: same rule
        let mut wide = Canvas::new(877, 620, PAPER);
        wide.draw_header(&Header { banner: Some(banner()), crumbs, crumb_pages: vec![], right: None });
        assert!(wide.px[((5 * 877 + 400) * 4) as usize] < 80);
        // without chapters, words on the right
        let mut cover = Canvas::new(620, 877, PAPER);
        cover.draw_header(&Header { banner: Some(banner()), crumbs: vec![], crumb_pages: vec![], right: Some("Notice".into()) });
        assert!((400..610).any(|x| cover.px[((hb / 2 * 620 + x) * 4) as usize] > 150), "light text on the band");
    }

    #[test]
    fn the_numbers_are_top_left_the_global_one_big_the_chapter_s_under_it() {
        let c = compose_step_page((620, 877), &step_page(None, vec![]));
        let l = step_layout((620, 877), 0, 0);
        let [nx, ny, nw, nh] = l.numbers;
        assert!(dark(&c, nx, ny, nx + nw, ny + nh) > 300, "the numbers are inked, top left");
        // the global number is big: a tall block of ink; "3 / 13" under it is smaller
        let rows = |y0: i32, y1: i32| (y0..y1).filter(|&y| dark(&c, nx, y, nx + nw, y + 1) > 0).count();
        assert!(rows(ny, ny + (l.number * 0.95) as i32) as f32 > l.number * 0.5, "212 is tall");
        let under = (ny + (l.number * 1.2) as i32..ny + nh).flat_map(|y| (nx..nx + nw).map(move |x| (x, y))).filter(|&(x, y)| c.px[((y as u32 * c.w + x as u32) * 4) as usize] < 250).count();
        assert!(under > 20, "the step in its chapter, got {under}");
        // and nothing big at the bottom left any more
        assert_eq!(dark(&c, 0, 700, 200, 877), 0, "the bottom left is empty (no gauges)");
    }

    #[test]
    fn a_red_mark_shows_the_movement_with_its_axis_direction_and_amount() {
        let none = compose_step_page((620, 877), &step_page(None, vec![]));
        assert_eq!(red(&none), 0, "no turn, no red");
        let small = compose_step_page((620, 877), &step_page(Some(Turn { yaw: 30.0, pitch: 0.0 }), vec![]));
        let big = compose_step_page((620, 877), &step_page(Some(Turn { yaw: 200.0, pitch: 0.0 }), vec![]));
        // the arc is as long as the turn: a bigger turn draws more red
        assert!(red(&small) > 60, "a turn of 30 degrees shows, got {}", red(&small));
        assert!(red(&big) > red(&small) + 60, "200 degrees draws a longer arc than 30 ({} against {})", red(&big), red(&small));
        // the other way round gives a mark too, and it is not the mirror image (the arrow head is at the other end)
        let back = compose_step_page((620, 877), &step_page(Some(Turn { yaw: -200.0, pitch: 0.0 }), vec![]));
        assert!(red(&back) > red(&small));
        assert_ne!(big.px, back.px, "a turn one way is not drawn like a turn the other way");
        // a tilt is another mark, beside or alone; both together draw more than either
        let tilt = compose_step_page((620, 877), &step_page(Some(Turn { yaw: 0.0, pitch: 40.0 }), vec![]));
        let both = compose_step_page((620, 877), &step_page(Some(Turn { yaw: 90.0, pitch: 40.0 }), vec![]));
        let turn_only = compose_step_page((620, 877), &step_page(Some(Turn { yaw: 90.0, pitch: 0.0 }), vec![]));
        assert!(red(&tilt) > 40);
        assert!(red(&both) > red(&turn_only) + 30 && red(&both) > red(&tilt));
        // a few degrees are not worth a mark
        assert_eq!(red(&compose_step_page((620, 877), &step_page(Some(Turn { yaw: 3.0, pitch: 2.0 }), vec![]))), 0);
        // the mark sits on the picture, towards its top right corner
        let l = step_layout((620, 877), 0, 0).picture;
        let (mut sx, mut n) = (0i64, 0i64);
        for i in 0..big.w * big.h {
            let p = &big.px[i as usize * 4..i as usize * 4 + 3];
            if p[0] > 180 && p[1] < 110 && p[2] < 110 { sx += (i % big.w) as i64; n += 1; }
        }
        assert!(sx / n.max(1) > (l[0] + l[2] / 2) as i64, "in the right half of the picture");
    }

    #[test]
    fn a_landscape_page_gives_the_picture_the_room_of_the_page_not_of_the_callout() {
        let portrait = step_layout((620, 877), 8, 0);
        let landscape = step_layout((877, 620), 8, 0);
        let area = |l: &StepLayout| l.picture[2] * l.picture[3];
        // the picture takes a good share of each page...
        assert!(area(&portrait) as f32 > 0.35 * (620 * 877) as f32, "portrait picture {:?}", portrait.picture);
        assert!(area(&landscape) as f32 > 0.35 * (877 * 620) as f32, "landscape picture {:?}", landscape.picture);
        // ...and in landscape it sits beside the numbers and the callout, which are a column on the left
        let [bx, _, bw, _] = landscape.callout.unwrap();
        assert!(landscape.picture[0] >= bx + bw, "the picture starts after the callout");
        assert!(landscape.picture[0] >= landscape.numbers[0] + landscape.numbers[2], "and after the numbers");
        assert!(landscape.cell <= 620 / 6, "cells follow the short side");
        // in portrait the callout is right of the numbers, not under them
        let [cx, _, _, _] = portrait.callout.unwrap();
        assert!(cx >= portrait.numbers[0] + portrait.numbers[2], "right of the numbers");
        // nothing overflows the page
        for (l, w, h) in [(&portrait, 620, 877), (&landscape, 877, 620)] {
            assert!(l.picture[0] + l.picture[2] <= w && l.picture[1] + l.picture[3] <= h, "{:?}", l.picture);
            let [bx, by, bw, bh] = l.callout.unwrap();
            assert!(bx + bw <= w && by + bh <= h, "callout {:?}", l.callout);
        }
    }

    #[test]
    fn step_page_has_callout_picture_and_numbers() {
        let page = StepPage {
            step: 7,
            page: 3,
            total_steps: 40,
            chapter_step: None,
            picture: pic(80, 60, [200, 20, 20, 255]),
            callout: vec![PartCell { label: "2x".into(), thumb: Some(pic(20, 20, [0, 0, 200, 255])), note: vec![], alt: String::new() }],
            multiplier: Some(2),
            gauges: vec![],
            rotation: None,
        };
        let c = compose_step_page((620, 877), &page);
        assert_eq!((c.w, c.h), (620, 877));
        let l = step_layout((620, 877), 1, 0);
        // the numbers (top left) and the callout frame are inked
        assert!(dark(&c, 0, 0, l.numbers[0] + l.numbers[2], l.numbers[1] + l.numbers[3]) > 100);
        let [bx, by, bw, bh] = l.callout.unwrap();
        assert!(dark(&c, bx, by, bx + bw, by + bh) > 50);
        // the red picture sits in the middle of its place
        let [px, py, pw, ph] = l.picture;
        let mid = (((py + ph / 2) as u32 * 620 + (px + pw / 2) as u32) * 4) as usize;
        assert_eq!(&c.px[mid..mid + 3], &[200, 20, 20]);
    }

    #[test]
    fn a_gauge_shows_the_part_at_real_size_with_its_dimension_and_makes_room() {
        // a "part" picture 300 x 30 px of dark ink: drawn 5 studs of 20 px wide, whatever its own size
        let part = Picture { w: 300, h: 30, px: (0..300 * 30).flat_map(|_| [10u8, 10, 10, 255]).collect() };
        let g = Gauge { studs: 5.0, stud_px: 20.0, picture: Some(part) };
        assert_eq!(g.length_px(), 100.0);
        assert_eq!(g.picture_h(), 10);
        assert_eq!(g.height(), 10 + g.cote_h() + g.gap());
        assert_eq!(gauges_height(&[g.clone(), g.clone(), g.clone(), g.clone()]), 3 * g.height(), "three at most");
        let base = compose_step_page((620, 877), &step_page(None, vec![]));
        let with = compose_step_page((620, 877), &step_page(None, vec![g.clone()]));
        let ink = |c: &Canvas| (0..c.w as i32 * c.h as i32).filter(|i| c.px[*i as usize * 4] < 80).count();
        assert!(ink(&with) > ink(&base) + 500, "the part and its dimension line add ink");
        // the gauges start at the left margin, now that no big number is there
        let m = step_layout((620, 877), 0, 0).m;
        let widest = (700..877).map(|y| { let (mut best, mut run) = (0, 0); for x in m - 2..620 { if with.px[((y * 620 + x) * 4) as usize] < 40 { run += 1; best = best.max(run) } else { run = 0 } } best }).max().unwrap();
        assert!((98..=104).contains(&widest), "100 px wide, got {widest}");
        // tall gauges take room from the picture, short ones do not
        let free = step_layout((620, 877), 4, 0).picture[3];
        assert_eq!(step_layout((620, 877), 4, 0).picture[3], free);
        assert!(step_layout((620, 877), 4, 400).picture[3] < free, "a tall stack makes the picture shorter");
        assert_eq!(Gauge { studs: 5.0, stud_px: 1.0, picture: None }.label(), "5");
        assert_eq!(Gauge { studs: 4.5, stud_px: 1.0, picture: None }.label(), "4.5");
        // a gauge too long for the page is left out
        let long = compose_step_page((620, 877), &step_page(None, vec![Gauge { studs: 40.0, stud_px: 20.0, picture: None }]));
        assert_eq!(ink(&long), ink(&base));
    }

    #[test]
    fn the_cover_has_the_title_the_model_the_counts_and_the_credits() {
        let texts = PageTexts { library: Some("Parts: LDraw library, CC BY 2.0, release 2026-10".into()), generated: "Made with Tessera v0.1.0.".into(), ..Default::default() };
        let info = CoverInfo { title: "42110".into(), subtitle: "Land Rover Defender".into(), steps: 407, chapters: 27, parts: 3012, texts, full: false };
        let model = pic(100, 60, [20, 120, 40, 255]);
        let c = compose_cover_page((620, 877), &info, Some(&model));
        let [px, py, pw, ph] = cover_picture_box((620, 877), false);
        let i = (((py + ph / 2) as u32 * 620 + (px + pw / 2) as u32) * 4) as usize;
        assert_eq!(&c.px[i..i + 3], &[20, 120, 40], "the finished model is in the middle of its box");
        // the title is big (a lot of ink in the top part), the credits sit in a grey box at the bottom
        assert!(dark(&c, 0, 60, 620, 200) > 1500, "a big title");
        let [bx, by, _, bh] = cover_geom((620, 877), "42110", false).credits;
        assert_eq!(c.px[(((by + bh / 2) as u32 * 620 + (bx + 3) as u32) * 4) as usize..][..3], [243, 243, 245], "the credits' box");
        assert!(dark(&c, 0, 780, 620, 877) > 15, "the credits' lines (very small type)");
        // without a library line there is one line less
        let without = compose_cover_page((620, 877), &CoverInfo { texts: PageTexts { library: None, generated: String::new(), ..Default::default() }, ..info.clone() }, None);
        assert!(dark(&without, 0, 780, 620, 877) < dark(&c, 0, 780, 620, 877));
        // a wide page puts the model on the right
        let w = compose_cover_page((877, 620), &info, Some(&model));
        let [px, _, _, _] = cover_picture_box((877, 620), false);
        assert!(px > 877 / 3, "the model is on the right: {px}");
        assert_eq!((w.w, w.h), (877, 620));
        // big counts are written with a thin gap
        assert_eq!(fill("steps {0} to {1}", &["1".into(), "9".into()]), "steps 1 to 9");
    }

    #[test]
    fn a_full_cover_runs_the_picture_under_the_band_and_puts_the_words_on_cards() {
        let info = CoverInfo { title: "42110".into(), subtitle: "Land Rover Defender".into(), steps: 407, chapters: 27, parts: 3012, texts: PageTexts::default(), full: true };
        for size in [(620u32, 877u32), (877, 620)] {
            let [px, py, pw, ph] = cover_picture_box(size, true);
            let model = pic(pw as u32, ph as u32, [20, 120, 40, 255]);
            let c = compose_cover_page(size, &info, Some(&model));
            assert_eq!([px, pw], [0, size.0 as i32], "the picture is as wide as the page");
            assert_eq!(py + ph, size.1 as i32, "and runs to the foot of the page");
            // a corner of the picture is square: its colour is there
            let i = (((py + 2) as u32 * size.0 + 2) * 4) as usize;
            assert_eq!(&c.px[i..i + 3], &[20, 120, 40]);
            // the model's place is inside the picture
            let [mx, my, mw, mh] = cover_model_box(size, true);
            assert!(mx >= px && my >= py && mx + mw <= px + pw && my + mh <= py + ph);
        }
    }

    #[test]
    fn a_chapter_page_has_its_badge_name_range_picture_and_a_leader_to_the_block() {
        let info = ChapterInfo { number: 27, name: "rooftrunk".into(), first_step: 396, last_step: 407, total_steps: 407, texts: PageTexts::default() };
        let model = pic(200, 100, [250, 250, 250, 255]);
        let c = compose_chapter_page((620, 877), &info, Some(&model), Some((150.0, 40.0)));
        let g = chapter_geom((620, 877));
        let [bx, by, bs, _] = g.badge;
        // the badge is amber
        let i = (((by + 4) as u32 * 620 + (bx + 4) as u32) * 4) as usize;
        assert_eq!(&c.px[i..i + 3], &[255, 179, 0]);
        let _ = bs;
        // the name is big, the label and the first step have ink, the leader reaches the picture
        assert!(dark(&c, g.name.0 as i32, g.name.1 as i32, 620, g.name.1 as i32 + 40) > 400, "the name");
        let [lx, ly, lw, lh] = g.label;
        assert!(dark(&c, lx, ly, lx + lw, ly + lh) > 200, "the label");
        let [px, py, pw, ph] = g.picture;
        let none = compose_chapter_page((620, 877), &info, Some(&model), None);
        assert!(dark(&c, px, py, px + pw, py + ph) > dark(&none, px, py, px + pw, py + ph) + 30, "a dotted line and a point in the picture");
        assert!(dark(&c, 0, (877.0 * 0.86) as i32, 620, 877) > 200, "the first step");
        // wide page: the picture is on the right
        assert!(chapter_picture_box((877, 620))[0] > 877 / 3);
        let wide = compose_chapter_page((877, 620), &info, Some(&model), Some((50.0, 50.0)));
        assert_eq!((wide.w, wide.h), (877, 620));
    }

    #[test]
    fn parts_page_grid() {
        let cells: Vec<PartCell> = (0..12).map(|i| PartCell { label: format!("{}x · {}", i + 1, 3000 + i), thumb: None, note: vec![], alt: String::new() }).collect();
        let c = compose_parts_page((620, 877), &cells, 4, 3, 2);
        assert!(dark(&c, 0, 0, 620, 877) > 500);
    }

    #[test]
    fn png_and_pdf_encode() {
        let c = Canvas::new(32, 16, [10, 200, 30, 255]);
        let png = encode_png(&c).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let pdf = encode_pdf(&[c.clone(), c], 150.0).unwrap();
        assert!(pdf.starts_with(b"%PDF-1.4"));
        let find = |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).rposition(|w| w == needle);
        assert!(find(&pdf, b"/Count 2").is_some() && find(&pdf, b"startxref").is_some() && pdf.ends_with(b"%%EOF\n"));
        // the xref offset points at the table
        let pos = find(&pdf, b"startxref\n").unwrap() + 10;
        let xref: usize = String::from_utf8_lossy(&pdf[pos..]).lines().next().unwrap().parse().unwrap();
        assert!(pdf[xref..].starts_with(b"xref"));
    }

    #[test]
    fn a_page_is_cut_in_two_either_way() {
        assert_eq!(step_slots((620, 877), 46, 2, false, false), vec![[0, 46, 620, 415], [0, 461, 620, 415]]);
        assert_eq!(step_slots((877, 620), 65, 2, true, false), vec![[0, 65, 438, 555], [438, 65, 439, 555]]);
        // side by side is for two steps only
        assert_eq!(step_slots((620, 877), 46, 3, false, true), vec![[0, 46, 620, 415], [0, 461, 310, 416], [310, 461, 310, 416]]);
        assert_eq!(step_slots((620, 877), 46, 4, false, true).len(), 4);
        assert_eq!(step_slots((620, 877), 46, 3, true, false).len(), 3);
        assert!(step_slots((620, 877), 46, 3, true, false).iter().all(|s| s[2] == 620));
        let [a, b] = attach_slots((620, 877), 46, 1.0 / 3.0, false);
        assert_eq!((a, b), ([0, 46, 620, 277], [0, 323, 620, 554]));
        // a narrow half keeps numbers that fit it, and leaves the callout room
        let l = step_layout((310, 830), 4, 0);
        assert!(l.number < 40.0 && l.callout.is_some_and(|[x, _, w, _]| x + w <= 310), "{l:?}");
    }

    #[test]
    fn a_description_breaks_at_the_spaces_and_keeps_its_own_lines() {
        let one = Canvas::wrap("alpha beta gamma delta", 10.0, 1000.0);
        assert_eq!(one, vec!["alpha beta gamma delta"]);
        let narrow = Canvas::wrap("alpha beta gamma delta", 10.0, Canvas::text_width("alpha beta", 10.0) + 1.0);
        assert!(narrow.len() >= 2 && narrow.iter().all(|l| Canvas::text_width(l, 10.0) <= Canvas::text_width("alpha beta", 10.0) + 1.0), "{narrow:?}");
        assert_eq!(Canvas::wrap("a\nb", 10.0, 1000.0), vec!["a", "b"]);
    }
}
