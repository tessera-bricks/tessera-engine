//! The layout of the 3D view: several **cells** (zones), each showing one camera inside a quadrilateral
//! of the view. A grid, a picture in picture and a comic-page composition are all the same thing: a
//! list of cells, drawn in order (the last one on top).
//!
//! Corners are fractions of the view (0..1, y down), in the order top-left, top-right, bottom-right,
//! bottom-left, so a zone can slant, grow or move and stays right at any window size. Every number is
//! reachable by a path (`<cell>/corner/0/x`, `<cell>/opacity`...) so the timeline can animate it.
//! A [`Composition`] is a named layout: the multi-camera picture one looks through, photographs and
//! cuts to, like a camera.
//!
//! Nothing here draws.

use serde::{Deserialize, Serialize};

/// Which camera a cell shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CameraSource {
    /// The view camera (the one you orbit).
    View,
    /// A shooting camera, by id.
    Shot(String),
}

/// The outline of a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// The four corners as they are.
    #[default]
    Quad,
    /// The upright rectangle that holds the corners.
    Rect,
    /// The ellipse inside that rectangle.
    Ellipse,
    /// A grey-level picture over that rectangle: dark appears first as `progress` grows.
    Image,
}

/// How a camera's picture sits in its cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Framing {
    /// The picture of the whole frame, cut out by the cell's outline.
    #[default]
    Mask,
    /// The camera's picture moved to the middle of the cell and shrunk just enough to cover it.
    Fill,
}

/// A grey-level picture used as a mask: `width * height` bytes, row by row, as base64.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaskImage {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub data: String,
}

/// The largest side of an imported mask.
pub const MASK_MAX: u32 = 512;

/// The masks that come with the program.
pub const BUILTIN_MASKS: [&str; 5] = ["brush", "circles", "clouds", "radial", "linear"];

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

impl MaskImage {
    pub fn from_pixels(name: &str, width: u32, height: u32, pixels: &[u8]) -> MaskImage {
        let mut data = String::with_capacity(pixels.len().div_ceil(3) * 4);
        for chunk in pixels.chunks(3) {
            let n = (0..3).fold(0u32, |n, k| (n << 8) | u32::from(*chunk.get(k).unwrap_or(&0)));
            for k in 0..4 {
                data.push(if k <= chunk.len() { B64[((n >> (18 - 6 * k)) & 63) as usize] as char } else { '=' });
            }
        }
        MaskImage { name: name.into(), width, height, data }
    }

    /// The grey levels; `None` when the text is not base64 of that size.
    pub fn pixels(&self) -> Option<Vec<u8>> {
        let (mut bits, mut have, mut out) = (0u32, 0u32, Vec::new());
        for b in self.data.bytes().filter(|b| *b != b'=') {
            bits = (bits << 6) | B64.iter().position(|c| *c == b)? as u32;
            have += 6;
            if have >= 8 {
                have -= 8;
                out.push((bits >> have) as u8);
            }
        }
        let n = (self.width as usize).checked_mul(self.height as usize)?;
        (n > 0 && self.width <= MASK_MAX && self.height <= MASK_MAX && out.len() == n).then_some(out)
    }
}

/// The grey levels of a built-in mask, `width * height`; an unknown name is the plain left-to-right ramp.
pub fn builtin_mask(name: &str, width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width.max(2), height.max(2));
    let mut out = Vec::with_capacity((w * h) as usize);
    for j in 0..h {
        for i in 0..w {
            let (x, y) = (i as f64 / (w - 1) as f64, j as f64 / (h - 1) as f64);
            let v = match name {
                // diagonal strokes of a broad brush, each a little ragged
                "brush" => {
                    let u = x * 0.8 + y * 0.35;
                    let stroke = crate::noise::fbm2(x * 3.0 - y * 3.0, (x + y) * 14.0, 7, 4) - 0.5;
                    u / 1.15 + stroke * 0.45
                }
                // dots that grow from a staggered grid
                "circles" => {
                    let (gx, gy) = (x * 8.0, y * 4.5);
                    let row = gy.floor();
                    let fx = (gx + if row as i64 % 2 == 0 { 0.0 } else { 0.5 }).fract() - 0.5;
                    let fy = gy.fract() - 0.5;
                    fx.hypot(fy) / 0.707 * 0.7 + x * 0.3
                }
                "clouds" => (crate::noise::fbm2(x * 5.0, y * 3.0, 21, 5) - 0.5) * 1.9 + 0.5,
                "radial" => (x - 0.5).hypot((y - 0.5) * 0.5625) / (0.5f64).hypot(0.28125),
                _ => x,
            };
            out.push((v.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    out
}

/// One zone of the layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub id: String,
    pub source: CameraSource,
    /// Top-left, top-right, bottom-right, bottom-left, as fractions of the view.
    pub corners: [[f64; 2]; 4],
    /// 0 (invisible) to 1.
    pub opacity: f64,
    /// Frame width in pixels of a 1080-pixel-high picture (0 = none).
    pub border: f64,
    #[serde(default)]
    pub name: String,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub shape: Shape,
    #[serde(default)]
    pub framing: Framing,
    #[serde(default = "white")]
    pub border_color: u32,
    /// Width of the soft edge in pixels of a 1080-pixel-high picture.
    #[serde(default)]
    pub feather: f64,
    /// Shape [`Shape::Image`]: how much of the mask has appeared, 0 to 1.
    #[serde(default = "one")]
    pub progress: f64,
    /// Shape [`Shape::Image`]: the softness of the edge, as a share of the grey range.
    #[serde(default = "default_soft")]
    pub mask_soft: f64,
    #[serde(default)]
    pub invert: bool,
    /// Shape [`Shape::Image`]: a built-in mask, when there is no `mask_image`.
    #[serde(default)]
    pub mask: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_image: Option<MaskImage>,
}

fn yes() -> bool {
    true
}
fn white() -> u32 {
    0xffffff
}
fn one() -> f64 {
    1.0
}
fn default_soft() -> f64 {
    0.08
}

impl Cell {
    /// An axis-aligned cell from its left, top, width and height (fractions of the view).
    pub fn rect(id: &str, source: CameraSource, x: f64, y: f64, w: f64, h: f64) -> Cell {
        Cell { id: id.into(), source, corners: [[x, y], [x + w, y], [x + w, y + h], [x, y + h]], opacity: 1.0, border: 0.0, name: String::new(), visible: true, shape: Shape::Quad, framing: Framing::Mask, border_color: white(), feather: 0.0, progress: 1.0, mask_soft: default_soft(), invert: false, mask: String::new(), mask_image: None }
    }

    fn with(mut self, framing: Framing, corners: Option<[[f64; 2]; 4]>) -> Cell {
        self.framing = framing;
        if let Some(c) = corners {
            self.corners = c;
        }
        self
    }

    /// Moves all four corners.
    pub fn translate(&mut self, dx: f64, dy: f64) {
        for c in &mut self.corners {
            c[0] += dx;
            c[1] += dy;
        }
    }

    /// Whether the outline is the upright rectangle of the bounds whatever the corners say.
    pub fn is_upright(&self) -> bool {
        !matches!(self.shape, Shape::Quad)
    }

    /// Drags corner `k` to `p`. For an upright shape the two neighbours follow, so that it stays one.
    pub fn move_corner(&mut self, k: usize, p: [f64; 2]) {
        if !self.is_upright() {
            self.corners[k] = p;
            return;
        }
        let b = self.bounds();
        let (mut l, mut t, mut r, mut bt) = (b[0], b[1], b[2], b[3]);
        if k == 0 || k == 3 {
            l = p[0].min(r - 0.01);
        } else {
            r = p[0].max(l + 0.01);
        }
        if k < 2 {
            t = p[1].min(bt - 0.01);
        } else {
            bt = p[1].max(t + 0.01);
        }
        self.corners = [[l, t], [r, t], [r, bt], [l, bt]];
    }

    /// The smallest rectangle (left, top, right, bottom) holding the cell.
    pub fn bounds(&self) -> [f64; 4] {
        let xs = self.corners.map(|c| c[0]);
        let ys = self.corners.map(|c| c[1]);
        [xs.iter().cloned().fold(f64::MAX, f64::min), ys.iter().cloned().fold(f64::MAX, f64::min), xs.iter().cloned().fold(f64::MIN, f64::max), ys.iter().cloned().fold(f64::MIN, f64::max)]
    }

    /// Whether the point (fractions of the view) is inside the quadrilateral (convex or not, any winding).
    pub fn contains(&self, p: [f64; 2]) -> bool {
        let mut inside = false;
        let c = &self.corners;
        for i in 0..4 {
            let (a, b) = (c[i], c[(i + 1) % 4]);
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
                inside = !inside;
            }
        }
        inside
    }
}

/// A cell placed in a view of known size.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub index: usize,
    pub source: CameraSource,
    /// The corners in pixels.
    pub quad: [[f32; 2]; 4],
    /// Bounding rectangle in pixels: x, y, width, height.
    pub rect: [f32; 4],
    pub opacity: f32,
    pub border: f32,
}

/// The cells of the view, bottom to top.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ViewLayout {
    pub cells: Vec<Cell>,
}

impl ViewLayout {
    /// One cell filling the view.
    pub fn single(source: CameraSource) -> ViewLayout {
        ViewLayout { cells: vec![Cell::rect("main", source, 0.0, 0.0, 1.0, 1.0)] }
    }

    /// `sources` in a grid of `columns` columns, `gap` apart (fraction of the view).
    pub fn grid(sources: &[CameraSource], columns: usize, gap: f64) -> ViewLayout {
        let n = sources.len();
        let cols = columns.clamp(1, n.max(1));
        let rows = n.div_ceil(cols).max(1);
        let (w, h) = ((1.0 - gap * (cols as f64 - 1.0)) / cols as f64, (1.0 - gap * (rows as f64 - 1.0)) / rows as f64);
        let cells = sources.iter().enumerate().map(|(i, s)| Cell::rect(&format!("cell{}", i + 1), s.clone(), (i % cols) as f64 * (w + gap), (i / cols) as f64 * (h + gap), w, h)).collect();
        ViewLayout { cells }
    }

    /// `main` full view with `inset` as a picture in picture of `size` (fraction of the width, view
    /// aspect kept by `aspect`), in a corner (`right`, `bottom`) at `margin` from the edges.
    pub fn picture_in_picture(main: CameraSource, inset: CameraSource, size: f64, aspect: f64, right: bool, bottom: bool, margin: f64) -> ViewLayout {
        let h = size / aspect.max(1e-6);
        let x = if right { 1.0 - margin - size } else { margin };
        let y = if bottom { 1.0 - margin * aspect - h } else { margin * aspect };
        let mut pip = Cell::rect("pip", inset, x, y, size, h);
        pip.border = 2.0;
        pip.framing = Framing::Fill;
        ViewLayout { cells: vec![Cell::rect("main", main, 0.0, 0.0, 1.0, 1.0), pip] }
    }

    /// Where the cells fall in a view of `size` pixels, bottom to top; invisible ones are left out.
    pub fn place(&self, size: (f32, f32)) -> Vec<Placed> {
        self.cells
            .iter()
            .enumerate()
            .filter(|(_, c)| c.visible && c.opacity > 0.0)
            .map(|(index, c)| {
                let quad = c.corners.map(|p| [p[0] as f32 * size.0, p[1] as f32 * size.1]);
                let b = c.bounds();
                let rect = [b[0] as f32 * size.0, b[1] as f32 * size.1, (b[2] - b[0]) as f32 * size.0, (b[3] - b[1]) as f32 * size.1];
                Placed { index, source: c.source.clone(), quad, rect, opacity: c.opacity as f32, border: c.border as f32 }
            })
            .collect()
    }

    /// The cell under the point (fractions of the view): the topmost visible one.
    pub fn hit(&self, p: [f64; 2]) -> Option<usize> {
        self.cells.iter().enumerate().rev().find(|(_, c)| c.visible && c.opacity > 0.0 && c.contains(p)).map(|(i, _)| i)
    }

    /// Every animatable number: `<cell>/corner/<0..3>/<x|y>`, `<cell>/opacity`, `border`, `feather`, `progress`, `mask_soft`.
    pub fn paths(&self) -> Vec<String> {
        let mut out = Vec::new();
        for c in &self.cells {
            for k in 0..4 {
                out.push(format!("{}/corner/{k}/x", c.id));
                out.push(format!("{}/corner/{k}/y", c.id));
            }
            for n in CELL_NUMBERS {
                out.push(format!("{}/{n}", c.id));
            }
        }
        out
    }

    fn slot(&mut self, path: &str) -> Option<&mut f64> {
        let (id, rest) = path.split_once('/')?;
        let parts: Vec<&str> = rest.split('/').collect();
        self.cells.iter_mut().find(|c| c.id == id)?.number(&parts)
    }

    pub fn get(&mut self, path: &str) -> Option<f64> {
        self.slot(path).map(|v| *v)
    }

    /// Returns whether the path exists (and was set).
    pub fn set(&mut self, path: &str, value: f64) -> bool {
        match self.slot(path) {
            Some(v) => {
                *v = value;
                true
            }
            None => false,
        }
    }
}

/// The animatable numbers of a cell besides its corners.
pub const CELL_NUMBERS: [&str; 5] = ["opacity", "border", "feather", "progress", "mask_soft"];

impl Cell {
    /// The number at `parts` (`["opacity"]`, `["corner", "2", "x"]`...).
    pub fn number(&mut self, parts: &[&str]) -> Option<&mut f64> {
        match parts {
            ["opacity"] => Some(&mut self.opacity),
            ["border"] => Some(&mut self.border),
            ["feather"] => Some(&mut self.feather),
            ["progress"] => Some(&mut self.progress),
            ["mask_soft"] => Some(&mut self.mask_soft),
            ["corner", k, axis @ ("x" | "y")] => {
                let k: usize = k.parse().ok().filter(|k| *k < 4)?;
                Some(&mut self.corners[k][usize::from(*axis == "y")])
            }
            _ => None,
        }
    }
}

/// The starting arrangements a composition can be made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutPreset {
    SideBySide,
    Stacked,
    Diagonal,
    Slices,
    PictureInPicture,
    Grid,
}

impl LayoutPreset {
    pub const ALL: [LayoutPreset; 6] = [LayoutPreset::SideBySide, LayoutPreset::Stacked, LayoutPreset::Diagonal, LayoutPreset::Slices, LayoutPreset::PictureInPicture, LayoutPreset::Grid];

    pub fn name(self) -> &'static str {
        match self {
            LayoutPreset::SideBySide => "side",
            LayoutPreset::Stacked => "stack",
            LayoutPreset::Diagonal => "diagonal",
            LayoutPreset::Slices => "slices",
            LayoutPreset::PictureInPicture => "pip",
            LayoutPreset::Grid => "grid",
        }
    }

    /// The layers of the arrangement, showing `cameras` in turn (the view camera when there is none).
    pub fn cells(self, cameras: &[String]) -> Vec<Cell> {
        let source = |i: usize| match cameras.len() {
            0 => CameraSource::View,
            n => CameraSource::Shot(cameras[i % n].clone()),
        };
        let cell = |i: usize| Cell::rect(&format!("layer{}", i + 1), source(i), 0.0, 0.0, 1.0, 1.0);
        let gap = 0.004;
        let mut out = match self {
            LayoutPreset::SideBySide => (0..2).map(|i| Cell::rect(&format!("layer{}", i + 1), source(i), i as f64 * (0.5 + gap / 2.0), 0.0, 0.5 - gap / 2.0, 1.0).with(Framing::Fill, None)).collect(),
            LayoutPreset::Stacked => (0..2).map(|i| Cell::rect(&format!("layer{}", i + 1), source(i), 0.0, i as f64 * (0.5 + gap / 2.0), 1.0, 0.5 - gap / 2.0).with(Framing::Fill, None)).collect(),
            LayoutPreset::Diagonal => {
                // the first layer is under the second, a little past the cut: no seam shows
                let left = cell(0).with(Framing::Fill, Some([[0.0, 0.0], [0.61, 0.0], [0.41, 1.0], [0.0, 1.0]]));
                let mut right = cell(1).with(Framing::Fill, Some([[0.6, 0.0], [1.0, 0.0], [1.0, 1.0], [0.4, 1.0]]));
                right.border = 6.0;
                vec![left, right]
            }
            LayoutPreset::Slices => (0..4)
                .map(|i| {
                    let (a, b) = (i as f64 * 0.25, (i + 1) as f64 * 0.25);
                    let lean = 0.06;
                    // the outer sides stay on the frame's edges
                    let (tl, bl) = if i == 0 { (0.0, 0.0) } else { (a + lean, a - lean) };
                    let (tr, br) = if i == 3 { (1.0, 1.0) } else { (b + lean, b - lean) };
                    let mut c = cell(i).with(Framing::Fill, Some([[tl, 0.0], [tr, 0.0], [br, 1.0], [bl, 1.0]]));
                    c.border = 4.0;
                    c
                })
                .collect(),
            LayoutPreset::PictureInPicture => {
                let mut pip = cell(1).with(Framing::Fill, Some([[0.69, 0.68], [0.97, 0.68], [0.97, 0.96], [0.69, 0.96]]));
                pip.shape = Shape::Rect;
                pip.border = 4.0;
                vec![cell(0), pip]
            }
            LayoutPreset::Grid => (0..4).map(|i| Cell::rect(&format!("layer{}", i + 1), source(i), (i % 2) as f64 * (0.5 + gap / 2.0), (i / 2) as f64 * (0.5 + gap / 2.0), 0.5 - gap / 2.0, 0.5 - gap / 2.0).with(Framing::Fill, None)).collect(),
        };
        for (i, c) in out.iter_mut().enumerate() {
            c.name = format!("{}", i + 1);
        }
        out
    }
}

/// A multi-camera picture: layers, bottom to top, over a background colour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Composition {
    pub id: String,
    pub name: String,
    /// What shows where no layer is.
    #[serde(default)]
    pub background: u32,
    pub cells: Vec<Cell>,
}

impl Composition {
    pub fn new(id: &str, name: &str, preset: LayoutPreset, cameras: &[String]) -> Composition {
        Composition { id: id.into(), name: name.into(), background: 0, cells: preset.cells(cameras) }
    }

    /// An id none of its layers has.
    pub fn free_cell_id(&self) -> String {
        (1..).map(|n| format!("layer{n}")).find(|id| !self.cells.iter().any(|c| c.id == *id)).unwrap_or_default()
    }

    /// The topmost visible layer under the point (fractions of the picture).
    pub fn hit(&self, p: [f64; 2]) -> Option<usize> {
        self.cells.iter().enumerate().rev().find(|(_, c)| c.visible && c.opacity > 0.0 && c.contains(p)).map(|(i, _)| i)
    }

    /// The ids of the shooting cameras its layers show.
    pub fn cameras(&self) -> impl Iterator<Item = &str> {
        self.cells.iter().filter_map(|c| match &c.source {
            CameraSource::Shot(id) => Some(id.as_str()),
            CameraSource::View => None,
        })
    }
}

/// A composition id none of `list` has. Cameras are `cam<n>`, compositions `comp<n>`: a cut names either.
pub fn next_composition_id(list: &[Composition]) -> String {
    (1..).map(|n| format!("comp{n}")).find(|id| !list.iter().any(|c| c.id == *id)).unwrap_or_default()
}

#[cfg(test)]
mod composition_tests {
    use super::*;

    #[test]
    fn every_preset_makes_layers_inside_the_frame_with_their_cameras() {
        let cams = vec!["cam1".to_string(), "cam2".to_string()];
        for p in LayoutPreset::ALL {
            let c = Composition::new("comp1", "c", p, &cams);
            assert!(c.cells.len() >= 2, "{p:?}");
            for cell in &c.cells {
                assert!(cell.corners.iter().all(|k| (0.0..=1.0).contains(&k[0]) && (0.0..=1.0).contains(&k[1])), "{p:?} {:?}", cell.corners);
            }
            assert!(c.cameras().all(|id| cams.iter().any(|x| x == id)));
            let back: Composition = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
            assert_eq!(back, c);
        }
        assert!(Composition::new("c", "c", LayoutPreset::Grid, &[]).cells.iter().all(|c| c.source == CameraSource::View));
    }

    #[test]
    fn a_mask_image_survives_base64_at_every_length() {
        for n in 1..8u32 {
            let px: Vec<u8> = (0..n).map(|i| (i * 83 + 7) as u8).collect();
            assert_eq!(MaskImage::from_pixels("m", n, 1, &px).pixels(), Some(px));
        }
        let mut bad = MaskImage::from_pixels("m", 2, 2, &[1, 2, 3, 4]);
        bad.width = 3;
        assert_eq!(bad.pixels(), None);
        for name in BUILTIN_MASKS {
            assert_eq!(builtin_mask(name, 32, 18).len(), 32 * 18);
        }
    }

    #[test]
    fn an_upright_shape_stays_upright_when_a_corner_is_dragged() {
        let mut c = Cell::rect("a", CameraSource::View, 0.2, 0.2, 0.4, 0.4);
        c.shape = Shape::Ellipse;
        c.move_corner(2, [0.9, 0.8]);
        assert_eq!(c.corners, [[0.2, 0.2], [0.9, 0.2], [0.9, 0.8], [0.2, 0.8]]);
        c.shape = Shape::Quad;
        c.move_corner(0, [0.1, 0.3]);
        assert_eq!((c.corners[0], c.corners[1]), ([0.1, 0.3], [0.9, 0.2]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shots(n: usize) -> Vec<CameraSource> {
        (1..=n).map(|i| CameraSource::Shot(format!("cam{i}"))).collect()
    }

    #[test]
    fn grid_covers_the_view_exactly() {
        for (n, cols) in [(1, 1), (2, 2), (3, 2), (4, 2), (6, 3)] {
            let l = ViewLayout::grid(&shots(n), cols, 0.0);
            let area: f64 = l.cells.iter().map(|c| { let b = c.bounds(); (b[2] - b[0]) * (b[3] - b[1]) }).sum();
            let rows = n.div_ceil(cols);
            // Full rows cover the view; a short last row leaves its missing cells empty.
            assert!((area - (n as f64 / (cols * rows) as f64)).abs() < 1e-9, "{n} in {cols}: {area}");
        }
    }

    #[test]
    fn gaps_are_kept_and_cells_stay_inside() {
        let l = ViewLayout::grid(&shots(4), 2, 0.02);
        for c in &l.cells {
            let b = c.bounds();
            assert!(b[0] >= 0.0 && b[1] >= 0.0 && b[2] <= 1.0 + 1e-9 && b[3] <= 1.0 + 1e-9);
        }
        let (a, b) = (l.cells[0].bounds(), l.cells[1].bounds());
        assert!((b[0] - a[2] - 0.02).abs() < 1e-9);
    }

    #[test]
    fn pip_sits_in_its_corner_on_top() {
        let l = ViewLayout::picture_in_picture(CameraSource::View, CameraSource::Shot("cam1".into()), 0.25, 16.0 / 9.0, true, true, 0.02);
        let b = l.cells[1].bounds();
        assert!(b[2] <= 0.98 + 1e-9 && b[3] <= 0.98 + 1e-9 && b[0] > 0.5 && b[1] > 0.5);
        // A point inside the inset hits it; elsewhere the main cell.
        assert_eq!(l.hit([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]), Some(1));
        assert_eq!(l.hit([0.1, 0.1]), Some(0));
    }

    #[test]
    fn a_slanted_comic_panel_hits_by_its_shape() {
        let mut c = Cell::rect("p", CameraSource::View, 0.0, 0.0, 0.5, 1.0);
        c.corners[1] = [0.6, 0.0]; // top-right leans out
        c.corners[2] = [0.4, 1.0]; // bottom-right leans in
        let l = ViewLayout { cells: vec![c] };
        assert_eq!(l.hit([0.55, 0.1]), Some(0));
        assert_eq!(l.hit([0.55, 0.9]), None);
        assert_eq!(l.hit([0.9, 0.5]), None);
    }

    #[test]
    fn placement_scales_with_the_view_and_skips_invisible_cells() {
        let mut l = ViewLayout::grid(&shots(2), 2, 0.0);
        l.cells[1].opacity = 0.0;
        let p = l.place((1920.0, 1080.0));
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].rect, [0.0, 0.0, 960.0, 1080.0]);
        assert_eq!(p[0].quad[2], [960.0, 1080.0]);
    }

    #[test]
    fn every_number_is_reachable_by_path_and_round_trips() {
        let mut l = ViewLayout::picture_in_picture(CameraSource::View, CameraSource::Shot("cam2".into()), 0.3, 1.5, false, false, 0.05);
        assert_eq!(l.paths().len(), 2 * 13);
        for p in l.paths() {
            let v = l.get(&p).expect(&p);
            assert!(l.set(&p, v));
        }
        assert!(l.set("pip/corner/0/x", 0.4) && l.get("pip/corner/0/x") == Some(0.4));
        assert!(l.set("pip/opacity", 0.5));
        assert!(!l.set("pip/corner/4/x", 0.0) && !l.set("nope/opacity", 0.0) && !l.set("pip/corner/0/z", 0.0));
        let back: ViewLayout = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(back, l);
    }
}
