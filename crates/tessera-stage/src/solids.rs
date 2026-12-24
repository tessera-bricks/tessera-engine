//! Placing the solids of a staging (lighting grid, lamp bodies, ceiling) in the world.

use crate::lights::{LightKind, LightSpec, Space};
use crate::state::{Follow, ModelContext, SolidSpec};

fn world(p: [f64; 3], space: Space, ctx: &ModelContext) -> [f64; 3] {
    match space {
        Space::World => p,
        Space::Model | Space::Attached => [0, 1, 2].map(|k| ctx.center[k] + p[k] * ctx.radius),
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn unit(v: [f64; 3]) -> [f64; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l < 1e-12 { [0.0, 1.0, 0.0] } else { [v[0] / l, v[1] / l, v[2] / l] }
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn light<'a>(lights: &'a [LightSpec], id: &str) -> Option<&'a LightSpec> {
    lights.iter().find(|l| l.id == id && l.enabled)
}

/// The position and aim of a light that has one (a spot or a panel): where it is, what it points at.
fn pose(l: &LightSpec, ctx: &ModelContext) -> Option<([f64; 3], [f64; 3])> {
    match l.kind {
        LightKind::Spot { position, target, .. } | LightKind::Area { position, target, .. } | LightKind::Ring { position, target, .. } => Some((world(position, l.space, ctx), world(target, l.space, ctx))),
        LightKind::Point { position } => Some((world(position, l.space, ctx), ctx.center)),
        _ => None,
    }
}

/// The world position, the unit direction its Y axis points along, and its size in world units.
pub fn solid_pose(s: &SolidSpec, lights: &[LightSpec], ctx: &ModelContext) -> Option<([f64; 3], [f64; 3], [f64; 3])> {
    let r = ctx.radius;
    let size = s.size.map(|v| v * r);
    match &s.follow {
        None => {
            // On the ground: heights count from the floor, not from the model's centre.
            let place = |q: [f64; 3]| {
                let mut w = world(q, Space::Model, ctx);
                if s.on_ground {
                    w[1] = ctx.ground_y + q[1] * ctx.radius;
                }
                w
            };
            let p = place(s.position);
            let axis = s.aim_at.map_or([0.0, 1.0, 0.0], |a| unit(sub(place(a), p)));
            Some((p, axis, size))
        }
        Some(Follow::Beam { light: id, offset }) => {
            let (p, t) = pose(light(lights, id)?, ctx)?;
            let d = unit(sub(t, p));
            Some(([0, 1, 2].map(|k| p[k] + d[k] * offset * r), d, size))
        }
        Some(Follow::Rod { light: id, top }) => {
            let (p, _) = pose(light(lights, id)?, ctx)?;
            let top_y = ctx.center[1] + top * r;
            let length = (top_y - p[1]).max(1e-3);
            Some(([p[0], p[1] + length / 2.0, p[2]], [0.0, 1.0, 0.0], [size[0], length, size[2]]))
        }
    }
}

/// The solid's matrix (column-major): its unit mesh (centred, Y along its length) turned so Y points
/// along the aim, stretched to its size, and put in place. `None` when it follows a light that is
/// missing or off.
pub fn solid_matrix(s: &SolidSpec, lights: &[LightSpec], ctx: &ModelContext) -> Option<[f32; 16]> {
    let (p, y, size) = solid_pose(s, lights, ctx)?;
    // Any vector not along Y gives the other two axes.
    // Upright: x stays along world X (a box's width along X, its depth along Z), not turned a quarter.
    let (x, z) = if y[1].abs() > 0.99 {
        let x = [1.0, 0.0, 0.0];
        (x, cross(x, y))
    } else {
        let x = unit(cross([0.0, 1.0, 0.0], y));
        (x, cross(x, y))
    };
    let col = |a: [f64; 3], k: f64| [(a[0] * k) as f32, (a[1] * k) as f32, (a[2] * k) as f32, 0.0];
    let (cx, cy, cz) = (col(x, size[0]), col(y, size[1]), col(z, size[2]));
    Some([cx[0], cx[1], cx[2], 0.0, cy[0], cy[1], cy[2], 0.0, cz[0], cz[1], cz[2], 0.0, p[0] as f32, p[1] as f32, p[2] as f32, 1.0])
}
