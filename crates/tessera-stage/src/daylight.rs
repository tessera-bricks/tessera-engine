//! One sky for every hour: the height of the sun gives day, dusk or night, and the air is a veil in front of space that can
//! be thinned down to nothing. Both are plain numbers of the sky, so a timeline key on them animates a sunset or a take-off.
//!
//! It only applies to a sky that asks for it (`AerialSky::follow`): the colours of the scene are those of its day, and the
//! light, the haze and the clouds are worked out from them.

use crate::lights::LightKind;
use crate::sky::SkySpec;
use crate::state::{FogSpec, StageState};
use std::borrow::Cow;

const NIGHT_ZENITH: u32 = 0x0a1228;
const NIGHT_HORIZON: u32 = 0x22345a;
const NIGHT_GROUND: u32 = 0x05070c;
const DUSK_ZENITH: u32 = 0x1d1c4a;
const DUSK_HORIZON: u32 = 0xf29a5c;
const DUSK_SUN: u32 = 0xff8a3c;
const SPACE_HAZE: u32 = 0x07080f;
const MOONLIGHT: u32 = 0x9db4ff;

fn smooth(from: f64, to: f64, x: f64) -> f64 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The colour a fraction `t` of the way from `a` to `b` (`0xRRGGBB`).
fn blend(a: u32, b: u32, t: f64) -> u32 {
    [16, 8, 0].iter().fold(0, |out, &s| {
        let (x, y) = (f64::from((a >> s) & 0xff), f64::from((b >> s) & 0xff));
        out | (((x + (y - x) * t.clamp(0.0, 1.0)).round() as u32) << s)
    })
}

/// An hour to jump to: it places the sun (and the air), which stay free to change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Moment {
    Day,
    Dusk,
    Night,
    Space,
}

impl Moment {
    pub const ALL: [Moment; 4] = [Moment::Day, Moment::Dusk, Moment::Night, Moment::Space];

    /// Key of the name in the interface's texts (`stage.moment.<key>`).
    pub fn key(self) -> &'static str {
        match self {
            Moment::Day => "day",
            Moment::Dusk => "dusk",
            Moment::Night => "night",
            Moment::Space => "space",
        }
    }
}

/// [`blend`] in linear light, as the shader darkens the sky: the haze then stays the colour of the horizon above it.
fn thinned(air: f64, color: u32) -> u32 {
    let to_linear = |v: u32| (f64::from(v) / 255.0).powf(2.2);
    [16, 8, 0].iter().fold(0, |out, &s| {
        let (none, full) = (to_linear((SPACE_HAZE >> s) & 0xff), to_linear((color >> s) & 0xff));
        out | (((none + (full - none) * air).powf(1.0 / 2.2) * 255.0).round() as u32) << s
    })
}

/// What the sky is doing, from the sun's height and the thickness of the air.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Daylight {
    /// 1: air as on the ground; 0: none, this is space.
    pub air: f64,
    /// 1 in daylight, 0 at night.
    pub day: f64,
    /// How orange the light of a low sun is, 0 to 1 (0 at night and high up).
    pub dusk: f64,
}

impl Daylight {
    pub fn new(sun_elevation: f64, air: f64) -> Self {
        let air = air.clamp(0.0, 1.0);
        let day = smooth(-10.0, 6.0, sun_elevation);
        let dusk = (1.0 - smooth(3.0, 30.0, sun_elevation)) * smooth(-12.0, -2.0, sun_elevation);
        Daylight { air, day, dusk }
    }

    /// How much of what is beyond the air shows through: nothing in daylight, all of it at night or in space.
    pub fn stars(self) -> f64 {
        1.0 - self.air * self.day
    }

    /// A colour of the scene's day, as it is now.
    fn sky(self, day: u32, dusk: u32, how_much: f64, night: u32) -> u32 {
        blend(night, blend(day, dusk, self.dusk * how_much), self.day)
    }
}

impl StageState {
    /// The light that is the setting's own sun: the casting directional one, else the first (the second and third suns of the
    /// sky aside).
    pub fn main_sun(&self) -> Option<usize> {
        let suns = |casting: bool| {
            self.lighting.iter().position(move |l| l.enabled && (l.cast_shadow || !casting) && matches!(l.kind, LightKind::Directional { .. }) && l.id != "sun2" && l.id != "sun3")
        };
        suns(true).or_else(|| suns(false))
    }

    /// Makes the sky follow its sun, with what space needs to show through (stars, bodies).
    pub fn follow_sky(&mut self) -> bool {
        if !self.add_bodies() {
            return false;
        }
        let SkySpec::Clouds(c) = &mut self.sky else { return false };
        let Some(a) = c.aerial.as_mut() else { return false };
        if a.backdrop > 0.5 {
            (a.backdrop, a.atmosphere) = (0.0, 0.0);
        }
        a.follow = 1.0;
        true
    }

    /// Moves the setting's own sun, in the sky and in the lights (and in the scene's settings that say where it is).
    pub fn aim_sun(&mut self, azimuth: f64, elevation: f64) {
        if let SkySpec::Clouds(c) = &mut self.sky {
            (c.sun_azimuth, c.sun_elevation) = (azimuth, elevation);
        }
        if let Some(i) = self.main_sun() {
            if let LightKind::Directional { azimuth: az, elevation: el } = &mut self.lighting[i].kind {
                (*az, *el) = (azimuth, elevation);
            }
        }
        for (id, value) in [("sun_az", azimuth), ("sun_el", elevation)] {
            if let Some(p) = self.params.iter_mut().find(|p| p.id == id) {
                p.value = Some(value);
            }
        }
    }

    /// Jumps to an hour: the height of the sun and the air; its direction and the weather stay.
    pub fn set_moment(&mut self, moment: Moment) {
        if !self.follow_sky() {
            return;
        }
        let SkySpec::Clouds(c) = &mut self.sky else { return };
        let (azimuth, height) = (c.sun_azimuth, c.sun_elevation);
        let (elevation, air) = match moment {
            Moment::Day => (45.0, 1.0),
            Moment::Dusk => (6.0, 1.0),
            Moment::Night => (-25.0, 1.0),
            Moment::Space => (height.max(20.0), 0.0),
        };
        if let Some(a) = c.aerial.as_mut() {
            a.atmosphere = air;
        }
        self.aim_sun(azimuth, elevation);
    }

    /// Takes over the hour and the weather of `other` (the setting just left), when its sky followed its sun and was changed:
    /// `untouched` is that setting as it loads.
    pub fn carry_sky(&mut self, other: &StageState, untouched: Option<&StageState>) {
        let SkySpec::Clouds(theirs) = other.sky else { return };
        let chosen = |s: &StageState| match s.sky {
            SkySpec::Clouds(c) => Some((c.sun_azimuth, c.sun_elevation, c.coverage, c.cloud_scale, c.haze, c.aerial.map(|a| (a.follow, a.atmosphere)))),
            _ => None,
        };
        if untouched.is_some_and(|u| chosen(u) == chosen(other)) {
            return;
        }
        let Some(air) = theirs.aerial.filter(|a| a.follow > 0.5).map(|a| a.atmosphere) else { return };
        if !self.follow_sky() {
            return;
        }
        let SkySpec::Clouds(c) = &mut self.sky else { return };
        (c.coverage, c.cloud_scale, c.haze) = (theirs.coverage, theirs.cloud_scale, theirs.haze);
        if let Some(a) = c.aerial.as_mut() {
            a.atmosphere = air;
        }
        self.aim_sun(theirs.sun_azimuth, theirs.sun_elevation);
    }

    /// How the sky stands, when it follows its sun.
    pub fn daylight(&self) -> Option<Daylight> {
        let SkySpec::Clouds(c) = self.sky else { return None };
        let a = c.aerial.filter(|a| a.follow > 0.5)?;
        let air = if a.backdrop > 0.5 { 0.0 } else { a.atmosphere };
        Some(Daylight::new(c.sun_elevation, air))
    }

    /// This state as its sky lights it: the colours of the hour, the sun's light where the sun is (a faint moonlight once
    /// it has set), less light from all round at night, and a haze that takes the colour of the horizon.
    pub fn under_the_sky(&self) -> Cow<'_, StageState> {
        let Some(light) = self.daylight() else { return Cow::Borrowed(self) };
        let mut out = self.clone();
        let SkySpec::Clouds(c) = &mut out.sky else { return Cow::Borrowed(self) };
        let (azimuth, elevation) = (c.sun_azimuth, c.sun_elevation);
        c.zenith = light.sky(c.zenith, DUSK_ZENITH, 0.7, NIGHT_ZENITH);
        c.horizon = light.sky(c.horizon, DUSK_HORIZON, 0.85, NIGHT_HORIZON);
        c.ground = blend(NIGHT_GROUND, c.ground, light.day);
        c.sun_color = blend(c.sun_color, DUSK_SUN, light.dusk * light.air * 0.8);
        c.coverage *= light.air;
        c.haze *= light.air;
        // the haze of the ground takes the colour of the hour, and darkens as the air thins (an automatic one already takes
        // the horizon's, until the air thins)
        if let Some(g) = out.ground.as_mut() {
            let set = g.fog.and_then(|f| f.color);
            if set.is_some() || light.air < 1.0 {
                let hour = match set {
                    Some(color) => light.sky(color, DUSK_HORIZON, 0.7, NIGHT_HORIZON),
                    None => light.sky(self.sky.horizon_color(), DUSK_HORIZON, 0.85, NIGHT_HORIZON),
                };
                let mut fog = g.fog.unwrap_or_else(|| FogSpec { start: 5.0f64.max(g.size * 0.45), ..Default::default() });
                fog.color = Some(thinned(light.air, hour));
                g.fog = Some(fog);
            }
        }
        let moon = c.aerial.filter(|a| !a.is_hidden("moon")).map(|a| a.moon).filter(|m| m.shown > 0.5);
        let share = c.aerial.map_or(0.0, |a| a.moon_share(crate::lights::direction_from_angles(c.sun_azimuth, c.sun_elevation)));
        // the setting's night lamps, and what glows with them
        let lamps = match c.aerial.map_or(0, |a| a.lamps.round() as i64) {
            1 => false,
            2 => true,
            _ => elevation < 2.0,
        };
        for l in out.lighting.iter_mut().filter(|l| l.night) {
            l.enabled = lamps;
        }
        for s in &mut out.solids {
            if let Some(glow) = s.night_emissive.filter(|_| lamps) {
                s.emissive = glow;
            }
        }
        // from all round: the blue of the day, little at night, and in space only what the stars and the ground give back
        // at night a moon that is up fills the shadows too, so that a model with the moon behind it stays readable
        let filled = moon.filter(|m| m.elevation > 0.0).map_or(0.0, |m| 1.6 * m.light.clamp(0.0, 1.0) * (0.25 + 0.75 * share));
        let round = (1.0 - light.air) * 0.55 + light.air * (0.45 + 0.55 * light.day + filled * (1.0 - light.day));
        let main = out.main_sun();
        for (i, l) in out.lighting.iter_mut().enumerate() {
            match &mut l.kind {
                LightKind::Ambient => l.intensity *= round,
                LightKind::Hemisphere { ground_color } => {
                    l.intensity *= round;
                    *ground_color = blend(NIGHT_GROUND, *ground_color, light.day.max(1.0 - light.air));
                }
                LightKind::Directional { azimuth: az, elevation: el } if Some(i) == main => {
                    if elevation > 0.0 {
                        (*az, *el) = (azimuth, elevation);
                        l.intensity *= smooth(0.0, 7.0, elevation);
                        l.color = blend(l.color, DUSK_SUN, light.dusk * light.air * 0.7);
                    } else if let Some(m) = moon.filter(|m| m.elevation > 0.0) {
                        // the moon lights the night: more when it is fuller, less as it nears the horizon
                        (*az, *el) = (m.azimuth, m.elevation.max(8.0));
                        let full = 0.25 + 0.75 * share;
                        l.intensity *= 1.5 * m.light.clamp(0.0, 1.0) * full * smooth(0.0, 8.0, -elevation) * smooth(0.0, 10.0, m.elevation);
                        l.color = blend(MOONLIGHT, m.color, 0.3);
                    } else {
                        // no moon up: a faint glimmer, high, on the side the sun was (the model stays readable)
                        (*az, *el) = (azimuth + 30.0, 40.0);
                        l.intensity *= if moon.is_some() { 0.15 } else { 0.45 } * smooth(0.0, 8.0, -elevation);
                        l.color = MOONLIGHT;
                    }
                }
                _ => {}
            }
        }
        Cow::Owned(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jungle(elevation: f64, air: f64) -> StageState {
        let mut s = crate::preset("jungle").unwrap();
        s.add_bodies();
        let SkySpec::Clouds(c) = &mut s.sky else { panic!("a painted sky") };
        c.sun_elevation = elevation;
        let a = c.aerial.as_mut().unwrap();
        (a.follow, a.atmosphere) = (1.0, air);
        s
    }

    fn clouds(s: &StageState) -> crate::sky::CloudSky {
        let SkySpec::Clouds(c) = s.sky else { panic!("a painted sky") };
        c
    }

    fn sun(s: &StageState) -> (f64, f64) {
        let l = s.lighting.iter().find(|l| matches!(l.kind, LightKind::Directional { .. })).unwrap();
        let LightKind::Directional { elevation, .. } = l.kind else { unreachable!() };
        (elevation, l.intensity)
    }

    #[test]
    fn a_moment_moves_the_sun_everywhere_and_goes_with_the_setting() {
        let mut s = crate::preset("jungle").unwrap();
        s.set_moment(Moment::Night);
        assert_eq!(clouds(&s).sun_elevation, -25.0);
        assert_eq!(sun(&s).0, -25.0);
        assert_eq!(s.params.iter().find(|p| p.id == "sun_el").unwrap().current(), -25.0);
        let mut next = crate::preset("desert").unwrap();
        next.carry_sky(&s, crate::preset("jungle").as_ref());
        assert_eq!((clouds(&next).sun_elevation, next.daylight().unwrap().day), (-25.0, 0.0));
        s.set_moment(Moment::Space);
        assert_eq!(s.daylight().unwrap().air, 0.0);
    }

    #[test]
    fn the_circuit_lights_up_after_sunset_and_keeps_its_hour_to_itself() {
        let mut s = crate::preset("racetrack").unwrap();
        let lit = |s: &StageState| s.under_the_sky().lighting.iter().filter(|l| l.night && l.enabled).count();
        assert_eq!(lit(&s), 0);
        let mut next = crate::preset("jungle").unwrap();
        next.carry_sky(&s, crate::preset("racetrack").as_ref());
        assert!(next.daylight().is_none(), "nothing was chosen: nothing goes along");
        s.set_moment(Moment::Night);
        assert!(lit(&s) > 0);
        assert!(s.under_the_sky().solids.iter().any(|x| x.night_emissive.is_some_and(|g| x.emissive == g)));
    }

    #[test]
    fn the_moon_lights_the_night_from_where_it_stands() {
        let mut s = jungle(-30.0, 1.0);
        let SkySpec::Clouds(c) = &mut s.sky else { panic!("a painted sky") };
        let m = &mut c.aerial.as_mut().unwrap().moon;
        (m.shown, m.elevation, m.auto_phase, m.phase, m.light) = (1.0, 50.0, 0.0, 1.0, 0.3);
        let (elevation, full) = sun(&s.under_the_sky());
        assert_eq!(elevation, 50.0);
        let SkySpec::Clouds(c) = &mut s.sky else { panic!("a painted sky") };
        c.aerial.as_mut().unwrap().moon.phase = 0.0;
        assert!(sun(&s.under_the_sky()).1 < full);
        // left to the suns, it is full opposite the sun and new beside it
        let SkySpec::Clouds(c) = &mut s.sky else { panic!("a painted sky") };
        let (azimuth, elevation) = (c.sun_azimuth, c.sun_elevation);
        let a = c.aerial.as_mut().unwrap();
        a.moon.auto_phase = 1.0;
        let sun = crate::lights::direction_from_angles(azimuth, elevation);
        (a.moon.azimuth, a.moon.elevation) = (azimuth + 180.0, -elevation);
        assert!((a.moon_share(sun) - 1.0).abs() < 1e-6);
        (a.moon.azimuth, a.moon.elevation) = (azimuth, elevation);
        assert!(a.moon_share(sun) < 1e-6);
    }

    #[test]
    fn a_sky_that_does_not_follow_its_sun_is_left_alone() {
        let s = crate::preset("jungle").unwrap();
        assert!(matches!(s.under_the_sky(), Cow::Borrowed(_)));
    }

    #[test]
    fn a_high_sun_keeps_the_colours_of_the_scene() {
        let s = jungle(60.0, 1.0);
        let (was, now) = (clouds(&s), clouds(&s.under_the_sky()));
        assert_eq!((now.zenith, now.horizon, now.sun_color), (was.zenith, was.horizon, was.sun_color));
        assert_eq!((now.coverage, now.haze), (was.coverage, was.haze));
    }

    #[test]
    fn the_night_is_dark_and_lit_from_high_enough() {
        let s = jungle(-30.0, 1.0);
        let night = s.under_the_sky();
        assert_eq!(clouds(&night).zenith, NIGHT_ZENITH);
        let (elevation, intensity) = sun(&night);
        assert!(elevation > 20.0 && intensity < sun(&s).1 * 0.5 && intensity > 0.0);
        assert_eq!(night.daylight().unwrap().stars(), 1.0);
    }

    #[test]
    fn without_air_there_are_stars_and_no_cloud_by_day() {
        let s = jungle(40.0, 0.0);
        assert_eq!(s.daylight().unwrap().stars(), 1.0);
        let space = s.under_the_sky();
        assert_eq!((clouds(&space).coverage, clouds(&space).haze), (0.0, 0.0));
        assert!(sun(&space).1 > 0.0);
    }

    #[test]
    fn a_low_sun_is_orange_and_a_set_one_is_not() {
        assert!(Daylight::new(5.0, 1.0).dusk > 0.9);
        assert_eq!(Daylight::new(-20.0, 1.0).dusk, 0.0);
        assert_eq!(Daylight::new(45.0, 1.0).dusk, 0.0);
    }
}
