//! The page of a building step.

use super::*;

/// One cell of a callout or of the parts list: a thumbnail of the part and its label.
#[derive(Debug, Clone, PartialEq)]
pub struct PartCell {
    /// e.g. `2x` in a callout, `8x · 3001` in the parts list.
    pub label: String,
    pub thumb: Option<Picture>,
    /// Smaller lines under the label: what the part stands for.
    pub note: Vec<String>,
    /// What a PDF search finds on the thumbnail (the part's number and name); never drawn.
    pub alt: String,
}

/// The credit line at the foot of a page: the logo, the program's name, its version.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Banner {
    pub name: &'static str,
    pub version: &'static str,
}

/// The logo, decoded once.
pub(super) fn logo() -> Option<&'static Picture> {
    static LOGO: std::sync::OnceLock<Option<Picture>> = std::sync::OnceLock::new();
    LOGO.get_or_init(|| {
        let img = image::load_from_memory_with_format(include_bytes!("../../assets/tessera-logo-64.png"), image::ImageFormat::Png).ok()?.into_rgba8();
        let (w, h) = img.dimensions();
        Some(Picture { w, h, px: img.into_raw() })
    })
    .as_ref()
}

/// What the band at the top of a page holds (see [`Canvas::draw_header`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Header {
    /// The logo's name and the version, on the left.
    pub banner: Option<Banner>,
    /// The chapters from the current one on, each as "8 · backbottom": the first is lit, the others grey.
    pub crumbs: Vec<String>,
    /// The page (in the plan) each of `crumbs` opens: a PDF makes them links.
    pub crumb_pages: Vec<usize>,
    /// Words on the right of the band (the cover has no chapters).
    pub right: Option<String>,
}

/// Height of the band at the top of a page `page_w` pixels wide.
pub fn header_height(page_w: u32) -> i32 {
    ((page_w as f32 * 0.074).round() as i32).max(24)
}

/// How much the view turned since the step before, in degrees: `yaw` round the vertical axis (positive:
/// the model turns clockwise seen from above), `pitch` tilted (positive: the view comes up).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    pub yaw: f32,
    pub pitch: f32,
}

/// A part of the step shown at real size, to hold the real one against it: its picture seen from the
/// side, the long way, with a dimension line under it that says how many studs it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Gauge {
    /// The length, in studs (a stud is 8 mm): the number on the dimension line.
    pub studs: f32,
    /// How many pixels a stud is on this page (8 mm at the page's resolution).
    pub stud_px: f32,
    /// The part seen from the side, cropped to its outline and laid horizontally. Drawn as wide as
    /// `studs` studs, so at real size. `None`: a plain axle is drawn instead.
    pub picture: Option<Picture>,
}

impl Gauge {
    pub fn length_px(&self) -> f32 {
        self.studs * self.stud_px
    }

    /// `5`, or `4.5` for a half stud.
    pub fn label(&self) -> String {
        if (self.studs - self.studs.round()).abs() < 0.15 { format!("{:.0}", self.studs) } else { format!("{:.1}", self.studs) }
    }

    /// Height of the part's picture at real size (an axle is 4.8 mm across when there is no picture).
    pub(super) fn picture_h(&self) -> i32 {
        match &self.picture {
            Some(p) if p.w > 0 => ((p.h as f32 * self.length_px() / p.w as f32).round() as i32).max(4),
            _ => ((self.stud_px * 0.6).round() as i32).max(6),
        }
    }

    /// Height of the dimension line under the picture.
    pub(super) fn cote_h(&self) -> i32 {
        ((self.stud_px * 0.5).round() as i32).max(10)
    }

    pub(super) fn gap(&self) -> i32 {
        ((self.stud_px * 0.25).round() as i32).max(4)
    }

    /// Height of the whole gauge: the picture, the dimension line, the space after it.
    pub fn height(&self) -> i32 {
        self.picture_h() + self.cote_h() + self.gap()
    }
}

/// Height of the stack of gauges at the foot of a page (at most three are drawn).
pub fn gauges_height(gauges: &[Gauge]) -> i32 {
    gauges.iter().take(MAX_GAUGES).map(Gauge::height).sum()
}

/// Gauges on a page.
pub const MAX_GAUGES: usize = 3;

/// What a step page shows.
#[derive(Debug, Clone, PartialEq)]
pub struct StepPage {
    pub step: u32,
    pub page: u32,
    /// How many steps the notice has: "212 / 407".
    pub total_steps: u32,
    /// Which step of its chapter this is, and how many the chapter has: "3 / 13".
    pub chapter_step: Option<(u32, u32)>,
    /// The rendered assembly picture (previous parts faded, arrows already drawn).
    pub picture: Picture,
    /// The callout of the parts added by the step; empty = no callout.
    pub callout: Vec<PartCell>,
    /// "x2" sub-assembly multiplier.
    pub multiplier: Option<u32>,
    /// The parts of the step at real size along the bottom, the longest at the top (at most three).
    pub gauges: Vec<Gauge>,
    /// How the view turned since the step before: a red mark on the picture shows the movement.
    pub rotation: Option<Turn>,
}

/// Where things go on a step page: shared by the page composer and by whoever draws the picture,
/// so the picture is rendered at exactly the size of its place and is never resampled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepLayout {
    /// Margin.
    pub m: i32,
    /// Side of a callout cell.
    pub cell: i32,
    /// Callout cells per row.
    pub cols: i32,
    /// The step numbers, top left: x, y, width, height.
    pub numbers: [i32; 4],
    /// The callout frame: x, y, width, height (`None` without a callout).
    pub callout: Option<[i32; 4]>,
    /// The assembly picture: x, y, width, height.
    pub picture: [i32; 4],
    /// Size of the big step number.
    pub number: f32,
}

/// The layout of a step page of `size` with `callout_len` parts in its callout and `gauges_h` pixels of
/// gauges along the bottom. The step numbers are top left. On a portrait page the callout sits right of
/// them and the picture takes the rest below; on a landscape page the numbers and the callout are a column
/// on the left and the picture takes all the rest, so it is as big as can be. The callout's cells follow
/// the room they have and the short side of the page, never the width alone.
pub fn step_layout(size: (u32, u32), callout_len: usize, gauges_h: i32) -> StepLayout {
    let (w, h) = (size.0 as i32, size.1 as i32);
    let landscape = w > h;
    let m = w.min(h) / 24;
    // (a half page side by side is narrow: the numbers follow its width then, not its height)
    let number = ((h as f32).min(w as f32 * 1.45) / 12.0).max(24.0);
    let numbers = [m, m, (number * 3.3) as i32, (number * 1.55) as i32];
    let foot = gauges_h.max(0);
    let bottom = h - m - foot - if foot > 0 { m / 2 } else { 0 };
    let mut cell = (w.min(h) / 6).max(40);
    let mut cols = callout_len.clamp(1, 4) as i32;
    let mut callout = None;
    let picture = if landscape {
        let mut left = numbers[2];
        if callout_len > 0 {
            cols = callout_len.min(2) as i32;
            let rows = (callout_len as i32 + cols - 1) / cols;
            let (bw, bh) = (cols * cell + m / 2, rows * cell + m / 2);
            callout = Some([m, numbers[1] + numbers[3] + m / 2, bw, bh]);
            left = left.max(bw);
        }
        let x = m + left + m / 2;
        [x, m, (w - x - m).max(1), (bottom - m).max(1)]
    } else {
        let mut row_bottom = numbers[1] + numbers[3];
        if callout_len > 0 {
            let x = m + numbers[2] + m / 2;
            let room = (w - m - x).max(40);
            cols = callout_len.min(4) as i32;
            cell = cell.min(((room - m / 2) / cols).max(32));
            let rows = (callout_len as i32 + cols - 1) / cols;
            let (bw, bh) = (cols * cell + m / 2, rows * cell + m / 2);
            callout = Some([x, m, bw, bh]);
            row_bottom = row_bottom.max(m + bh);
        }
        let py = row_bottom + m / 2;
        [m, py, (w - 2 * m).max(1), (bottom - py).max(1)]
    };
    StepLayout { m, cell, cols, numbers, callout, picture, number }
}

/// Lays out a step page on a `size` canvas (without the band at its top: the page puts that on).
pub fn compose_step_page(size: (u32, u32), p: &StepPage) -> Canvas {
    let (w, h) = (size.0 as i32, size.1 as i32);
    let mut c = Canvas::new(size.0, size.1, PAPER);
    let l = step_layout(size, p.callout.len(), gauges_height(&p.gauges));
    let (m, cell, number) = (l.m, l.cell, l.number);
    // the step numbers, top left: the global number big, "/ total" beside it, the step in its chapter under it
    let [nx, ny, _, _] = l.numbers;
    let step = p.step.to_string();
    c.text(&step, nx as f32, ny as f32, number, INK);
    let small = number * 0.3;
    c.text(&format!("/ {}", p.total_steps), nx as f32 + Canvas::text_width(&step, number) + number * 0.12, ny as f32 + number * 0.62, small, GREY_LIGHT);
    if let Some((i, n)) = p.chapter_step {
        c.text(&format!("{i} / {n}"), nx as f32 + number * 0.06, ny as f32 + number * 1.2, number * 0.2, GREY);
    }
    if let Some([bx, by, bw, bh]) = l.callout {
        let cols = l.cols;
        c.stroke_rect(bx, by, bw, bh, (w / 400).max(2), INK);
        for (i, part) in p.callout.iter().enumerate() {
            let (cx, cy) = (bx + m / 4 + (i as i32 % cols) * cell, by + m / 4 + (i as i32 / cols) * cell);
            if let Some(t) = &part.thumb {
                c.draw_picture(t, cx, cy, cell, cell * 3 / 4);
            }
            c.text_centered(&part.label, (cx + cell / 2) as f32, (cy + cell * 3 / 4) as f32, cell as f32 / 5.0, INK);
            c.hidden_text(&part.alt, cx as f32, (cy + cell / 2) as f32, cell as f32 / 8.0);
        }
    }
    let [px, py, pw, ph] = l.picture;
    c.draw_picture(&p.picture, px, py, pw, ph);
    if let Some(n) = p.multiplier.filter(|&n| n > 1) {
        c.text(&format!("{n}x"), px as f32, py as f32, number * 0.5, INK);
    }
    if let Some(turn) = p.rotation {
        draw_turn_mark(&mut c, px + pw - m * 2, py + m * 2, m, turn);
    }
    // the gauges, along the bottom, the whole width; the page number bottom right when it says something else
    draw_gauges(&mut c, &p.gauges, m, w - m, h - m, number);
    if p.page != p.step {
        let pn = p.page.to_string();
        let ps = number * 0.22;
        c.text(&pn, (w - m) as f32 - Canvas::text_width(&pn, ps), (h - m) as f32 - ps * 1.3, ps, GREY_LIGHT);
    }
    c
}

/// Plots the arc of an ellipse centred on (`cx`, `cy`) from angle `a0` to `a1` (radians, on the screen:
/// increasing is clockwise) as a line `thick` px wide.
pub(super) fn plot_arc(c: &mut Canvas, cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32, thick: i32, color: Rgba) {
    let steps = ((rx.max(ry) * (a1 - a0).abs()) as i32).max(8);
    for k in 0..=steps {
        let a = a0 + (a1 - a0) * k as f32 / steps as f32;
        c.fill_rect((cx + rx * a.cos()).round() as i32 - thick / 2, (cy + ry * a.sin()).round() as i32 - thick / 2, thick, thick, color);
    }
}

/// An arc whose line swells from `t0` to `t1` pixels along its way, like the tail of a curved arrow.
pub(super) fn plot_arc_taper(c: &mut Canvas, cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32, t0: f32, t1: f32, color: Rgba) {
    let steps = ((rx.max(ry) * (a1 - a0).abs() * 1.5) as i32).max(12);
    for k in 0..=steps {
        let f = k as f32 / steps as f32;
        let a = a0 + (a1 - a0) * f;
        let th = (t0 + (t1 - t0) * f).max(1.0);
        let (x, y) = (cx + rx * a.cos(), cy + ry * a.sin());
        let h = th / 2.0;
        for yy in (y - h).floor() as i32..=(y + h).ceil() as i32 {
            for xx in (x - h).floor() as i32..=(x + h).ceil() as i32 {
                if (xx as f32 + 0.5 - x).powi(2) + (yy as f32 + 0.5 - y).powi(2) <= h * h {
                    c.fill_rect(xx, yy, 1, 1, color);
                }
            }
        }
    }
}

/// A solid triangle.
pub(super) fn fill_triangle(c: &mut Canvas, p: [(f32, f32); 3], color: Rgba) {
    let (x0, x1) = (p.iter().map(|q| q.0).fold(f32::MAX, f32::min).floor() as i32, p.iter().map(|q| q.0).fold(f32::MIN, f32::max).ceil() as i32);
    let (y0, y1) = (p.iter().map(|q| q.1).fold(f32::MAX, f32::min).floor() as i32, p.iter().map(|q| q.1).fold(f32::MIN, f32::max).ceil() as i32);
    let side = |a: (f32, f32), b: (f32, f32), x: f32, y: f32| (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = [side(p[0], p[1], fx, fy), side(p[1], p[2], fx, fy), side(p[2], p[0], fx, fy)];
            if d.iter().all(|v| *v >= 0.0) || d.iter().all(|v| *v <= 0.0) {
                c.fill_rect(x, y, 1, 1, color);
            }
        }
    }
}

/// A solid arrow head at the end of an arc of the ellipse (`cx`, `cy`, `rx`, `ry`) that was drawn towards `a1`,
/// from `dir` (+1 when the angle was growing): its base across the arc, its tip along the way the arc was going.
pub(super) fn arc_head(c: &mut Canvas, cx: f32, cy: f32, rx: f32, ry: f32, a1: f32, dir: f32, size: f32, color: Rgba) {
    let (ex, ey) = (cx + rx * a1.cos(), cy + ry * a1.sin());
    let (tx, ty) = (-rx * a1.sin() * dir, ry * a1.cos() * dir);
    let len = (tx * tx + ty * ty).sqrt().max(1e-3);
    let (tx, ty) = (tx / len, ty / len);
    let (nx, ny) = (-ty, tx);
    let half = size * 0.55;
    fill_triangle(c, [(ex + nx * half, ey + ny * half), (ex - nx * half, ey - ny * half), (ex + tx * size * 1.1, ey + ty * size * 1.1)], color);
}

/// The red mark that shows how the view moved since the step before. A turn round the vertical axis is an arc
/// drawn on a flat ring (a turntable seen a little from above): its length is the angle, it goes the way the
/// model turns, and the angle is written under it. A tilt is an arc on a ring seen from the side, beside it.
/// `r` is the ring's radius in pixels. A few degrees draw nothing.
pub(super) fn cx_i(x: f32) -> i32 {
    x.round() as i32
}

pub(super) fn draw_turn_mark(c: &mut Canvas, cx: i32, cy: i32, r: i32, turn: Turn) {
    const RED: Rgba = [229, 57, 53, 255];
    const PALE: Rgba = [245, 190, 188, 255];
    let r = r.max(10) as f32;
    let t = (r / 6.0).round().max(2.0) as i32;
    // both rings side by side: the pair is anchored by its right end, so it stays inside the page
    let both = turn.yaw.abs() >= 5.0 && turn.pitch.abs() >= 5.0;
    let (cxf, cyf) = (cx as f32 - if both { r * 2.2 } else { 0.0 }, cy as f32);
    let size = (r * 0.8).max(9.0);
    let mut label_y = cyf;
    if turn.yaw.abs() >= 5.0 {
        let (rx, ry) = (r * 1.15, r * 0.42);
        // the turntable, faint; the arc is centred on the front of it
        plot_arc(c, cxf, cyf, rx, ry, 0.0, std::f32::consts::TAU, 1.max(t / 3), PALE);
        let span = turn.yaw.abs().min(300.0).to_radians();
        let dir = turn.yaw.signum();
        let mid = std::f32::consts::FRAC_PI_2;
        let (a0, a1) = (mid - dir * span / 2.0, mid + dir * span / 2.0);
        // the turntable's axis, faint, up through its middle
        for k in 0..6 {
            c.fill_rect(cx_i(cxf), (cyf - ry - r * 0.9 + k as f32 * (r * 0.9 + ry) / 6.0) as i32, 1.max(t / 3), ((r * 0.9 + ry) / 12.0).max(1.0) as i32, PALE);
        }
        plot_arc_taper(c, cxf, cyf, rx, ry, a0, a1, t as f32 * 0.5, t as f32 * 1.5, RED);
        arc_head(c, cxf, cyf, rx, ry, a1, dir, t as f32 * 3.2, RED);
        label_y = cyf + ry + 3.0;
        let label = format!("{:.0}°", turn.yaw.abs());
        c.text(&label, cxf - Canvas::text_width(&label, size) / 2.0, label_y, size, RED);
        label_y += size * 1.1;
    }
    if turn.pitch.abs() >= 5.0 {
        // a ring seen from the side, to the right of the turntable (or alone)
        let ox = if turn.yaw.abs() >= 5.0 { r * 2.1 } else { 0.0 };
        let (qx, qy, q) = (cxf + ox, cyf, r * 0.6);
        let span = turn.pitch.abs().min(150.0).to_radians();
        let dir = turn.pitch.signum();
        // seen from the right of the model its front is on the left: the arc is centred there, like the turn's arc
        // is centred on the front of the turntable, and the view coming up sweeps it downward
        let pi = std::f32::consts::PI;
        let (a0, a1) = (pi + dir * span / 2.0, pi - dir * span / 2.0);
        plot_arc(c, qx, qy, q, q, 0.0, std::f32::consts::TAU, 1.max(t / 3), PALE);
        // the axis points at the reader: a dot in the middle
        plot_arc(c, qx, qy, 1.0, 1.0, 0.0, std::f32::consts::TAU, t.max(3) / 2 + 1, RED);
        plot_arc_taper(c, qx, qy, q, q, a0, a1, t as f32 * 0.5, t as f32 * 1.5, RED);
        arc_head(c, qx, qy, q, q, a1, -dir, t as f32 * 3.2, RED);
        let label = format!("{:.0}°", turn.pitch.abs());
        c.text(&label, qx - Canvas::text_width(&label, size * 0.85) / 2.0, qy + q + 3.0, size * 0.85, RED);
    }
    let _ = label_y;
}

/// Draws the gauges in the band at the bottom of a step page, from `x0` to `x1`, the first (the
/// longest) on top, with a `1:1` caption over them. A gauge that does not fit across is left out.
pub(super) fn draw_gauges(c: &mut Canvas, gauges: &[Gauge], x0: i32, x1: i32, bottom: i32, number: f32) {
    let label = (number * 0.2).max(10.0);
    let fits: Vec<&Gauge> = gauges.iter().filter(|g| x0 + g.length_px().round() as i32 + (label * 1.4) as i32 <= x1).take(MAX_GAUGES).collect();
    if fits.is_empty() {
        return;
    }
    let total: i32 = fits.iter().map(|g| g.height()).sum();
    let mut y = bottom - total;
    c.text("1:1", x0 as f32, (y - 3) as f32 - label, label, [110, 110, 110, 255]);
    for g in fits {
        let len = g.length_px().round() as i32;
        let ph = g.picture_h();
        match &g.picture {
            Some(p) => c.draw_picture(p, x0, y, len, ph),
            None => draw_axle(c, x0, y, len, ph, g.stud_px),
        }
        draw_cote(c, x0, y + ph + g.cote_h() / 2, len, g.cote_h(), &g.label(), label);
        y += g.height();
    }
}

/// A dimension line of `len` px with a head at each end and the number on it, the way a drawing
/// measures a part: `cy` is the line's height, `h` the room it has.
pub(super) fn draw_cote(c: &mut Canvas, x: i32, cy: i32, len: i32, h: i32, text: &str, size: f32) {
    let t = ((h as f32 / 12.0).round() as i32).max(1);
    // the two witness lines, as high as the room
    c.fill_rect(x, cy - h / 2, t, h, INK);
    c.fill_rect(x + len - t, cy - h / 2, t, h, INK);
    c.fill_rect(x, cy - t / 2, len, t.max(1), INK);
    // arrow heads pointing outwards to the witness lines
    let head = (h / 2).max(4).min(len / 3);
    for k in 0..head {
        let half = ((head - k) as f32 * 0.4).round() as i32;
        c.fill_rect(x + k, cy - half, 1, 2 * half + 1, INK);
        c.fill_rect(x + len - 1 - k, cy - half, 1, 2 * half + 1, INK);
    }
    // the number, on the line, on a patch of paper
    let w = Canvas::text_width(text, size).ceil() as i32;
    let tx = x + (len - w) / 2;
    c.fill_rect(tx - 4, cy - h / 2, w + 8, h, PAPER);
    c.text(text, tx as f32, cy as f32 - size * 0.55, size, INK);
}

/// A Technic axle seen from the side, 4.8 mm across at real size: the stand-in when a part's own
/// picture could not be drawn. Its arm that faces us (1.8 mm) is lighter than the two beside it.
pub(super) fn draw_axle(c: &mut Canvas, x: i32, y: i32, len: i32, t: i32, stud_px: f32) {
    const BODY: Rgba = [168, 170, 176, 255];
    const ARM: Rgba = [218, 220, 226, 255];
    const SIDE: Rgba = [112, 114, 122, 255];
    let arm = ((stud_px * 0.225).round() as i32).max(2);
    c.fill_rect(x, y, len, t, BODY);
    c.fill_rect(x, y, len, (t - arm) / 2, SIDE);
    c.fill_rect(x, y + (t - arm) / 2 + arm, len, t - (t - arm) / 2 - arm, SIDE);
    c.fill_rect(x, y + (t - arm) / 2, len, arm, ARM);
    c.stroke_rect(x, y, len, t, 2, INK);
}

/// The places of the `n` steps of a page of `page` under a band `hb` high, as x, y, width, height: one above
/// the other; for two of them side by side when `side`; for three or four in a grid when `grid` (of three, the
/// first takes the whole width).
pub fn step_slots(page: (u32, u32), hb: i32, n: u32, side: bool, grid: bool) -> Vec<[i32; 4]> {
    let (w, h) = (page.0 as i32, (page.1 as i32 - hb).max(1));
    let n = n.max(1) as i32;
    let (l, r, top, bottom) = (w / 2, w - w / 2, h / 2, h - h / 2);
    match n {
        2 if side => vec![[0, hb, l, h], [l, hb, r, h]],
        3 if grid => vec![[0, hb, w, top], [0, hb + top, l, bottom], [l, hb + top, r, bottom]],
        4 if grid => vec![[0, hb, l, top], [l, hb, r, top], [0, hb + top, l, bottom], [l, hb + top, r, bottom]],
        _ => {
            let sh = (h / n).max(1);
            (0..n).map(|k| [0, hb + k * sh, w, sh]).collect()
        }
    }
}

/// The two places of an attach page: the last step of the chapter (`share` of the page), then its sub-assembly
/// put on the model.
pub fn attach_slots(page: (u32, u32), hb: i32, share: f32, side: bool) -> [[i32; 4]; 2] {
    let (w, h) = (page.0 as i32, (page.1 as i32 - hb).max(1));
    if side {
        let a = ((w as f32 * share).round() as i32).clamp(1, w - 1);
        [[0, hb, a, h], [a, hb, w - a, h]]
    } else {
        let a = ((h as f32 * share).round() as i32).clamp(1, (h - 1).max(1));
        [[0, hb, w, a], [0, hb + a, w, h - a]]
    }
}

/// The hairlines between a place of a page and the ones left of it and above it (`hb`: the band's height).
pub fn draw_divider(c: &mut Canvas, slot: [i32; 4], hb: i32) {
    const LINE: Rgba = [217, 218, 224, 255];
    let [x, y, w, h] = slot;
    let (m, t) = ((c.w.min(c.h) as i32 / 40).max(4), (c.w.min(c.h) as i32 / 400).max(1));
    if x > 0 {
        c.fill_rect(x, y + m, t, h - 2 * m, LINE);
    }
    if y > hb {
        c.fill_rect(x + m, y, w - 2 * m, t, LINE);
    }
}

/// The title line of the half that shows a sub-assembly on the model: the badge's side and the margin.
fn mount_head(size: (u32, u32)) -> (i32, i32) {
    let short = size.0.min(size.1) as i32;
    ((short / 24).max(6), (short / 11).max(20))
}

/// Where the picture goes in the half that shows a sub-assembly on the model.
pub fn mount_picture_box(size: (u32, u32)) -> [i32; 4] {
    let (m, badge) = mount_head(size);
    let y = m + badge + m / 2;
    [m, y, (size.0 as i32 - 2 * m).max(1), (size.1 as i32 - y - m).max(1)]
}

/// Lays out the half that shows the sub-assembly of chapter `number` put on the model, under the words `title`.
pub fn compose_mount(size: (u32, u32), number: usize, title: &str, picture: Option<&Picture>, page: u32) -> Canvas {
    let (w, h) = (size.0 as i32, size.1 as i32);
    let mut c = Canvas::new(size.0, size.1, PAPER);
    let (m, badge) = mount_head(size);
    let [px, py, pw, ph] = mount_picture_box(size);
    if let Some(p) = picture {
        c.draw_picture(p, px, py, pw, ph);
    }
    c.fill_rect(m, m, badge * 3 / 2, badge, AMBER);
    let b = badge as f32;
    c.text_centered(&number.to_string(), (m + badge * 3 / 4) as f32, m as f32 + b * 0.18, b * 0.6, INK);
    let x = m + badge * 3 / 2 + m / 2;
    let size_t = fitted(title, b * 0.6, (w - x - m) as f32);
    c.text(title, x as f32, m as f32 + (b - size_t) / 2.0, size_t, INK);
    let pn = page.to_string();
    let ps = (w.min(h) as f32 / 40.0).max(8.0);
    c.text(&pn, (w - m) as f32 - Canvas::text_width(&pn, ps), (h - m) as f32 - ps * 1.3, ps, GREY_LIGHT);
    c
}
