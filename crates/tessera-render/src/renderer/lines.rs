//! Conditional lines (LDraw type 5).


/// Conditional segments `[p1 p2 p3 p4]` (12 floats) -> two vertices of 12 floats each:
/// `[this end, other end, c1, c2]`, so each vertex can evaluate the visibility rule alone.
pub fn expand_conditional(segments: &[f32]) -> Vec<f32> {
    let mut out = Vec::with_capacity(segments.len() * 2);
    for s in segments.chunks_exact(12) {
        out.extend_from_slice(&[s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7], s[8], s[9], s[10], s[11]]);
        out.extend_from_slice(&[s[3], s[4], s[5], s[0], s[1], s[2], s[6], s[7], s[8], s[9], s[10], s[11]]);
    }
    out
}

/// Clip-space point `[x, y, z, w]`.
pub type Clip = [f32; 4];

/// LDraw conditional line rule: `p1 p2` is drawn only if the control points `p3` and `p4` are on
/// the same side of it on screen. Reference for the `vs_cond` shader. A point behind the camera hides the line.
pub fn conditional_visible(p1: Clip, p2: Clip, p3: Clip, p4: Clip) -> bool {
    if [p1, p2, p3, p4].iter().any(|p| p[3] <= 0.0) {
        return false;
    }
    let (ax, ay) = (p1[0] / p1[3], p1[1] / p1[3]);
    let (lx, ly) = (p2[0] / p2[3] - ax, p2[1] / p2[3] - ay);
    let side = |p: Clip| lx * (p[1] / p[3] - ay) - ly * (p[0] / p[3] - ax);
    side(p3) * side(p4) > 0.0
}
