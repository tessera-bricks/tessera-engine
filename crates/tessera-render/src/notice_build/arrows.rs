//! The arrows showing where the parts of a step go.

use super::*;

/// The helper arrows of a step that has none of its own, like the arrows of a 3D gizmo: one dotted
/// arrow with a solid head, from above, onto each group of parts the step adds. Parts closer than a
/// brick and a half share an arrow; at most four arrows, the groups with most parts first.
pub fn auto_arrows(model: &ModelData, step: u32) -> Vec<tessera_stage::Arrow> {
    const RADIUS: f64 = 120.0;
    // scene space: Y up, so LDraw's Y is flipped
    let points: Vec<[f64; 3]> = model.instances.iter().filter(|i| i.step == step).map(|i| [i.matrix[3], -i.matrix[7], -i.matrix[11]]).collect();
    // greedy groups: a part joins the first group whose centre is near, else starts one
    let mut groups: Vec<([f64; 3], usize)> = vec![];
    for p in points {
        let near = groups.iter_mut().find(|(sum, n)| (0..3).map(|k| (sum[k] / *n as f64 - p[k]).powi(2)).sum::<f64>().sqrt() < RADIUS);
        match near {
            Some((sum, n)) => {
                (0..3).for_each(|k| sum[k] += p[k]);
                *n += 1;
            }
            None => groups.push((p, 1)),
        }
    }
    groups.sort_by_key(|g| std::cmp::Reverse(g.1));
    groups
        .into_iter()
        .take(4)
        .map(|(sum, n)| {
            let c = sum.map(|v| v / n as f64);
            tessera_stage::Arrow { from: [c[0], c[1] + 110.0, c[2]], to: [c[0], c[1] + 30.0, c[2]], dashed: true }
        })
        .collect()
}

/// A default arrow for `step`: from above the parts the step adds, pointing down at them (scene
/// space: Y up, so LDraw's Y is flipped). `None` when the step adds nothing.
pub fn default_arrow(model: &ModelData, step: u32) -> Option<tessera_stage::Arrow> {
    let added: Vec<&tessera_core::PartInstance> = model.instances.iter().filter(|i| i.step == step).collect();
    if added.is_empty() {
        return None;
    }
    let n = added.len() as f64;
    let c = [0, 1, 2].map(|k| added.iter().map(|i| i.matrix[[3, 7, 11][k]]).sum::<f64>() / n);
    let (x, y, z) = (c[0], -c[1], -c[2]);
    Some(tessera_stage::Arrow { from: [x, y + 110.0, z], to: [x, y + 30.0, z], dashed: false })
}
