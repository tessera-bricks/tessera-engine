//! A model on the GPU: building it and moving its parts.

use super::*;

impl Drop for Scene {
    fn drop(&mut self) {
        self.tally.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

impl Scene {
    pub(super) fn add_bytes(&mut self, n: u64) {
        self.bytes += n;
        self.tally.fetch_add(n, Ordering::Relaxed);
    }

    pub(super) fn empty(tally: Arc<AtomicU64>) -> Scene {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Scene {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            changes: AtomicU64::new(0),
            inst: Vec::new(),
            base: Vec::new(),
            transform: std::sync::Mutex::new(glam::Mat4::IDENTITY.to_cols_array()),
            ids: Vec::new(),
            parts_state: std::sync::Mutex::new(0),
            steps: Vec::new(),
            counts: Vec::new(),
            opaque: Vec::new(),
            edges: Vec::new(),
            cond: Vec::new(),
            blend: Vec::new(),
            colors: None,
            bounds: None,
            corners: Vec::new(),
            step: None,
            show_edges: true,
            show_cond: true,
            show_faces: true,
            bytes: 0,
            tally,
        }
    }

    /// The same value means the same thing is drawn.
    pub(super) fn stamp(&self) -> (u64, u64) {
        (self.id, self.changes.load(Ordering::Relaxed))
    }

    fn changed(&self) {
        self.changes.fetch_add(1, Ordering::Relaxed);
    }

    /// Bounding box of the model in the renderer's Y-up space.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        self.bounds
    }

    /// Points to fit the camera on: the corners of every instance's box.
    pub fn fit_points(&self) -> &[Vec3] {
        &self.corners
    }

    /// A backdrop that puts the ground under the model and the shadow on its centre.
    pub fn backdrop(&self) -> Option<Backdrop> {
        // an empty model has no box: the staging is still drawn, round the size a small model is framed at
        let (lo, hi) = self.bounds.unwrap_or((glam::Vec3::new(-40.0, 0.0, -40.0), glam::Vec3::new(40.0, 80.0, 40.0)));
        let c = (lo + hi) * 0.5;
        Some(Backdrop { ground_y: lo.y, centre: [c.x, c.z], radius: ((hi - lo).length() * 0.5).max(20.0), placement: None })
    }

    /// Puts the whole model through `world`, a transform in the renderer's Y-up world (a turn about
    /// the model's centre, a lift...). The bounds and the camera fit keep describing the model as
    /// built, so a staging stays where it is. Cheap when nothing changed.
    pub fn set_transform(&self, queue: &wgpu::Queue, world: glam::Mat4) {
        let world = world.to_cols_array();
        let mut current = self.transform.lock().unwrap_or_else(|e| e.into_inner());
        let mut parts = self.parts_state.lock().unwrap_or_else(|e| e.into_inner());
        if *current == world && *parts == 0 {
            return;
        }
        *current = world;
        *parts = 0;
        self.changed();
        let w = glam::Mat4::from_cols_array(&world);
        let identity = world == glam::Mat4::IDENTITY.to_cols_array();
        for (buf, base) in self.inst.iter().zip(&self.base) {
            if identity {
                queue.write_buffer(buf, 0, bytemuck::cast_slice(base));
                continue;
            }
            let placed: Vec<f32> = base.chunks_exact(16).flat_map(|m| placed_matrix(&w, m)).collect();
            queue.write_buffer(buf, 0, bytemuck::cast_slice(&placed));
        }
    }

    /// Like [`Scene::set_transform`], with some parts also moved on their own: `parts` are
    /// (`PartInstance.id`, transform in the same Y-up world, applied to the part as built and before
    /// `world`). Parts not listed just follow `world`. Cheap when nothing changed since the last call.
    pub fn set_parts(&self, queue: &wgpu::Queue, world: glam::Mat4, parts: &[(u32, glam::Mat4)]) {
        if parts.is_empty() {
            return self.set_transform(queue, world);
        }
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for (id, m) in parts {
            id.hash(&mut hasher);
            for v in m.to_cols_array() {
                v.to_bits().hash(&mut hasher);
            }
        }
        let hash = hasher.finish().max(1);
        let world_arr = world.to_cols_array();
        let mut current = self.transform.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = self.parts_state.lock().unwrap_or_else(|e| e.into_inner());
        if *current == world_arr && *state == hash {
            return;
        }
        *current = world_arr;
        *state = hash;
        self.changed();
        let own: std::collections::HashMap<u32, glam::Mat4> = parts.iter().copied().collect();
        for ((buf, base), ids) in self.inst.iter().zip(&self.base).zip(&self.ids) {
            let mut placed: Vec<f32> = Vec::with_capacity(base.len());
            for (m, id) in base.chunks_exact(16).zip(ids) {
                let w = own.get(id).map_or(world, |p| world * *p);
                placed.extend(placed_matrix(&w, m));
            }
            queue.write_buffer(buf, 0, bytemuck::cast_slice(&placed));
        }
    }

    /// Shows the model as it is after build step `step` (`None` = complete).
    pub fn set_step(&mut self, step: Option<u32>) {
        if self.step == step && self.counts.len() == self.steps.len() {
            return;
        }
        self.step = step;
        self.changed();
        self.counts = self
            .steps
            .iter()
            .map(|s| step.map_or(s.len(), |st| s.partition_point(|&x| x <= st)) as u32)
            .collect();
    }

    /// Shows or hides the plain edge lines (type 2).
    pub fn set_edges(&mut self, on: bool) {
        if self.show_edges != on {
            self.changed();
        }
        self.show_edges = on;
    }

    /// Shows or hides the surfaces (types 3 and 4); the lines stay.
    pub fn set_faces(&mut self, on: bool) {
        if self.show_faces != on {
            self.changed();
        }
        self.show_faces = on;
    }

    /// Shows or hides the conditional (type 5) lines.
    pub fn set_conditional(&mut self, on: bool) {
        if self.show_cond != on {
            self.changed();
        }
        self.show_cond = on;
    }
}

/// An instance matrix (column-major, LDraw space: Y down) after the Y-up world transform `world`:
/// turn to Y-up (half a turn about X), transform, turn back.
pub fn placed_matrix(world: &glam::Mat4, m: &[f32]) -> [f32; 16] {
    let flip = glam::Mat4::from_scale(Vec3::new(1.0, -1.0, -1.0));
    (flip * *world * flip * glam::Mat4::from_cols_slice(m)).to_cols_array()
}

impl Renderer {
    pub(super) fn upload_part(&self, geo: &PartGeometry) -> PartGpu {
        let bytes = std::cell::Cell::new(0u64);
        let buf = |g: &GeometryGroup| {
            bytes.set(bytes.get() + (g.positions.len() * 4) as u64);
            Arc::new(self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&geo.name),
                contents: bytemuck::cast_slice(&g.positions),
                usage: wgpu::BufferUsages::VERTEX,
            }))
        };
        let (mut min, mut max) = ([f64::MAX; 3], [f64::MIN; 3]);
        for g in geo.faces.iter().chain(&geo.edges) {
            for (i, v) in g.positions.iter().enumerate() {
                min[i % 3] = min[i % 3].min(*v as f64);
                max[i % 3] = max[i % 3].max(*v as f64);
            }
        }
        let cond_buf = |g: &GeometryGroup| {
            let expanded = expand_conditional(&g.positions);
            bytes.set(bytes.get() + (expanded.len() * 4) as u64);
            Arc::new(self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&geo.name),
                contents: bytemuck::cast_slice(&expanded),
                usage: wgpu::BufferUsages::VERTEX,
            }))
        };
        // Smooth normals (35 degree crease), one buffer per face group, for the lit materials.
        let normal_buf = |g: &GeometryGroup| {
            let n = tessera_core::normals::compute_smooth_normals(&g.positions, 35.0);
            bytes.set(bytes.get() + (n.len() * 4) as u64);
            Arc::new(self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&geo.name),
                contents: bytemuck::cast_slice(&n),
                usage: wgpu::BufferUsages::VERTEX,
            }))
        };
        let textures: Vec<Option<Arc<TexGpu>>> = geo.faces.iter().map(|g| self.pipes.textured.upload(&self.device, &self.queue, g).map(Arc::new)).collect();
        bytes.set(bytes.get() + textures.iter().flatten().map(|t| t.bytes).sum::<u64>());
        PartGpu {
            textures,
            normals: geo.faces.iter().map(normal_buf).collect(),
            cond: geo.conditional.iter().map(|g| (g.color, cond_buf(g), (g.positions.len() / 6) as u32)).collect(),
            faces: geo.faces.iter().map(|g| (g.color, buf(g), (g.positions.len() / 3) as u32)).collect(),
            edges: geo.edges.iter().map(|g| (g.color, buf(g), (g.positions.len() / 3) as u32)).collect(),
            min,
            max,
            // Read last: the buffer closures above have filled it by then.
            bytes: bytes.get(),
        }
    }

    /// For every instance of `model`, in order: the lowest point of its box (Y-up, the model as built)
    /// and how far its box reaches from its own origin. Parts must have been uploaded (by `build_scene`);
    /// an instance whose part is unknown or empty gets its origin's height and 0.
    pub fn instance_extents(&self, model: &ModelData) -> Vec<(f32, f32)> {
        model
            .instances
            .iter()
            .map(|inst| {
                let origin = Vec3::new(inst.matrix[3] as f32, -(inst.matrix[7] as f32), -(inst.matrix[11] as f32));
                let Some(p) = self.parts.get(&inst.part).filter(|p| p.min[0] <= p.max[0]) else { return (origin.y, 0.0) };
                let (mut low, mut reach) = (f32::MAX, 0.0f32);
                for c in 0..8 {
                    let pt = |k: usize, i: usize| if c >> k & 1 == 1 { p.max[i] } else { p.min[i] };
                    let w = apply(&inst.matrix, pt(0, 0), pt(1, 1), pt(2, 2));
                    let v = Vec3::new(w[0] as f32, -(w[1] as f32), -(w[2] as f32));
                    low = low.min(v.y);
                    reach = reach.max((v - origin).length());
                }
                (low, reach)
            })
            .collect()
    }

    /// Uploads a model: one instance buffer per group, one draw per (group, colour group).
    /// Parts already uploaded for another scene are reused.
    pub fn build_scene<S: Source>(
        &mut self,
        builder: &mut GeometryBuilder<S>,
        colors: &ColorTable,
        model: &ModelData,
    ) -> Result<Scene, String> {
        let mut scene = Scene::empty(self.scene_bytes.clone());
        let mut uniforms: Vec<DrawUniform> = Vec::new();
        let stride = self.uniform_align;

        for (gi, g) in model.groups.iter().enumerate() {
            let part = match self.parts.get(&g.part) {
                Some(p) => p.clone(),
                None => {
                    let geo = builder.build(&g.part)?;
                    let p = Arc::new(self.upload_part(&geo));
                    self.parts_bytes += p.bytes;
                    self.parts.insert(g.part.clone(), p.clone());
                    p
                }
            };
            scene.add_bytes((g.matrices.len() * 4) as u64);
            scene.inst.push(self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&g.part),
                contents: bytemuck::cast_slice(&g.matrices),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            }));
            scene.base.push(g.matrices.clone());
            scene.steps.push(g.steps.clone());
            scene.ids.push(g.ids.clone());

            let parent = resolve_color(colors, g.color, DEFAULT_COLOR);
            let mut add = |list: &mut Vec<Draw>, items: &[(i32, Arc<wgpu::Buffer>, u32)], normals: Option<&[Arc<wgpu::Buffer>]>, faces: bool, blend: &mut Vec<Draw>| {
                for (idx, (key, vbuf, verts)) in items.iter().enumerate() {
                    if *verts == 0 {
                        continue;
                    }
                    let c = resolve_color(colors, *key, parent);
                    let offset = (uniforms.len() as u32) * stride;
                    uniforms.push(DrawUniform::of(&c));
                    let d = Draw { vbuf: vbuf.clone(), nbuf: normals.map(|n| n[idx].clone()), tex: faces.then(|| part.textures[idx].clone()).flatten(), verts: *verts, group: gi, offset };
                    if faces && c.alpha < 1.0 {
                        blend.push(d);
                    } else {
                        list.push(d);
                    }
                }
            };
            let mut opaque = std::mem::take(&mut scene.opaque);
            let mut edges = std::mem::take(&mut scene.edges);
            let mut cond = std::mem::take(&mut scene.cond);
            let mut blend = std::mem::take(&mut scene.blend);
            add(&mut opaque, &part.faces, Some(&part.normals), true, &mut blend);
            add(&mut edges, &part.edges, None, false, &mut Vec::new());
            add(&mut cond, &part.cond, None, false, &mut Vec::new());
            scene.opaque = opaque;
            scene.edges = edges;
            scene.cond = cond;
            scene.blend = blend;
        }

        // Camera fit: every instance's local box, flipped to Y-up.
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        let mut any = false;
        let mut corners = Vec::with_capacity(model.instances.len() * 8);
        // the ghosted parts (what is around a sub-model being looked at) are not what the camera frames, unless
        // there is nothing else
        let mut ghost_corners = Vec::new();
        for inst in &model.instances {
            let Some(p) = self.parts.get(&inst.part) else { continue };
            if p.min[0] > p.max[0] {
                continue;
            }
            for c in 0..8 {
                let pt = |k: usize, i: usize| if c >> k & 1 == 1 { p.max[i] } else { p.min[i] };
                let w = apply(&inst.matrix, pt(0, 0), pt(1, 1), pt(2, 2));
                let v = Vec3::new(w[0] as f32, -(w[1] as f32), -(w[2] as f32));
                lo = lo.min(v);
                hi = hi.max(v);
                if inst.color == crate::GHOST_CODE { ghost_corners.push(v) } else { corners.push(v) }
                any = true;
            }
        }
        scene.bounds = any.then_some((lo, hi));
        scene.corners = if corners.is_empty() { ghost_corners } else { corners };

        let size = (uniforms.len().max(1) as u64) * stride as u64;
        let mut bytes = vec![0u8; size as usize];
        for (i, u) in uniforms.iter().enumerate() {
            let o = i * stride as usize;
            bytes[o..o + std::mem::size_of::<DrawUniform>()].copy_from_slice(bytemuck::bytes_of(u));
        }
        let buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("draw colours"),
            contents: &bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("draw colours"),
            layout: &self.draw_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<DrawUniform>() as u64),
                }),
            }],
        });
        scene.add_bytes(bytes.len() as u64);
        scene.colors = Some((buf, bg));
        scene.set_step(None);
        Ok(scene)
    }
}
