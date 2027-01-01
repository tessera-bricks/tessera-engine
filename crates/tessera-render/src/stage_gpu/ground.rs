//! The meshes of a setting: ground, walls, platform, objects, stones.

use super::*;
use tessera_stage::MaterialSpec;

impl StageShared {
    /// A solid's unit mesh put in place by `m`, as a surface mesh (normals by the inverse transpose).
    pub(super) fn bake_solid(shape: tessera_stage::SolidShape, m: glam::Mat4) -> TerrainMesh {
        let unit = tessera_stage::mesh::solid_mesh(shape, 24);
        let normal = glam::Mat3::from_mat4(m).inverse().transpose();
        let mut mesh = TerrainMesh::default();
        for (p, n) in unit.positions.iter().zip(&unit.normals) {
            let q = m.transform_point3(glam::Vec3::from(*p));
            let n = (normal * glam::Vec3::from(*n)).normalize_or_zero();
            mesh.positions.push(q.to_array());
            mesh.normals.push(n.to_array());
            mesh.tints.push([1.0; 3]);
            mesh.local.push([0.0, 0.0]);
            mesh.uv.push([0.0, 0.0]);
        }
        mesh.indices = (0..mesh.positions.len() as u32).collect();
        mesh
    }

    /// The height of a ground (model radii): its relief, with its trail levelled into it, if it has one. Everything that stands on the
    /// ground (the mesh, stones, trees, gravel, the trail itself) reads the height through this, so they agree.
    pub(super) fn ground_height_fn(g: &tessera_stage::GroundSpec, zone: Option<tessera_stage::Footprint>) -> Box<dyn Fn(f64, f64) -> f64 + '_> {
        let flat_r = g.flat_radius.unwrap_or(tessera_stage::terrain::FLAT_RADIUS);
        let params = TerrainParams { relief: g.relief, scale: g.relief_scale, seed: g.seed, flat: g.flat_radius, variation: g.variation };
        let base: Box<dyn Fn(f64, f64) -> f64 + '_> = match &g.style {
            Some(tessera_stage::TerrainStyle::Canyon(c)) if c.enabled => Box::new(move |x, z| tessera_stage::terrain::with_dunes(tessera_stage::canyon_height(x, z, c, g.seed, flat_r), x, z, &params)),
            _ => Box::new(move |x, z| tessera_stage::terrain_height(x, z, &params)),
        };
        // The banks of the levelled path span two cells of the ground at least, or the mesh shows them as steps.
        let segments = if matches!(&g.style, Some(tessera_stage::TerrainStyle::Canyon(c)) if c.enabled) { 360.0 } else { 128.0 };
        let banked = g.trail.as_ref().map(|t| tessera_stage::TrailSpec { shoulder: t.shoulder.max(4.0 * g.size / segments), ..t.clone() });
        let grade = banked.and_then(|t| tessera_stage::trail_grade(&t, &*base));
        let levelled: Box<dyn Fn(f64, f64) -> f64 + '_> = match grade {
            Some(grade) => Box::new(move |x, z| grade.height(&*base, x, z)),
            None => base,
        };
        // Under the model, level with its base. Before the sea floor: a ship stays on the water.
        let levelled: Box<dyn Fn(f64, f64) -> f64 + '_> = match zone {
            Some(zone) => Box::new(move |x, z| levelled(x, z) * (1.0 - zone.weight(x, z))),
            None => levelled,
        };
        // The sea floor lies `seabed` radii under the model's base, except in the dry zone round the model (which keeps its level).
        let sunk: Box<dyn Fn(f64, f64) -> f64 + '_> = match g.water.filter(|w| w.seabed > 0.0) {
            Some(w) => Box::new(move |x, z| levelled(x, z) - w.seabed * tessera_stage::terrain::seabed_mask(x.hypot(z), w.hole)),
            None => levelled,
        };
        match &g.roll {
            Some(roll) => Box::new(move |x, z| sunk(x, z) + roll.at_model(x, z)),
            None => sunk,
        }
    }

    /// The ground (first), the walls, and the stones of a staging around a model, on the GPU.
    pub(crate) fn build_ground(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, state: &StageState, ctx: &ModelContext, model: &[[f32; 3]]) -> (Vec<SurfaceGpu>, Option<RocksGpu>, u32) {
        let plan = plan_ground(state, ctx, model, self.draft);
        self.realize(device, queue, state, &plan)
    }

    /// Puts a planned ground on the GPU: the part of building it that needs the device.
    pub(crate) fn realize(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, state: &StageState, plan: &GroundPlan) -> (Vec<SurfaceGpu>, Option<RocksGpu>, u32) {
        self.collider = plan
            .items
            .iter()
            // not the objects: under the ceiling of a film set, the camera would be lifted above it, in the dark
            .filter_map(|item| match item {
                PlanItem::Surface(p) => (!p.solid).then(|| (p.mesh.positions.clone(), p.mesh.indices.clone())),
                PlanItem::Wall { mesh, .. } => Some((mesh.positions.clone(), mesh.indices.clone())),
            })
            .collect::<Vec<_>>()
            .into();
        self.collider_top = self.collider.iter().flat_map(|(p, _)| p.iter().map(|v| v[1])).fold(f32::MIN, f32::max);
        self.material_unit = (1.0 / plan.radius.max(1e-3)) as f32;
        let mut surfaces = Vec::new();
        for item in &plan.items {
            match item {
                PlanItem::Surface(p) => {
                    self.coating = p.coating;
                    let mut surface = match &p.paint {
                        Some((paint, earth)) => self.painted_surface(device, queue, &p.mesh, &p.tex, p.fade, p.mirror, p.emissive, paint, earth),
                        None => match p.wear {
                            Some(wear) => self.worn_surface(device, queue, &p.mesh, &p.tex, p.fade, p.mirror, p.emissive, wear),
                            None => self.surface(device, queue, &p.mesh, &p.tex, p.fade, p.mirror, p.emissive),
                        },
                    };
                    surface.in_mirror = p.in_mirror;
                    surfaces.push(surface);
                }
                PlanItem::Wall { index, mesh } => {
                    self.coating = false;
                    let mut mesh = mesh.clone();
                    surfaces.push(self.wall_surface(device, queue, &state.walls[*index], &mut mesh, plan.radius));
                }
            }
        }
        let rocks = plan.rocks.as_ref().map(|matrices| {
            let sphere = icosphere(1);
            RocksGpu {
                vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("rock"), contents: bytemuck::cast_slice(&sphere), usage: wgpu::BufferUsages::VERTEX }),
                vertex_count: sphere.len() as u32,
                instances: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("rock instances"), contents: bytemuck::cast_slice(matrices), usage: wgpu::BufferUsages::VERTEX }),
                count: matrices.len() as u32,
            }
        });
        (surfaces, rocks, plan.rock_color)
    }
}

/// A surface of the ground plan: the mesh and how it is to be drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedSurface {
    pub mesh: TerrainMesh,
    pub tex: TextureSpec,
    pub fade: f32,
    pub mirror: (f64, f64),
    pub emissive: f64,
    pub in_mirror: bool,
    /// An object standing or hanging in the setting (a lamp, a lighting grid, a ceiling), not its ground.
    pub solid: bool,
    /// The trail painted over this surface (the ground), with the material of its earth.
    pub paint: Option<(tessera_stage::TrailPaint, TextureSpec)>,
    /// A painted marking that is worn: how much (0-1) and the size of its patches in world units.
    pub wear: Option<[f32; 2]>,
    /// A marking over the ground: it takes the ground's puddles and stains, not its grain.
    pub coating: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlanItem {
    Surface(PlannedSurface),
    /// A wall: its picture (if any) is composed where the GPU is.
    Wall { index: usize, mesh: TerrainMesh },
}

/// The ground, walls, props and stones of a staging, worked out without the GPU (so that it can be done
/// on another thread, or in a worker of the browser): every mesh, in the order they are drawn.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GroundPlan {
    pub items: Vec<PlanItem>,
    /// The stones' matrices, none when there are none.
    pub rocks: Option<Vec<[f32; 16]>>,
    pub rock_color: u32,
    /// Radius the walls' pictures are scaled to.
    pub radius: f64,
}

fn surface_item(mesh: TerrainMesh, tex: TextureSpec, fade: f32, mirror: (f64, f64), emissive: f64, in_mirror: bool) -> PlanItem {
    PlanItem::Surface(PlannedSurface { mesh, tex, fade, mirror, emissive, in_mirror, solid: false, paint: None, wear: None, coating: false })
}

/// Plans the ground of `state` round a model (`model`: its corners); `draft` is the light version used while a setting is dragged.
pub fn plan_ground(state: &StageState, ctx: &ModelContext, model: &[[f32; 3]], draft: bool) -> GroundPlan {
    {
        let mut surfaces: Vec<PlanItem> = Vec::new();
        // what the stones and props keep clear of: nothing unless the ground asks for it
        let asked = state.ground.as_ref().is_some_and(|g| g.clear_under_model);
        let clear_of = tessera_stage::Obstacles::new(if asked { model } else { &[] }, ctx.radius);
        let mut rocks: Option<Vec<[f32; 16]>> = None;
        // With a platform, the floor around it lies at the platform's foot.
        let lowered = state.platform.as_ref().map(|p| ModelContext { ground_y: ctx.ground_y - p.height * ctx.radius, ..*ctx });
        let floor_ctx = lowered.as_ref().unwrap_or(ctx);
        let ctx_model = ctx;
        let ctx = floor_ctx;
        let mut rock_color = 0x7a6a58;
        if let Some(g) = &state.ground {
            let params = TerrainParams { relief: g.relief, scale: g.relief_scale, seed: g.seed, flat: g.flat_radius, variation: g.variation };
            let rolls = g.roll.is_some();
            let flat = g.relief <= 0.0 && g.variation <= 0.0 && !rolls;
            // The sun that shades the relief: the first directional light, the shadow-casting one first.
            let sun = state
                .lighting
                .iter()
                .filter(|l| l.enabled)
                .filter_map(|l| match l.kind {
                    LightKind::Directional { azimuth, elevation } => Some((l.cast_shadow, tessera_stage::direction_from_angles(azimuth, elevation))),
                    _ => None,
                })
                .max_by_key(|(casts, _)| *casts)
                .map(|(_, d)| d);
            let (ao, shadow) = if draft { (0.0, 0.0) } else { (g.ao, g.self_shadow) };
            let bake = Bake { ao, shadow, clear: g.flat_radius.unwrap_or(tessera_stage::terrain::FLAT_RADIUS) + 0.8, sun, variation: g.variation };
            let canyon = g.style.as_ref().map(|tessera_stage::TerrainStyle::Canyon(c)| c).filter(|c| c.enabled);
            let flat_r = g.flat_radius.unwrap_or(tessera_stage::terrain::FLAT_RADIUS);
            // With a trail the relief is levelled under it: the mesh is built from the levelled height.
            let levelled = g.trail.as_ref().is_some_and(|t| t.enabled && t.level > 0.0);
            // the preserved zone, wider than the spacing of the ground's vertices (see the meshes below)
            let (fine, coarse) = if draft { (96, 64) } else { (360, 128) };
            // hills need the fine grid: paint lies on their exact height, a coarse mesh would cut through it
            let coarse = if rolls { fine } else { coarse };
            let segments = if canyon.is_some() { fine as f64 } else { coarse as f64 };
            let zone = asked.then(|| tessera_stage::Footprint::new(model, ctx, 2.0 * g.size / segments)).flatten();
            let ground_h = StageShared::ground_height_fn(g, zone);
            // the mesh follows `ground_h` when something reshapes the relief (the stones only move for a trail)
            let shaped = levelled || zone.is_some() || rolls;
            // A sea floor sunk below the model: the mesh is built from the sunk height.
            let sunk = g.water.filter(|w| w.seabed > 0.0);
            let mesh = match (flat, g.shape) {
                _ if canyon.is_some() && sunk.is_some() => TerrainMesh::canyon_with(g.size, ctx, canyon.unwrap(), g.seed, fine, &bake, &*ground_h, -sunk.unwrap().level),
                _ if canyon.is_some() && (shaped || g.relief > 0.0) => TerrainMesh::canyon_leveled(g.size, ctx, canyon.unwrap(), g.seed, fine, &bake, &*ground_h),
                _ if canyon.is_some() => TerrainMesh::canyon(g.size, ctx, canyon.unwrap(), g.seed, flat_r, fine, &bake),
                (false, _) if shaped => TerrainMesh::build_leveled(g.size, ctx, &params, coarse, &bake, &*ground_h),
                // A plain disc is a real circle; the rest is a square grid (a round one fades at the rim).
                (true, GroundShape::Disc) => TerrainMesh::disc(g.size * ctx.radius, ctx, 96),
                (true, GroundShape::Square) => TerrainMesh::build(g.size, ctx, &params, 2, &Bake::default()),
                (false, _) => TerrainMesh::build(g.size, ctx, &params, coarse, &bake),
            };
            // Round grounds fade (or end hard) at the rim; a square one fades along its sides (3 + start, see `stage.wgsl`), or is cut square.
            let fade = match g.shape {
                GroundShape::Disc if g.edge_fade > 0.0 => (1.0 - g.edge_fade).max(0.0) as f32,
                GroundShape::Disc => 1.0,
                GroundShape::Square if g.edge_fade > 0.0 => 3.0 + (1.0 - g.edge_fade).max(0.0) as f32,
                GroundShape::Square => 2.0,
            };
            // The trail: trodden earth painted on the ground, through the model's centre.
            let paint = g.trail.as_ref().and_then(|t| {
                let earth = TextureSpec { procedural: Some(tessera_stage::texture::Procedural::Dirt), color: t.color, tile_size: 260.0, bump: 1.2, roughness: 0.97, metalness: 0.0, anti_tiling: true, material: None };
                tessera_stage::trail_paint(t, ctx, if draft { 512 } else { 2048 }).map(|p| (p, earth))
            });
            let in_mirror = g.reflection <= 0.0 && state.platform.is_none();
            surfaces.push(PlanItem::Surface(PlannedSurface { mesh, tex: g.texture, fade, mirror: (g.reflection, g.reflection_blur), emissive: g.glow, in_mirror, solid: false, paint, wear: None, coating: false }));
            // Painted markings, one mesh a colour, lying on the ground and mirroring like it. Not part of the camera's collider.
            if !g.paint.is_empty() {
                let ground = StageShared::ground_height_fn(g, zone);
                // on hills the mesh cuts a little above the exact height between two of its points: the paint clears it
                let clear = if g.roll.is_some() { 0.008 } else { 0.0 };
                let height = move |x: f64, z: f64| ground(x, z) + clear;
                let level = g.relief <= 0.0 && canyon.is_none() && !levelled && g.roll.is_none();
                for batch in tessera_stage::paint_batches(&g.paint, ctx, &height, level) {
                    // the same puddles and stains as the ground under it, without its grain
                    // its own material (a road on grass), or the same puddles and stains as the ground under it without its grain
                    let own = batch.material.is_some();
                    let material = batch.material.or_else(|| g.texture.material.map(|m| MaterialSpec { joints: 0.0, cracks: 0.0, wear: 0.0, ..m }));
                    let tex = TextureSpec { color: batch.color, roughness: batch.roughness, material, ..TextureSpec::default() };
                    let wear = (batch.wear > 0.0).then(|| [batch.wear as f32, (ctx.radius * 0.12) as f32]);
                    surfaces.push(PlanItem::Surface(PlannedSurface { mesh: batch.mesh, tex, fade: 2.0, mirror: (g.reflection, g.reflection_blur), emissive: g.glow, in_mirror, solid: true, paint: None, wear, coating: !own }));
                }
            }
            // Water: a glossy plane that the relief pierces, so it shows in the hollows only.
            if let Some(w) = g.water {
                let mesh = TerrainMesh::water_waves(g.size, ctx, &w, if draft { 96 } else if w.wave_height > 0.0 || w.shore_foam > 0.0 { 360 } else { 224 }, g.seed, &*ground_h);
                if !mesh.indices.is_empty() {
                    let texture = TextureSpec { color: w.color, roughness: w.roughness, metalness: 0.0, ..TextureSpec::default() };
                    surfaces.push(surface_item(mesh, texture, fade, (0.0, 0.0), 0.0, false));
                }
            }
            rock_color = g.rocks.and_then(|r| r.color).unwrap_or(0x7a6a58);
            rocks = g.rocks.filter(|r| r.count.unwrap_or(40) > 0).and_then(|spec| {
                let matrices = match canyon {
                    Some(_) => tessera_stage::rock_matrices_buried(&spec, ctx, g.seed, g.flat_radius, &*ground_h, g.size * 0.95),
                    // dunes with a levelled trail: the stones stand on the levelled ground (without one, the placement of the reference viewer)
                    None if levelled => tessera_stage::rock_matrices_on(&spec, ctx, g.seed, g.flat_radius, &*ground_h, g.size * 0.95),
                    None => rock_matrices(&spec, ctx, &params, g.size * 0.95),
                };
                // the small stones of the ground keep off the trail (its gravel lies there): a stone on the path is left out
                let matrices = match g.trail.as_ref().filter(|t| t.enabled) {
                    Some(t) => {
                        let pts = tessera_stage::trail_points(t);
                        matrices
                            .into_iter()
                            .filter(|m| !tessera_stage::near_trail(&pts, t.clear.max(0.4) + 0.3, (m[12] as f64 - ctx.center[0]) / ctx.radius, (m[14] as f64 - ctx.center[2]) / ctx.radius))
                            .collect()
                    }
                    None => matrices,
                };
                let matrices: Vec<_> = matrices.into_iter().filter(|m| !clear_of.touches_stone(m)).collect();
                // no stone left (all on the trail, or all in the model): nothing to draw, and an empty buffer cannot be
                if matrices.is_empty() {
                    return None;
                }
                Some(matrices)
            });
        }
        if let Some(g) = &state.ground {
            // The ground's height with its trail levelled into it: what the props stand on.
            let segments = if matches!(&g.style, Some(tessera_stage::TerrainStyle::Canyon(c)) if c.enabled) { 360.0 } else { 128.0 };
            let zone = asked.then(|| tessera_stage::Footprint::new(model, ctx, 2.0 * g.size / segments)).flatten();
            let height_box = StageShared::ground_height_fn(g, zone);
            let height = |x: f64, z: f64| height_box(x, z);
            // Waterfalls down the relief: white and blue by vertex, lit like any surface.
            // A waterfall runs down the shaped relief: with the relief switched off (and its settings hidden) it is not drawn either.
            let relief_off = matches!(&g.style, Some(tessera_stage::TerrainStyle::Canyon(c)) if !c.enabled);
            for wf in state.waterfalls.iter().filter(|_| !relief_off) {
                let mesh = tessera_stage::waterfall_mesh(wf, ctx_model, &height, g.size);
                if !mesh.indices.is_empty() {
                    let texture = TextureSpec { color: 0xffffff, roughness: 0.3, ..TextureSpec::default() };
                    surfaces.push(surface_item(mesh, texture, 2.0, (0.0, 0.0), 0.0, false));
                }
            }
            // The vegetation keeps off the trail (painted on the ground, above).
            let trail = g.trail.as_ref().filter(|t| t.enabled);
            let trail_pts = trail.map(tessera_stage::trail_points).unwrap_or_default();
            let clear = trail.map_or(0.0, |t| t.clear);
            for spec in &state.scatter {
                let mesh = if spec.on_water {
                    // Floating props (icebergs): only where the ground lies well under the water, riding the surface (sunk by a share of their size).
                    match g.water {
                        Some(w) => {
                            let surface = w.level - spec.size * 0.15;
                            let deep = |x: f64, z: f64| height(x, z) > w.level - 0.12 || tessera_stage::near_trail(&trail_pts, clear, x, z);
                            let points = tessera_stage::scatter_points_avoiding(spec, &deep);
                            tessera_stage::scatter_mesh_clear(spec, ctx_model, &|_, _| surface, &points, &clear_of)
                        }
                        None => tessera_stage::TerrainMesh::default(),
                    }
                } else if spec.on_trail {
                    // gravel: spread along the path and its edges
                    tessera_stage::scatter_mesh_clear(spec, ctx_model, &height, &tessera_stage::scatter_points_on_trail(spec, &trail_pts), &clear_of)
                } else {
                    // Nothing grows in the water: the props keep to ground above the water's level (plus a margin for the beach).
                    let water_level = g.water.map(|w| w.level + 0.06);
                    let skip = |x: f64, z: f64| (spec.keep_off_trail && tessera_stage::near_trail(&trail_pts, clear, x, z)) || water_level.is_some_and(|l| height(x, z) < l);
                    tessera_stage::scatter_mesh_clear(spec, ctx_model, &height, &tessera_stage::scatter_points_avoiding(spec, &skip), &clear_of)
                };
                if !mesh.indices.is_empty() {
                    let texture = TextureSpec { color: 0xffffff, roughness: 0.92, ..TextureSpec::default() };
                    // objects, like the solids: a camera passing under a tree's crown is not to be lifted onto it (and left there)
                    let mut item = surface_item(mesh, texture, 2.0, (0.0, 0.0), 0.0, true);
                    if let PlanItem::Surface(p) = &mut item {
                        p.solid = true;
                    }
                    surfaces.push(item);
                }
            }
        }
        // The cavern: a rough closed chamber seen from the inside. Its glow is the ambient light of the decor (it does not light the model).
        if let Some(cv) = state.cavern.as_ref().filter(|c| c.enabled) {
            let mesh = tessera_stage::cavern_mesh(cv, ctx_model);
            if !mesh.indices.is_empty() {
                let texture = TextureSpec { color: 0xffffff, roughness: 0.92, metalness: 0.0, ..TextureSpec::default() };
                surfaces.push(surface_item(mesh, texture, 2.0, (0.0, 0.0), cv.glow, true));
            }
        }
        for (index, wall) in state.walls.iter().enumerate().filter(|(_, w)| w.visible) {
            surfaces.push(PlanItem::Wall { index, mesh: TerrainMesh::wall(wall, ctx) });
        }
        // The raised stage: its top (the mirror) and its side.
        if let Some(p) = &state.platform {
            let height = p.height * ctx_model.radius;
            let top = TerrainMesh::platform_top(p.shape, p.radius, ctx_model);
            surfaces.push(surface_item(top, p.top, 2.0, (p.reflection, p.reflection_blur), 0.0, false));
            let side = TerrainMesh::platform_side(p.shape, p.radius * ctx_model.radius, height, ctx_model, 96);
            surfaces.push(surface_item(side, p.side, 2.0, (0.0, 0.0), 0.0, true));
        }
        // The other solids, placed in the world now (a lamp follows its light: rebuilt when it moves). Those that look
        // alike are one mesh: a setting of thousands of blocks is a few dozen draws.
        type Look = (u32, u64, u64, u64, Option<[u64; 10]>, u64);
        let mut looks: std::collections::HashMap<Look, usize> = std::collections::HashMap::new();
        for s in state.solids.iter().filter(|s| s.visible) {
            let Some(m) = tessera_stage::solids::solid_matrix(s, &state.lighting, ctx_model) else { continue };
            let mut mesh = StageShared::bake_solid(s.shape, glam::Mat4::from_cols_array(&m));
            let material = s.material.map(|m| [m.kind as u64, m.wear.to_bits(), m.wet.to_bits(), m.joints.to_bits(), m.cracks.to_bits(), m.stains.to_bits(), m.diamond.to_bits(), m.angle.to_bits(), m.contrast.to_bits(), m.wave.to_bits()]);
            // a top the model stands on, above the floor of a raised spot, mirrors it
            let floor = (ctx.ground_y + state.raised * ctx.radius) as f32;
            let top = mesh.positions.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
            let mirrors = s.reflection > 0.0 && state.raised > 0.0 && (top - floor).abs() < (ctx.radius * 0.02) as f32;
            let reflection = if mirrors { s.reflection } else { 0.0 };
            let look = (s.color, s.roughness.to_bits(), s.metalness.to_bits(), s.emissive.to_bits(), material, reflection.to_bits());
            if let Some(PlanItem::Surface(same)) = looks.get(&look).map(|&i| &mut surfaces[i]) {
                let first = same.mesh.positions.len() as u32;
                same.mesh.positions.append(&mut mesh.positions);
                same.mesh.normals.append(&mut mesh.normals);
                same.mesh.tints.append(&mut mesh.tints);
                same.mesh.local.append(&mut mesh.local);
                same.mesh.uv.append(&mut mesh.uv);
                same.mesh.indices.extend(mesh.indices.iter().map(|i| i + first));
                continue;
            }
            looks.insert(look, surfaces.len());
            let tex = TextureSpec { color: s.color, roughness: s.roughness, metalness: s.metalness, tile_size: 1.0, material: s.material, ..TextureSpec::default() };
            surfaces.push(PlanItem::Surface(PlannedSurface { mesh, tex, fade: 2.0, mirror: (reflection, 0.8), emissive: s.emissive, in_mirror: !mirrors, solid: true, paint: None, wear: None, coating: false }));
        }
        GroundPlan { items: surfaces, rocks, rock_color, radius: ctx.radius }
    }
}
