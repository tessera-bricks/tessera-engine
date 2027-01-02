//! The bodies a setting with a painted sky can be given: suns, neighbour planets, far objects, and space behind them. Their starting
//! values and their settings come from `scenes/sky_bodies.json` (written by `scenes/tools/bodies.py`).

use crate::{AerialSky, LightSpec, ParamSpec, SkySpec, StageState};

#[derive(serde::Deserialize)]
struct Bodies {
    aerial: AerialSky,
    lights: Vec<LightSpec>,
    params: Vec<ParamSpec>,
}

fn bodies() -> &'static Bodies {
    static BODIES: std::sync::OnceLock<Bodies> = std::sync::OnceLock::new();
    BODIES.get_or_init(|| serde_json::from_str(include_str!("../../../scenes/sky_bodies.json")).expect("sky_bodies.json is written by scenes/tools/bodies.py"))
}

/// The planets' slots and their count.
const PLANETS: usize = 3;

impl StageState {
    fn aerial(&self) -> Option<&AerialSky> {
        match &self.sky {
            SkySpec::Clouds(c) => c.aerial.as_ref(),
            _ => None,
        }
    }

    fn aerial_mut(&mut self) -> Option<&mut AerialSky> {
        match &mut self.sky {
            SkySpec::Clouds(c) => c.aerial.as_mut(),
            _ => None,
        }
    }

    /// Can bodies stand in this sky? (A painted one: not a room, not a photo.)
    pub fn takes_bodies(&self) -> bool {
        matches!(self.sky, SkySpec::Clouds(_))
    }

    /// Makes the sky able to hold bodies, and offers their settings: nothing shows until one is asked for. What the scene already
    /// has (its own planets, its own settings) is kept. Calling it again changes nothing.
    pub fn add_bodies(&mut self) -> bool {
        let SkySpec::Clouds(sky) = &mut self.sky else { return false };
        let from = bodies();
        match &mut sky.aerial {
            None => sky.aerial = Some(AerialSky { suns: 1.0, planet_count: 0.0, ..from.aerial }),
            // an open sky of its own: it lacks only the far objects
            Some(a) => a.space = a.space.or(from.aerial.space),
        }
        for light in &from.lights {
            if !self.lighting.iter().any(|l| l.id == light.id) {
                self.lighting.push(light.clone());
            }
        }
        for param in &from.params {
            if !self.params.iter().any(|p| p.id == param.id) {
                self.params.push(param.clone());
            }
        }
        true
    }

    /// Takes over the bodies of `other` (the setting just left): what was added to its sky follows into this one.
    pub fn carry_bodies(&mut self, other: &StageState) {
        let Some(&theirs) = other.aerial().filter(|a| a.grounded > 0.5) else { return };
        if !theirs.has_bodies() || !self.add_bodies() {
            return;
        }
        let Some(mine) = self.aerial_mut() else { return };
        let grounded = mine.grounded;
        *mine = AerialSky { grounded, ..theirs };
        for param in &bodies().params {
            let value = other.params.iter().find(|p| p.id == param.id).and_then(|p| p.value);
            if let (Some(value), Some(p)) = (value, self.params.iter_mut().find(|p| p.id == param.id)) {
                p.value = Some(value);
            }
        }
        for id in ["sun2", "sun3"] {
            if let (Some(from), Some(to)) = (other.lighting.iter().find(|l| l.id == id), self.lighting.iter_mut().find(|l| l.id == id)) {
                *to = from.clone();
            }
        }
    }

    /// Takes planet `n` (0 to 2) out: the ones after it move up, with their settings.
    pub fn remove_planet(&mut self, n: usize) {
        let count = self.aerial().map_or(0, |a| a.planet_count.round() as usize).min(PLANETS);
        if n >= count {
            return;
        }
        for k in n..count - 1 {
            self.copy_settings(&format!("planet{}_", k + 2), &format!("planet{}_", k + 1));
            if let Some(a) = self.aerial_mut() {
                a.planets[k] = a.planets[k + 1];
                a.move_hidden(3 + k, 2 + k);
            }
        }
        if let Some(a) = self.aerial_mut() {
            a.planet_count = (count - 1) as f64;
            a.set_hidden(AerialSky::HIDDEN[2 + count - 1], false);
        }
        self.keep("planet_count", (count - 1) as f64);
    }

    /// Takes the second or third sun out (`n` = 2 or 3): the third one moves up.
    pub fn remove_sun(&mut self, n: usize) {
        let count = self.aerial().map_or(1, |a| a.suns.round() as usize);
        if n < 2 || n > count {
            return;
        }
        if n == 2 && count == 3 {
            self.copy_settings("sun3_", "sun2_");
            let third = self.lighting.iter().find(|l| l.id == "sun3").cloned();
            if let (Some(third), Some(second)) = (third, self.lighting.iter_mut().find(|l| l.id == "sun2")) {
                *second = LightSpec { id: "sun2".into(), enabled: true, ..third };
            }
            if let Some(a) = self.aerial_mut() {
                a.sun2 = a.sun3;
                a.move_hidden(1, 0);
            }
        }
        let left = count - 1;
        if let Some(a) = self.aerial_mut() {
            a.suns = left as f64;
            a.set_hidden(AerialSky::HIDDEN[count - 2], false);
        }
        if let Some(light) = self.lighting.iter_mut().find(|l| l.id == format!("sun{count}")) {
            light.enabled = false;
        }
        // the setting counts from "one sun"
        self.keep("sun_count", (left - 1) as f64);
    }

    fn keep(&mut self, id: &str, value: f64) {
        if let Some(p) = self.params.iter_mut().find(|p| p.id == id) {
            p.value = Some(value);
        }
    }

    /// The values of the settings starting with `from` go to their likes starting with `to`.
    fn copy_settings(&mut self, from: &str, to: &str) {
        let values: Vec<(String, Option<f64>)> = self.params.iter().filter_map(|p| Some((format!("{to}{}", p.id.strip_prefix(from)?), p.value))).collect();
        for (id, value) in values {
            if let Some(p) = self.params.iter_mut().find(|p| p.id == id) {
                p.value = value;
            }
        }
    }
}

impl AerialSky {
    /// Is there anything more in this sky than its own sun?
    pub fn has_bodies(&self) -> bool {
        self.suns > 1.5 || self.moon.shown > 0.5 || self.planet_count > 0.5 || self.backdrop > 0.5 || self.space.is_some_and(|s| s.galaxy.shown > 0.5 || s.pulsar.shown > 0.5 || s.black_hole.shown > 0.5)
    }

    pub fn set_hidden(&mut self, body: &str, hidden: bool) {
        if let Some(bit) = Self::HIDDEN.iter().position(|b| *b == body) {
            let mask = self.hidden as u32;
            self.hidden = f64::from(if hidden { mask | (1 << bit) } else { mask & !(1 << bit) });
        }
    }

    /// The hidden mark of bit `from` moves to bit `to`.
    fn move_hidden(&mut self, from: usize, to: usize) {
        let was = self.is_hidden(Self::HIDDEN[from]);
        self.set_hidden(Self::HIDDEN[to], was);
        self.set_hidden(Self::HIDDEN[from], false);
    }
}
