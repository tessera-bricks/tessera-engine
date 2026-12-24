//! Putting a page together once its pictures are there.

use super::*;

impl NoticeBuild {
    pub(super) fn finish(&mut self, flight: InFlight, mut px: Vec<u8>) {
        match flight {
            InFlight::Step { index, cam, arrows, wrap, size, .. } => {
                draw_arrows(&mut px, size, &cam.view_proj(size.0 as f32 / size.1 as f32), &arrows, ARROW);
                if let Some(w) = &wrap {
                    draw_wrap_arrow(&mut px, size, &cam.view_proj(size.0 as f32 / size.1 as f32), w, TURN_RED);
                }
                self.step_pics[index] = Some(picture(px, size.0, size.1));
            }
            InFlight::Mount { chapter, cam, marks, size, .. } => {
                marks.draw(&mut px, size, &cam);
                self.mount_pics.insert(chapter, picture(px, size.0, size.1));
            }
            InFlight::Cover { size, .. } => self.cover_pic = Some(picture(px, size.0, size.1)),
            InFlight::Overview { chapter, size, leader, .. } => {
                self.overview_pics.insert(chapter, (picture(px, size.0, size.1), leader));
            }
            InFlight::Gauge { part, .. } => {
                // the picture is square: cut it to the part and lay it down (a part that drew nothing keeps
                // no picture, and its gauge is a plain axle)
                let side = ((px.len() / 4) as f64).sqrt() as u32;
                if let Some(p) = crop_part(&px, side, side, paper_rgb(self.opts.paper)) {
                    self.gauge_candidates.entry(part.clone()).or_default().push(p);
                }
                // when every way of looking is back, keep the one that shows the most through the part
                // (its holes); an axle looks alike from both sides
                let left = self.gauge_pending.get_mut(&part).map(|n| {
                    *n -= 1;
                    *n
                });
                if left == Some(0) {
                    self.gauge_pending.remove(&part);
                    if let Some(best) = self.gauge_candidates.remove(&part).and_then(|c| c.into_iter().max_by(|a, b| hole_share(a).total_cmp(&hole_share(b)))) {
                        self.gauges.insert(part, best);
                    }
                }
            }
            InFlight::Thumb { key, size, .. } => {
                self.sizes.insert(key.0.clone(), size);
                self.thumbs_done.insert(key.clone());
                self.thumbs.insert(key, picture(px, THUMB_SIZE.0, THUMB_SIZE.1));
            }
        }
    }

    /// The gauges of a step: each long thin part it adds, at real size (the longest first, three at most).
    pub(super) fn gauges_of(&self, info: &StepInfo) -> Vec<Gauge> {
        // 1 stud = 8 mm = 20 LDU; the page is `scale` times the size asked for
        let stud_px = 8.0 * self.notice.layout.px_per_mm() * self.scale;
        let mut found: Vec<(f32, &str)> = vec![];
        for l in info.bom.iter().take(CALLOUT_PARTS) {
            let Some(studs) = self.sizes.get(&l.part).and_then(|s| slender(*s)) else { continue };
            if !found.iter().any(|(s, _)| *s == studs) {
                found.push((studs, &l.part));
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        found.into_iter().take(MAX_GAUGES).map(|(studs, part)| Gauge { studs, stud_px, picture: self.gauges.get(part).cloned() }).collect()
    }

    pub(super) fn cell(&self, label: String, part: &str, color: i32) -> PartCell {
        let id = part.trim_end_matches(".dat").trim_end_matches(".DAT");
        PartCell { label, thumb: self.thumbs.get(&(part.to_string(), color)).cloned(), note: Vec::new(), alt: id.to_string() }
    }

    /// Lays out page `p`, whose pictures are all there: a step page or a parts-list page.
    pub(super) fn compose_page(&mut self, p: usize) -> Canvas {
        let (pw, ph) = self.page;
        let hb = self.hb;
        match self.map.pages[p].clone() {
            PageKind::Cover => {
                let info = self.cover_info();
                let picture = self.cover_pic.take();
                let mut page = compose_cover_page(self.page, &info, picture.as_ref());
                page.draw_header(&self.header_for(None, true));
                page
            }
            PageKind::ChapterOpener { chapter, .. } => {
                let c = &self.chapter_list[chapter];
                let info = ChapterInfo { number: chapter + 1, name: self.chapter_title(chapter), first_step: c.first_step, last_step: c.last_step, total_steps: self.infos.len() as u32, texts: self.cover.texts.clone() };
                let (picture, leader) = match self.overview_pics.remove(&chapter) {
                    Some((p, l)) => (Some(p), l),
                    None => (None, None),
                };
                let mut page = compose_chapter_page(self.page, &info, picture.as_ref(), leader);
                page.draw_header(&self.header_for(Some(chapter), false));
                page
            }
            PageKind::Steps(steps) => {
                let mut page = Canvas::new(pw, ph, [255, 255, 255, 255]);
                let slots = self.slots_of(&steps);
                for (k, &step) in steps.iter().enumerate() {
                    // only the last step of the page says its page number
                    let number = if k + 1 == steps.len() { p as u32 + 1 } else { step };
                    self.compose_slot(&mut page, slots[k], step, number);
                }
                for &slot in &slots {
                    draw_divider(&mut page, slot, hb);
                }
                // the band, with the chapters from the one the page is in
                let chapter = steps.first().and_then(|&s| self.chapter_list.iter().position(|c| c.first_step <= s && s <= c.last_step));
                page.draw_header(&self.header_for(chapter, false));
                self.draw_note(&mut page, steps[0]);
                page
            }
            PageKind::Attach { chapter, step } => {
                let mut page = Canvas::new(pw, ph, [255, 255, 255, 255]);
                let [first, second] = self.attach_slots_of(step);
                self.compose_slot(&mut page, first, step, step);
                // "Sub-assembly finished", bottom right of the last step
                let done = &self.cover.texts.sub_done;
                let size = (pw.min(ph) as f32 / 48.0).max(8.0);
                let m = (pw.min(ph) as i32 / 40).max(4) as f32;
                page.text(done, (first[0] + first[2]) as f32 - m - Canvas::text_width(done, size), (first[1] + first[3]) as f32 - size * 1.6, size, [120, 120, 120, 255]);
                let title = self.cover.texts.mount.replace("{0}", &self.chapter_title(chapter));
                let picture = self.mount_pics.remove(&chapter);
                let half = compose_mount((second[2] as u32, second[3] as u32), chapter + 1, &title, picture.as_ref(), p as u32 + 1);
                blit(&mut page, &half, second[0], second[1]);
                draw_divider(&mut page, second, hb);
                page.draw_header(&self.header_for(Some(chapter), false));
                self.draw_note(&mut page, step);
                page
            }
            PageKind::Contents => {
                let mut page = compose_contents_page(self.page, &self.contents_info());
                page.draw_header(&self.extra_header(&self.cover.texts.contents));
                page
            }
            PageKind::Custom(i) => {
                let page = self.notice.custom[i].clone();
                let pictures: HashMap<u32, Picture> = page.blocks.iter().filter_map(|b| self.opts.custom_pictures.get(&(page.id, b.id)).map(|p| (b.id, p.clone()))).collect();
                let mut canvas = compose_custom_page(self.page, &page.blocks, &pictures, &self.opts.lang);
                canvas.draw_header(&self.extra_header(&page.name));
                // the page number, bottom right like a step page
                let size = (pw.min(ph) as f32 / 50.0).max(8.0);
                let number = (p + 1).to_string();
                let m = (pw.min(ph) as f32 / 40.0).max(4.0);
                canvas.text(&number, pw as f32 - m - Canvas::text_width(&number, size), ph as f32 - m - size, size, [120, 120, 120, 255]);
                canvas
            }
            PageKind::Credits => {
                let t = &self.cover.texts;
                let (model, notice) = self.opts.credits.clone().unwrap_or_default();
                let info = CreditsInfo {
                    title: t.credits.clone(),
                    texts: PageTextsCredits { model: t.credit_model.clone(), notice: t.credit_notice.clone(), parts: t.credit_parts.clone(), parts_intro: t.credit_parts_intro.clone() },
                    model,
                    notice,
                    authors: self.authors.clone(),
                };
                let mut page = compose_credits_page(self.page, &info);
                page.draw_header(&self.extra_header(&t.credits));
                page
            }
            PageKind::PartsList(n) => {
                // The parts list, after the steps: a grid of cells, or a compact table.
                let mut page = if self.notice.layout.parts_table {
                    let rows: Vec<TableRow> = self
                        .list_pages[n]
                        .iter()
                        .map(|l| TableRow {
                            thumb: self.thumbs.get(&(l.part.clone(), l.color)).cloned(),
                            id: l.part.trim_end_matches(".dat").trim_end_matches(".DAT").to_string(),
                            name: l.name.clone(),
                            detail: l.color_name.clone(),
                            note: l.row_note.clone(),
                            count: format!("{}x", l.count),
                        })
                        .collect();
                    compose_parts_table((pw, ph), &rows, self.notice.layout.parts_rows.max(1), self.notice.layout.table_columns(), p as u32 + 1)
                } else {
                    let per = self.notice.layout.parts_per_page.max(1);
                    let (cols, rows) = parts_grid(per, (pw, ph));
                    let cells: Vec<PartCell> = self.list_pages[n].iter().map(|l| PartCell { note: l.cell_note.clone(), ..self.cell(l.label.clone(), &l.part, l.color) }).collect();
                    compose_parts_page((pw, ph), &cells, cols, rows, p as u32 + 1)
                };
                page.draw_header(&self.header_for(None, false));
                page
            }
        }
    }

    /// Draws `step` in its place `slot` of `page`; `number` is the page number it says (none when it is the step's).
    fn compose_slot(&mut self, page: &mut Canvas, slot: [i32; 4], step: u32, number: u32) {
        let index = step as usize - 1;
        let info = &self.infos[index];
        let spec = self.notice.spec(info.step);
        let callout: Vec<PartCell> = if spec.callout { info.bom.iter().take(CALLOUT_PARTS).map(|l| self.cell(format!("{}x", l.count), &l.part, l.color)).collect() } else { vec![] };
        let multiplier = spec.multiplier.or_else(|| info.sub_assemblies.iter().map(|s| s.count as u32).max());
        let picture = self.step_pics[index].take().unwrap_or_else(|| Picture { w: self.pic_size.0, h: self.pic_size.1, px: vec![255; (self.pic_size.0 * self.pic_size.1 * 4) as usize] });
        let gauges = if self.notice.layout.scale_bars { self.gauges_of(info) } else { vec![] };
        // the red mark: how the view moved since the step before (a few degrees are not worth a mark)
        let rotation = (step > 1)
            .then(|| {
                let (now, before) = (self.orientation_of(step), self.orientation_of(step - 1));
                Turn { yaw: now.turn_from(before) as f32, pitch: (now.pitch - before.pitch).to_degrees() as f32 }
            })
            .filter(|t| t.yaw.abs() >= 5.0 || t.pitch.abs() >= 5.0);
        let chapter_step = self.chapter_list.iter().find(|c| c.first_step <= step && step <= c.last_step).map(|c| (step - c.first_step + 1, c.len()));
        let [x, y, w, h] = slot;
        let size = (w as u32, h as u32);
        let rect = step_layout(size, callout_len_of(&callout), gauges_height(&gauges)).picture;
        self.rects.insert(step, [rect[0] + x, rect[1] + y, rect[2], rect[3]]);
        let drawn = compose_step_page(size, &StepPage { step, page: number, total_steps: self.infos.len() as u32, chapter_step, picture, callout, multiplier, gauges, rotation });
        blit(page, &drawn, x, y);
    }

    /// The title of a chapter: the author's, or its block's name.
    pub(super) fn chapter_title(&self, chapter: usize) -> String {
        let c = &self.chapter_list[chapter];
        self.notice.chapter_titles.get(&c.first_step).cloned().unwrap_or_else(|| c.name.clone())
    }

    /// The lines of the description under the page that begins at `step` (none without one).
    pub(super) fn note_lines(&self, step: u32) -> Vec<String> {
        let (pw, ph) = self.page;
        let size = (pw.min(ph) as f32 / 46.0).max(8.0);
        let m = (pw.min(ph) as f32 / 18.0).max(6.0);
        match self.notice.note_at(step, &self.opts.lang) {
            Some(text) => Canvas::wrap(text, size, pw as f32 - 2.0 * m).into_iter().take(6).collect(),
            None => vec![],
        }
    }

    /// The height taken at the bottom of the page by its description: 0 without one.
    pub(super) fn note_band(&self, step: u32) -> i32 {
        let n = self.note_lines(step).len();
        if n == 0 {
            return 0;
        }
        let size = (self.page.0.min(self.page.1) as f32 / 46.0).max(8.0);
        (n as f32 * size * 1.4 + size * 2.0) as i32
    }

    /// Writes the description of the page that begins at `step` in the band at the foot of `page`.
    fn draw_note(&self, page: &mut Canvas, step: u32) {
        let lines = self.note_lines(step);
        if lines.is_empty() {
            return;
        }
        let (pw, ph) = self.page;
        let size = (pw.min(ph) as f32 / 46.0).max(8.0);
        let m = (pw.min(ph) as f32 / 18.0).max(6.0);
        let band = self.note_band(step);
        page.fill_rect(m as i32, ph as i32 - band, pw as i32 - 2 * m as i32, 1, [227, 228, 232, 255]);
        for (k, line) in lines.iter().enumerate() {
            page.text(line, m, (ph as i32 - band) as f32 + size * 0.9 + k as f32 * size * 1.4, size, [30, 30, 30, 255]);
        }
    }

    /// The band at the top of a page: the logo, the name and the version when the layout wants them, and the
    /// chapters from `chapter` on (when the layout has chapters).
    pub(super) fn header_for(&self, chapter: Option<usize>, cover: bool) -> Header {
        let crumbs = chapter.filter(|_| self.notice.layout.chapters).map(|c| self.chapter_labels[c..].iter().take(16).cloned().collect()).unwrap_or_default();
        let crumb_pages = chapter.filter(|_| self.notice.layout.chapters).map(|c| (c..self.chapter_labels.len()).take(16).map(|n| self.page_of_chapter(n)).collect()).unwrap_or_default();
        Header { banner: self.opts.banner.filter(|_| self.notice.layout.banner), crumbs, crumb_pages, right: cover.then(|| self.cover.texts.manual.clone()) }
    }

    /// The band of the table of contents and of the credits: no chapters, their name on the right.
    fn extra_header(&self, name: &str) -> Header {
        Header { banner: self.opts.banner.filter(|_| self.notice.layout.banner), crumbs: vec![], crumb_pages: vec![], right: Some(name.to_string()) }
    }

    /// The page (in the plan) a chapter starts on: its opener, else the page of its first step.
    pub(super) fn page_of_chapter(&self, chapter: usize) -> usize {
        self.map.opener_of(chapter).or_else(|| self.chapter_list.get(chapter).and_then(|c| self.map.page_of_step(c.first_step))).unwrap_or(0)
    }

    /// The lines of the table of contents: the cover, the chapters, the parts list, the credits.
    fn contents_info(&self) -> ContentsInfo {
        let t = &self.cover.texts;
        let line = |page: usize, badge: Option<usize>, label: String, detail: String| ContentsEntry { badge, label, detail, number: page as u32 + 1, page };
        let mut entries = vec![];
        for (p, kind) in self.map.pages.iter().enumerate() {
            match kind {
                PageKind::Cover => entries.push(line(p, None, t.cover_page.clone(), String::new())),
                PageKind::ChapterOpener { chapter, .. } => entries.push(self.chapter_line(*chapter, p)),
                PageKind::PartsList(0) => entries.push(line(p, None, t.parts_list.clone(), String::new())),
                PageKind::Credits => entries.push(line(p, None, t.credits.clone(), String::new())),
                PageKind::Custom(i) if self.notice.custom[*i].in_contents => entries.push(line(p, None, self.notice.custom[*i].name.clone(), String::new())),
                _ => {}
            }
        }
        // chapters without an opener page start on their first step's page
        if !self.notice.layout.chapter_pages {
            let at = entries.iter().position(|e| e.label == t.parts_list || e.label == t.credits).unwrap_or(entries.len());
            let chapters: Vec<ContentsEntry> = (0..self.chapter_list.len()).map(|c| self.chapter_line(c, self.page_of_chapter(c))).collect();
            entries.splice(at..at, chapters);
        }
        ContentsInfo { title: t.contents.clone(), entries }
    }

    fn chapter_line(&self, chapter: usize, page: usize) -> ContentsEntry {
        let c = &self.chapter_list[chapter];
        let detail = self.cover.texts.steps_range.replace("{0}", &c.first_step.to_string()).replace("{1}", &c.last_step.to_string());
        ContentsEntry { badge: Some(chapter + 1), label: self.chapter_title(chapter), detail, number: page as u32 + 1, page }
    }

    pub(super) fn cover_info(&self) -> CoverInfo {
        CoverInfo {
            title: self.cover.title.clone(),
            subtitle: self.cover.subtitle.clone(),
            steps: self.infos.len() as u32,
            chapters: self.chapter_list.len().max(1) as u32,
            parts: self.model.piece_count() as u32,
            texts: self.cover.texts.clone(),
            full: self.notice.cover_layout == CoverLayout::Full,
        }
    }

    /// The plan of the pages: what each is, and which steps it holds.
    pub fn page_map(&self) -> &PageMap {
        &self.map
    }
}

/// Copies `from`, opaque, into `into` at (`x`, `y`); what would fall outside is left out.
fn blit(into: &mut Canvas, from: &Canvas, x: i32, y: i32) {
    let w = (from.w as i32).min(into.w as i32 - x).max(0) as usize * 4;
    for row in 0..(from.h as i32).min(into.h as i32 - y).max(0) {
        let off = ((y + row) as usize * into.w as usize + x as usize) * 4;
        let src = row as usize * from.w as usize * 4;
        into.px[off..off + w].copy_from_slice(&from.px[src..src + w]);
    }
    // the words and the links go with the pixels, moved to their new place
    let (dx, dy) = (x as f32, y as f32);
    into.texts.extend(from.texts.iter().map(|t| crate::notice_page::TextRun { x: t.x + dx, y: t.y + dy, ..t.clone() }));
    into.links.extend(from.links.iter().map(|l| crate::notice_page::PageLink { rect: [l.rect[0] + dx, l.rect[1] + dy, l.rect[2], l.rect[3]], ..l.clone() }));
}
