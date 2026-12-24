//! Pages written as PNG or PDF.

use super::*;

/// PNG bytes of a canvas.
pub fn encode_png(c: &Canvas) -> Result<Vec<u8>, String> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::write_buffer_with_format(&mut out, &c.px, c.w, c.h, image::ColorType::Rgba8, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// A PDF built one page at a time: only the compressed pages are kept, so a notice of hundreds of
/// pages never holds its pixels all at once.
pub struct PdfWriter {
    pub(super) out: Vec<u8>,
    /// Byte offset of each object, object `n` at index `n - 1` (objects 1 and 2 are written last).
    pub(super) offsets: Vec<usize>,
    pub(super) pages: usize,
    pub(super) dpi: f32,
    /// The outline: a title and the page (0-based) it leads to.
    pub(super) bookmarks: Vec<(String, usize)>,
}

impl PdfWriter {
    pub fn new(dpi: f32) -> PdfWriter {
        let mut w = PdfWriter { out: b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec(), offsets: vec![0, 0], pages: 0, dpi, bookmarks: Vec::new() };
        // object 3: the standard font the words of a page are written in (never drawn: see `add_page`)
        w.obj(b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>");
        w
    }

    pub(super) fn obj(&mut self, body: &[u8]) {
        self.offsets.push(self.out.len());
        self.out.extend_from_slice(format!("{} 0 obj\n", self.offsets.len()).as_bytes());
        self.out.extend_from_slice(body);
        self.out.extend_from_slice(b"\nendobj\n");
    }

    /// Adds a page: one full-bleed image, its pixels mapped at the writer's dpi.
    pub fn add_page(&mut self, c: &Canvas) -> Result<(), String> {
        self.add_page_linked(c, &|_| None)
    }

    /// [`PdfWriter::add_page`], the links of the page leading to the page `in_file` gives for the plan's page
    /// they name (0-based, in this file; a page it does not know has no link).
    pub fn add_page_linked(&mut self, c: &Canvas, in_file: &dyn Fn(usize) -> Option<usize>) -> Result<(), String> {
        use flate2::{write::ZlibEncoder, Compression};
        use std::io::Write;
        let (wp, hp) = (c.w as f32 * 72.0 / self.dpi, c.h as f32 * 72.0 / self.dpi);
        let base = 4 + self.pages * 3;
        // links are written in the page itself, so that every page keeps its three objects and can be named before it exists
        let k = 72.0 / self.dpi;
        let annots: String = c
            .links
            .iter()
            .filter_map(|l| {
                let page = in_file(l.page)?;
                let [x, y, w, h] = l.rect.map(|v| v * k);
                Some(format!("<< /Type /Annot /Subtype /Link /Border [0 0 0] /Rect [{x:.2} {:.2} {:.2} {:.2}] /Dest [{} 0 R /Fit] >> ", hp - y - h, x + w, hp - y, 4 + page * 3))
            })
            .collect();
        let annots = if annots.is_empty() { String::new() } else { format!(" /Annots [ {annots}]") };
        self.obj(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {wp:.2} {hp:.2}] /Contents {} 0 R /Resources << /XObject << /Im0 {} 0 R >> /Font << /F1 3 0 R >> >>{annots} >>", base + 1, base + 2).as_bytes());
        let mut content = format!("q {wp:.2} 0 0 {hp:.2} 0 0 cm /Im0 Do Q");
        // the words, invisible (render mode 3) over their own drawing: selecting, searching and copying work
        if !c.texts.is_empty() {
            let k = 72.0 / self.dpi;
            content += "\nBT 3 Tr";
            for t in &c.texts {
                let size = (t.size * k).max(1.0);
                // Courier is as monospaced as the page's font: its width is stretched to the drawn line's, so the
                // selection box covers exactly the words
                let n = t.text.chars().count().max(1) as f32;
                let tz = (100.0 * Canvas::text_width(&t.text, t.size) / (n * 0.6 * t.size)).clamp(20.0, 400.0);
                content += &format!("\n{tz:.2} Tz /F1 {size:.2} Tf 1 0 0 1 {:.2} {:.2} Tm ", t.x * k, hp - t.y * k);
                content.push_str(&pdf_win_ansi(&t.text));
                content += " Tj";
            }
            content += "\nET";
        }
        self.obj(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()).as_bytes());
        let rgb: Vec<u8> = c.px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        z.write_all(&rgb).map_err(|e| e.to_string())?;
        let data = z.finish().map_err(|e| e.to_string())?;
        let mut body = format!("<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n", c.w, c.h, data.len()).into_bytes();
        body.extend_from_slice(&data);
        body.extend_from_slice(b"\nendstream");
        self.obj(&body);
        self.pages += 1;
        Ok(())
    }

    /// Adds an entry to the outline, that readers show as a table of contents leading to the page.
    pub fn add_bookmark(&mut self, title: &str, page: usize) {
        self.bookmarks.push((title.to_string(), page));
    }

    pub fn page_count(&self) -> usize {
        self.pages
    }

    /// The finished file.
    pub fn finish(mut self) -> Vec<u8> {
        let kids: String = (0..self.pages).map(|i| format!("{} 0 R ", 4 + i * 3)).collect();
        // Objects 1 (catalog) and 2 (pages) go last, at the offsets reserved for them.
        // the outline comes first: its objects take the numbers after the pages'
        let marks: Vec<(String, usize)> = self.bookmarks.iter().filter(|(_, p)| *p < self.pages).cloned().collect();
        let outline_root = self.offsets.len() + 1;
        let mut catalog_extra = String::new();
        if !marks.is_empty() {
            let n = marks.len();
            self.obj(format!("<< /Type /Outlines /First {} 0 R /Last {} 0 R /Count {n} >>", outline_root + 1, outline_root + n).as_bytes());
            for (i, (title, page)) in marks.iter().enumerate() {
                let mut body = format!("<< /Title {} /Parent {outline_root} 0 R /Dest [{} 0 R /Fit]", pdf_text(title), 4 + page * 3);
                if i > 0 {
                    body += &format!(" /Prev {} 0 R", outline_root + i);
                }
                if i + 1 < n {
                    body += &format!(" /Next {} 0 R", outline_root + i + 2);
                }
                body += " >>";
                self.obj(body.as_bytes());
            }
            catalog_extra = format!(" /Outlines {outline_root} 0 R /PageMode /UseOutlines");
        }
        let catalog = self.out.len();
        self.out.extend_from_slice(format!("1 0 obj\n<< /Type /Catalog /Pages 2 0 R{catalog_extra} >>\nendobj\n").as_bytes());
        let pages = self.out.len();
        self.out.extend_from_slice(format!("2 0 obj\n<< /Type /Pages /Kids [{kids}] /Count {} >>\nendobj\n", self.pages).as_bytes());
        self.offsets[0] = catalog;
        self.offsets[1] = pages;
        let xref = self.out.len();
        self.out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", self.offsets.len() + 1).as_bytes());
        for o in &self.offsets {
            self.out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        self.out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", self.offsets.len() + 1).as_bytes());
        self.out
    }
}

/// A PDF with one page per canvas, each page one full-bleed image (pixels are mapped at `dpi`).
pub fn encode_pdf(pages: &[Canvas], dpi: f32) -> Result<Vec<u8>, String> {
    let mut pdf = PdfWriter::new(dpi);
    for c in pages {
        pdf.add_page(c)?;
    }
    Ok(pdf.finish())
}

/// `s` as a PDF string in WinAnsi (what the standard fonts read): Latin-1 as it is, a few more signs of Windows-1252, `?` for the rest.
fn pdf_win_ansi(s: &str) -> String {
    let mut out = String::from("<");
    for ch in s.chars() {
        let byte = match ch {
            '\u{20}'..='\u{7e}' | '\u{a0}'..='\u{ff}' => ch as u32 as u8,
            '\u{20ac}' => 0x80,
            '\u{2026}' => 0x85,
            '\u{2018}' => 0x91,
            '\u{2019}' => 0x92,
            '\u{201c}' => 0x93,
            '\u{201d}' => 0x94,
            '\u{2022}' => 0x95,
            '\u{2013}' => 0x96,
            '\u{2014}' => 0x97,
            _ => b'?',
        };
        out += &format!("{byte:02X}");
    }
    out + ">"
}

/// A PDF text string: UTF-16 with its byte-order mark, in hex.
fn pdf_text(s: &str) -> String {
    let mut out = String::from("<FEFF");
    for u in s.encode_utf16() {
        out += &format!("{u:04X}");
    }
    out + ">"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notice_page::{PartCell, Picture, StepPage};

    #[test]
    fn bookmarks_lead_to_their_pages() {
        let c = Canvas { w: 2, h: 2, px: vec![255; 16], texts: Vec::new(), links: Vec::new() };
        let mut pdf = PdfWriter::new(150.0);
        pdf.add_page(&c).unwrap();
        pdf.add_page(&c).unwrap();
        pdf.add_bookmark("Châssis", 1);
        pdf.add_bookmark("lost", 9);
        let bytes = pdf.finish();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/Outlines") && text.contains("/Count 1") && text.contains("/Dest [7 0 R /Fit]"));
        assert!(text.contains("<FEFF0043"), "titles are UTF-16");
    }

    #[test]
    fn the_words_of_a_page_are_text_in_the_pdf() {
        let mut c = Canvas::new(100, 50, [255, 255, 255, 255]);
        c.text("Châssis – étape", 5.0, 5.0, 12.0, [0, 0, 0, 255]);
        c.text("   ", 5.0, 30.0, 12.0, [0, 0, 0, 255]);
        assert_eq!(c.texts.len(), 1, "a blank is not a word");
        let mut pdf = PdfWriter::new(72.0);
        pdf.add_page(&c).unwrap();
        let text = String::from_utf8_lossy(&pdf.finish()).into_owned();
        assert!(text.contains("3 Tr") && text.contains("/BaseFont /Courier") && text.contains("/F1 3 0 R"));
        // C h â (E2) s s i s, space, en dash (96), space, é (E9) t a p e
        assert!(text.contains("<4368E273736973209620E974617065> Tj"));
    }

    #[test]
    fn a_chapter_link_of_a_page_leads_to_the_page_of_its_chapter() {
        let mut c = Canvas::new(100, 50, [255; 4]);
        c.links.push(crate::notice_page::canvas::PageLink { rect: [10.0, 5.0, 40.0, 10.0], page: 1 });
        c.links.push(crate::notice_page::canvas::PageLink { rect: [60.0, 5.0, 30.0, 10.0], page: 7 });
        let mut pdf = PdfWriter::new(72.0);
        pdf.add_page_linked(&c, &|page| (page == 1).then_some(2)).unwrap();
        let text = String::from_utf8_lossy(&pdf.finish()).into_owned();
        assert_eq!(text.matches("/Subtype /Link").count(), 1, "a chapter that is not in the file has no link");
        // page 2 is object 4 + 2 * 3; the rectangle is flipped to the PDF's bottom-up axis (height 50)
        assert!(text.contains("/Rect [10.00 35.00 50.00 45.00] /Dest [10 0 R /Fit]"), "{text}");
    }

    #[test]
    fn a_part_number_on_a_step_page_can_be_searched() {
        let cell = PartCell { label: "2x".into(), thumb: None, note: vec![], alt: "3001".into() };
        let page = StepPage { step: 1, page: 3, total_steps: 5, chapter_step: None, picture: Picture { w: 8, h: 8, px: vec![200; 256] }, callout: vec![cell], multiplier: None, gauges: vec![], rotation: None };
        let c = crate::notice_page::compose_step_page((620, 877), &page);
        let mut pdf = PdfWriter::new(150.0);
        pdf.add_page(&c).unwrap();
        // "3001" in hex, as the text layer writes it
        assert!(String::from_utf8_lossy(&pdf.finish()).contains("<33303031> Tj"));
    }
}
