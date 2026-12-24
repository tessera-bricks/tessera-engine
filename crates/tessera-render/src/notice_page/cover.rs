//! The cover and the pages that open a chapter.

use super::*;

/// What the cover shows besides the finished model.
#[derive(Debug, Clone, PartialEq)]
pub struct CoverInfo {
    pub title: String,
    pub subtitle: String,
    pub steps: u32,
    pub chapters: u32,
    pub parts: u32,
    pub texts: PageTexts,
    /// The picture covers the page and the words sit on cards (the mockup's "plein cadre"), instead of a framed picture.
    pub full: bool,
}

/// The cover as the mockup draws it (`notice_pages_v2` and `cover_fullbleed` in the design file): everything is in
/// units of 1/620 of a portrait page's width (1/877 of a landscape one), so it follows the page size.
pub(super) struct CoverGeom {
    pub(super) full: bool,
    /// The unit, px.
    pub(super) u: f32,
    pub(super) title: (f32, f32),
    pub(super) title_size: f32,
    pub(super) subtitle: (f32, f32),
    pub(super) subtitle_size: f32,
    pub(super) picture: [i32; 4],
    /// Where the model is framed, inside the picture (page pixels): the picture itself, or a part of it when it
    /// is stretched over the page.
    pub(super) model: [i32; 4],
    /// Where the counts start (x, y of the figures), the gap between two of them, the figures' size and the labels'.
    pub(super) stats: (i32, i32, i32),
    pub(super) stat_size: f32,
    pub(super) label_size: f32,
    pub(super) label_dy: f32,
    /// The card under the counts (full layout).
    pub(super) stats_card: [i32; 4],
    pub(super) credits: [i32; 4],
    /// The credits box: text size of the first line and of the others, and the lines' tops from the box's top.
    pub(super) credit_sizes: (f32, f32),
    pub(super) credit_lines: [f32; 3],
    pub(super) credit_pad: f32,
}

pub(super) fn cover_geom(size: (u32, u32), title: &str, full: bool) -> CoverGeom {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let hb = header_height(size.0) as f32;
    let m = w.min(h) / 24.0;
    let under_band = [0, hb as i32, size.0 as i32, size.1 as i32 - hb as i32];
    if w > h {
        let u = w / 877.0;
        // the counts sit just over the footer, so the model has the rest of the height
        let foot = h - 40.0 * u;
        let model = [(w * 0.42) as i32, (hb + m * 0.5) as i32, (w * 0.58 - m * 0.6) as i32, (foot - 8.0 * u - hb - m * 0.5) as i32];
        if full {
            return CoverGeom {
                full,
                u,
                title: (40.0 * u + 26.0 * u, 95.0 * u + 20.0 * u),
                title_size: fitted(title, 70.0 * u, 360.0 * u - 52.0 * u),
                subtitle: (0.0, 0.0),
                subtitle_size: 24.0 * u,
                picture: under_band,
                model,
                stats: ((40.0 * u + 20.0 * u) as i32, (foot - 14.0 * u - 96.0 * u + 14.0 * u) as i32, (120.0 * u) as i32),
                stat_size: 32.0 * u,
                label_size: 12.0 * u,
                label_dy: 38.0 * u,
                stats_card: [(40.0 * u) as i32, (foot - 14.0 * u - 96.0 * u) as i32, (360.0 * u) as i32, (96.0 * u) as i32],
                credits: footer(size, u),
                credit_sizes: (7.0 * u, 6.4 * u),
                credit_lines: [7.0 * u, 17.0 * u, 27.0 * u],
                credit_pad: 40.0 * u,
            };
        }
        // wide page: the words on the left, the model on the right
        let col = w * 0.38;
        let ts = fitted(title, w * 0.1, col);
        let title_y = hb + h * 0.12;
        let sub_y = title_y + ts * 1.15;
        CoverGeom {
            full,
            u,
            title: (m * 1.6, title_y),
            title_size: ts,
            subtitle: (m * 1.6, sub_y),
            subtitle_size: w * 0.026,
            picture: model,
            model,
            stats: ((m * 1.6) as i32, (foot - 18.0 * u - w * 0.062 * 1.15 - w * 0.021 * 1.2) as i32, (col / 3.0) as i32),
            stat_size: w * 0.062,
            label_size: w * 0.021,
            label_dy: w * 0.062 * 1.15,
            stats_card: [0; 4],
            credits: footer(size, u),
            credit_sizes: (7.0 * u, 6.4 * u),
            credit_lines: [7.0 * u, 17.0 * u, 27.0 * u],
            credit_pad: 40.0 * u,
        }
    } else {
        let u = w / 620.0;
        // the counts sit just over the footer (a card 84 high, or the bare figures 64), the model has what is above them
        let foot = h - 40.0 * u;
        let stats_top = if full { foot - 12.0 * u - 84.0 * u } else { foot - 14.0 * u - 64.0 * u };
        let model = [(30.0 * u) as i32, (232.0 * u) as i32, (560.0 * u) as i32, (stats_top - 14.0 * u - 232.0 * u).max(120.0 * u) as i32];
        if full {
            return CoverGeom {
                full,
                u,
                title: (30.0 * u + 26.0 * u, 70.0 * u + 18.0 * u),
                title_size: fitted(title, 75.0 * u, 560.0 * u - 52.0 * u),
                subtitle: (0.0, 0.0),
                subtitle_size: 24.0 * u,
                picture: under_band,
                model,
                stats: ((30.0 * u + 20.0 * u) as i32, (stats_top + 12.0 * u) as i32, (560.0 * u / 3.0) as i32),
                stat_size: 32.0 * u,
                label_size: 12.5 * u,
                label_dy: 38.0 * u,
                stats_card: [(30.0 * u) as i32, stats_top as i32, (560.0 * u) as i32, (84.0 * u) as i32],
                credits: footer(size, u),
                credit_sizes: (7.0 * u, 6.4 * u),
                credit_lines: [7.0 * u, 17.0 * u, 27.0 * u],
                credit_pad: 30.0 * u,
            };
        }
        let ts = fitted(title, 96.0 * u, w - 2.0 * 40.0 * u);
        CoverGeom {
            full,
            u,
            title: (40.0 * u, 57.0 * u),
            title_size: ts,
            subtitle: (42.0 * u, 167.0 * u),
            subtitle_size: 30.0 * u,
            picture: model,
            model,
            stats: ((40.0 * u) as i32, stats_top as i32, (190.0 * u) as i32),
            stat_size: 38.0 * u,
            label_size: 13.0 * u,
            label_dy: 48.0 * u,
            stats_card: [0; 4],
            credits: footer(size, u),
            credit_sizes: (7.0 * u, 6.4 * u),
            credit_lines: [7.0 * u, 17.0 * u, 27.0 * u],
            credit_pad: 30.0 * u,
        }
    }
}

/// The credits: a footer across the whole page, in very small type (page pixels).
pub(super) fn footer(size: (u32, u32), u: f32) -> [i32; 4] {
    let h = (40.0 * u) as i32;
    [0, size.1 as i32 - h, size.0 as i32, h]
}

/// Where the finished model is framed in the cover's picture (page pixels): with the full layout the picture is
/// bigger than that, so the ground and sky reach the edges of the page while the model stays where it is.
pub fn cover_model_box(size: (u32, u32), full: bool) -> [i32; 4] {
    cover_geom(size, "", full).model
}

/// Where the finished model's picture goes on the cover, so it can be drawn at that size.
pub fn cover_picture_box(size: (u32, u32), full: bool) -> [i32; 4] {
    cover_geom(size, "", full).picture
}

/// A card for words over a picture: nearly white, a hairline round it.
pub(super) fn card(c: &mut Canvas, rect: [i32; 4], r: f32) {
    let [x, y, w, h] = rect;
    c.fill_rrect(x, y, w, h, r, CARD_LINE);
    c.fill_rrect(x + 1, y + 1, w - 2, h - 2, (r - 1.0).max(0.0), CARD);
}

/// The cover: the title, the finished model, the counts, and the credits (library, trademark, who made it).
/// The band at the top is the caller's.
pub fn compose_cover_page(size: (u32, u32), info: &CoverInfo, picture: Option<&Picture>) -> Canvas {
    let mut c = Canvas::new(size.0, size.1, PAPER);
    let g = cover_geom(size, &info.title, info.full);
    if let Some(p) = picture {
        let [x, y, bw, bh] = g.picture;
        c.draw_picture(p, x, y, bw, bh);
    }
    let radius = 8.0 * g.u;
    let digits = |n: u32| {
        // thousands with a thin gap: 3 012
        let d = n.to_string();
        d.as_bytes().rchunks(3).rev().map(|c| String::from_utf8_lossy(c).to_string()).collect::<Vec<_>>().join(" ")
    };
    // the three figures share one size: the biggest that lets each fit its column
    let figures = [digits(info.steps), digits(info.chapters), digits(info.parts)];
    let figure_size = figures.iter().map(|t| fitted(t, g.stat_size, g.stats.2 as f32 * if g.full { 0.8 } else { 0.92 })).fold(g.stat_size, f32::min);
    if g.full {
        // the title card: as wide as its words, with the accent bar on its left
        let (tw, sw) = (Canvas::text_width(&info.title, g.title_size), Canvas::text_width(&info.subtitle, g.subtitle_size));
        let pad = 26.0 * g.u;
        let (cx, cy) = (g.title.0 - pad, g.title.1 - 18.0 * g.u);
        let sub_h = if info.subtitle.is_empty() { 0.0 } else { g.subtitle_size * 1.25 + 4.0 * g.u };
        let ch = 18.0 * g.u + g.title_size * 1.2 + sub_h + 16.0 * g.u;
        card(&mut c, [cx as i32, cy as i32, (tw.max(sw) + 2.0 * pad) as i32, ch as i32], radius);
        c.fill_rrect(cx as i32, cy as i32, (5.0 * g.u).max(2.0) as i32, ch as i32, 2.5 * g.u, AMBER);
        c.text(&info.title, g.title.0, g.title.1, g.title_size, INK);
        if !info.subtitle.is_empty() {
            c.text(&info.subtitle, g.title.0 + 1.0, g.title.1 + g.title_size * 1.2 + 4.0 * g.u, g.subtitle_size, [68, 70, 77, 255]);
        }
        // the counts, in one card with a hairline between them
        card(&mut c, g.stats_card, radius);
        let [kx, ky, kw, kh] = g.stats_card;
        let (sx, sy, sw) = g.stats;
        for (k, (n, label)) in [(info.steps, &info.texts.steps), (info.chapters, &info.texts.chapters), (info.parts, &info.texts.parts)].iter().enumerate() {
            let x = (sx + k as i32 * sw) as f32;
            if k > 0 {
                c.fill_rect(kx + k as i32 * kw / 3, ky + kh / 5, 1.max((g.u) as i32), kh * 3 / 5, CARD_LINE);
            }
            let _ = n;
            let text = &figures[k];
            c.text(text, x, sy as f32, figure_size, INK);
            c.text(label, x + 1.0, sy as f32 + g.label_dy, g.label_size, GREY);
        }
    } else {
        c.text(&info.title, g.title.0, g.title.1, g.title_size, INK);
        c.text(&info.subtitle, g.subtitle.0, g.subtitle.1, g.subtitle_size, [68, 70, 77, 255]);
        let (sx, sy, sw) = g.stats;
        for (k, (n, label)) in [(info.steps, &info.texts.steps), (info.chapters, &info.texts.chapters), (info.parts, &info.texts.parts)].iter().enumerate() {
            let x = (sx + k as i32 * sw) as f32;
            let _ = n;
            let text = &figures[k];
            c.text(text, x, sy as f32, figure_size, INK);
            c.text(label, x + 2.0, sy as f32 + g.label_dy, g.label_size, GREY);
        }
    }
    let [bx, by, bw, bh] = g.credits;
    if g.full {
        c.fill_rect(bx, by, bw, bh, CARD);
        c.fill_rect(bx, by, bw, 1, CARD_LINE);
    } else {
        c.fill_rect(bx, by, bw, bh, [243, 243, 245, 255]);
    }
    let mut lines: Vec<(String, Rgba, f32)> = vec![];
    if let Some(l) = &info.texts.library {
        lines.push((l.clone(), [51, 53, 60, 255], g.credit_sizes.0));
    }
    lines.push((info.texts.lego.clone(), GREY, g.credit_sizes.1));
    if !info.texts.generated.is_empty() {
        lines.push((info.texts.generated.clone(), GREY, g.credit_sizes.1));
    }
    for (k, (t, col, ts)) in lines.into_iter().enumerate() {
        let size = fitted(&t, ts, bw as f32 - 2.0 * g.credit_pad);
        c.text(&t, bx as f32 + g.credit_pad, by as f32 + g.credit_lines[k], size, col);
    }
    c
}

/// What a chapter's opening page shows besides the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct ChapterInfo {
    /// 1-based, as in the band.
    pub number: usize,
    pub name: String,
    pub first_step: u32,
    pub last_step: u32,
    pub total_steps: u32,
    pub texts: PageTexts,
}

pub(super) struct ChapterGeom {
    pub(super) badge: [i32; 4],
    pub(super) name: (f32, f32),
    pub(super) name_w: f32,
    pub(super) detail: (f32, f32),
    pub(super) picture: [i32; 4],
    pub(super) label: [i32; 4],
    pub(super) first: (f32, f32),
}

pub(super) fn chapter_geom(size: (u32, u32)) -> ChapterGeom {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let hb = header_height(size.0) as f32;
    let m = w.min(h) / 24.0;
    if w > h {
        let badge = h * 0.2;
        let col = w * 0.4;
        let by = hb + m * 1.4;
        ChapterGeom {
            badge: [(m * 1.6) as i32, by as i32, badge as i32, badge as i32],
            name: (m * 1.6 + badge + m * 0.6, by + badge * 0.08),
            name_w: col - badge - m,
            detail: (m * 1.6 + badge + m * 0.6, by + badge * 0.66),
            picture: [(w * 0.44) as i32, (hb + m) as i32, (w * 0.56 - m) as i32, (h - hb - 2.0 * m) as i32],
            label: [(m * 1.6) as i32, (h * 0.52) as i32, (col - m) as i32, (h * 0.12) as i32],
            first: (m * 1.6, h * 0.72),
        }
    } else {
        let badge = w * 0.155;
        let by = hb + h * 0.043;
        let pic_y = hb + h * 0.187;
        let pic_h = h * 0.55;
        ChapterGeom {
            badge: [(m * 1.6) as i32, by as i32, badge as i32, badge as i32],
            name: (m * 1.6 + badge + w * 0.032, by + badge * 0.1),
            name_w: w - (m * 1.6 + badge + w * 0.032) - m,
            detail: (m * 1.6 + badge + w * 0.032 + 2.0, by + badge * 0.68),
            picture: [m as i32, pic_y as i32, (w - 2.0 * m) as i32, pic_h as i32],
            label: [(w - m - w * 0.39) as i32, (pic_y + pic_h + h * 0.012) as i32, (w * 0.39) as i32, (h * 0.05) as i32],
            first: (m * 1.6, h * 0.88),
        }
    }
}

/// Where the picture of a chapter's opening page goes.
pub fn chapter_picture_box(size: (u32, u32)) -> [i32; 4] {
    chapter_geom(size).picture
}

/// A chapter's opening page: its number and name, the steps it holds, the whole model in outline with the
/// chapter's block in colour (`picture`), and a dotted line from a label to that block (`leader`: its
/// place in the picture, in the picture's own pixels). The band at the top is the caller's.
pub fn compose_chapter_page(size: (u32, u32), info: &ChapterInfo, picture: Option<&Picture>, leader: Option<(f32, f32)>) -> Canvas {
    const AMBER: Rgba = [255, 179, 0, 255];
    let mut c = Canvas::new(size.0, size.1, PAPER);
    let g = chapter_geom(size);
    let w = size.0 as f32;
    let [bx, by, bs, _] = g.badge;
    c.fill_rect(bx, by, bs, bs, AMBER);
    let num = info.number.to_string();
    let ns = fitted(&num, bs as f32 * 0.52, bs as f32 * 0.8);
    c.text(&num, bx as f32 + (bs as f32 - Canvas::text_width(&num, ns)) / 2.0, by as f32 + (bs as f32 - ns) * 0.42, ns, [26, 26, 31, 255]);
    let name_size = fitted(&info.name, w.min(size.1 as f32) * 0.07, g.name_w);
    c.text(&info.name, g.name.0, g.name.1, name_size, INK);
    let range = fill(&info.texts.chapter_range, &[info.first_step.to_string(), info.last_step.to_string(), (info.last_step + 1 - info.first_step).to_string()]);
    c.text(&range, g.detail.0, g.detail.1, w.min(size.1 as f32) * 0.023, GREY);
    let [px, py, pw, ph] = g.picture;
    if let Some(p) = picture {
        c.draw_picture(p, px, py, pw, ph);
        if let Some((lx, ly)) = leader {
            // the same fit as draw_picture: where the point lands on the page
            let s = (pw as f32 / p.w as f32).min(ph as f32 / p.h as f32);
            let (ox, oy) = (px as f32 + (pw as f32 - p.w as f32 * s) / 2.0, py as f32 + (ph as f32 - p.h as f32 * s) / 2.0);
            let (tx, ty) = (ox + lx * s, oy + ly * s);
            let [lbx, lby, lbw, _] = g.label;
            c.dashed_line(lbx as f32 + lbw as f32 * 0.3, lby as f32, tx, ty, 2, 6.0, 4.0, INK);
            c.fill_rect(tx as i32 - 4, ty as i32 - 4, 8, 8, INK);
        }
    }
    let [lbx, lby, lbw, lbh] = g.label;
    c.fill_rect(lbx, lby, lbw, lbh, PAPER);
    c.stroke_rect(lbx, lby, lbw, lbh, 2, INK);
    let ls = (lbh as f32 * 0.26).max(9.0);
    let name = format!("{} · {}", info.number, info.name);
    c.text(&info.texts.chapter_builds, lbx as f32 + ls, lby as f32 + lbh as f32 * 0.12, ls * 0.85, GREY);
    c.text(&name, lbx as f32 + ls, lby as f32 + lbh as f32 * 0.5, fitted(&name, ls * 1.05, lbw as f32 - 2.0 * ls), INK);
    let (fx, fy) = g.first;
    c.text(&info.texts.chapter_first, fx, fy, w.min(size.1 as f32) * 0.019, GREY);
    let first = info.first_step.to_string();
    let big = w.min(size.1 as f32) * 0.09;
    c.text(&first, fx, fy + big * 0.38, big, INK);
    c.text(&format!("/ {}", info.total_steps), fx + Canvas::text_width(&first, big) + big * 0.15, fy + big * 0.38 + big * 0.55, big * 0.3, GREY_LIGHT);
    c
}
