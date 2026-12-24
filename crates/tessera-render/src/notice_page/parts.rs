//! The parts list.

use super::*;

/// Columns and rows of the parts list's grid for `per` references on a page of `size`: the cells stay about
/// as tall as they are wide, 4 x 3 for the default 12 on a portrait page.
pub fn parts_grid(per: u32, size: (u32, u32)) -> (u32, u32) {
    let per = per.max(1);
    let cols = ((per as f32 * size.0 as f32 / size.1.max(1) as f32 * 1.4).sqrt().ceil() as u32).max(3);
    (cols, per.div_ceil(cols))
}

/// The ink of what a part stands for.
pub(super) const NOTE: Rgba = [178, 107, 0, 255];

/// One row of the parts table.
#[derive(Debug, Clone, PartialEq)]
pub struct TableRow {
    pub thumb: Option<Picture>,
    /// The part's number (`3001`).
    pub id: String,
    /// What the part is (`Brick 2 x 4`); may be empty.
    pub name: String,
    /// A second, smaller line under the name: the colour.
    pub detail: String,
    /// More lines under it: what the part stands for.
    pub note: Vec<String>,
    /// `12x`
    pub count: String,
}

/// Cuts `text` into at most two lines no wider than `max_w` at `size` (the second is shrunk if it still does not fit).
pub(super) fn two_lines(text: &str, size: f32, max_w: f32) -> Vec<(String, f32)> {
    if Canvas::text_width(text, size) <= max_w {
        return vec![(text.to_string(), size)];
    }
    let mut first = String::new();
    let mut rest = text;
    for word in text.split(' ') {
        let tried = if first.is_empty() { word.to_string() } else { format!("{first} {word}") };
        if Canvas::text_width(&tried, size) > max_w && !first.is_empty() {
            break;
        }
        first = tried;
        rest = text[first.len().min(text.len())..].trim_start();
    }
    if rest.is_empty() {
        return vec![(first.clone(), fitted(&first, size, max_w))];
    }
    vec![(first.clone(), fitted(&first, size, max_w)), (rest.to_string(), fitted(rest, size, max_w))]
}

/// Lays out a parts-list page as a compact table of `columns` columns of `rows_per_column` rows each, filled column
/// by column like a catalogue: picture | number | name (and colour) | quantity. The rows get thinner as there are
/// more of them, and so does the type; a name too long for its column goes on two lines.
pub fn compose_parts_table(size: (u32, u32), rows: &[TableRow], rows_per_column: u32, columns: u32, page: u32) -> Canvas {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let mut c = Canvas::new(size.0, size.1, PAPER);
    let m = w / 16.0;
    let (per, columns) = (rows_per_column.max(1), columns.clamp(1, 3));
    let top = header_height(size.0) as f32 + m * 0.6;
    let bottom = h - m * 1.3;
    let row_h = ((bottom - top) / per as f32).max(8.0);
    let gap = if columns > 1 { m * 0.6 } else { 0.0 };
    let col_w = (w - 2.0 * m - gap * (columns - 1) as f32) / columns as f32;
    let (count_size, name_size, small) = if columns == 1 { (row_h * 0.46, row_h * 0.34, row_h * 0.25) } else { (row_h * 0.42, row_h * 0.27, row_h * 0.21) };
    let (count_size, name_size, small) = (count_size.max(6.0), name_size.max(5.0), small.max(4.5));
    let thumb_w = (row_h * 1.25).min(col_w * 0.2);
    for (i, row) in rows.iter().take((per * columns) as usize).enumerate() {
        let (col, at) = ((i as u32 / per) as f32, (i as u32 % per) as f32);
        let x0 = m + col * (col_w + gap);
        let right = x0 + col_w;
        let y = top + at * row_h;
        if (at as u32).is_multiple_of(2) {
            c.fill_rect(x0 as i32 - 3, y as i32, col_w as i32 + 6, row_h as i32, [246, 246, 248, 255]);
        }
        if let Some(t) = &row.thumb {
            c.draw_picture(t, x0 as i32, (y + row_h * 0.08) as i32, thumb_w as i32, (row_h * 0.84) as i32);
        }
        let mid = y + row_h * 0.5;
        let id_x = x0 + thumb_w + row_h * 0.3;
        let id_w = col_w * 0.19;
        c.text(&row.id, id_x, mid - count_size * 0.6, fitted(&row.id, count_size, id_w), INK);
        let count_w = Canvas::text_width(&row.count, count_size);
        c.text(&row.count, right - count_w, mid - count_size * 0.6, count_size, INK);
        let name_x = id_x + id_w + row_h * 0.25;
        let name_w = right - count_w - row_h * 0.4 - name_x;
        let lines = two_lines(&row.name, name_size, name_w);
        let detail_h = if row.detail.is_empty() { 0.0 } else { small * 1.3 };
        let block = lines.iter().map(|(_, s)| s * 1.2).sum::<f32>() + detail_h + row.note.len() as f32 * small * 1.3;
        let mut ty = mid - block / 2.0;
        for (t, s) in &lines {
            c.text(t, name_x, ty, *s, INK);
            ty += s * 1.2;
        }
        if !row.detail.is_empty() {
            c.text(&row.detail, name_x, ty + small * 0.1, fitted(&row.detail, small, name_w), GREY);
            ty += detail_h;
        }
        for note in &row.note {
            c.text(note, name_x, ty + small * 0.1, fitted(note, small, name_w), NOTE);
            ty += small * 1.3;
        }
    }
    let pn = page.to_string();
    let ps = h / 50.0;
    c.text(&pn, w - m - Canvas::text_width(&pn, ps), h - m, ps, INK);
    c
}

/// Lays out a parts-list page: a grid of `cols` columns (4 x 3 = 12 by default in the design).
pub fn compose_parts_page(size: (u32, u32), cells: &[PartCell], cols: u32, rows: u32, page: u32) -> Canvas {
    let (w, h) = (size.0 as i32, size.1 as i32);
    let mut c = Canvas::new(size.0, size.1, PAPER);
    let m = w / 16;
    let (cols, rows) = (cols.max(1) as i32, rows.max(1) as i32);
    let (cw, ch) = ((w - 2 * m) / cols, (h - 3 * m) / rows);
    for (i, cell) in cells.iter().take((cols * rows) as usize).enumerate() {
        let (x, y) = (m + (i as i32 % cols) * cw, m + (i as i32 / cols) * ch);
        c.stroke_rect(x + 4, y + 4, cw - 8, ch - 8, 2, [200, 200, 200, 255]);
        if let Some(t) = &cell.thumb {
            c.draw_picture(t, x + cw / 10, y + ch / 10, cw * 8 / 10, ch * 6 / 10);
        }
        let size = (cw as f32 / 9.0).max(10.0);
        c.text_centered(&cell.label, (x + cw / 2) as f32, (y + ch * 3 / 4) as f32, size, INK);
        c.hidden_text(&cell.alt, x as f32, (y + ch / 2) as f32, size * 0.6);
        let small = (size * 0.6).max(7.0);
        for (k, note) in cell.note.iter().enumerate() {
            let at = (y + ch * 3 / 4) as f32 + size * 1.35 + k as f32 * small * 1.25;
            c.text_centered(note, (x + cw / 2) as f32, at, fitted(note, small, cw as f32 * 0.9), NOTE);
        }
    }
    let pn = page.to_string();
    let ps = h as f32 / 50.0;
    c.text(&pn, (w - m) as f32 - Canvas::text_width(&pn, ps), (h - m) as f32, ps, INK);
    c
}
