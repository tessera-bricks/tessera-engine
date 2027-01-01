//! Drawing a picture: targets, shadows, reflections and the passes.

use super::*;

impl Renderer {
    pub(super) fn ensure_targets(&mut self, size: (u32, u32)) {
        let samples = self.pipes.samples;
        if self.targets.as_ref().is_some_and(|t| t.size == size && t.samples == samples) {
            return;
        }
        let make = |format, label, usage| {
            self.device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        // The depth is read by the depth of field pass (not in the browser: WebGL cannot).
        let depth_usage = if cfg!(target_arch = "wasm32") { wgpu::TextureUsages::RENDER_ATTACHMENT } else { wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING };
        self.targets = Some(Targets { size, samples, msaa: (samples > 1).then(|| make(self.format, "msaa", wgpu::TextureUsages::RENDER_ATTACHMENT)), depth: make(DEPTH, "depth", depth_usage) });
    }

    /// Makes (or resizes) one mirror target per view that has a reflection, half the size of the view.
    pub(super) fn ensure_reflections(&mut self, view_sizes: &[(u32, u32)]) {
        let sizes: Vec<(u32, u32)> = view_sizes.iter().map(|v| ((v.0 / 2).max(16), (v.1 / 2).max(16))).collect();
        let samples = self.pipes.samples;
        if self.reflections.len() == sizes.len() && self.reflections.iter().zip(&sizes).all(|(r, s)| r.size == *s && r.samples == samples) {
            return;
        }
        let device = &self.device;
        let format = self.format;
        self.reflections = sizes
            .iter()
            .map(|&size| {
                let make = |label: &str, format: wgpu::TextureFormat, samples: u32, usage: wgpu::TextureUsages| {
                    device
                        .create_texture(&wgpu::TextureDescriptor {
                            label: Some(label),
                            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                            mip_level_count: 1,
                            sample_count: samples,
                            dimension: wgpu::TextureDimension::D2,
                            format,
                            usage,
                            view_formats: &[],
                        })
                        .create_view(&Default::default())
                };
                ReflectionTarget {
                    size,
                    samples,
                    msaa: (samples > 1).then(|| make("mirror colour", format, samples, wgpu::TextureUsages::RENDER_ATTACHMENT)),
                    depth: make("mirror depth", DEPTH, samples, wgpu::TextureUsages::RENDER_ATTACHMENT),
                    resolve: make("mirror", format, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING),
                }
            })
            .collect();
        self.rebuild_reflection_groups();
    }

    /// The stage's bind group for each mirror target (its surfaces read that target's picture).
    pub(super) fn rebuild_reflection_groups(&mut self) {
        self.reflection_bgs = match &self.stage {
            Some(st) => self.reflections.iter().map(|r| self.stage_shared.stage_bind_group(&self.device, &st.uniforms, st.shadow.as_ref().map(|s| &s.view), Some(&r.resolve))).collect(),
            None => Vec::new(),
        };
    }

    pub(super) fn ensure_globals(&mut self, views: usize) {
        if views > self.globals_cap {
            let cap = views.next_power_of_two();
            let (buf, bg) = make_globals(&self.device, &self.globals_bgl, self.globals_stride, cap);
            self.globals = buf;
            self.globals_bg = bg;
            self.globals_cap = cap;
        }
    }

    /// Clears `target` and draws every view into its rectangle, in one pass.
    /// `target` must be of `format` and `size`.
    pub fn render(&mut self, target: &wgpu::TextureView, size: (u32, u32), background: [f64; 3], views: &[View]) {
        let size = (size.0.max(1), size.1.max(1));
        self.fit_ground_to(views);
        self.ensure_targets(size);
        // The views that show a glossy floor get their own mirror picture (up to `MAX_MIRRORS`).
        let reflective = self.stage.as_ref().is_some_and(|s| s.state.ground.as_ref().is_some_and(|g| g.reflection > 0.0) || s.state.platform.as_ref().is_some_and(|p| p.reflection > 0.0) || (s.state.raised > 0.0 && s.state.solids.iter().any(|x| x.visible && x.reflection > 0.0)));
        let refl_views: Vec<usize> = if reflective { views.iter().enumerate().filter(|(_, v)| v.backdrop.is_some()).map(|(i, _)| i).take(MAX_MIRRORS).collect() } else { Vec::new() };
        // One more set of globals per mirror: the mirrored view of the floor's reflection.
        self.ensure_globals(views.len() + refl_views.len());

        // Per view: the clamped rectangle (a rect that spills over the target is a validation
        // error) and its globals, written at its own dynamic offset.
        let stride = self.globals_stride as usize;
        let mut bytes = vec![0u8; stride * (views.len() + refl_views.len()).max(1)];
        let mut rects = Vec::with_capacity(views.len());
        for (i, v) in views.iter().enumerate() {
            let [x, y, w, h] = v.rect.unwrap_or([0.0, 0.0, size.0 as f32, size.1 as f32]);
            let (x, y) = (x.clamp(0.0, size.0 as f32 - 1.0), y.clamp(0.0, size.1 as f32 - 1.0));
            let r = [x, y, w.clamp(1.0, size.0 as f32 - x), h.clamp(1.0, size.1 as f32 - y)];
            rects.push(r);

            let cam = v.camera;
            let fwd = (cam.target - cam.eye()).normalize();
            let right = fwd.cross(Vec3::Y).normalize();
            let up = right.cross(fwd);
            let light = (-fwd * 0.6 + up * 0.7 - right * 0.5).normalize();
            let eye = cam.eye();
            let view_proj = cam.view_proj_covering(r[2] / r[3], self.stage_reach(cam));
            let floor = v.backdrop.and_then(|b| b.placement);
            let ground = v.backdrop.map_or([0.0; 4], |b| [b.ground_y, b.centre[0], b.centre[1], b.radius]);
            let g = Globals {
                view_proj: view_proj.to_cols_array(),
                inv_view_proj: view_proj.inverse().to_cols_array(),
                ground,
                eye: [eye.x, eye.y, eye.z, 1.0],
                light: [light.x, light.y, light.z, if self.format.is_srgb() { 0.0 } else { 1.0 }],
                // z: this view has a mirror picture to read.
                clip: [0.0, 0.0, if refl_views.contains(&i) { 1.0 } else { 0.0 }, self.look.load(std::sync::atomic::Ordering::Relaxed) as f32],
                rect: r,
                floor_origin: floor.map_or([0.0; 4], |p| [p.origin[0], p.origin[1], p.origin[2], 0.0]),
                floor_x: floor.map_or([0.0; 4], |p| [p.x[0], p.x[1], p.x[2], 0.0]),
                floor_up: floor.map_or([0.0; 4], |p| [p.up[0], p.up[1], p.up[2], 0.0]),
                floor_z: floor.map_or([0.0; 4], |p| [p.z[0], p.z[1], p.z[2], 0.0]),
                floor_footprint: floor.map_or([0.0; 4], |p| p.footprint),
                floor_region: floor.map_or([0.0; 4], |p| p.region),
                floor_flags: floor.map_or([0.0; 4], |p| [1.0, f32::from(u8::from(p.grid)), f32::from(u8::from(p.tint)), 0.0]),
                clay: {
                    let rgb = self.clay.load(std::sync::atomic::Ordering::Relaxed);
                    let linear = |shift: u32| {
                        let c = (rgb >> shift & 255) as f32 / 255.0;
                        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
                    };
                    [linear(16), linear(8), linear(0), 1.0]
                },
            };
            bytes[i * stride..i * stride + std::mem::size_of::<Globals>()].copy_from_slice(bytemuck::bytes_of(&g));
        }
        if !refl_views.is_empty() {
            let sizes: Vec<(u32, u32)> = refl_views.iter().map(|&vi| (rects[vi][2] as u32, rects[vi][3] as u32)).collect();
            self.ensure_reflections(&sizes);
        } else if !self.reflections.is_empty() {
            self.reflections.clear();
            self.reflection_bgs.clear();
        }
        for (k, &vi) in refl_views.iter().enumerate() {
            let r = rects[vi];
            // on a raised spot, a mirroring top lies where the model stands, above the setting's ground
            let stage = self.stage.as_ref().unwrap();
            let raised = if stage.state.solids.iter().any(|x| x.visible && x.reflection > 0.0) { stage.state.raised * stage.ctx.radius } else { 0.0 };
            let gy = (stage.ctx.ground_y + raised - 0.2) as f32;
            let cam = views[vi].camera;
            let eye = cam.eye();
            // y -> 2 * gy - y: the scene as seen from the other side of the floor.
            let mirror = glam::Mat4::from_translation(Vec3::new(0.0, gy, 0.0)) * glam::Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0)) * glam::Mat4::from_translation(Vec3::new(0.0, -gy, 0.0));
            let vp = cam.view_proj_covering(r[2] / r[3], self.stage_reach(cam)) * mirror;
            let mut g: Globals = bytemuck::pod_read_unaligned(&bytes[vi * stride..vi * stride + std::mem::size_of::<Globals>()]);
            g.view_proj = vp.to_cols_array();
            g.inv_view_proj = vp.inverse().to_cols_array();
            g.eye = [eye.x, 2.0 * gy - eye.y, eye.z, 1.0];
            g.clip = [1.0, gy, 0.0, 0.0];
            let at = (views.len() + k) * stride;
            bytes[at..at + std::mem::size_of::<Globals>()].copy_from_slice(bytemuck::bytes_of(&g));
        }
        self.queue.write_buffer(&self.globals, 0, &bytes);

        // The clear colour is given in linear light; a non-sRGB target wants it encoded.
        let background = if self.format.is_srgb() { background } else { background.map(|c| if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }) };
        let mut stats = FrameStats::default();
        // Depth of field: the brick pass resolves into a texture of ours and keeps its depth.
        let dof = (!cfg!(target_arch = "wasm32") && (self.dof.is_some() || self.view_dofs.iter().any(|d| d.is_some()))).then_some(());
        let dof_scene = dof.map(|_| {
            if self.post.is_none() {
                self.post = Some(Post::new(&self.device, self.format));
            }
            self.post.as_mut().unwrap().scene_view(&self.device, size)
        });
        // The sun's map is the same whatever the camera: it is drawn again only when what casts shadows changed.
        let mut casters: Vec<(u64, u64)> = views.iter().map(|v| v.scene.stamp()).collect();
        casters.sort_unstable();
        casters.dedup();
        let sun_moved = self.stage.as_ref().is_some_and(|s| s.shadow.is_some()) && self.shadow_of != casters;
        if sun_moved {
            self.shadow_of = casters;
        }
        let t = self.targets.as_ref().unwrap();
        let mut enc = self.device.create_command_encoder(&Default::default());
        // The sun's depth map: every scene of every view, and the stones.
        if let Some((st, map)) = self.stage.as_ref().filter(|_| sun_moved).and_then(|s| s.shadow.as_ref().map(|m| (s, m))) {
            let mut sp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sun shadow pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &map.view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            sp.set_bind_group(2, &st.bind_group_shadow, &[]);
            sp.set_pipeline(&self.pipes.stage.shadow_part);
            // A scene shown in several views (the cells of a split screen) goes in once.
            let mut drawn: Vec<*const Scene> = Vec::new();
            for v in views {
                let scene = v.scene;
                if drawn.contains(&(scene as *const Scene)) {
                    continue;
                }
                drawn.push(scene as *const Scene);
                for d in &scene.opaque {
                    let n = scene.counts[d.group];
                    if n == 0 {
                        continue;
                    }
                    sp.set_vertex_buffer(0, d.vbuf.slice(..));
                    sp.set_vertex_buffer(1, scene.inst[d.group].slice(..));
                    sp.draw(0..d.verts, 0..n);
                }
            }
            if let Some(r) = &st.rocks {
                sp.set_pipeline(&self.pipes.stage.shadow_rock);
                sp.set_vertex_buffer(0, r.vertices.slice(..));
                sp.set_vertex_buffer(1, r.instances.slice(..));
                sp.draw(0..r.vertex_count, 0..r.count);
            }
        }
        // The floor's mirror: the sky, the walls, the stones and the models seen from below the floor,
        // with whatever is under it left out.
        for (k, &vi) in refl_views.iter().enumerate() {
            let (Some(st), Some(rt)) = (self.stage.as_ref(), self.reflections.get(k)) else { continue };
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("floor mirror pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: rt.msaa.as_ref().unwrap_or(&rt.resolve),
                    depth_slice: None,
                    resolve_target: rt.msaa.is_some().then_some(&rt.resolve),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: background[0], g: background[1], b: background[2], a: 1.0 }), store: if rt.msaa.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store } },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &rt.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rp.set_bind_group(0, &self.globals_bg, &[((views.len() + k) * stride) as u32]);
            rp.set_bind_group(1, &self.dummy_draw, &[0]);
            rp.set_bind_group(2, &st.bind_group_mirror, &[]);
            rp.set_pipeline(&self.pipes.stage.sky);
            rp.set_vertex_buffer(0, self.sky_dummy.slice(..));
            rp.draw(0..3, 0..1);
            rp.set_pipeline(&self.pipes.stage.surface);
            // The first surface is the floor itself: it is what shows the mirror, not part of it.
            for sf in st.surfaces.iter().filter(|sf| sf.in_mirror) {
                rp.set_bind_group(3, &sf.bind_group, &[]);
                rp.set_vertex_buffer(0, sf.vertices.slice(..));
                rp.set_index_buffer(sf.indices.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(0..sf.index_count, 0, 0..1);
            }
            if let Some(r) = &st.rocks {
                rp.set_pipeline(&self.pipes.stage.rocks);
                rp.set_vertex_buffer(0, r.vertices.slice(..));
                rp.set_vertex_buffer(1, r.instances.slice(..));
                rp.draw(0..r.vertex_count, 0..r.count);
            }
            rp.set_pipeline(&self.pipes.stage.face);
            // The scenes of this view: its own and those drawn over it with the same rectangle.
            for (j, v) in views.iter().enumerate() {
                if j != vi && !(v.backdrop.is_none() && rects[j] == rects[vi]) {
                    continue;
                }
                let scene = v.scene;
                let Some((_, colors_bg)) = &scene.colors else { continue };
                for d in &scene.opaque {
                    let n = scene.counts[d.group];
                    let Some(nb) = &d.nbuf else { continue };
                    if n == 0 {
                        continue;
                    }
                    match &d.tex {
                        Some(t) => {
                            rp.set_pipeline(&self.pipes.textured.lit);
                            rp.set_bind_group(3, &t.image, &[]);
                            rp.set_vertex_buffer(3, t.uvs.slice(..));
                        }
                        None => rp.set_pipeline(&self.pipes.stage.face),
                    }
                    rp.set_bind_group(1, colors_bg, &[d.offset]);
                    rp.set_vertex_buffer(0, d.vbuf.slice(..));
                    rp.set_vertex_buffer(1, scene.inst[d.group].slice(..));
                    rp.set_vertex_buffer(2, nb.slice(..));
                    rp.draw(0..d.verts, 0..n);
                }
            }
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("brick pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: t.msaa.as_ref().unwrap_or_else(|| dof_scene.as_ref().unwrap_or(target)),
                    depth_slice: None,
                    resolve_target: t.msaa.is_some().then(|| dof_scene.as_ref().unwrap_or(target)),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: background[0], g: background[1], b: background[2], a: 1.0 }),
                        store: if t.msaa.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: if dof.is_some() { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard } }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            for (i, (v, r)) in views.iter().zip(&rects).enumerate() {
                let scene = v.scene;
                // Views never overlap, so they can share the depth buffer without clearing it.
                pass.set_viewport(r[0], r[1], r[2], r[3], 0.0, 1.0);
                pass.set_scissor_rect(r[0] as u32, r[1] as u32, r[2] as u32, r[3] as u32);
                pass.set_bind_group(0, &self.globals_bg, &[(i * stride) as u32]);
                let staged = v.backdrop.is_some() && self.stage.is_some();
                if staged {
                    let st = self.stage.as_ref().unwrap();
                    pass.set_bind_group(1, &self.dummy_draw, &[0]);
                    // Its own mirror picture when it has one.
                    let group = refl_views.iter().position(|&x| x == i).and_then(|k| self.reflection_bgs.get(k)).unwrap_or(&st.bind_group);
                    pass.set_bind_group(2, group, &[]);
                    pass.set_pipeline(&self.pipes.stage.sky);
                    pass.set_vertex_buffer(0, self.sky_dummy.slice(..));
                    pass.draw(0..3, 0..1);
                    stats.draw_calls += 1;
                    pass.set_pipeline(&self.pipes.stage.surface);
                    for sf in &st.surfaces {
                        pass.set_bind_group(3, &sf.bind_group, &[]);
                        pass.set_vertex_buffer(0, sf.vertices.slice(..));
                        pass.set_index_buffer(sf.indices.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..sf.index_count, 0, 0..1);
                        stats.draw_calls += 1;
                        stats.triangles += (sf.index_count / 3) as u64;
                    }
                    if let Some(r) = &st.rocks {
                        pass.set_pipeline(&self.pipes.stage.rocks);
                        pass.set_vertex_buffer(0, r.vertices.slice(..));
                        pass.set_vertex_buffer(1, r.instances.slice(..));
                        pass.draw(0..r.vertex_count, 0..r.count);
                        stats.draw_calls += 1;
                        stats.triangles += (r.vertex_count / 3) as u64 * r.count as u64;
                    }
                } else if v.backdrop.is_some() {
                    pass.set_pipeline(&self.pipes.sky);
                    pass.set_vertex_buffer(0, self.sky_dummy.slice(..));
                    pass.draw(0..3, 0..1);
                    stats.draw_calls += 1;
                }
                let Some((_, colors_bg)) = &scene.colors else { continue };
                // The last flag: these draws are triangles (true) or line segments (false).
                let lists: [(&wgpu::RenderPipeline, &Vec<Draw>, bool, bool); 4] = [
                    (if staged { &self.pipes.stage.face } else { &self.pipes.face_opaque }, &scene.opaque, scene.show_faces, true),
                    (&self.pipes.edge, &scene.edges, scene.show_edges && !self.lines_off, false),
                    (&self.pipes.cond, &scene.cond, scene.show_cond && !self.lines_off, false),
                    (if staged { &self.pipes.stage.face_blend } else { &self.pipes.face_blend }, &scene.blend, scene.show_faces, true),
                ];
                for (pipeline, draws, on, faces) in lists {
                    if !on {
                        continue;
                    }
                    pass.set_pipeline(pipeline);
                    let textured = match (staged, std::ptr::eq(draws, &scene.blend)) {
                        (false, false) => &self.pipes.textured.face,
                        (false, true) => &self.pipes.textured.face_blend,
                        (true, false) => &self.pipes.textured.lit,
                        (true, true) => &self.pipes.textured.lit_blend,
                    };
                    // whether the textured pipeline is the one set
                    let mut painting = false;
                    for d in draws {
                        let n = scene.counts[d.group];
                        if n == 0 {
                            continue;
                        }
                        if painting != d.tex.is_some() {
                            painting = d.tex.is_some();
                            pass.set_pipeline(if painting { textured } else { pipeline });
                        }
                        if let Some(t) = &d.tex {
                            pass.set_bind_group(3, &t.image, &[]);
                            pass.set_vertex_buffer(if staged { 3 } else { 2 }, t.uvs.slice(..));
                        }
                        pass.set_bind_group(1, colors_bg, &[d.offset]);
                        pass.set_vertex_buffer(0, d.vbuf.slice(..));
                        pass.set_vertex_buffer(1, scene.inst[d.group].slice(..));
                        if let (true, Some(nb)) = (staged && faces, &d.nbuf) {
                            pass.set_vertex_buffer(2, nb.slice(..));
                        }
                        pass.draw(0..d.verts, 0..n);
                        stats.draw_calls += 1;
                        stats.instances += n as u64;
                        if faces {
                            stats.triangles += (d.verts / 3) as u64 * n as u64;
                        } else {
                            stats.segments += (d.verts / 2) as u64 * n as u64;
                        }
                    }
                }
            }
            // WebGL resolves the multisampled picture through the scissor: left on the last view, the others stay empty.
            pass.set_viewport(0.0, 0.0, size.0 as f32, size.1 as f32, 0.0, 1.0);
            pass.set_scissor_rect(0, 0, size.0, size.1);
        }
        // The blur: one rectangle per distinct view (the model and its selection share one).
        if let (Some(()), Some(post)) = (dof, self.post.as_ref()) {
            let mut items: Vec<DofItem> = Vec::new();
            for (i, (v, r)) in views.iter().zip(&rects).enumerate() {
                if items.iter().any(|it| it.rect == *r) {
                    continue;
                }
                // a view without a depth of field is blurred by nothing (an aperture of zero)
                let d = if self.view_dofs.is_empty() { self.dof } else { self.view_dofs.get(i).copied().flatten() };
                let (near, far) = v.camera.near_far_covering(self.stage_reach(v.camera));
                items.push(DofItem { rect: *r, near, far, focus: d.map_or(1.0, |d| d.focus) * v.camera.distance, aperture: d.map_or(0.0, |d| d.aperture) });
            }
            post.dof_pass(&self.device, &self.queue, &mut enc, target, &t.depth, background, size, &items);
        }
        self.queue.submit([enc.finish()]);
        self.stats = stats;
    }

    /// Like [`Self::render`], for the two eyes: side by side (or crossed) in each view's rectangle,
    /// or as a red / cyan anaglyph. The eyes are the view cameras moved apart and converging on
    /// their target.
    pub fn render_stereo(&mut self, target: &wgpu::TextureView, size: (u32, u32), background: [f64; 3], views: &[View], stereo: &Stereo) {
        let size = (size.0.max(1), size.1.max(1));
        let eyes: Vec<(Camera, Camera)> = views.iter().map(|v| post::eyes(v.camera, stereo.separation)).collect();
        match stereo.mode {
            StereoMode::Off => self.render(target, size, background, views),
            StereoMode::SideBySide | StereoMode::Crossed => {
                let mut out: Vec<View> = Vec::with_capacity(views.len() * 2);
                for (v, (l, r)) in views.iter().zip(&eyes) {
                    let (a, b) = post::halves(v.rect.unwrap_or([0.0, 0.0, size.0 as f32, size.1 as f32]));
                    let (left, right) = if stereo.mode == StereoMode::Crossed { (b, a) } else { (a, b) };
                    out.push(View { scene: v.scene, camera: l, rect: Some(left), backdrop: v.backdrop });
                    out.push(View { scene: v.scene, camera: r, rect: Some(right), backdrop: v.backdrop });
                }
                self.render(target, size, background, &out);
            }
            StereoMode::Anaglyph => {
                if self.post.is_none() {
                    self.post = Some(Post::new(&self.device, self.format));
                }
                let (le, re) = self.post.as_mut().unwrap().eye_views(&self.device, size);
                let left: Vec<View> = views.iter().zip(&eyes).map(|(v, (l, _))| View { scene: v.scene, camera: l, rect: v.rect, backdrop: v.backdrop }).collect();
                let right: Vec<View> = views.iter().zip(&eyes).map(|(v, (_, r))| View { scene: v.scene, camera: r, rect: v.rect, backdrop: v.backdrop }).collect();
                self.render(&le, size, background, &left);
                self.render(&re, size, background, &right);
                let mut enc = self.device.create_command_encoder(&Default::default());
                self.post.as_ref().unwrap().anaglyph_pass(&self.device, &mut enc, target);
                self.queue.submit([enc.finish()]);
            }
        }
    }
}
