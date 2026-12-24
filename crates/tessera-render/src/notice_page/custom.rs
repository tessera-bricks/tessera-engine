//! The pages the author laid out: pictures and words in shapes, with curved arrows.

use super::*;
use std::collections::HashMap;
use tessera_stage::{parse_rich, Block, BlockArrow, BlockKind, BlockShape, ImageSource, Look};

/// How much of the pixel (x, y) the shape covers: 2 x 2 samples.
fn shape_cover(shape: &BlockShape, rect: (i32, i32, i32, i32), x: i32, y: i32) -> f32 {
    let (rx, ry, rw, rh) = rect;
    let mut n = 0;
    for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
        let (u, v) = ((x as f32 + ox - rx as f32) / rw as f32, (y as f32 + oy - ry as f32) / rh as f32);
        if shape.contains_in(u, v, rw as f32 / rh.max(1) as f32) {
            n += 1;
        }
    }
    n as f32 / 4.0
}

impl Canvas {
    /// A line of `width` pixels inside the edge of the shape.
    fn outline_shape(&mut self, rect: (i32, i32, i32, i32), shape: &BlockShape, width: f32, color: Rgba) {
        let (rx, ry, rw, rh) = rect;
        let inside: Vec<f32> = (0..rw * rh).map(|n| shape_cover(shape, rect, rx + n % rw, ry + n / rw)).collect();
        let at = |x: i32, y: i32| if x < 0 || y < 0 || x >= rw || y >= rh { 0.0 } else { inside[(y * rw + x) as usize] };
        let reach = width.ceil() as i32;
        let mut mark = vec![0.0f32; (rw * rh) as usize];
        for y in 0..rh {
            for x in 0..rw {
                let c = at(x, y);
                if c <= 0.0 || [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|(dx, dy)| at(x + dx, y + dy) >= 1.0) && c >= 1.0 {
                    continue;
                }
                // an edge pixel: everything inside within `width` of it is on the line
                for dy in -reach..=reach {
                    for dx in -reach..=reach {
                        let d = ((dx * dx + dy * dy) as f32).sqrt();
                        if d > width {
                            continue;
                        }
                        let (px, py) = (x + dx, y + dy);
                        if px >= 0 && py >= 0 && px < rw && py < rh {
                            let m = &mut mark[(py * rw + px) as usize];
                            *m = m.max((width - d + 0.5).clamp(0.0, 1.0));
                        }
                    }
                }
            }
        }
        for y in 0..rh {
            for x in 0..rw {
                let a = mark[(y * rw + x) as usize].min(inside[(y * rw + x) as usize]);
                if a > 0.0 {
                    self.blend(rx + x, ry + y, color, a);
                }
            }
        }
    }

    /// The shape filled with one colour.
    pub fn fill_shape(&mut self, rect: (i32, i32, i32, i32), shape: &BlockShape, c: Rgba) {
        let (x, y, w, h) = rect;
        for yy in y..y + h {
            for xx in x..x + w {
                let cover = shape_cover(shape, rect, xx, yy);
                if cover > 0.0 {
                    self.blend(xx, yy, c, cover);
                }
            }
        }
    }

    /// `pic` stretched over the box and cut by the shape.
    pub fn draw_picture_shaped(&mut self, pic: &Picture, rect: (i32, i32, i32, i32), shape: &BlockShape) {
        let (x, y, w, h) = rect;
        if w <= 0 || h <= 0 {
            return;
        }
        // the picture goes over what is already on the page there, so its see-through parts show it
        let mut tmp = Canvas::new(w as u32, h as u32, PAPER);
        for yy in 0..h {
            for xx in 0..w {
                let (px, py) = (x + xx, y + yy);
                if px >= 0 && py >= 0 && px < self.w as i32 && py < self.h as i32 {
                    let (from, to) = (((py as u32 * self.w + px as u32) * 4) as usize, ((yy as u32 * tmp.w + xx as u32) * 4) as usize);
                    tmp.px[to..to + 4].copy_from_slice(&self.px[from..from + 4]);
                }
            }
        }
        tmp.draw_picture(pic, 0, 0, w, h);
        for yy in 0..h {
            for xx in 0..w {
                let cover = shape_cover(shape, (0, 0, w, h), xx, yy);
                if cover > 0.0 {
                    let i = ((yy as u32 * tmp.w + xx as u32) * 4) as usize;
                    self.blend(x + xx, y + yy, [tmp.px[i], tmp.px[i + 1], tmp.px[i + 2], 255], cover);
                }
            }
        }
    }

    /// A round dot, anti-aliased.
    fn dot(&mut self, cx: f32, cy: f32, r: f32, c: Rgba) {
        for yy in (cy - r - 1.0).floor() as i32..=(cy + r + 1.0).ceil() as i32 {
            for xx in (cx - r - 1.0).floor() as i32..=(cx + r + 1.0).ceil() as i32 {
                let d = ((xx as f32 + 0.5 - cx).powi(2) + (yy as f32 + 0.5 - cy).powi(2)).sqrt();
                let cover = (r + 0.5 - d).clamp(0.0, 1.0);
                if cover > 0.0 {
                    self.blend(xx, yy, c, cover);
                }
            }
        }
    }

    /// A quadratic curve from `a` to `b` bent through `ctrl`, `thick` px wide, solid or dashed, with an arrow head at `b`.
    pub fn arrow_curve(&mut self, a: (f32, f32), ctrl: (f32, f32), b: (f32, f32), thick: f32, dashed: bool, c: Rgba) {
        let at = |t: f32| {
            let u = 1.0 - t;
            (u * u * a.0 + 2.0 * u * t * ctrl.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * ctrl.1 + t * t * b.1)
        };
        let len = ((b.0 - a.0).hypot(b.1 - a.1) + (ctrl.0 - a.0).hypot(ctrl.1 - a.1) + (b.0 - ctrl.0).hypot(b.1 - ctrl.1)) / 2.0;
        let head = thick * 5.0;
        let steps = (len.max(2.0) * 2.0) as usize;
        let (on, off) = (thick * 4.0, thick * 3.0);
        let mut travelled = 0.0;
        let mut prev = at(0.0);
        for k in 0..=steps {
            let p = at(k as f32 / steps as f32);
            travelled += (p.0 - prev.0).hypot(p.1 - prev.1);
            prev = p;
            // the dashes stop short of the head, which closes the line
            let remaining = (b.0 - p.0).hypot(b.1 - p.1);
            if remaining < head * 0.6 {
                continue;
            }
            if !dashed || travelled % (on + off) < on {
                self.dot(p.0, p.1, thick / 2.0, c);
            }
        }
        // the head: a triangle along the curve's end
        let before = at(0.97);
        let (dx, dy) = (b.0 - before.0, b.1 - before.1);
        let n = dx.hypot(dy).max(1e-3);
        let (ux, uy) = (dx / n, dy / n);
        let base = (b.0 - ux * head, b.1 - uy * head);
        let (px, py) = (-uy * head * 0.45, ux * head * 0.45);
        let tri = [b, (base.0 + px, base.1 + py), (base.0 - px, base.1 - py)];
        let (min_x, max_x) = (tri.iter().map(|p| p.0).fold(f32::MAX, f32::min).floor() as i32, tri.iter().map(|p| p.0).fold(f32::MIN, f32::max).ceil() as i32);
        let (min_y, max_y) = (tri.iter().map(|p| p.1).fold(f32::MAX, f32::min).floor() as i32, tri.iter().map(|p| p.1).fold(f32::MIN, f32::max).ceil() as i32);
        let side = |p: (f32, f32), q: (f32, f32), r: (f32, f32)| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
        for yy in min_y..=max_y {
            for xx in min_x..=max_x {
                let r = (xx as f32 + 0.5, yy as f32 + 0.5);
                let (d1, d2, d3) = (side(tri[0], tri[1], r), side(tri[1], tri[2], r), side(tri[2], tri[0], r));
                if (d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0) || (d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0) {
                    self.blend(xx, yy, c, 1.0);
                }
            }
        }
    }
}

/// A word (or part of one) with its look, ready to be set on a line.
struct Atom {
    text: String,
    look: Look,
    /// A space comes before it.
    gap: bool,
    /// A line break comes before it.
    newline: bool,
}

fn atoms_of(words: &str) -> Vec<Atom> {
    let mut out: Vec<Atom> = Vec::new();
    let (mut gap, mut newline) = (false, false);
    for span in parse_rich(words) {
        let mut word = String::new();
        let flush = |word: &mut String, out: &mut Vec<Atom>, gap: &mut bool, newline: &mut bool| {
            if !word.is_empty() {
                out.push(Atom { text: std::mem::take(word), look: span.look, gap: *gap, newline: *newline });
                *gap = false;
                *newline = false;
            }
        };
        for ch in span.text.chars() {
            if ch == '\n' {
                flush(&mut word, &mut out, &mut gap, &mut newline);
                newline = true;
                gap = false;
            } else if ch.is_whitespace() {
                flush(&mut word, &mut out, &mut gap, &mut newline);
                gap = true;
            } else {
                word.push(ch);
            }
        }
        flush(&mut word, &mut out, &mut gap, &mut newline);
    }
    out
}

/// One placed piece of a line.
struct Placed {
    text: String,
    look: Look,
    x: f32,
    /// Top of the letters.
    y: f32,
    size: f32,
}

/// The words laid out in the shape: the pieces placed, and whether they all fit.
fn layout_words(words: &str, size: f32, shape: &BlockShape, rect: (i32, i32, i32, i32), align: u8, valign: u8) -> (Vec<Placed>, bool) {
    let (bx, by, bw, bh) = (rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32);
    let pad = size * 0.5;
    let atoms = atoms_of(words);
    // the lines: the atoms on each, then their height
    let mut lines: Vec<Vec<usize>> = vec![vec![]];
    let mut fits = true;
    let width = |a: &Atom| Canvas::text_width(&a.text, size * a.look.scale);
    let space = |a: &Atom| Canvas::text_width(" ", size * a.look.scale);
    let height_of = |line: &[usize]| line.iter().map(|&i| size * atoms[i].look.scale).fold(size, f32::max) * 1.3;
    let avail_at = |y: f32, h: f32| shape.span_at((y + h / 2.0 - by) / bh).map_or(0.0, |(a, b)| (b - a) * bw - 2.0 * pad);
    let mut y = by + pad;
    let mut used = 0.0f32;
    for (n, a) in atoms.iter().enumerate() {
        let cur = lines.last().unwrap().clone();
        if a.newline && !cur.is_empty() {
            y += height_of(&cur);
            lines.push(vec![]);
            used = 0.0;
        }
        let cur = lines.last().unwrap();
        let add = width(a) + if a.gap && !cur.is_empty() { space(a) } else { 0.0 };
        let h = height_of(&[cur.as_slice(), &[n]].concat());
        if !cur.is_empty() && used + add > avail_at(y, h) {
            y += height_of(cur);
            lines.push(vec![]);
            used = 0.0;
            used += width(a);
        } else {
            used += add;
            if used > avail_at(y, h) + 0.5 {
                fits = false;
            }
        }
        lines.last_mut().unwrap().push(n);
    }
    let heights: Vec<f32> = lines.iter().map(|l| height_of(l)).collect();
    let total: f32 = heights.iter().sum();
    if total + pad > bh {
        fits = false;
    }
    let edge = pad.min(bh / 2.0);
    let mut y = match valign {
        0 => by + edge,
        2 => by + (bh - total - edge).max(edge),
        _ => by + ((bh - total) / 2.0).max(edge),
    };
    let mut out = Vec::new();
    for (line, h) in lines.iter().zip(&heights) {
        let spans = shape.span_at((y + h / 2.0 - by) / bh);
        let Some((a, b)) = spans else {
            fits = false;
            y += h;
            continue;
        };
        let (l, r) = (bx + a * bw + pad, bx + b * bw - pad);
        let w: f32 = line.iter().enumerate().map(|(k, &i)| width(&atoms[i]) + if k > 0 && atoms[i].gap { space(&atoms[i]) } else { 0.0 }).sum();
        if w > r - l + 0.5 {
            fits = false;
        }
        let mut x = match align {
            0 => l,
            2 => r - w,
            _ => (l + r) / 2.0 - w / 2.0,
        };
        let base_line = y + h / 1.3 * 0.85;
        for (k, &i) in line.iter().enumerate() {
            let a = &atoms[i];
            if k > 0 && a.gap {
                x += space(a);
            }
            let sz = size * a.look.scale;
            out.push(Placed { text: a.text.clone(), look: a.look, x, y: base_line - Canvas::ascent(sz), size: sz });
            x += width(a);
        }
        y += h;
    }
    (out, fits)
}

/// Where the arrow of a block leaves it: the edge of the shape on the way to the target.
fn leaves_at(shape: &BlockShape, rect: (i32, i32, i32, i32), to: (f32, f32)) -> (f32, f32) {
    let (rx, ry, rw, rh) = (rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32);
    let c = (rx + rw / 2.0, ry + rh / 2.0);
    let (dx, dy) = (to.0 - c.0, to.1 - c.1);
    let n = dx.hypot(dy).max(1e-3);
    let mut t = 0.0;
    while t < n {
        let p = (c.0 + dx / n * t, c.1 + dy / n * t);
        if !shape.contains_in((p.0 - rx) / rw, (p.1 - ry) / rh, rw / rh.max(1.0)) {
            break;
        }
        t += 1.0;
    }
    (c.0 + dx / n * t, c.1 + dy / n * t)
}

fn rgb(c: u32) -> Rgba {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
}

/// A custom page: its blocks bottom to top over white. `pictures` are the images of the picture blocks, by block id.
pub fn compose_custom_page(size: (u32, u32), blocks: &[Block], pictures: &HashMap<u32, Picture>, lang: &str) -> Canvas {
    let mut c = Canvas::new(size.0, size.1, PAPER);
    let (w, h) = (size.0 as f32, size.1 as f32);
    let short = w.min(h);
    let thick = (short / 220.0).max(1.5);
    for b in blocks {
        let rect = ((b.rect[0] * w).round() as i32, (b.rect[1] * h).round() as i32, ((b.rect[2] * w).round() as i32).max(2), ((b.rect[3] * h).round() as i32).max(2));
        match &b.kind {
            BlockKind::Image(source) => match pictures.get(&b.id) {
                Some(p) => {
                    c.draw_picture_shaped(p, rect, &b.shape);
                    // the words a PDF search finds on a camera or a step
                    let alt = match source {
                        ImageSource::Step { step, .. } => format!("{step}"),
                        ImageSource::Shot(_) => String::new(),
                    };
                    c.hidden_text(&alt, rect.0 as f32, (rect.1 + rect.3 / 2) as f32, short * 0.02);
                }
                None => c.fill_shape(rect, &b.shape, [228, 230, 236, 255]),
            },
            BlockKind::Text(t) => {
                if let Some(fill) = t.fill {
                    {
                        let [r, g, bl, _] = rgb(fill);
                        c.fill_shape(rect, &b.shape, [r, g, bl, t.fill_alpha]);
                    }
                }
                let words = t.words(lang);
                let mut size = (t.size * short).max(6.0);
                // as large as asked, made smaller until it all fits in the shape
                let mut laid = layout_words(words, size, &b.shape, rect, t.align, t.valign);
                for _ in 0..24 {
                    if laid.1 || size <= 6.0 {
                        break;
                    }
                    size *= 0.92;
                    laid = layout_words(words, size, &b.shape, rect, t.align, t.valign);
                }
                for p in &laid.0 {
                    let ink = p.look.color.map_or(rgb(t.ink), rgb);
                    c.text_styled(&p.text, p.x, p.y, p.size, ink, p.look.bold, p.look.italic, p.look.underline);
                }
            }
        }
        if let Some(o) = &b.outline {
            c.outline_shape(rect, &b.shape, (o.width / 1000.0 * short).max(1.0), rgb(o.color));
        }
        if let Some(BlockArrow { to, dashed, bend }) = &b.arrow {
            let target = (to[0] * w, to[1] * h);
            let from = leaves_at(&b.shape, rect, target);
            let (mx, my) = ((from.0 + target.0) / 2.0, (from.1 + target.1) / 2.0);
            let (dx, dy) = (target.0 - from.0, target.1 - from.1);
            let ctrl = (mx - dy * bend, my + dx * bend);
            c.arrow_curve(from, ctrl, target, thick, *dashed, INK);
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use tessera_stage::{CustomPage, CustomPlace, TextBlock};

    #[test]
    fn a_text_in_an_ellipse_stays_in_the_ellipse_and_shrinks_to_fit() {
        let mut page = CustomPage::new(1, "p", CustomPlace::End);
        let mut t = TextBlock::default();
        t.text.insert("en".into(), "A rather long sentence that cannot possibly fit on a single line of a small ellipse at this size".into());
        t.size = 0.08;
        let i = page.add(BlockKind::Text(t), [0.2, 0.2, 0.3, 0.2]);
        page.blocks[i].shape = BlockShape::Ellipse;
        let c = compose_custom_page((620, 877), &page.blocks, &HashMap::new(), "en");
        assert!(!c.texts.is_empty());
        let (cx, cy, rx, ry) = (0.35 * 620.0, 0.3 * 877.0, 0.15 * 620.0, 0.1 * 877.0);
        for t in &c.texts {
            let (x0, x1) = (t.x, t.x + Canvas::text_width(&t.text, t.size));
            let y = t.y - t.size * 0.4;
            let inside = |x: f32| ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) <= 1.05;
            assert!(inside(x0) && inside(x1), "{t:?}");
        }
    }

    #[test]
    fn the_lines_sit_at_the_top_the_middle_or_the_bottom() {
        let top_of_text = |valign: u8| {
            let mut words = std::collections::BTreeMap::new();
            words.insert("en".to_string(), "Hello".to_string());
            let mut page = CustomPage::new(1, "p", CustomPlace::End);
            page.add(BlockKind::Text(TextBlock { text: words, fill: Some(0xFFFFFF), ink: 0, valign, ..TextBlock::default() }), [0.1, 0.1, 0.8, 0.6]);
            let c = compose_custom_page((400, 600), &page.blocks, &HashMap::new(), "en");
            // the first row, in the block (y 60 to 420), where a dark pixel appears
            (60..420).find(|&y| (40..360).any(|x| c.px[(y * 400 + x) * 4] < 100)).expect("the text is drawn")
        };
        let (top, middle, bottom) = (top_of_text(0), top_of_text(1), top_of_text(2));
        assert!(top < middle && middle < bottom, "{top} {middle} {bottom}");
        assert!(top < 120 && bottom > 330, "{top} {bottom}");
    }

    #[test]
    fn an_outline_colours_the_edge_and_leaves_the_middle() {
        let mut page = CustomPage::new(1, "p", CustomPlace::End);
        let i = page.add(BlockKind::Text(TextBlock { fill: Some(0xFFFFFF), ..TextBlock::default() }), [0.2, 0.2, 0.5, 0.3]);
        page.blocks[i].outline = Some(tessera_stage::BlockOutline { color: 0xFF0000, width: 10.0 });
        let c = compose_custom_page((400, 600), &page.blocks, &HashMap::new(), "en");
        let px = |x: usize, y: usize| [c.px[(y * 400 + x) * 4], c.px[(y * 400 + x) * 4 + 1], c.px[(y * 400 + x) * 4 + 2]];
        assert_eq!(px(81, 210), [255, 0, 0], "just inside the left edge");
        assert_eq!(px(200, 210), [255, 255, 255], "the middle keeps the fill");
    }

    #[test]
    fn an_arrow_marks_pixels_between_the_block_and_its_target() {
        let mut page = CustomPage::new(1, "p", CustomPlace::End);
        let i = page.add(BlockKind::Text(TextBlock::default()), [0.1, 0.1, 0.2, 0.1]);
        page.blocks[i].arrow = Some(BlockArrow { to: [0.8, 0.7], dashed: false, bend: 0.2 });
        let c = compose_custom_page((400, 600), &page.blocks, &HashMap::new(), "en");
        let dark = |x: usize, y: usize| c.px[(y * 400 + x) * 4] < 80;
        assert!((0..400).any(|x| (0..600).any(|y| x > 200 && y > 300 && dark(x, y))), "the arrow head is near the target");
    }
}
