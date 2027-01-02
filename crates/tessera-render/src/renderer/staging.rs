//! The setting on the renderer: ground, sky, panorama.

use super::*;

impl Renderer {
    /// Puts a staging (sky, ground, lights) behind and around every view that asks for a backdrop;
    /// `None` goes back to the plain backdrop. Cheap when only the lights or the sky changed: the
    /// ground is rebuilt only when its description or the model's size or place changed.
    /// Gives the renderer the picture files the staging's backdrops name (`WallImage::file`), as PNG or JPEG bytes. The staging is
    /// rebuilt when the set changed; the same set again costs a comparison.
    pub fn sync_stage_pictures(&mut self, files: &HashMap<String, Arc<Vec<u8>>>) {
        let same = files.len() == self.stage_shared.pictures.len() && files.iter().all(|(k, v)| self.stage_shared.pictures.get(k).is_some_and(|o| Arc::ptr_eq(o, v)));
        if !same {
            self.stage_shared.pictures = files.clone();
            self.pictures_epoch += 1;
            self.stage_revision += 1;
        }
    }

    /// While a setting is dragged, the ground is built coarse and without its shading, so that each move
    /// of the slider shows at once. Turned off again, [`Renderer::stage_draft_stale`] says the ground is to be built in full.
    pub fn set_stage_draft(&mut self, draft: bool) {
        self.stage_draft = draft;
        self.stage_shared.draft = draft;
    }

    /// The ground in place was built light and the drag is over: the staging is to be applied again.
    pub fn stage_draft_stale(&self) -> bool {
        !self.stage_draft && self.stage.as_ref().is_some_and(|s| s.draft)
    }

    /// Works the ground out with `builder` instead of in the frame (see [`GroundBuilder`]).
    pub fn set_ground_builder(&mut self, builder: Box<dyn crate::stage_gpu::GroundBuilder>) {
        self.ground.builder = Some(builder);
    }

    /// Where a ray (`origin`, `dir` in the renderer's space) first meets the ground or a wall of the staging, as the distance
    /// along `dir`: a mountain, a canyon wall, not only the floor. None without a staging or when it misses everything.
    pub fn stage_ray(&self, origin: [f32; 3], dir: [f32; 3]) -> Option<f32> {
        self.stage.as_ref()?;
        crate::stage_gpu::ray_meshes(&self.stage_shared.collider, origin, dir)
    }

    /// The height of the relief (ground, walls) of the staging at `x`, `z`: where a ray from above meets it. None without a
    /// staging or when nothing is there. The last answer is kept while the staging stays as it is.
    pub fn stage_height_at(&self, x: f32, z: f32) -> Option<f32> {
        self.stage.as_ref()?;
        let key = (self.stage_revision, x.to_bits(), z.to_bits());
        if let Some((r, kx, kz, h)) = *self.relief_cache.lock().unwrap_or_else(|e| e.into_inner()) {
            if (r, kx, kz) == key {
                return h;
            }
        }
        let top = self.stage_shared.collider_top + 1.0;
        let h = self.stage_ray([x, top, z], [0.0, -1.0, 0.0]).map(|t| top - t);
        *self.relief_cache.lock().unwrap_or_else(|e| e.into_inner()) = Some((key.0, key.1, key.2, h));
        h
    }

    /// A handle on the relief of the staging in place, to ask heights of away from the renderer. None without a staging.
    pub fn relief(&self) -> Option<crate::stage_gpu::Relief> {
        self.stage.as_ref().map(|_| self.stage_shared.relief())
    }

    /// A ground is being worked out aside: the caller should draw again soon to take it.
    pub fn ground_pending(&self) -> bool {
        self.ground.pending()
    }

    /// Takes in what the builder has finished. Called by every frame.
    pub(super) fn poll_ground(&mut self) {
        loop {
            let Some(builder) = self.ground.builder.as_mut() else { return };
            if !builder.usable() {
                // it cannot work: the ground is built in line from now on
                self.ground = Default::default();
                if let Some((state, ctx)) = self.stage.take().map(|s| (s.state, s.model_ctx)) {
                    self.set_stage(Some((&state, &ctx)));
                }
                return;
            }
            let Some(answer) = builder.poll() else { return };
            let seq = self.ground.in_flight.take();
            if let Some((job, next)) = self.ground.queued.take() {
                if let Some(b) = self.ground.builder.as_mut() {
                    b.start(job);
                }
                self.ground.in_flight = Some(next);
            }
            // an answer to a job that a later one replaced is not wanted
            if seq != Some(self.ground.wanted) {
                continue;
            }
            let plan = match crate::stage_gpu::decode_plan(&answer) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("tessera: ground: {e}");
                    continue;
                }
            };
            let Some(stage) = self.stage.as_mut() else { continue };
            let (surfaces, rocks, rock_color) = self.stage_shared.realize(&self.device, &self.queue, &stage.state, &plan);
            (stage.surfaces, stage.rocks, stage.rock_color) = (surfaces, rocks, rock_color);
            self.stage_revision += 1;
            self.shadow_of.clear();
            // the stones' colour is in the uniforms: the staging is put on again, with the ground it now has
            let (state, ctx) = (stage.state.clone(), stage.model_ctx);
            self.set_stage(Some((&state, &ctx)));
        }
    }

    /// Asks for the ground of the staging in place to be worked out aside.
    fn ask_ground(&mut self) {
        let Some(s) = self.stage.as_ref() else { return };
        let job = crate::stage_gpu::encode_job(&s.state, &s.ctx, &self.stage_model.1, s.draft);
        self.ground.ask(job);
    }

    pub fn set_stage(&mut self, staging: Option<(&StageState, &ModelContext)>) {
        self.stage_revision += 1;
        // the sun may have moved, or the stones: its map is to be drawn again
        self.shadow_of.clear();
        let Some((state, ctx)) = staging else {
            self.stage = None;
            return;
        };
        // the chosen place of the setting comes under the model
        let resolved = state.at_spot();
        // and a sky that follows its sun sets the colours and the light of the hour
        let lit = resolved.under_the_sky();
        let state = &*lit;
        // the setting stands at the world origin (or on the model) and has its own size
        let model_ctx = *ctx;
        let placed = state.placed(ctx);
        let ctx = &placed;
        // The sun's depth map is kept between changes of the lights (it only depends on the size).
        let old_shadow = self.stage.as_ref().and_then(|s| s.shadow.clone());
        let same_ground = self.stage.as_ref().is_some_and(|s| s.draft == self.stage_draft && s.state.ground == state.ground && s.state.walls == state.walls && s.state.platform == state.platform && s.state.solids == state.solids && s.state.scatter == state.scatter && s.state.waterfalls == state.waterfalls && s.state.cavern == state.cavern && s.pictures_epoch == self.pictures_epoch && s.ctx == *ctx && (s.state.lighting == state.lighting || !state.solids.iter().any(|x| x.follow.is_some())));
        let draft = self.stage_draft;
        let aside = !same_ground && self.stage.is_some() && self.ground.builder.as_ref().is_some_and(|b| b.usable());
        let (surfaces, rocks, rock_color) = if same_ground || aside {
            let old = self.stage.take().unwrap();
            (old.surfaces, old.rocks, old.rock_color)
        } else {
            self.stage_shared.build_ground(&self.device, &self.queue, state, ctx, &self.stage_model.1)
        };
        let sun_vp = stage_gpu::sun_view_proj(state, &model_ctx);
        let shadow = sun_vp.map(|_| old_shadow.unwrap_or_else(|| Arc::new(stage_gpu::create_shadow_map(&self.device))));
        let uniforms_cpu = StageUniforms::of(state, ctx, rock_color, sun_vp.unwrap_or(glam::Mat4::IDENTITY.to_cols_array()), sun_vp.is_some());
        let uniforms = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("stage uniforms"),
            contents: bytemuck::bytes_of(&uniforms_cpu),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = self.stage_shared.stage_bind_group(&self.device, &uniforms, shadow.as_ref().map(|s| &s.view), None);
        let bind_group_shadow = self.stage_shared.stage_bind_group(&self.device, &uniforms, None, None);
        let bind_group_mirror = self.stage_shared.stage_bind_group(&self.device, &uniforms, shadow.as_ref().map(|s| &s.view), None);
        self.stage = Some(StageGpu { pictures_epoch: self.pictures_epoch, draft, state: state.clone(), ctx: *ctx, model_ctx, uniforms, bind_group, bind_group_shadow, bind_group_mirror, surfaces, rocks, rock_color, shadow });
        self.rebuild_reflection_groups();
        if aside {
            self.ask_ground();
        }
    }

    /// Remembers the model the staging is drawn round (the first view with a backdrop), and builds the ground again
    /// when it keeps clear of the model and the model is another one.
    pub(super) fn fit_ground_to(&mut self, views: &[View]) {
        self.poll_ground();
        let Some(scene) = views.iter().find(|v| v.backdrop.is_some()).map(|v| v.scene) else { return };
        if self.stage_model.0 == scene.id {
            return;
        }
        self.stage_model = (scene.id, scene.corners.iter().map(|c| c.to_array()).collect());
        let Some(s) = self.stage.as_mut().filter(|s| s.state.ground.as_ref().is_some_and(|g| g.clear_under_model)) else { return };
        if self.ground.builder.as_ref().is_some_and(|b| b.usable()) {
            self.ask_ground();
            return;
        }
        let (surfaces, rocks, rock_color) = self.stage_shared.build_ground(&self.device, &self.queue, &s.state, &s.ctx, &self.stage_model.1);
        (s.surfaces, s.rocks, s.rock_color) = (surfaces, rocks, rock_color);
        s.draft = self.stage_draft;
        self.stage_revision += 1;
        self.shadow_of.clear();
        self.rebuild_reflection_groups();
    }

    /// How far from `cam`'s eye the staging reaches (the far corner of its ground), so the far plane
    /// can cover it: zero without a ground.
    pub(super) fn stage_reach(&self, cam: &Camera) -> f32 {
        let Some(s) = self.stage.as_ref() else { return 0.0 };
        let Some(g) = s.state.ground.as_ref() else { return 0.0 };
        let c = Vec3::new(s.ctx.center[0] as f32, s.ctx.center[1] as f32, s.ctx.center[2] as f32);
        // the half diagonal of a square ground is 1.42 times its half side
        (cam.eye() - c).length() + (g.size * s.ctx.radius * 1.42) as f32
    }

    /// Gives the renderer an environment panorama (equirectangular, linear light, 4 floats a texel).
    /// A setting whose sky is `SkySpec::Environment` shows it, is lit and reflects it.
    pub fn set_environment(&mut self, width: u32, height: u32, rgba: &[f32]) {
        self.stage_shared.env = Some(stage_gpu::upload_env(&self.device, &self.queue, width, height, rgba));
        self.rebuild_stage_groups();
    }

    pub fn clear_environment(&mut self) {
        self.stage_shared.env = None;
        self.rebuild_stage_groups();
    }

    /// The stage's bind groups again, after what they bind changed (the environment).
    pub(super) fn rebuild_stage_groups(&mut self) {
        self.stage_revision += 1;
        if let Some(st) = self.stage.as_mut() {
            let sh = st.shadow.as_ref().map(|s| &s.view);
            st.bind_group = self.stage_shared.stage_bind_group(&self.device, &st.uniforms, sh, None);
            st.bind_group_shadow = self.stage_shared.stage_bind_group(&self.device, &st.uniforms, None, None);
            st.bind_group_mirror = self.stage_shared.stage_bind_group(&self.device, &st.uniforms, sh, None);
        }
        self.rebuild_reflection_groups();
    }

    pub fn has_stage(&self) -> bool {
        self.stage.is_some()
    }
}
