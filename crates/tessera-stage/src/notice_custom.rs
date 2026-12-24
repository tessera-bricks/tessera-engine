//! The pages the author lays out by hand in a notice: blocks of pictures (a camera, a composition, a view of a
//! step) and of text, in rectangles, ellipses or free polygons, with an arrow if wanted. The blocks of a page
//! are bottom to top: the last one is in front.

use crate::notice::Orientation;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Where a custom page goes in the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CustomPlace {
    Start,
    AfterCover,
    AfterContents,
    /// Before the opener of the chapter that begins at this step.
    BeforeChapter(u32),
    /// Right after the opener of the chapter that begins at this step.
    AfterOpener(u32),
    /// After the page this step is on.
    AfterStep(u32),
    BeforeParts,
    #[default]
    End,
}

/// What a picture block shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ImageSource {
    /// A shooting camera or a composition of the scene, by its id.
    Shot(String),
    /// The model built up to a step, seen from an orientation (the step's own when none).
    Step { step: u32, orientation: Option<Orientation> },
}

/// The outline of a block, in the block's own box (0..1 each way for a polygon).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BlockShape {
    /// A rectangle, its corners rounded by `radius` (a fraction of the shorter side, 0..0.5).
    Rect { radius: f32 },
    Ellipse,
    Polygon(Vec<[f32; 2]>),
}

impl Default for BlockShape {
    fn default() -> Self {
        BlockShape::Rect { radius: 0.06 }
    }
}

impl BlockShape {
    /// A triangle to start a polygon from.
    pub fn new_polygon() -> BlockShape {
        BlockShape::Polygon(vec![[0.5, 0.0], [1.0, 1.0], [0.0, 1.0]])
    }

    /// Whether the point (0..1 in the block's box) is inside the shape.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.contains_in(x, y, 1.0)
    }

    /// [`contains`](Self::contains) for a box `aspect` (width / height) wide: the corners stay circular.
    pub fn contains_in(&self, x: f32, y: f32, aspect: f32) -> bool {
        match self {
            BlockShape::Rect { radius } => {
                // work in units of the box's height: the box is `aspect` wide and 1 high
                let a = aspect.max(1e-3);
                let r = radius.clamp(0.0, 0.5) * a.min(1.0);
                let (dx, dy) = ((x - 0.5).abs() * a - (a / 2.0 - r), (y - 0.5).abs() - (0.5 - r));
                x >= 0.0 && x <= 1.0 && y >= 0.0 && y <= 1.0 && (dx <= 0.0 || dy <= 0.0 || dx * dx + dy * dy <= r * r)
            }
            BlockShape::Ellipse => (x - 0.5).powi(2) + (y - 0.5).powi(2) <= 0.25,
            BlockShape::Polygon(p) => {
                let mut inside = false;
                let mut j = p.len().wrapping_sub(1);
                for i in 0..p.len() {
                    let (a, b) = (p[i], p[j]);
                    if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
                        inside = !inside;
                    }
                    j = i;
                }
                inside
            }
        }
    }

    /// The span (left, right; 0..1) of the shape on the row `y` (0..1), the widest piece of it; `None` outside.
    pub fn span_at(&self, y: f32) -> Option<(f32, f32)> {
        if !(0.0..=1.0).contains(&y) {
            return None;
        }
        match self {
            BlockShape::Rect { .. } => Some((0.0, 1.0)),
            BlockShape::Ellipse => {
                let h = 0.25 - (y - 0.5).powi(2);
                (h > 0.0).then(|| (0.5 - h.sqrt(), 0.5 + h.sqrt()))
            }
            BlockShape::Polygon(p) => {
                let mut xs: Vec<f32> = vec![];
                let mut j = p.len().wrapping_sub(1);
                for i in 0..p.len() {
                    let (a, b) = (p[i], p[j]);
                    if (a[1] > y) != (b[1] > y) {
                        xs.push((b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0]);
                    }
                    j = i;
                }
                xs.sort_by(f32::total_cmp);
                // pairs of crossings are the inside pieces: the widest one
                xs.chunks_exact(2).map(|c| (c[0], c[1])).max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
            }
        }
    }
}

/// The curved arrow from a block to a place of the page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlockArrow {
    /// Where it points, as fractions of the page.
    pub to: [f32; 2],
    #[serde(default)]
    pub dashed: bool,
    /// How much the curve bends: 0 is straight, the sign is the side.
    #[serde(default = "default_bend")]
    pub bend: f32,
}

fn default_bend() -> f32 {
    0.25
}

/// The words of a text block, with their look.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextBlock {
    /// By language code (`fr`, `en`); a language without text takes the first written.
    pub text: BTreeMap<String, String>,
    /// The size of the letters as a fraction of the shorter side of the page; made smaller to fit the shape.
    pub size: f32,
    /// The ink and the fill of the shape, `0xRRGGBB`; the fill is `None` for no shape drawn.
    pub ink: u32,
    pub fill: Option<u32>,
    /// 0 left, 1 centred, 2 right.
    #[serde(default = "centred")]
    pub align: u8,
    /// 0 top, 1 middle, 2 bottom: where the lines sit in the shape.
    #[serde(default = "centred")]
    pub valign: u8,
    /// How opaque the fill is, 0..=255.
    #[serde(default = "opaque", skip_serializing_if = "is_opaque")]
    pub fill_alpha: u8,
}

fn opaque() -> u8 {
    255
}

fn is_opaque(a: &u8) -> bool {
    *a == 255
}

fn centred() -> u8 {
    1
}

impl Default for TextBlock {
    fn default() -> Self {
        TextBlock { text: BTreeMap::new(), size: 0.03, ink: 0x1A1A1F, fill: Some(0xFFB300), align: 1, valign: 1, fill_alpha: 255 }
    }
}

impl TextBlock {
    /// The words in `lang`, else the first language written.
    pub fn words(&self, lang: &str) -> &str {
        self.text.get(lang).or_else(|| self.text.values().find(|t| !t.trim().is_empty())).map(String::as_str).unwrap_or("")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BlockKind {
    Image(ImageSource),
    Text(TextBlock),
}

/// A mark in a rich text: `[b]`, `[i]`, `[u]`, `[c=RRGGBB]` (colour), `[s=1.5]` (size, times the block's), each closed by
/// `[/b]`, `[/i]`, `[/u]`, `[/c]`, `[/s]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tag {
    Bold,
    Italic,
    Underline,
    Color(u32),
    Size(f32),
}

/// A piece of a rich text: letters, or a mark that opens or closes a style.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Token<'a> {
    Text(&'a str),
    Open(Tag, &'a str),
    Close(Tag, &'a str),
}

fn mark_at(rest: &str) -> Option<(Token<'_>, usize)> {
    let end = rest.find(']')?;
    if end > 12 || !rest.starts_with('[') {
        return None;
    }
    let (inner, raw) = (&rest[1..end], &rest[..=end]);
    let tok = match inner {
        "b" => Token::Open(Tag::Bold, raw),
        "i" => Token::Open(Tag::Italic, raw),
        "u" => Token::Open(Tag::Underline, raw),
        "/b" => Token::Close(Tag::Bold, raw),
        "/i" => Token::Close(Tag::Italic, raw),
        "/u" => Token::Close(Tag::Underline, raw),
        "/c" => Token::Close(Tag::Color(0), raw),
        "/s" => Token::Close(Tag::Size(1.0), raw),
        _ => {
            if let Some(h) = inner.strip_prefix("c=") {
                Token::Open(Tag::Color(u32::from_str_radix(h.trim_start_matches('#'), 16).ok().filter(|_| h.trim_start_matches('#').len() == 6)?), raw)
            } else if let Some(n) = inner.strip_prefix("s=") {
                Token::Open(Tag::Size(n.parse::<f32>().ok()?.clamp(0.3, 4.0)), raw)
            } else {
                return None;
            }
        }
    };
    Some((tok, end + 1))
}

/// The letters and marks of `src`, in order; a `[` that starts no known mark is just a letter.
pub fn tokens(src: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let (mut start, mut i) = (0, 0);
    while i < src.len() {
        if src.as_bytes()[i] == b'[' {
            if let Some((tok, len)) = mark_at(&src[i..]) {
                if start < i {
                    out.push(Token::Text(&src[start..i]));
                }
                out.push(tok);
                i += len;
                start = i;
                continue;
            }
        }
        i += src[i..].chars().next().map_or(1, char::len_utf8);
    }
    if start < src.len() {
        out.push(Token::Text(&src[start..]));
    }
    out
}

/// How a run of letters looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: Option<u32>,
    /// Times the block's letter size.
    pub scale: f32,
}

impl Default for Look {
    fn default() -> Self {
        Look { bold: false, italic: false, underline: false, color: None, scale: 1.0 }
    }
}

/// Follows the marks of a text to say how each run of letters looks.
#[derive(Default)]
pub struct Styler {
    bold: u32,
    italic: u32,
    underline: u32,
    colors: Vec<u32>,
    sizes: Vec<f32>,
}

impl Styler {
    pub fn open(&mut self, tag: Tag) {
        match tag {
            Tag::Bold => self.bold += 1,
            Tag::Italic => self.italic += 1,
            Tag::Underline => self.underline += 1,
            Tag::Color(c) => self.colors.push(c),
            Tag::Size(s) => self.sizes.push(s),
        }
    }

    pub fn close(&mut self, tag: Tag) {
        match tag {
            Tag::Bold => self.bold = self.bold.saturating_sub(1),
            Tag::Italic => self.italic = self.italic.saturating_sub(1),
            Tag::Underline => self.underline = self.underline.saturating_sub(1),
            Tag::Color(_) => {
                self.colors.pop();
            }
            Tag::Size(_) => {
                self.sizes.pop();
            }
        }
    }

    pub fn look(&self) -> Look {
        Look { bold: self.bold > 0, italic: self.italic > 0, underline: self.underline > 0, color: self.colors.last().copied(), scale: self.sizes.iter().product::<f32>().clamp(0.3, 6.0) }
    }

    /// Follows one token; gives the letters it holds, if any.
    pub fn feed<'a>(&mut self, t: Token<'a>) -> Option<&'a str> {
        match t {
            Token::Text(s) => return Some(s),
            Token::Open(tag, _) => self.open(tag),
            Token::Close(tag, _) => self.close(tag),
        }
        None
    }
}

/// A run of letters with its look.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub text: String,
    pub look: Look,
}

/// The runs of a rich text.
pub fn parse_rich(src: &str) -> Vec<Span> {
    let mut st = Styler::default();
    let mut out: Vec<Span> = Vec::new();
    for t in tokens(src) {
        if let Some(text) = st.feed(t) {
            out.push(Span { text: text.to_string(), look: st.look() });
        }
    }
    out
}

/// The letters of a rich text without its marks.
pub fn plain_text(src: &str) -> String {
    tokens(src).into_iter().filter_map(|t| if let Token::Text(s) = t { Some(s) } else { None }).collect()
}

/// How the model is drawn in a picture block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LookStyle {
    /// The model's own colours.
    #[default]
    Color,
    /// Every part in the same light grey.
    Clay,
    /// Only the lines.
    Wireframe,
}

/// The drawing options of a picture block: the model's style, its edges and the staging behind it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BlockLook {
    pub style: LookStyle,
    /// The black outlines of the parts.
    pub edges: bool,
    /// The sky, the ground, the lights and the shadows of the scene (a camera or a composition only).
    pub decor: bool,
    /// What is behind the model where there is no staging.
    pub background: BlockBackground,
    /// How opaque a plain background colour is, 0..=255.
    pub background_alpha: u8,
}

/// The backdrop of a picture block's model (where it has no staging of its own).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BlockBackground {
    /// White for a view of a step, the viewer's grey-blue for a camera.
    #[default]
    Auto,
    /// A plain colour, `0xRRGGBB`.
    Color(u32),
    /// Nothing: the page shows through.
    Transparent,
}

impl BlockBackground {
    /// The colour as linear red, green and blue (what the renderer clears with), for a plain colour.
    pub fn linear(rgb: u32) -> [f64; 3] {
        let c = |shift: u32| (((rgb >> shift) & 255) as f64 / 255.0).powf(2.2);
        [c(16), c(8), c(0)]
    }
}

impl Default for BlockLook {
    fn default() -> Self {
        BlockLook { style: LookStyle::Color, edges: true, decor: true, background: BlockBackground::Auto, background_alpha: 255 }
    }
}

/// How a picture block frames its picture: the subject moved and magnified inside the block, the shooting camera itself
/// untouched (the scene goes on past the camera's frame, so nothing is left empty).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BlockCrop {
    /// How far the subject is moved, as a fraction of the block's width and height (right and down are positive).
    pub dx: f32,
    pub dy: f32,
    /// 1 = as the camera frames it, 2 = twice as large.
    pub zoom: f32,
}

impl Default for BlockCrop {
    fn default() -> Self {
        BlockCrop { dx: 0.0, dy: 0.0, zoom: 1.0 }
    }
}

impl BlockCrop {
    pub const ZOOM_RANGE: (f32, f32) = (0.25, 4.0);

    /// Nothing moved, nothing magnified.
    pub fn is_default(&self) -> bool {
        *self == BlockCrop::default()
    }

    /// The camera's `window` (`[centre x, centre y, scale x, scale y]`, normalised device coordinates, y up) that
    /// does it, or `None` for the plain picture.
    pub fn window(&self) -> Option<[f32; 4]> {
        if self.is_default() {
            return None;
        }
        let z = if self.zoom.is_finite() { self.zoom.clamp(Self::ZOOM_RANGE.0, Self::ZOOM_RANGE.1) } else { 1.0 };
        let finite = |v: f32| if v.is_finite() { v } else { 0.0 };
        Some([2.0 * finite(self.dx), -2.0 * finite(self.dy), z, z])
    }
}

/// A line drawn inside the edge of a block's shape.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BlockOutline {
    /// `0xRRGGBB`.
    pub color: u32,
    /// In thousandths of the shorter side of the page.
    pub width: f32,
}

impl Default for BlockOutline {
    fn default() -> Self {
        BlockOutline { color: 0x1A1A1F, width: 6.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    /// Unique in its page (what the pictures asked for it are kept under).
    pub id: u32,
    /// Left, top, width, height as fractions of the page.
    pub rect: [f32; 4],
    pub kind: BlockKind,
    #[serde(default)]
    pub shape: BlockShape,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrow: Option<BlockArrow>,
    #[serde(default)]
    pub look: BlockLook,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<BlockOutline>,
    /// The framing of a picture block inside its box.
    #[serde(default, skip_serializing_if = "BlockCrop::is_default")]
    pub crop: BlockCrop,
}

impl Block {
    pub fn is_image(&self) -> bool {
        matches!(self.kind, BlockKind::Image(_))
    }
}

/// One page laid out by hand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomPage {
    /// Unique in the notice.
    pub id: u32,
    pub name: String,
    /// Listed in the table of contents and the outline.
    #[serde(default = "yes")]
    pub in_contents: bool,
    pub place: CustomPlace,
    /// Bottom to top.
    pub blocks: Vec<Block>,
}

fn yes() -> bool {
    true
}

impl CustomPage {
    pub fn new(id: u32, name: &str, place: CustomPlace) -> CustomPage {
        CustomPage { id, name: name.into(), in_contents: true, place, blocks: vec![] }
    }

    fn next_block_id(&self) -> u32 {
        self.blocks.iter().map(|b| b.id).max().map_or(1, |m| m + 1)
    }

    /// Adds a block on top and gives its index.
    pub fn add(&mut self, kind: BlockKind, rect: [f32; 4]) -> usize {
        let shape = if matches!(kind, BlockKind::Image(_)) { BlockShape::default() } else { BlockShape::Rect { radius: 0.12 } };
        let id = self.next_block_id();
        self.blocks.push(Block { id, rect, kind, shape, arrow: None, look: BlockLook::default(), outline: None, crop: BlockCrop::default() });
        self.blocks.len() - 1
    }

    /// Moves the block at `index` to `to` in the stacking (0 = the very back); gives where it is now.
    pub fn move_block(&mut self, index: usize, to: usize) -> usize {
        if index >= self.blocks.len() {
            return index;
        }
        let b = self.blocks.remove(index);
        let to = to.min(self.blocks.len());
        self.blocks.insert(to, b);
        to
    }

    /// The topmost block that holds the page point (fractions of the page), by index.
    pub fn block_at(&self, x: f32, y: f32) -> Option<usize> {
        self.blocks.iter().enumerate().rev().find(|(_, b)| {
            let [bx, by, bw, bh] = b.rect;
            bw > 0.0 && bh > 0.0 && b.shape.contains((x - bx) / bw, (y - by) / bh)
        }).map(|(i, _)| i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_know_their_inside_and_their_span() {
        let e = BlockShape::Ellipse;
        assert!(e.contains(0.5, 0.5) && !e.contains(0.02, 0.02));
        let (a, b) = e.span_at(0.5).unwrap();
        assert!((a - 0.0).abs() < 1e-4 && (b - 1.0).abs() < 1e-4);
        let t = BlockShape::new_polygon();
        assert!(t.contains(0.5, 0.7) && !t.contains(0.05, 0.1));
        let (a, b) = t.span_at(0.5).unwrap();
        assert!((a - 0.25).abs() < 1e-4 && (b - 0.75).abs() < 1e-4, "{a} {b}");
        assert!(BlockShape::default().contains(0.5, 0.5) && !BlockShape::Rect { radius: 0.5 }.contains(0.01, 0.01));
    }

    #[test]
    fn blocks_stack_and_the_top_one_is_hit() {
        let mut p = CustomPage::new(1, "p", CustomPlace::End);
        let a = p.add(BlockKind::Text(TextBlock::default()), [0.1, 0.1, 0.5, 0.5]);
        let b = p.add(BlockKind::Image(ImageSource::Shot("c".into())), [0.2, 0.2, 0.5, 0.5]);
        assert_eq!((a, b), (0, 1));
        assert_eq!(p.block_at(0.3, 0.3), Some(1));
        assert_eq!(p.move_block(1, 0), 0);
        assert_eq!(p.block_at(0.3, 0.3), Some(1), "the text is now the top one: it was moved to index 1 by the removal");
        assert!(matches!(p.blocks[0].kind, BlockKind::Image(_)));
    }

    #[test]
    fn a_custom_page_round_trips_through_json() {
        let mut p = CustomPage::new(2, "Intro", CustomPlace::AfterStep(3));
        let i = p.add(BlockKind::Text(TextBlock::default()), [0.0, 0.0, 1.0, 0.2]);
        p.blocks[i].arrow = Some(BlockArrow { to: [0.5, 0.5], dashed: true, bend: 0.3 });
        let back: CustomPage = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back, p);
    }
}

#[cfg(test)]
mod rich_tests {
    use super::*;

    #[test]
    fn marks_style_the_letters_they_wrap_and_unknown_brackets_stay() {
        let spans = parse_rich("a [b]bold [i]both[/i][/b] [c=FF0000]red[/c] [x] [s=2]big[/s]");
        let by = |t: &str| spans.iter().find(|s| s.text == t).unwrap().look;
        assert!(by("bold ").bold && !by("bold ").italic);
        assert!(by("both").bold && by("both").italic);
        assert_eq!(by("red").color, Some(0xFF0000));
        assert_eq!(by("big").scale, 2.0);
        assert_eq!(plain_text("a [b]b[/b] [x] [c=12]"), "a b [x] [c=12]");
    }
}

#[cfg(test)]
mod aspect_tests {
    use super::*;

    #[test]
    fn rounded_corners_stay_circular_in_a_wide_box() {
        let s = BlockShape::Rect { radius: 0.5 };
        // a 4:1 box with the full radius is a stadium: its ends are half circles of the box's height
        assert!(s.contains_in(0.5, 0.5, 4.0));
        assert!(s.contains_in(0.13, 0.5, 4.0));
        // the corner of the box is cut by a circle of radius 0.5 (height units), not stretched
        assert!(!s.contains_in(0.02, 0.1, 4.0));
        assert!(s.contains_in(0.2, 0.1, 4.0));
    }
}

#[cfg(test)]
mod crop_tests {
    use super::*;

    #[test]
    fn a_plain_framing_leaves_the_camera_alone() {
        assert_eq!(BlockCrop::default().window(), None);
    }

    #[test]
    fn a_crop_moves_and_magnifies_in_the_cameras_window() {
        let w = BlockCrop { dx: 0.25, dy: 0.1, zoom: 2.0 }.window().unwrap();
        // right and down on the page are +x and -y in device coordinates (y up); a block is 2 units wide
        assert_eq!(w, [0.5, -0.2, 2.0, 2.0]);
        assert_eq!(BlockCrop { dx: f32::NAN, dy: 0.0, zoom: 100.0 }.window().unwrap(), [0.0, 0.0, 4.0, 4.0]);
    }

    #[test]
    fn a_file_without_a_crop_reads_back_and_a_default_crop_is_not_written() {
        let page = CustomPage::new(1, "p", CustomPlace::End);
        let text = serde_json::to_string(&page).unwrap();
        assert!(!text.contains("crop"));
        let mut with = page.clone();
        let mut p = CustomPage::new(1, "p", CustomPlace::End);
        let i = p.add(BlockKind::Text(TextBlock::default()), [0.0, 0.0, 0.5, 0.5]);
        p.blocks[i].crop = BlockCrop { dx: 0.1, dy: 0.0, zoom: 1.5 };
        with = p;
        let back: CustomPage = serde_json::from_str(&serde_json::to_string(&with).unwrap()).unwrap();
        assert_eq!(back.blocks[0].crop.zoom, 1.5);
    }
}
