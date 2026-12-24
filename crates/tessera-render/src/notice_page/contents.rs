//! The table of contents and the credits: two pages that hold whatever there is to say on one page, by
//! putting the lines in more columns and making them smaller rather than going on to a second page.

use super::*;

/// One line of the table of contents.
#[derive(Debug, Clone, PartialEq)]
pub struct ContentsEntry {
    /// The chapter's number, in an amber badge; none for the cover, the parts list and the credits.
    pub badge: Option<usize>,
    pub label: String,
    /// Smaller, after the label: "steps 1 to 20".
    pub detail: String,
    /// The number written on that page.
    pub number: u32,
    /// The page's place in the plan, what a PDF link leads to.
    pub page: usize,
}

/// What the table of contents says.
#[derive(Debug, Clone, PartialEq)]
pub struct ContentsInfo {
    pub title: String,
    pub entries: Vec<ContentsEntry>,
}

/// What the credits say. A field left empty is a line left out.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CreditsInfo {
    pub title: String,
    pub texts: PageTextsCredits,
    /// (label, value) lines of the model block.
    pub model: Vec<(String, String)>,
    /// (label, value) lines of the notice block.
    pub notice: Vec<(String, String)>,
    /// The authors of the parts used, the most used first.
    pub authors: Vec<String>,
}

/// The words of the credits page.
#[derive(Debug, Clone, PartialEq)]
pub struct PageTextsCredits {
    pub model: String,
    pub notice: String,
    pub parts: String,
    pub parts_intro: String,
}

impl Default for PageTextsCredits {
    fn default() -> Self {
        PageTextsCredits { model: "MODEL".into(), notice: "NOTICE".into(), parts: "PARTS".into(), parts_intro: "The parts come from the LDraw library. Authors of the parts of this model:".into() }
    }
}

/// How many columns and how tall a line must be so that `n` lines fit in `height` pixels, each at most
/// `ideal` tall and at least `floor` (it goes to more columns before it goes below that). Gives (columns, line height).
fn fit_lines(n: usize, height: f32, ideal: f32, floor: f32, max_cols: usize) -> (usize, f32) {
    let n = n.max(1);
    for cols in 1..=max_cols {
        let rows = n.div_ceil(cols);
        let h = height / rows as f32;
        if h >= floor.min(ideal) {
            return (cols, h.min(ideal));
        }
    }
    (max_cols, height / n.div_ceil(max_cols) as f32)
}

/// The table of contents: every line on this page, in as many columns as needed.
pub fn compose_contents_page(size: (u32, u32), info: &ContentsInfo) -> Canvas {
    const LINE: Rgba = [227, 228, 232, 255];
    let mut c = Canvas::new(size.0, size.1, PAPER);
    let (w, h) = (size.0 as f32, size.1 as f32);
    let short = w.min(h);
    let (m, top) = (w * 0.07, header_height(size.0) as f32 + h * 0.04);
    let ts = short * 0.07;
    c.text(&info.title, m, top, fitted(&info.title, ts, w - 2.0 * m), INK);
    let area_top = top + ts * 1.6;
    let area_h = h - area_top - h * 0.06;
    let (cols, rh) = fit_lines(info.entries.len(), area_h, short * 0.052, short * 0.03, 4);
    let gap = w * 0.035;
    let cw = (w - 2.0 * m - gap * (cols as f32 - 1.0)) / cols as f32;
    let rows = info.entries.len().div_ceil(cols).max(1);
    let fs = rh * 0.48;
    for (i, e) in info.entries.iter().enumerate() {
        let (col, row) = (i / rows, i % rows);
        let (x, y) = (m + col as f32 * (cw + gap), area_top + row as f32 * rh);
        c.fill_rect(x as i32, y as i32, cw as i32, 1, LINE);
        let mut tx = x;
        if let Some(n) = e.badge {
            let bs = (rh * 0.62).max(8.0);
            let by = y + (rh - bs) / 2.0;
            c.fill_rrect(x as i32, by as i32, bs as i32, bs as i32, bs * 0.2, AMBER);
            let num = n.to_string();
            let ns = fitted(&num, bs * 0.58, bs * 0.8);
            c.text(&num, x + (bs - Canvas::text_width(&num, ns)) / 2.0, by + (bs - ns) * 0.45, ns, [26, 26, 31, 255]);
            tx += bs + fs * 0.6;
        }
        let number = e.number.to_string();
        let nw = Canvas::text_width(&number, fs);
        c.text(&number, x + cw - nw, y + (rh - fs) * 0.5, fs, INK);
        let room = x + cw - nw - fs - tx;
        let ls = fitted(&e.label, fs, room * if e.detail.is_empty() { 1.0 } else { 0.62 });
        c.text(&e.label, tx, y + (rh - ls) * 0.5, ls, INK);
        if !e.detail.is_empty() {
            let used = Canvas::text_width(&e.label, ls) + fs * 0.7;
            let ds = fitted(&e.detail, fs * 0.72, (room - used).max(1.0));
            c.text(&e.detail, tx + used, y + (rh - ds) * 0.5 + ds * 0.08, ds, GREY);
        }
        c.links.push(PageLink { rect: [x, y, cw, rh], page: e.page });
    }
    c
}

/// The credits: the model, the notice, then the authors of the parts as small as it takes to show them all.
pub fn compose_credits_page(size: (u32, u32), info: &CreditsInfo) -> Canvas {
    let mut c = Canvas::new(size.0, size.1, PAPER);
    let (w, h) = (size.0 as f32, size.1 as f32);
    let short = w.min(h);
    let (m, mut y) = (w * 0.07, header_height(size.0) as f32 + h * 0.04);
    let ts = short * 0.07;
    c.text(&info.title, m, y, fitted(&info.title, ts, w - 2.0 * m), INK);
    y += ts * 1.7;
    let (head, body) = (short * 0.017, short * 0.021);
    let key_w = w * 0.26;
    for (name, lines) in [(&info.texts.model, &info.model), (&info.texts.notice, &info.notice)] {
        let lines: Vec<_> = lines.iter().filter(|(_, v)| !v.trim().is_empty()).collect();
        if lines.is_empty() {
            continue;
        }
        c.text(name, m, y, head, GREY);
        y += head * 2.0;
        for (k, v) in lines {
            c.text(k, m, y, body, GREY);
            c.text(v, m + key_w, y, fitted(v, body, w - m - (m + key_w)), INK);
            y += body * 1.7;
        }
        y += body * 1.6;
    }
    if info.authors.is_empty() {
        return c;
    }
    c.text(&info.texts.parts, m, y, head, GREY);
    y += head * 2.0;
    let intro = &info.texts.parts_intro;
    c.text(intro, m, y, fitted(intro, body, w - 2.0 * m), INK);
    y += body * 2.0;
    // the names go in as many columns as it takes, as large as the room allows (never larger than the text above)
    let room_h = h - y - h * 0.07;
    let room_w = w - 2.0 * m;
    let widest = info.authors.iter().map(|a| Canvas::text_width(a, 1.0)).fold(1.0, f32::max);
    let gap = w * 0.025;
    let mut best = (0usize, 0f32);
    for cols in 1..=8usize {
        let rows = info.authors.len().div_ceil(cols);
        let by_h = room_h / (rows as f32 * 1.45);
        let by_w = (room_w - gap * (cols as f32 - 1.0)) / cols as f32 / widest;
        let size = by_h.min(by_w).min(body);
        if size > best.1 {
            best = (cols, size);
        }
    }
    let (cols, size) = best;
    let rows = info.authors.len().div_ceil(cols);
    let cw = (room_w - gap * (cols as f32 - 1.0)) / cols as f32;
    for (i, a) in info.authors.iter().enumerate() {
        let (col, row) = (i / rows, i % rows);
        c.text(a, m + col as f32 * (cw + gap), y + row as f32 * size * 1.45, size, INK);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(n: usize) -> Vec<ContentsEntry> {
        (0..n).map(|i| ContentsEntry { badge: Some(i + 1), label: format!("chapter {i}"), detail: "steps 1 to 20".into(), number: i as u32 + 3, page: i + 2 }).collect()
    }

    #[test]
    fn a_long_contents_goes_in_more_columns_and_stays_on_its_page() {
        let few = compose_contents_page((620, 877), &ContentsInfo { title: "Contents".into(), entries: entries(8) });
        let many = compose_contents_page((620, 877), &ContentsInfo { title: "Contents".into(), entries: entries(120) });
        assert_eq!(few.links.len(), 8);
        assert_eq!(many.links.len(), 120, "every entry is on the one page");
        let bottom = many.links.iter().map(|l| l.rect[1] + l.rect[3]).fold(0.0, f32::max);
        assert!(bottom <= 877.0, "{bottom}");
        let columns = |c: &Canvas| c.links.iter().map(|l| l.rect[0] as i32).collect::<std::collections::BTreeSet<_>>().len();
        assert_eq!(columns(&few), 1);
        assert!(columns(&many) > 1);
    }

    #[test]
    fn the_authors_all_fit_by_shrinking() {
        let authors: Vec<String> = (0..150).map(|i| format!("Author Number {i} [user{i}]")).collect();
        let info = CreditsInfo { title: "Credits".into(), authors, ..Default::default() };
        let page = compose_credits_page((620, 877), &info);
        let last = page.texts.iter().filter(|t| t.text.starts_with("Author Number")).count();
        assert_eq!(last, 150);
        assert!(page.texts.iter().all(|t| t.y <= 877.0 && t.x + Canvas::text_width(&t.text, t.size) <= 620.0), "nothing runs off the page");
    }
}
