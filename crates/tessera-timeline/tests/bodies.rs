//! Bodies added over a setting with a ground, and their settings.

use tessera_stage::{preset, SkySpec, StageState, PRESET_NAMES};
use tessera_timeline::set_stage_param;

fn aerial(s: &StageState) -> tessera_stage::AerialSky {
    let SkySpec::Clouds(c) = s.sky else { panic!("a painted sky") };
    c.aerial.expect("bodies")
}

#[test]
fn every_painted_sky_takes_bodies_and_shows_none_until_asked() {
    for name in PRESET_NAMES {
        let mut s = preset(name).unwrap();
        let before = s.clone();
        if !s.add_bodies() {
            assert_eq!(s, before, "{name}");
            continue;
        }
        let ids: std::collections::HashSet<&str> = s.params.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids.len(), s.params.len(), "{name}: an id twice");
        if name != "aerial" {
            assert!(!aerial(&s).has_bodies(), "{name}");
            assert!(s.lighting.iter().all(|l| !(l.id == "sun2" || l.id == "sun3") || !l.enabled), "{name}");
        }
        let again = s.clone();
        s.add_bodies();
        assert_eq!(s, again, "{name}");
    }
}

#[test]
fn bodies_follow_to_another_setting_and_leave_in_order() {
    let mut jungle = preset("jungle").unwrap();
    jungle.add_bodies();
    for (id, v) in [("planet_count", 2.0), ("planet1_size", 30.0), ("planet2_size", 11.0), ("sun_count", 1.0), ("pulsar_on", 1.0)] {
        assert!(set_stage_param(&mut jungle, id, v), "{id}");
    }
    let mut swamp = preset("marecage").unwrap();
    swamp.carry_bodies(&jungle);
    let a = aerial(&swamp);
    assert_eq!((a.planet_count, a.suns, a.planets[0].size), (2.0, 2.0, 30.0));
    assert!(swamp.lighting.iter().any(|l| l.id == "sun2" && l.enabled));
    assert_eq!(a.space.map(|s| s.pulsar.shown), Some(1.0));

    swamp.remove_planet(0);
    assert_eq!((aerial(&swamp).planet_count, aerial(&swamp).planets[0].size), (1.0, 11.0));
    assert_eq!(swamp.params.iter().find(|p| p.id == "planet1_size").map(|p| p.current()), Some(11.0));
    swamp.remove_sun(2);
    assert_eq!(aerial(&swamp).suns, 1.0);
    assert!(swamp.lighting.iter().all(|l| l.id != "sun2" || !l.enabled));
}
