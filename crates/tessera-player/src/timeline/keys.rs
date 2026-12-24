//! Setting keys from what the user does.

use super::*;

impl TimelineState {
    /// The objects with at least one track (`lights/key`, `model`...), and for each the properties that are played: all but
    /// those of the idle position / orbit family, the muted ones and those a link or a formula writes.
    pub(super) fn animated_paths(&self, stage: &mut Stage, shots: &mut ShotState, skip_camera: Option<&str>) -> Vec<String> {
        if self.tl.tracks.is_empty() {
            return Vec::new();
        }
        let mut scene = SceneProps { stage: &mut stage.state, cameras: &mut shots.cameras, extras: &mut self.extras.clone() };
        let mut out = Vec::new();
        for object in scene.objects() {
            let prefix = format!("{object}/");
            if skip_camera.is_some_and(|id| object == format!("cameras/{id}")) || !self.tl.tracks.iter().any(|t| t.path.starts_with(&prefix)) {
                continue;
            }
            for path in scene.paths_of(&object) {
                let driven = self.tl.formula_of(&path).is_some() || self.tl.links.iter().any(|l| l.dest == path);
                if !driven && !self.tl.is_muted(&path) && !self.tl.is_inactive_motion(&path) {
                    out.push(path);
                }
            }
        }
        out
    }

    /// Records what the animated properties hold now (after the animation was written).
    pub(super) fn remember_applied(&mut self, stage: &mut Stage, shots: &mut ShotState) {
        let skip = shots.looking.and_then(|i| shots.cameras.get(i)).map(|c| c.id.clone());
        let paths = self.animated_paths(stage, shots, skip.as_deref());
        let mut scene = SceneProps { stage: &mut stage.state, cameras: &mut shots.cameras, extras: &mut self.extras };
        self.applied = paths.into_iter().filter_map(|p| scene.get(&p).map(|v| (p, v))).collect();
    }

    /// The user changed a property of an object that is already animated (dragged a light, edited a field): a key at the
    /// playhead records it, so the animation does not put the old value back. Only when nothing else moves the scene (not
    /// playing, the playhead still), and with the auto-key on.
    pub(super) fn auto_key_edits(&mut self, stage: &mut Stage, shots: &mut ShotState) {
        if self.tl.tracks.is_empty() {
            self.applied.clear();
            return;
        }
        let skip = shots.looking.and_then(|i| shots.cameras.get(i)).map(|c| c.id.clone());
        let paths = self.animated_paths(stage, shots, skip.as_deref());
        let mut scene = SceneProps { stage: &mut stage.state, cameras: &mut shots.cameras, extras: &mut self.extras };
        let now: std::collections::HashMap<String, f64> = paths.iter().filter_map(|p| scene.get(p).map(|v| (p.clone(), v))).collect();
        let keying = self.auto_key && !self.playing && !self.dirty;
        let changed: Vec<(String, f64)> = if keying {
            now.iter().filter(|(p, v)| self.applied.get(*p).is_some_and(|before| (*before - **v).abs() > 1e-6 * (1.0 + v.abs()))).map(|(p, v)| (p.clone(), *v)).collect()
        } else {
            Vec::new()
        };
        for (path, v) in &changed {
            let v = self.tl.unwrapped(path, self.time, *v);
            self.tl.set_key(path, self.time, v, self.easing);
        }
        if let Some((path, _)) = changed.first() {
            let object = path.rsplit_once('/').map_or(path.as_str(), |(o, _)| o);
            // a layer of a composition is `compositions/<id>/<layer>`, whatever follows
            let layer: String = path.split('/').take(3).collect::<Vec<_>>().join("/");
            let object = if path.starts_with("compositions/") { layer.as_str() } else { ["position", "orbit", "target", "assembly", "color", "size"].iter().fold(object, |o, g| o.strip_suffix(&format!("/{g}")).unwrap_or(o)) };
            self.status = Msg::new("timeline.autokeyed", &[object, &format!("{:.2}", self.time)]);
        }
        self.applied = now;
    }

    /// The user reframed the camera being looked through: if it is animated, key the new framing
    /// at the playhead. (While playing, the animation moves the camera, so nothing is recorded.)
    pub fn auto_key_framing(&mut self, shots: &ShotState) {
        let Some(c) = shots.looking.and_then(|i| shots.cameras.get(i)) else {
            self.cam_snapshot = None;
            return;
        };
        let now = framing(c);
        let before = match &self.cam_snapshot {
            Some((id, before)) if *id == c.id => Some(*before),
            _ => None,
        };
        self.cam_snapshot = Some((c.id.clone(), now));
        let Some(before) = before else { return };
        // What moved, by group: the eye, what it looks at, the lens, the depth of field. Only those are keyed,
        // and the eye in the way this camera moves (a straight position, or an orbit about its aim).
        let moved = |r: std::ops::Range<usize>| r.into_iter().any(|k| (before[k] - now[k]).abs() > 1e-3);
        // the point of a camera aiming by its heading goes along with it: that is not the user moving it
        let (eye, aim, lens, dof) = (moved(0..3), moved(3..6) && c.aim_weight > 0.0, moved(6..7), moved(7..9));
        let (heading, weight_moved) = (moved(9..11), moved(11..12));
        if !(eye || aim || lens || dof || heading || weight_moved) || self.playing || self.dirty || !self.auto_key {
            return;
        }
        let object = format!("cameras/{}", c.id);
        let prefix = format!("{object}/");
        if !self.tl.tracks.iter().any(|t| t.path.starts_with(&prefix)) {
            return; // not animated yet: "Add a key" starts it
        }
        let orbit = self.tl.is_orbit(&object);
        let mut values: Vec<(String, f64)> = Vec::new();
        // About an orbit the eye is a turn about the aim, so moving the aim changes it too.
        if eye || (orbit && aim) {
            if orbit {
                let (yaw, pitch, dist) = tessera_timeline::orbit_of(c.position, c.target);
                values.extend([("orbit/yaw".to_string(), yaw), ("orbit/pitch".to_string(), pitch), ("orbit/distance".to_string(), dist)]);
            } else {
                values.extend((0..3).map(|k| (format!("position/{k}"), c.position[k])));
            }
        }
        // The aim by what it is aimed by: the point (weight above 0), the heading (weight below 1), both while mixed.
        // Turning the view with the mouse moves both the point and the heading, but only the one that counts is keyed.
        if (aim || heading) && c.aim_weight < 1.0 {
            values.extend([("heading/yaw".to_string(), c.look[0]), ("heading/pitch".to_string(), c.look[1])]);
        }
        if aim && c.aim_weight > 0.0 {
            values.extend((0..3).map(|k| (format!("target/{k}"), c.target[k])));
        }
        if weight_moved {
            values.push(("aim/weight".to_string(), c.aim_weight));
        }
        if lens {
            values.push(("fov".to_string(), c.fov));
        }
        if dof {
            if let Some(d) = c.dof {
                values.extend([("dof/focus".to_string(), d.focus), ("dof/aperture".to_string(), d.aperture)]);
            }
        }
        for (n, v) in values {
            let path = format!("{prefix}{n}");
            let v = self.tl.unwrapped(&path, self.time, v);
            self.tl.set_key(&path, self.time, v, self.easing);
        }
        self.status = Msg::new("timeline.autokeyed", &[&c.name, &format!("{:.2}", self.time)]);
    }

    /// Angles that can be turned: the camera being looked through and the chosen object go round
    /// their target, the model turns about its up axis, the free view about the model.
    pub fn spin_targets(&mut self, stage: &mut Stage, shots: &mut ShotState) -> Vec<String> {
        let mut candidates: Vec<String> = Vec::new();
        if let Some(c) = shots.looking.and_then(|i| shots.cameras.get(i)) {
            candidates.push(format!("cameras/{}/orbit/yaw", c.id));
        }
        if let Some(o) = &self.object {
            candidates.push(format!("{o}/orbit/yaw"));
            candidates.push(format!("{o}/azimuth"));
        }
        candidates.push("model/rotation/1".into());
        candidates.push("view/yaw".into());
        let mut scene = self.scene(stage, shots);
        let mut out: Vec<String> = Vec::new();
        for c in candidates {
            if scene.get(&c).is_some() && !out.contains(&c) {
                out.push(c);
            }
        }
        out
    }

    /// Creates the spin from the playhead: `spin_turns` turns of `spin_path` over `spin_seconds`.
    pub fn make_spin(&mut self, stage: &mut Stage, shots: &mut ShotState) {
        let Some(path) = self.spin_path.clone() else { return };
        let Some(start) = self.scene(stage, shots).get(&path) else { return };
        let (from, to) = (self.time, self.time + self.spin_seconds);
        self.status = match self.tl.spin(&path, start, self.spin_turns, from, to) {
            Ok(()) => {
                self.dirty = true;
                Msg::new("timeline.spin_done", &[&format!("{}", self.spin_turns), &path, &format!("{from:.2}"), &format!("{to:.2}")])
            }
            Err(e) => Msg::new("timeline.failed", &[&e]),
        };
    }

    /// "Add a key": records what is being framed (the camera looked through: position, target,
    /// field of view) or else the chosen object, at the playhead. Returns a message.
    pub fn add_key(&mut self, stage: &mut Stage, shots: &mut ShotState) -> Msg {
        // the layer selected in the composition being looked at
        let layer = shots.looking_comp.as_ref().zip(shots.selected_layer.as_ref()).and_then(|(comp, layer)| {
            let c = stage.state.compositions.iter().find(|c| c.id == *comp)?;
            let cell = c.cells.iter().find(|c| c.id == *layer)?;
            Some((format!("compositions/{comp}/{layer}"), format!("{} · {}", c.name, cell.name)))
        });
        let (object, name) = match layer.or_else(|| shots.looking.and_then(|i| shots.cameras.get(i)).map(|c| (format!("cameras/{}", c.id), c.name.clone()))) {
            Some(found) => found,
            None => match self.object.clone() {
                Some(o) => (o.clone(), o),
                None => {
                    self.status = Msg::key("timeline.pick_first");
                    return self.status.clone();
                }
            },
        };
        let n = self.key_object(stage, shots, &object);
        self.status = Msg::new("timeline.added", &[&n.to_string(), &name, &format!("{:.2}", self.time)]);
        self.status.clone()
    }

    pub fn scene<'a>(&'a mut self, stage: &'a mut Stage, shots: &'a mut ShotState) -> SceneProps<'a> {
        SceneProps { stage: &mut stage.state, cameras: &mut shots.cameras, extras: &mut self.extras }
    }

    /// Keys every property of `object` (`lights/key`...) at the playhead with its current value.
    pub fn key_object(&mut self, stage: &mut Stage, shots: &mut ShotState, object: &str) -> usize {
        let (time, chosen) = (self.time, self.easing);
        let mut scene = SceneProps { stage: &mut stage.state, cameras: &mut shots.cameras, extras: &mut self.extras };
        let paths = scene.paths_of(object);
        // Only the family the object is moved by (position, or orbit about its target) is keyed.
        let tl = &self.tl;
        let weights: std::collections::HashMap<String, f64> = scene.cameras.iter().map(|c| (format!("cameras/{}", c.id), c.aim_weight)).collect();
        let values: Vec<(String, f64)> = paths
            .into_iter()
            .filter(|p| !tl.is_inactive_motion(p))
            // a camera is keyed by what it aims by: no key on the heading when it aims at a point, none on the point when it aims
            // along its heading, and the weight itself only once it is animated (it stays as it is set until the user keys it)
            .filter(|p| match p.rsplit_once("/aim/").map(|(o, _)| o).or_else(|| p.rsplit_once("/heading/").map(|(o, _)| o)).or_else(|| p.rsplit_once("/target/").map(|(o, _)| o)) {
                Some(o) if weights.contains_key(o) => {
                    let w = weights[o];
                    if p.contains("/heading/") {
                        w < 1.0
                    } else if p.contains("/target/") {
                        w > 0.0
                    } else {
                        tl.track(p).is_some()
                    }
                }
                _ => true,
            })
            .filter_map(|p| scene.get(&p).map(|v| (p, v)))
            .collect();
        for (p, v) in &values {
            let v = self.tl.unwrapped(p, time, *v);
            self.tl.set_key(p, time, v, easing_for(p, chosen));
        }
        values.len()
    }
}
