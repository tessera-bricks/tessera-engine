//! A picture laid on a backdrop, composed on the CPU into one texture that covers the whole backdrop: the colour behind, the
//! free margins, the pictures with the space between them, their turn, mirror and opacity. The renderer then draws the
//! backdrop with that texture and nothing else (no shader change); no GPU here.

use crate::state::{Repeat, WallImage};

/// A picture as bytes: RGBA, 8 bits, straight (not premultiplied) alpha, sRGB.
#[derive(Debug, Clone, PartialEq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The longest side of the composed texture.
pub const MAX_SIDE: u32 = 2048;

/// The size of the texture for a backdrop `u_len` wide and `v_len` high (the same units): the longest side is `MAX_SIDE`.
pub fn composed_size(u_len: f64, v_len: f64) -> (u32, u32) {
    let longest = u_len.max(v_len).max(1e-6);
    let d = MAX_SIDE as f64 / longest;
    let side = |l: f64| ((l * d).round() as u32).clamp(16, MAX_SIDE);
    (side(u_len), side(v_len))
}

fn srgb(c: u32) -> [f32; 3] {
    [((c >> 16) & 255) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32]
}

/// Bilinear read, `s` and `t` in 0-1 across the picture (t downward), clamped at the edges.
fn sample(img: &Rgba, s: f64, t: f64) -> [f32; 4] {
    let x = (s * img.width as f64 - 0.5).clamp(0.0, img.width as f64 - 1.0);
    let y = (t * img.height as f64 - 0.5).clamp(0.0, img.height as f64 - 1.0);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(img.width as usize - 1), (y0 + 1).min(img.height as usize - 1));
    let (fx, fy) = ((x - x0 as f64) as f32, (y - y0 as f64) as f32);
    let px = |xx: usize, yy: usize| {
        let i = (yy * img.width as usize + xx) * 4;
        let a = img.pixels[i + 3] as f32;
        // premultiplied while filtering, so a transparent texel does not bleed its colour
        [img.pixels[i] as f32 * a, img.pixels[i + 1] as f32 * a, img.pixels[i + 2] as f32 * a, a]
    };
    let (a, b, c, d) = (px(x0, y0), px(x1, y0), px(x0, y1), px(x1, y1));
    let mut out = [0.0; 4];
    for k in 0..4 {
        out[k] = (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy;
    }
    let alpha = out[3];
    if alpha > 1e-6 {
        [out[0] / alpha, out[1] / alpha, out[2] / alpha, alpha / 255.0]
    } else {
        [0.0, 0.0, 0.0, 0.0]
    }
}

/// Where in a repeat axis a coordinate falls: `Some(position inside the picture, 0-1)` or `None` in a gap or outside.
fn cell(coord: f64, start: f64, end: f64, size: f64, gap: f64, repeats: bool) -> Option<f64> {
    if size <= 1e-9 {
        return None;
    }
    if !repeats {
        // one picture, in the middle of [start, end]
        let from = (start + end) / 2.0 - size / 2.0;
        let local = coord - from;
        return (0.0..=size).contains(&local).then_some(local / size);
    }
    if coord < start || coord > end {
        return None;
    }
    let pitch = size + gap.max(0.0);
    let local = (coord - start).rem_euclid(pitch);
    (local <= size).then_some(local / size)
}

/// The backdrop's texture: `colour` everywhere, the picture where it goes. `radius` is the model's radius (the unit of the
/// lengths in `spec`), `u_len` and `v_len` the backdrop's size along its width and up its surface, in the same unit as `radius`.
pub fn compose(img: &Rgba, spec: &WallImage, colour: u32, radius: f64, u_len: f64, v_len: f64) -> Rgba {
    let (w, h) = composed_size(u_len, v_len);
    let bg = srgb(colour);
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    // the placement area, inside the margins (top, right, bottom, left)
    let [mt, mr, mb, ml] = spec.margin.map(|m| m.max(0.0) * radius);
    let (x0, x1, y0, y1) = (ml, u_len - mr, mb, v_len - mt);
    let turn = (spec.turn % 4) as usize;
    let (iw, ih) = (img.width.max(1) as f64, img.height.max(1) as f64);
    let (shown_w, shown_h) = if turn % 2 == 1 { (ih, iw) } else { (iw, ih) };
    let tw = (spec.scale * radius).max(1e-6);
    let th = tw * shown_h / shown_w;
    let opacity = spec.opacity.clamp(0.0, 1.0) as f32;
    let usable = x1 > x0 && y1 > y0 && img.width > 0 && img.height > 0 && img.pixels.len() >= (img.width * img.height * 4) as usize && opacity > 0.0;
    let (rx, ry) = (matches!(spec.repeat, Repeat::X | Repeat::Xy), matches!(spec.repeat, Repeat::Y | Repeat::Xy));
    let (gx, gy) = (spec.gap[0] * radius, spec.gap[1] * radius);
    for py in 0..h {
        // row 0 is the foot of the backdrop: the surface's v runs up, the picture's top is at the larger v
        let v = (py as f64 + 0.5) / h as f64 * v_len;
        for px in 0..w {
            let u = (px as f64 + 0.5) / w as f64 * u_len;
            let mut c = bg;
            if usable {
                if let (Some(mut s), Some(local_v)) = (cell(u, x0, x1, tw, gx, rx), cell(v, y0, y1, th, gy, ry)) {
                    let mut t = 1.0 - local_v;
                    if spec.mirror_x {
                        s = 1.0 - s;
                    }
                    if spec.mirror_y {
                        t = 1.0 - t;
                    }
                    let (sx, sy) = match turn {
                        0 => (s, t),
                        1 => (t, 1.0 - s),
                        2 => (1.0 - s, 1.0 - t),
                        _ => (1.0 - t, s),
                    };
                    let p = sample(img, sx, sy);
                    let a = p[3] * opacity;
                    for k in 0..3 {
                        c[k] = bg[k] * (1.0 - a) + p[k] * a;
                    }
                }
            }
            pixels.extend_from_slice(&[c[0].round() as u8, c[1].round() as u8, c[2].round() as u8, 255]);
        }
    }
    Rgba { width: w, height: h, pixels }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2 x 1 picture: red on the left, blue on the right.
    fn flag() -> Rgba {
        Rgba { width: 2, height: 1, pixels: vec![255, 0, 0, 255, 0, 0, 255, 255] }
    }
    fn at(t: &Rgba, u: f64, v: f64, u_len: f64, v_len: f64) -> [u8; 3] {
        let x = ((u / u_len * t.width as f64) as u32).min(t.width - 1);
        let y = ((v / v_len * t.height as f64) as u32).min(t.height - 1);
        let i = ((y * t.width + x) * 4) as usize;
        [t.pixels[i], t.pixels[i + 1], t.pixels[i + 2]]
    }
    const BG: [u8; 3] = [0x20, 0x40, 0x60];
    fn spec() -> WallImage {
        WallImage { scale: 4.0, ..WallImage::default() }
    }

    #[test]
    fn one_picture_sits_in_the_middle_and_the_margins_stay_the_colour() {
        // a backdrop 10 x 6 (radius 1): the picture is 4 x 2, so it spans u 3..7 and v 2..4
        let t = compose(&flag(), &spec(), 0x204060, 1.0, 10.0, 6.0);
        assert_eq!(at(&t, 0.5, 0.5, 10.0, 6.0), BG);
        assert_eq!(at(&t, 3.5, 3.0, 10.0, 6.0), [255, 0, 0], "left half");
        assert_eq!(at(&t, 6.5, 3.0, 10.0, 6.0), [0, 0, 255], "right half");
        assert_eq!(at(&t, 5.0, 4.5, 10.0, 6.0), BG, "above the picture");
    }

    #[test]
    fn a_repeat_leaves_the_gap_between_two_pictures() {
        // pitch 4 + 2: pictures at u 0..4, 6..10; gap 4..6
        let s = WallImage { repeat: Repeat::X, gap: [2.0, 0.0], ..spec() };
        let t = compose(&flag(), &s, 0x204060, 1.0, 10.0, 6.0);
        assert_eq!(at(&t, 1.0, 3.0, 10.0, 6.0), [255, 0, 0]);
        assert_eq!(at(&t, 5.0, 3.0, 10.0, 6.0), BG, "the gap");
        assert_eq!(at(&t, 7.0, 3.0, 10.0, 6.0), [255, 0, 0], "the second picture starts again with its left half");
        assert_eq!(at(&t, 9.0, 3.0, 10.0, 6.0), [0, 0, 255]);
        // only along X: nothing above or below the row
        assert_eq!(at(&t, 1.0, 0.5, 10.0, 6.0), BG);
    }

    #[test]
    fn margins_bound_the_area_and_a_grid_repeats_both_ways() {
        // margins: top 1, right 2, bottom 0, left 1 -> area u 1..8, v 0..5; pictures 4 x 2 with gaps 1 x 1
        let s = WallImage { repeat: Repeat::Xy, gap: [1.0, 1.0], margin: [1.0, 2.0, 0.0, 1.0], ..spec() };
        let t = compose(&flag(), &s, 0x204060, 1.0, 10.0, 6.0);
        assert_eq!(at(&t, 0.5, 1.0, 10.0, 6.0), BG, "left margin");
        assert_eq!(at(&t, 2.0, 1.0, 10.0, 6.0), [255, 0, 0], "first picture, bottom row");
        assert_eq!(at(&t, 2.0, 2.5, 10.0, 6.0), BG, "gap along Y");
        assert_eq!(at(&t, 2.0, 3.5, 10.0, 6.0), [255, 0, 0], "second row");
        assert_eq!(at(&t, 9.0, 1.0, 10.0, 6.0), BG, "right margin");
        assert_eq!(at(&t, 2.0, 5.5, 10.0, 6.0), BG, "top margin");
    }

    #[test]
    fn turns_and_mirrors_move_the_picture_round() {
        let mirrored = compose(&flag(), &WallImage { mirror_x: true, ..spec() }, 0x204060, 1.0, 10.0, 6.0);
        assert_eq!(at(&mirrored, 3.5, 3.0, 10.0, 6.0), [0, 0, 255], "blue on the left");
        // a half turn is the same as both mirrors
        let half = compose(&flag(), &WallImage { turn: 2, ..spec() }, 0x204060, 1.0, 10.0, 6.0);
        assert_eq!(at(&half, 3.5, 3.0, 10.0, 6.0), [0, 0, 255]);
        // a quarter turn clockwise: the red half goes to the top, and the picture is 2 wide and 4 high on the wall
        let quarter = compose(&flag(), &WallImage { turn: 1, scale: 2.0, ..WallImage::default() }, 0x204060, 1.0, 10.0, 6.0);
        assert_eq!(at(&quarter, 5.0, 3.0 + 1.5, 10.0, 6.0), [255, 0, 0], "red up");
        assert_eq!(at(&quarter, 5.0, 3.0 - 1.5, 10.0, 6.0), [0, 0, 255], "blue down");
    }

    #[test]
    fn opacity_blends_with_the_colour_and_a_transparent_texel_shows_it() {
        let half = compose(&flag(), &WallImage { opacity: 0.5, ..spec() }, 0x000000, 1.0, 10.0, 6.0);
        let p = at(&half, 3.5, 3.0, 10.0, 6.0);
        assert!((p[0] as i32 - 128).abs() <= 1 && p[1] == 0, "{p:?}");
        let clear = Rgba { width: 1, height: 1, pixels: vec![255, 255, 255, 0] };
        assert_eq!(at(&compose(&clear, &spec(), 0x204060, 1.0, 10.0, 6.0), 5.0, 3.0, 10.0, 6.0), BG);
    }

    #[test]
    fn the_texture_is_at_most_2048_a_side_and_keeps_the_proportions() {
        assert_eq!(composed_size(4000.0, 1000.0), (2048, 512));
        assert_eq!(composed_size(10.0, 10.0), (2048, 2048));
        assert_eq!(composed_size(10000.0, 1.0), (2048, 16));
    }
}
