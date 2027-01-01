//! The ground plan as bytes: the job a thread or a worker of the browser is given, and the plan it
//! gives back. Meshes are raw little-endian floats (a JSON mesh would be megabytes); the rest is JSON.

use super::ground::{plan_ground, GroundPlan, PlanItem, PlannedSurface};
use serde::{Deserialize, Serialize};
use tessera_stage::{ModelContext, StageState, TerrainMesh, TextureSpec};

#[derive(Serialize, Deserialize)]
struct Job {
    state: StageState,
    center: [f64; 3],
    radius: f64,
    ground_y: f64,
    draft: bool,
    /// The model's corners, flat (the stones and props keep clear of them); empty when nothing asks for it.
    model: Vec<f32>,
}

/// The job that plans the ground of `state` round a model.
pub fn encode_job(state: &StageState, ctx: &ModelContext, model: &[[f32; 3]], draft: bool) -> Vec<u8> {
    let asked = state.ground.as_ref().is_some_and(|g| g.clear_under_model);
    let model = if asked { model.iter().flatten().copied().collect() } else { Vec::new() };
    serde_json::to_vec(&Job { state: state.clone(), center: ctx.center, radius: ctx.radius, ground_y: ctx.ground_y, draft, model }).unwrap_or_default()
}

/// Does a job (see [`encode_job`]) and gives the plan, encoded.
pub fn run_job(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let job: Job = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let model: Vec<[f32; 3]> = job.model.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    let ctx = ModelContext { center: job.center, radius: job.radius, ground_y: job.ground_y };
    Ok(encode_plan(&plan_ground(&job.state, &ctx, &model, job.draft)))
}

#[derive(Serialize, Deserialize)]
struct ItemMeta {
    wall: Option<usize>,
    tex: TextureSpec,
    fade: f32,
    mirror: (f64, f64),
    emissive: f64,
    in_mirror: bool,
    solid: bool,
    vertices: usize,
    indices: usize,
    paint: Option<PaintMeta>,
    wear: Option<[f32; 2]>,
    coating: bool,
}

#[derive(Serialize, Deserialize)]
struct PaintMeta {
    origin: [f32; 2],
    size: [f32; 2],
    width: u32,
    height: u32,
    earth: TextureSpec,
}

#[derive(Serialize, Deserialize)]
struct Meta {
    radius: f64,
    rock_color: u32,
    rocks: usize,
    items: Vec<ItemMeta>,
}

fn put<T: bytemuck::NoUninit>(out: &mut Vec<u8>, values: &[T]) {
    out.extend_from_slice(bytemuck::cast_slice(values));
}

pub fn encode_plan(plan: &GroundPlan) -> Vec<u8> {
    let mut blob = Vec::new();
    let mut items = Vec::new();
    for item in &plan.items {
        let (mesh, wall, tex, fade, mirror, emissive, in_mirror, solid) = match item {
            PlanItem::Surface(p) => (&p.mesh, None, p.tex, p.fade, p.mirror, p.emissive, p.in_mirror, p.solid),
            PlanItem::Wall { index, mesh } => (mesh, Some(*index), TextureSpec::default(), 2.0, (0.0, 0.0), 0.0, true, false),
        };
        let paint = match item {
            PlanItem::Surface(p) => p.paint.as_ref(),
            PlanItem::Wall { .. } => None,
        };
        let wear = match item {
            PlanItem::Surface(p) => p.wear,
            PlanItem::Wall { .. } => None,
        };
        let coating = matches!(item, PlanItem::Surface(p) if p.coating);
        put(&mut blob, &mesh.positions);
        put(&mut blob, &mesh.normals);
        put(&mut blob, &mesh.tints);
        put(&mut blob, &mesh.local);
        put(&mut blob, &mesh.uv);
        put(&mut blob, &mesh.indices);
        if let Some((p, _)) = paint {
            put(&mut blob, &p.pixels);
        }
        let paint = paint.map(|(p, earth)| PaintMeta { origin: p.origin, size: p.size, width: p.width, height: p.height, earth: *earth });
        items.push(ItemMeta { wall, tex, fade, mirror, emissive, in_mirror, solid, vertices: mesh.positions.len(), indices: mesh.indices.len(), paint, wear, coating });
    }
    if let Some(rocks) = &plan.rocks {
        put(&mut blob, rocks);
    }
    let meta = serde_json::to_vec(&Meta { radius: plan.radius, rock_color: plan.rock_color, rocks: plan.rocks.as_ref().map_or(0, Vec::len), items }).unwrap_or_default();
    let mut out = Vec::with_capacity(4 + meta.len() + blob.len());
    out.extend_from_slice(&(meta.len() as u32).to_le_bytes());
    out.extend_from_slice(&meta);
    out.extend_from_slice(&blob);
    out
}

pub fn decode_plan(bytes: &[u8]) -> Result<GroundPlan, String> {
    let short = || "the ground plan is cut short".to_string();
    let len = u32::from_le_bytes(bytes.get(..4).ok_or_else(short)?.try_into().map_err(|_| short())?) as usize;
    let meta: Meta = serde_json::from_slice(bytes.get(4..4 + len).ok_or_else(short)?).map_err(|e| e.to_string())?;
    let mut at = 4 + len;
    let mut take = |n: usize, size: usize| -> Result<&[u8], String> {
        let part = bytes.get(at..at + n * size).ok_or_else(short)?;
        at += n * size;
        Ok(part)
    };
    fn read<T: bytemuck::AnyBitPattern + bytemuck::NoUninit>(bytes: &[u8]) -> Vec<T> {
        bytemuck::pod_collect_to_vec(bytes)
    }
    let mut items = Vec::new();
    for m in &meta.items {
        let n = m.vertices;
        let mesh = TerrainMesh {
            positions: read(take(n, 12)?),
            normals: read(take(n, 12)?),
            tints: read(take(n, 12)?),
            local: read(take(n, 8)?),
            uv: read(take(n, 8)?),
            indices: read(take(m.indices, 4)?),
        };
        let paint = match &m.paint {
            Some(p) => Some((tessera_stage::TrailPaint { origin: p.origin, size: p.size, width: p.width, height: p.height, pixels: take((p.width * p.height) as usize, 4)?.to_vec() }, p.earth)),
            None => None,
        };
        items.push(match m.wall {
            Some(index) => PlanItem::Wall { index, mesh },
            None => PlanItem::Surface(PlannedSurface { mesh, tex: m.tex, fade: m.fade, mirror: m.mirror, emissive: m.emissive, in_mirror: m.in_mirror, solid: m.solid, wear: m.wear, coating: m.coating, paint }),
        });
    }
    let rocks = if meta.rocks > 0 { Some(read(take(meta.rocks, 64)?)) } else { None };
    Ok(GroundPlan { items, rocks, rock_color: meta.rock_color, radius: meta.radius })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ceiling_of_a_film_set_is_an_object_not_its_ground() {
        let state = tessera_stage::preset("plateau").expect("preset");
        let plan = plan_ground(&state, &ModelContext { center: [0.0, 50.0, 0.0], radius: 100.0, ground_y: 0.0 }, &[], false);
        let top = |solid: bool| {
            let of = |i: &PlanItem| match i {
                PlanItem::Surface(p) if p.solid == solid => p.mesh.positions.iter().map(|v| v[1]).fold(f32::MIN, f32::max),
                _ => f32::MIN,
            };
            plan.items.iter().map(of).fold(f32::MIN, f32::max)
        };
        assert!(top(true) > 800.0 && top(false) < 100.0, "objects up to {}, ground up to {}", top(true), top(false));
    }

    #[test]
    fn a_plan_survives_the_trip_and_a_job_gives_the_plan_that_was_asked() {
        let state = tessera_stage::preset("desert").expect("preset");
        let ctx = ModelContext { center: [0.0, 100.0, 0.0], radius: 400.0, ground_y: 0.0 };
        let direct = plan_ground(&state, &ctx, &[], true);
        assert!(!direct.items.is_empty() && direct.rocks.is_some());
        let sent = run_job(&encode_job(&state, &ctx, &[], true)).expect("job");
        assert_eq!(decode_plan(&sent).expect("plan"), direct);
        assert!(decode_plan(&sent[..sent.len() - 9]).is_err());
    }
}
