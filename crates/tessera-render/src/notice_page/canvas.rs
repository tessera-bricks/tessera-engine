//! A page being painted: rectangles, pictures, lines and text.

use super::*;

/// An opaque RGBA picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
    /// The words drawn on the page, in the order they were drawn: a PDF lays them under the picture as text that
    /// can be selected and searched.
    pub texts: Vec<TextRun>,
    /// Places of the page that lead to a chapter (a PDF makes them links).
    pub links: Vec<PageLink>,
}

/// A rectangle of a page (pixels: left, top, width, height) that leads to another page of the notice, by its
/// place in the plan.
#[derive(Debug, Clone, PartialEq)]
pub struct PageLink {
    pub rect: [f32; 4],
    pub page: usize,
}

/// One piece of text drawn on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRun {
    pub text: String,
    /// Left end of the baseline, in pixels from the page's top-left corner.
    pub x: f32,
    pub y: f32,
    /// Height of the letters (the em), in pixels.
    pub size: f32,
}

/// A picture to place on a page (tightly packed RGBA).
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Canvas {
    pub fn new(w: u32, h: u32, fill: Rgba) -> Canvas {
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..w * h {
            px.extend_from_slice(&fill);
        }
        Canvas { w, h, px, texts: Vec::new(), links: Vec::new() }
    }

    pub(super) fn blend(&mut self, x: i32, y: i32, c: Rgba, cover: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        let a = cover * c[3] as f32 / 255.0;
        for k in 0..3 {
            self.px[i + k] = (self.px[i + k] as f32 * (1.0 - a) + c[k] as f32 * a).round() as u8;
        }
        self.px[i + 3] = 255;
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgba) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.blend(xx, yy, c, 1.0);
            }
        }
    }

    pub fn stroke_rect(&mut self, x: i32, y: i32, w: i32, h: i32, t: i32, c: Rgba) {
        self.fill_rect(x, y, w, t, c);
        self.fill_rect(x, y + h - t, w, t, c);
        self.fill_rect(x, y, t, h, c);
        self.fill_rect(x + w - t, y, t, h, c);
    }

    /// A filled rectangle with rounded corners (radius `r` px), anti-aliased.
    pub fn fill_rrect(&mut self, x: i32, y: i32, w: i32, h: i32, r: f32, c: Rgba) {
        for yy in y..y + h {
            for xx in x..x + w {
                let cover = rrect_cover(xx, yy, (x, y, w, h), r);
                if cover > 0.0 {
                    self.blend(xx, yy, c, cover);
                }
            }
        }
    }

    /// Draws `pic` fitted inside the box (aspect kept, centred), alpha-blended, bilinear.
    pub fn draw_picture(&mut self, pic: &Picture, x: i32, y: i32, w: i32, h: i32) {
        self.draw_picture_rounded(pic, x, y, w, h, 0.0);
    }

    /// [`Canvas::draw_picture`] with the corners of the picture rounded to radius `r` px.
    pub fn draw_picture_rounded(&mut self, pic: &Picture, x: i32, y: i32, w: i32, h: i32, r: f32) {
        if pic.w == 0 || pic.h == 0 || w <= 0 || h <= 0 {
            return;
        }
        let s = (w as f32 / pic.w as f32).min(h as f32 / pic.h as f32);
        let (dw, dh) = (((pic.w as f32 * s).round() as i32).max(1), ((pic.h as f32 * s).round() as i32).max(1));
        let (ox, oy) = (x + (w - dw) / 2, y + (h - dh) / 2);
        let at = |sx: i32, sy: i32| {
            let i = ((sy.clamp(0, pic.h as i32 - 1) as u32 * pic.w + sx.clamp(0, pic.w as i32 - 1) as u32) * 4) as usize;
            [pic.px[i] as f32, pic.px[i + 1] as f32, pic.px[i + 2] as f32, pic.px[i + 3] as f32]
        };
        for dy in 0..dh {
            for dx in 0..dw {
                let (fx, fy) = ((dx as f32 + 0.5) / s - 0.5, (dy as f32 + 0.5) / s - 0.5);
                let (x0, y0) = (fx.floor() as i32, fy.floor() as i32);
                let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
                let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
                let mut o = [0u8; 4];
                for k in 0..4 {
                    let top = a[k] + (b[k] - a[k]) * tx;
                    let bot = c[k] + (d[k] - c[k]) * tx;
                    o[k] = (top + (bot - top) * ty).round() as u8;
                }
                let cover = if r > 0.0 { rrect_cover(ox + dx, oy + dy, (ox, oy, dw, dh), r) } else { 1.0 };
                self.blend(ox + dx, oy + dy, [o[0], o[1], o[2], 255], o[3] as f32 / 255.0 * cover);
            }
        }
    }

    /// The graphic band at the top of a page: the logo, the program's name and version on a dark ground, then
    /// the chapters as chevrons that nest like arrows. The first chevron is the chapter the page is in, lit;
    /// the next ones are grey. Only as many as fit are drawn, then a "…". Everything follows the band's height.
    pub fn draw_header(&mut self, h: &Header) {
        const BAND: Rgba = [28, 29, 34, 255];
        const WHITE: Rgba = [236, 237, 242, 255];
        const MUTED: Rgba = [138, 141, 153, 255];
        const LIT: Rgba = [255, 179, 0, 255];
        const LIT_TEXT: Rgba = [26, 26, 31, 255];
        const GREY: Rgba = [58, 61, 71, 255];
        let (w, hb) = (self.w as i32, header_height(self.w));
        let u = hb as f32;
        self.fill_rect(0, 0, w, hb, BAND);
        let (logo_px, pad) = ((u * 0.62) as i32, (u * 0.3) as i32);
        if let Some(l) = logo() {
            self.draw_picture(l, pad, (hb - logo_px) / 2, logo_px, logo_px);
        }
        let mut x = pad + logo_px + (u * 0.22) as i32;
        if let Some(b) = &h.banner {
            let ns = u * 0.34;
            let top = u * 0.5 - ns * 0.55;
            self.text(b.name, x as f32, top, ns, WHITE);
            x += Canvas::text_width(b.name, ns) as i32 + (u * 0.16) as i32;
            let (vs, ver) = (u * 0.2, format!("v{}", b.version));
            self.text(&ver, x as f32, top + (ns - vs) * 0.8, vs, MUTED);
            x += Canvas::text_width(&ver, vs) as i32;
        }
        if let Some(r) = &h.right {
            let rs = u * 0.28;
            self.text(r, (w - pad) as f32 - Canvas::text_width(r, rs), u * 0.5 - rs * 0.55, rs, [200, 202, 211, 255]);
        }
        // the chapters
        let (ch, fs) = ((u * 0.62) as i32, u * 0.26);
        let (top, d, limit) = ((hb - ch) / 2, ch / 2, w - pad);
        let tpad = (u * 0.28) as i32;
        let mut cx = x + (u * 0.7) as i32;
        let mut shown = 0;
        for (k, label) in h.crumbs.iter().enumerate() {
            let cw = Canvas::text_width(label, fs).ceil() as i32 + 2 * tpad + d;
            let reserve = if k + 1 < h.crumbs.len() { (u * 0.7) as i32 } else { 0 };
            if k > 0 && cx + cw + reserve > limit {
                break;
            }
            let (fill, ink) = if k == 0 { (LIT, LIT_TEXT) } else { (GREY, MUTED) };
            for dy in 0..ch {
                // 0 at the top and the bottom, 1 half way: how far the point and the notch reach
                let t = 1.0 - (2.0 * dy as f32 / ch as f32 - 1.0).abs();
                let x0 = if k == 0 { cx } else { cx + (d as f32 * t) as i32 };
                let x1 = cx + cw - d + (d as f32 * t) as i32;
                self.fill_rect(x0, top + dy, x1 - x0, 1, fill);
            }
            let tx = if k == 0 { cx + tpad } else { cx + d + tpad / 2 };
            self.text(label, tx as f32, top as f32 + (ch as f32 - fs) * 0.5 - fs * 0.05, fs, ink);
            if let Some(&page) = h.crumb_pages.get(k) {
                self.links.push(PageLink { rect: [cx as f32, top as f32, (cw - d / 2) as f32, ch as f32], page });
            }
            shown += 1;
            // the next one nests its notch in this one's point, a hair apart
            cx += cw - d + (u * 0.08) as i32;
        }
        if shown < h.crumbs.len() {
            self.text("…", cx as f32 + d as f32, top as f32 + (ch as f32 - fs) * 0.5 - fs * 0.05, fs * 1.3, MUTED);
        }
    }

    /// Draws a dotted line of `thick` px, `on` px drawn then `off` px skipped.
    pub fn dashed_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thick: i32, on: f32, off: f32, c: Rgba) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1.0 {
            return;
        }
        let mut d = 0.0;
        while d < len {
            let t = d / len;
            self.fill_rect((x0 + dx * t) as i32 - thick / 2, (y0 + dy * t) as i32 - thick / 2, thick, thick, c);
            d += 1.0;
            if (d % (on + off)) >= on {
                d += off;
            }
        }
    }

    /// Width in pixels of `text` at `size` px.
    /// `text` broken into lines no wider than `max_w` at `size` (at the spaces; a new line where the text has one).
    pub fn wrap(text: &str, size: f32, max_w: f32) -> Vec<String> {
        let mut lines = vec![];
        for para in text.lines() {
            let mut line = String::new();
            for word in para.split_whitespace() {
                let tried = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if !line.is_empty() && Canvas::text_width(&tried, size) > max_w {
                    lines.push(std::mem::replace(&mut line, word.to_string()));
                } else {
                    line = tried;
                }
            }
            lines.push(line);
        }
        lines
    }

    pub fn text_width(text: &str, size: f32) -> f32 {
        let font = FontRef::try_from_slice(FONT_BYTES).expect("bundled font");
        let sf = font.as_scaled(PxScale::from(size));
        text.chars().map(|ch| sf.h_advance(font.glyph_id(ch))).sum()
    }

    /// Draws `text` with its top-left at (x, y).
    /// Words a PDF can be searched for that are not drawn: the alternative text of a picture. `y` is the baseline.
    pub fn hidden_text(&mut self, text: &str, x: f32, y: f32, size: f32) {
        if !text.trim().is_empty() {
            self.texts.push(TextRun { text: text.to_string(), x, y, size });
        }
    }

    pub fn text(&mut self, text: &str, x: f32, y: f32, size: f32, c: Rgba) {
        let font = FontRef::try_from_slice(FONT_BYTES).expect("bundled font");
        let scale = PxScale::from(size);
        let sf = font.as_scaled(scale);
        let mut pen = x;
        let base = y + sf.ascent();
        if !text.trim().is_empty() {
            self.texts.push(TextRun { text: text.to_string(), x, y: base, size });
        }
        for ch in text.chars() {
            let id = font.glyph_id(ch);
            let glyph = id.with_scale_and_position(scale, ab_glyph::point(pen, base));
            pen += sf.h_advance(id);
            if let Some(o) = font.outline_glyph(glyph) {
                let b = o.px_bounds();
                o.draw(|gx, gy, cov| self.blend(b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, c, cov));
            }
        }
    }

    /// The distance from the top of a line of letters of `size` to its baseline.
    pub fn ascent(size: f32) -> f32 {
        let font = FontRef::try_from_slice(FONT_BYTES).expect("bundled font");
        font.as_scaled(PxScale::from(size)).ascent()
    }

    /// [`text`](Self::text) in bold (the letters drawn twice, a little apart), italic (slanted) and/or underlined.
    pub fn text_styled(&mut self, text: &str, x: f32, y: f32, size: f32, c: Rgba, bold: bool, italic: bool, underline: bool) {
        let font = FontRef::try_from_slice(FONT_BYTES).expect("bundled font");
        let scale = PxScale::from(size);
        let sf = font.as_scaled(scale);
        let base = y + sf.ascent();
        if !text.trim().is_empty() {
            self.texts.push(TextRun { text: text.to_string(), x, y: base, size });
        }
        let passes: &[f32] = if bold { &[0.0, size * 0.045] } else { &[0.0] };
        let mut pen = x;
        for ch in text.chars() {
            let id = font.glyph_id(ch);
            for dx in passes {
                let glyph = id.with_scale_and_position(scale, ab_glyph::point(pen + dx, base));
                if let Some(o) = font.outline_glyph(glyph) {
                    let b = o.px_bounds();
                    o.draw(|gx, gy, cov| {
                        let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                        // the slant: the higher the pixel above the baseline, the further right it goes
                        let lean = if italic { ((base - py as f32) * 0.22).round() as i32 } else { 0 };
                        self.blend(px + lean, py, c, cov);
                    });
                }
            }
            pen += sf.h_advance(id);
        }
        if underline {
            let (thick, yy) = ((size / 14.0).max(1.0), base + size * 0.12);
            for row in 0..thick.ceil() as i32 {
                for xx in x as i32..pen as i32 {
                    self.blend(xx, yy as i32 + row, c, 1.0);
                }
            }
        }
    }

    /// Text centred on `cx`.
    pub fn text_centered(&mut self, text: &str, cx: f32, y: f32, size: f32, c: Rgba) {
        let w = Canvas::text_width(text, size);
        self.text(text, cx - w / 2.0, y, size, c);
    }
}

/// How much of the pixel (`x`, `y`) is inside the rectangle `(left, top, width, height)` whose corners are rounded to `r`.
pub(super) fn rrect_cover(x: i32, y: i32, rect: (i32, i32, i32, i32), r: f32) -> f32 {
    let (rx, ry, rw, rh) = rect;
    let (half_w, half_h) = (rw as f32 / 2.0, rh as f32 / 2.0);
    let r = r.min(half_w).min(half_h);
    let (px, py) = (x as f32 + 0.5 - (rx as f32 + half_w), y as f32 + 0.5 - (ry as f32 + half_h));
    let (qx, qy) = (px.abs() - (half_w - r), py.abs() - (half_h - r));
    let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
    (0.5 - d).clamp(0.0, 1.0)
}
