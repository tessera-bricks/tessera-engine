use super::*;
use tessera_stage::{preset, LightKind, ShotCamera, StageState};

/// A bag of numbers: the simplest thing to animate.
#[derive(Default)]
struct Bag(std::collections::BTreeMap<String, f64>);

impl Animatable for Bag {
    fn get(&mut self, path: &str) -> Option<f64> {
        self.0.get(path).copied()
    }
    fn set(&mut self, path: &str, value: f64) -> bool {
        match self.0.get_mut(path) {
            Some(v) => {
                *v = value;
                true
            }
            None => false,
        }
    }
}

fn bag(paths: &[&str]) -> Bag {
    Bag(paths.iter().map(|p| (p.to_string(), 0.0)).collect())
}

#[test]
fn easings_start_at_zero_end_at_one_and_stay_between() {
    for e in Easing::ALL {
        assert_eq!(e.at(0.0), 0.0, "{e:?}");
        assert_eq!(e.at(1.0), 1.0, "{e:?}");
        for k in 0..=20 {
            let v = e.at(k as f64 / 20.0);
            if e.overshoots() {
                assert!((-0.5..=1.8).contains(&v), "{e:?} at {k}: {v}");
            } else {
                assert!((0.0..=1.0).contains(&v), "{e:?} at {k}: {v}");
            }
        }
    }
    assert_eq!(Easing::Linear.at(0.25), 0.25);
    assert_eq!(Easing::Smooth.at(0.5), 0.5);
    assert!(Easing::In.at(0.5) < 0.5 && Easing::Out.at(0.5) > 0.5);
    assert_eq!(Easing::Step.at(0.99), 0.0, "a step holds until the key");
}

#[test]
fn a_track_holds_before_and_after_and_eases_between() {
    let mut tl = Timeline::default();
    tl.set_key("a", 1.0, 10.0, Easing::Linear);
    tl.set_key("a", 3.0, 30.0, Easing::Linear);
    let tr = tl.track("a").unwrap();
    assert_eq!(tr.value_at(0.0), Some(10.0), "before the first key");
    assert_eq!(tr.value_at(2.0), Some(20.0));
    assert_eq!(tr.value_at(9.0), Some(30.0), "after the last key");
    // The easing of the move that *arrives* at a key shapes the segment.
    tl.set_key("a", 3.0, 30.0, Easing::In);
    assert!(tl.track("a").unwrap().value_at(2.0).unwrap() < 20.0);
    assert!(Timeline::default().track("a").is_none());
}

#[test]
fn keys_stay_sorted_replace_at_the_same_time_and_stretch_the_duration() {
    let mut tl = Timeline::default();
    tl.set_key("a", 5.0, 1.0, Easing::Linear);
    tl.set_key("a", 2.0, 2.0, Easing::Linear);
    tl.set_key("a", 5.0, 9.0, Easing::Linear); // replaces
    let times: Vec<f64> = tl.track("a").unwrap().keys.iter().map(|k| k.t).collect();
    assert_eq!(times, [2.0, 5.0]);
    assert_eq!(tl.track("a").unwrap().keys[1].value, 9.0);
    assert_eq!(tl.duration, 10.0);
    tl.set_key("a", 14.0, 0.0, Easing::Linear);
    assert_eq!(tl.duration, 14.0, "a key past the end stretches it");
    assert_eq!(tl.set_duration(3.0), 14.0, "never shorter than the last key");
    assert!(tl.move_key("a", 14.0, 4.0));
    assert_eq!(tl.track("a").unwrap().keys.iter().map(|k| k.t).collect::<Vec<_>>(), [2.0, 4.0, 5.0]);
    assert!(tl.remove_key("a", 4.0) && !tl.remove_key("a", 4.0));
    tl.remove_key("a", 2.0);
    tl.remove_key("a", 5.0);
    assert!(tl.track("a").is_none(), "an empty track goes away");
}

#[test]
fn cuts_choose_the_camera_in_charge() {
    let mut tl = Timeline::default();
    assert_eq!(tl.camera_at(1.0), None);
    tl.set_cut(0.0, "front");
    tl.set_cut(4.0, "side");
    tl.set_cut(4.0, "top"); // replaces
    assert_eq!(tl.camera_at(0.0), Some("front"));
    assert_eq!(tl.camera_at(3.99), Some("front"));
    assert_eq!(tl.camera_at(4.0), Some("top"));
    assert_eq!(tl.camera_at(100.0), Some("top"));
    tl.remove_cut(4.0);
    assert_eq!(tl.camera_at(5.0), Some("front"));
}

#[test]
fn links_make_a_property_follow_another_in_dependency_order() {
    let mut tl = Timeline::default();
    tl.set_key("a", 0.0, 0.0, Easing::Linear);
    tl.set_key("a", 2.0, 10.0, Easing::Linear);
    // c follows b, b follows a: listed in the "wrong" order on purpose.
    tl.link("c", "b", 1.0, 100.0).unwrap();
    tl.link("b", "a", 2.0, 0.0).unwrap();
    let mut s = bag(&["a", "b", "c"]);
    let out = tl.apply(1.0, &mut s);
    assert_eq!(s.0["a"], 5.0);
    assert_eq!(s.0["b"], 10.0);
    assert_eq!(s.0["c"], 110.0, "c saw b's new value");
    assert_eq!(out.written, 3);
    // A cycle is refused, and so is following oneself.
    assert!(tl.link("a", "c", 1.0, 0.0).is_err());
    assert!(tl.link("a", "a", 1.0, 0.0).is_err());
    // A new link on the same property replaces the old one.
    tl.link("c", "a", 1.0, 0.0).unwrap();
    assert_eq!(tl.links.iter().filter(|l| l.dest == "c").count(), 1);
    tl.unlink("c");
    assert!(tl.links.iter().all(|l| l.dest != "c"));
}

#[test]
fn apply_skips_paths_the_scene_does_not_have() {
    let mut tl = Timeline::default();
    tl.set_key("here", 0.0, 7.0, Easing::Linear);
    tl.set_key("gone", 0.0, 1.0, Easing::Linear);
    let mut s = bag(&["here"]);
    let out = tl.apply(0.0, &mut s);
    assert_eq!((s.0["here"], out.written), (7.0, 1));
}

#[test]
fn a_timeline_round_trips_through_json_and_bad_input_is_refused() {
    let mut tl = Timeline::default();
    tl.set_key("lights/key/intensity", 0.0, 1.0, Easing::Smooth);
    tl.set_key("lights/key/intensity", 2.5, 6.0, Easing::InOut);
    tl.set_cut(1.0, "cam1");
    tl.link("lights/fill/intensity", "lights/key/intensity", 0.25, 0.0).unwrap();
    let back = Timeline::from_json(&tl.to_json()).unwrap();
    assert_eq!(back, tl);
    assert!(Timeline::from_json("{").is_err());
    assert!(Timeline::from_json(r#"{"duration":-1,"fps":30,"tracks":[],"cuts":[],"links":[]}"#).is_err());
    assert!(Timeline::from_json(r#"{"duration":5,"fps":0,"tracks":[],"cuts":[],"links":[]}"#).is_err());
    // Keys given out of order are put in order.
    let t = Timeline::from_json(r#"{"duration":5,"fps":30,"tracks":[{"path":"a","keys":[{"t":3,"value":1},{"t":1,"value":2}]}],"cuts":[],"links":[]}"#).unwrap();
    assert_eq!(t.tracks[0].keys[0].t, 1.0);
    assert_eq!(t.tracks[0].keys[0].easing, Easing::Smooth, "easing defaults");
}

#[test]
fn frames_cover_the_duration() {
    let mut tl = Timeline { duration: 2.0, fps: 10.0, ..Default::default() };
    assert_eq!(tl.frame_count(), 21);
    assert_eq!(tl.frame_time(0), 0.0);
    assert!((tl.frame_time(20) - 2.0).abs() < 1e-12);
    assert_eq!(tl.frame_time(999), 2.0);
    tl.fps = 30.0;
    assert_eq!(tl.frame_count(), 61);
}

#[test]
fn a_staged_scene_is_animated_by_path() {
    let mut stage = preset("plateau").unwrap();
    let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
    let mut extras = Extras::default();
    let mut tl = Timeline::default();
    tl.set_key("lights/key/intensity", 0.0, 2.0, Easing::Linear);
    tl.set_key("lights/key/intensity", 4.0, 10.0, Easing::Linear);
    tl.set_key("lights/ring/position/1", 0.0, 1.0, Easing::Linear);
    tl.set_key("lights/ring/position/1", 4.0, 3.0, Easing::Linear);
    tl.set_key("cameras/cam1/fov", 0.0, 30.0, Easing::Linear);
    tl.set_key("cameras/cam1/fov", 4.0, 60.0, Easing::Linear);
    tl.set_key("lights/rim/color/r", 0.0, 255.0, Easing::Linear);
    tl.set_key("lights/rim/color/r", 4.0, 0.0, Easing::Linear);
    tl.set_key("stage/exposure", 0.0, 1.0, Easing::Linear);
    tl.set_key("stage/exposure", 4.0, 2.0, Easing::Linear);
    tl.set_cut(0.0, "cam1");
    let before_rim = stage.lighting.iter().find(|l| l.id == "rim").unwrap().color;
    let out = tl.apply(2.0, &mut SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras });
    assert_eq!(out.written, 5);
    assert_eq!(out.camera.as_deref(), Some("cam1"));
    let light = |id: &str| stage.lighting.iter().find(|l| l.id == id).unwrap().clone();
    assert_eq!(light("key").intensity, 6.0);
    match light("ring").kind {
        LightKind::Ring { position, .. } => assert_eq!(position[1], 2.0),
        _ => panic!("ring"),
    }
    assert_eq!(cams[0].fov, 45.0);
    assert_eq!(stage.exposure, 1.5);
    // Red went from 255 to 0: at the middle it is about half, and green and blue are untouched.
    let rim = light("rim").color;
    assert!(((rim >> 16) & 0xff) as i32 - 128 <= 1);
    assert_eq!(rim & 0xffff, before_rim & 0xffff);
}

#[test]
fn objects_list_what_can_be_animated() {
    let mut stage = preset("plateau").unwrap();
    let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
    let mut extras = Extras::default();
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    let spot = s.paths_of("lights/key");
    assert!(spot.contains(&"lights/key/intensity".to_string()) && spot.contains(&"lights/key/angle".to_string()) && spot.contains(&"lights/key/target/2".to_string()));
    assert!(!spot.contains(&"lights/key/azimuth".to_string()), "a spot has no azimuth");
    let ring = s.paths_of("lights/ring");
    assert!(ring.contains(&"lights/ring/radius".to_string()) && !ring.contains(&"lights/ring/angle".to_string()));
    assert_eq!(s.paths_of("cameras/cam1").len(), 13, "position, target, fov, the orbit, the heading and the aim weight");
    assert!(s.paths_of("lights/nope").is_empty());
    assert_eq!(s.paths_of("stage").len(), 3, "exposure, environment, on/off");
    let solid = s.paths_of("solids/ceiling");
    assert!(solid.contains(&"solids/ceiling/size/0".to_string()) && solid.contains(&"solids/ceiling/emissive".to_string()));
    // Bad indices and unknown objects are not properties.
    assert_eq!(s.get("lights/key/position/3"), None);
    assert!(!s.set("cameras/nope/fov", 1.0));
}

#[test]
fn the_extra_easings_have_their_characters() {
    assert!(Easing::SineInOut.at(0.25) < 0.25 && Easing::SineInOut.at(0.75) > 0.75);
    assert!(Easing::CubicIn.at(0.5) < Easing::In.at(0.5));
    assert!(Easing::CubicOut.at(0.5) > Easing::Out.at(0.5));
    assert!(Easing::ExpoInOut.at(0.1) < 0.01 && Easing::ExpoInOut.at(0.9) > 0.99);
    // Back overshoots 1 then settles; elastic crosses 1 repeatedly; bounce never leaves 0..1.
    assert!((0..=100).any(|k| Easing::BackOut.at(k as f64 / 100.0) > 1.05));
    assert!((0..=100).any(|k| Easing::ElasticOut.at(k as f64 / 100.0) > 1.0) && (0..=100).any(|k| Easing::ElasticOut.at(k as f64 / 100.0) < 1.0 && k > 30));
    assert!((0..=100).all(|k| (0.0..=1.0).contains(&Easing::BounceOut.at(k as f64 / 100.0))));
    assert!((Easing::BounceOut.at(0.5) - 0.765625).abs() < 1e-9);
}

#[test]
fn a_bezier_easing_follows_its_control_points() {
    // (0,0) (0,0) (1,1) (1,1) is a straight line; css ease-in-out is slow at both ends.
    let line = Easing::Bezier { x1: 0.0, y1: 0.0, x2: 1.0, y2: 1.0 };
    for k in 1..10 {
        let s = k as f64 / 10.0;
        assert!((line.at(s) - s).abs() < 1e-6, "{s}");
    }
    let e = Easing::bezier();
    assert!(e.at(0.2) < 0.2 && e.at(0.8) > 0.8 && (e.at(0.5) - 0.5).abs() < 1e-6);
    // A bezier with y past 1 overshoots; x outside 0..1 is clamped rather than breaking the curve.
    assert!(Easing::Bezier { x1: 0.3, y1: 1.6, x2: 0.7, y2: 1.0 }.at(0.4) > 1.0);
    assert!(Easing::Bezier { x1: -3.0, y1: 0.0, x2: 4.0, y2: 1.0 }.at(0.5).is_finite());
    // It survives JSON, and the old string form still reads.
    let mut tl = Timeline::default();
    tl.set_key("a", 0.0, 0.0, Easing::bezier());
    tl.set_key("a", 1.0, 1.0, Easing::Bezier { x1: 0.1, y1: 0.2, x2: 0.3, y2: 0.4 });
    assert_eq!(Timeline::from_json(&tl.to_json()).unwrap(), tl);
    let old = Timeline::from_json(r#"{"duration":5,"fps":30,"tracks":[{"path":"a","keys":[{"t":0,"value":0,"easing":"in_out"}]}],"cuts":[],"links":[]}"#).unwrap();
    assert_eq!(old.tracks[0].keys[0].easing, Easing::InOut);
}

#[test]
fn switches_flip_at_their_key_and_colours_are_channels() {
    let mut stage = preset("plateau").unwrap();
    let mut cams = Vec::new();
    let mut extras = Extras::default();
    let mut tl = Timeline::default();
    // A light on until 2 s, off from then on; a hold means no half-on in between.
    tl.set_key("lights/key/enabled", 0.0, 1.0, Easing::Step);
    tl.set_key("lights/key/enabled", 2.0, 0.0, Easing::Step);
    tl.set_key("stage/enabled", 1.0, 1.0, Easing::Step);
    tl.set_key("stage/enabled", 3.0, 0.0, Easing::Step);
    let on = |stage: &StageState| stage.lighting.iter().find(|l| l.id == "key").unwrap().enabled;
    tl.apply(1.99, &mut SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras });
    assert!(on(&stage) && extras.stage_on);
    tl.apply(2.0, &mut SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras });
    assert!(!on(&stage) && extras.stage_on);
    tl.apply(3.0, &mut SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras });
    assert!(!extras.stage_on);
    // Eased, a switch still ends up 0 or 1 (it flips half way).
    let mut smooth = Timeline::default();
    smooth.set_key("lights/key/enabled", 0.0, 1.0, Easing::Linear);
    smooth.set_key("lights/key/enabled", 2.0, 0.0, Easing::Linear);
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    smooth.apply(0.9, &mut s);
    assert_eq!(s.get("lights/key/enabled"), Some(1.0));
    smooth.apply(1.1, &mut s);
    assert_eq!(s.get("lights/key/enabled"), Some(0.0));
    assert_eq!(PropKind::of("lights/key/enabled"), PropKind::Switch);
    assert_eq!(PropKind::of("ground/color/g"), PropKind::Channel);
    assert_eq!(PropKind::of("lights/key/intensity"), PropKind::Number);
}

#[test]
fn the_model_the_view_and_the_setting_are_animated_by_path_too() {
    let mut stage = preset("desert").unwrap();
    let mut cams = Vec::new();
    let mut extras = Extras::default();
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    for (path, v) in [
        ("model/position/1", 0.5),
        ("model/rotation/1", 90.0),
        ("model/scale", 2.0),
        ("model/step", 4.0),
        ("view/yaw", 30.0),
        ("view/distance", 800.0),
        ("sky/coverage", 0.9),
        ("sky/zenith/b", 10.0),
        ("ground/reflection", 0.4),
        ("ground/color/r", 200.0),
        ("stage/environment", 1.2),
    ] {
        assert!(s.set(path, v), "{path}");
        assert_eq!(s.get(path), Some(v), "{path}");
    }
    assert_eq!(extras.model.rotation, [0.0, 90.0, 0.0]);
    assert!(!extras.model.is_identity());
    assert_eq!(extras.view.yaw, 30.0);
    // The desert has no platform, walls or lamps; a film stage has.
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert!(s.paths_of("platform").is_empty() && s.paths_of("walls/none").is_empty());
    let objects = s.objects();
    for o in ["model", "view", "stage", "sky", "ground"] {
        assert!(objects.contains(&o.to_string()), "{o} in {objects:?}");
    }
    let mut film = preset("plateau").unwrap();
    let mut s = SceneProps { stage: &mut film, cameras: &mut cams, extras: &mut extras };
    assert!(s.set("platform/height", 0.3) && s.set("platform/top_color/g", 99.0));
    let objects = s.objects();
    assert!(objects.contains(&"platform".to_string()) && objects.contains(&"lights/ring".to_string()) && objects.contains(&"solids/ceiling".to_string()));
    assert!(!objects.iter().any(|o| o.ends_with("-lamp") || o.ends_with("-rod")), "lamps follow their light: they are not objects of their own");
    // A sky that is not a cloud sky has no cloud properties.
    let mut flat = preset("plateau").unwrap();
    let mut s = SceneProps { stage: &mut flat, cameras: &mut cams, extras: &mut extras };
    assert!(!s.set("sky/coverage", 1.0));
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[test]
fn orbit_properties_read_and_write_a_position_as_a_turn_about_the_target() {
    let mut stage = preset("plateau").unwrap();
    let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
    cams[0].position = [3.0, 0.0, 4.0];
    cams[0].target = [1.0, 0.5, 0.0];
    let mut extras = Extras::default();
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    // From (3,0,4) about (1,0.5,0): d = (2,-0.5,4).
    let d = (4.0f64 + 0.25 + 16.0).sqrt();
    assert!((s.get("cameras/cam1/orbit/distance").unwrap() - d).abs() < 1e-9);
    assert!((s.get("cameras/cam1/orbit/yaw").unwrap() - 2f64.atan2(4.0).to_degrees()).abs() < 1e-9);
    assert!((s.get("cameras/cam1/orbit/pitch").unwrap() - (-0.5 / d).asin().to_degrees()).abs() < 1e-9);
    // Writing the same numbers back changes nothing; writing a yaw keeps distance, height, target.
    let (y, p, dd) = (s.get("cameras/cam1/orbit/yaw").unwrap(), s.get("cameras/cam1/orbit/pitch").unwrap(), s.get("cameras/cam1/orbit/distance").unwrap());
    s.set("cameras/cam1/orbit/yaw", y);
    s.set("cameras/cam1/orbit/pitch", p);
    s.set("cameras/cam1/orbit/distance", dd);
    assert!(dist(cams[0].position, [3.0, 0.0, 4.0]) < 1e-9);
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    s.set("cameras/cam1/orbit/yaw", 90.0 + 3.0 * 360.0);
    let c = &cams[0];
    assert!((dist(c.position, c.target) - d).abs() < 1e-9, "distance kept");
    assert!((c.position[1] - (0.5 - 0.5)).abs() < 1e-9, "height kept");
    assert!(c.position[0] > c.target[0] && (c.position[2] - c.target[2]).abs() < 1e-9, "yaw 90 is on the +X side, whatever the extra turns");
    assert_eq!(c.target, [1.0, 0.5, 0.0]);
}

#[test]
fn two_full_turns_of_a_camera_go_round_the_model_and_come_back() {
    let mut stage = preset("plateau").unwrap();
    let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
    cams[0].position = [0.0, 1.0, 3.0];
    cams[0].target = [0.0; 3];
    let mut extras = Extras::default();
    let mut tl = Timeline::default();
    let start = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras }.get("cameras/cam1/orbit/yaw").unwrap();
    tl.spin("cameras/cam1/orbit/yaw", start, 2.0, 0.0, 8.0).unwrap();
    assert_eq!(tl.track("cameras/cam1/orbit/yaw").unwrap().keys.last().unwrap().value, 720.0);
    let radius = dist(cams[0].position, cams[0].target);
    let mut seen = Vec::new();
    for k in 0..=8 {
        tl.apply(k as f64, &mut SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras });
        assert!((dist(cams[0].position, cams[0].target) - radius).abs() < 1e-9, "stays on its circle at {k} s");
        assert!((cams[0].position[1] - 1.0).abs() < 1e-9, "stays at its height");
        seen.push(cams[0].position);
    }
    // A quarter turn per second at 2 turns over 8 s = 90 deg a second: back at the start every 4 s.
    assert!(dist(seen[0], seen[4]) < 1e-9 && dist(seen[0], seen[8]) < 1e-9);
    assert!(dist(seen[0], seen[2]) > 2.0 * 3.0 * 0.9, "half a turn away at 2 s");
    assert!(dist(seen[0], seen[1]) > 1.0 && dist(seen[1], seen[2]) > 1.0);
    // A straight keyed position between the same two framings would not turn at all.
    let mut line = Timeline::default();
    line.set_key("cameras/cam1/position/2", 0.0, 3.0, Easing::Linear);
    line.set_key("cameras/cam1/position/2", 8.0, 3.0, Easing::Linear);
    line.apply(2.0, &mut SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras });
    assert!(cams[0].position[0].abs() < 1e-9, "a straight line does not go round");
}

#[test]
fn turns_may_be_fractional_negative_and_a_light_orbits_its_target_or_the_centre() {
    let mut tl = Timeline::default();
    tl.spin("a", 10.0, -0.5, 1.0, 3.0).unwrap();
    let k = &tl.track("a").unwrap().keys;
    assert_eq!((k[0].t, k[0].value, k[1].t, k[1].value), (1.0, 10.0, 3.0, -170.0));
    assert!(k.iter().all(|k| k.easing == Easing::Linear));
    assert!(tl.spin("a", 0.0, 1.0, 3.0, 3.0).is_err(), "ends after it starts");
    assert!(tl.spin("a", 0.0, 0.0, 0.0, 1.0).is_err());
    assert!(tl.spin("a", f64::NAN, 1.0, 0.0, 1.0).is_err());
    let mut stage = preset("plateau").unwrap();
    let mut cams = Vec::new();
    let mut extras = Extras::default();
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    // The key light is a spot: it turns about its target; a lamp following it comes along.
    assert!(s.paths_of("lights/key").contains(&"lights/key/orbit/yaw".to_string()));
    let before = s.get("lights/key/orbit/distance").unwrap();
    assert!(s.set("lights/key/orbit/yaw", 200.0));
    assert!((s.get("lights/key/orbit/distance").unwrap() - before).abs() < 1e-9);
    // Ambient has no position, so no orbit.
    assert!(!s.set("lights/ambient/orbit/yaw", 1.0));
    assert!(s.paths_of("cameras/none").is_empty());
}



#[test]
fn a_cameras_depth_of_field_is_animatable_only_while_it_has_one() {
    let mut stage = preset("plateau").unwrap();
    let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
    let mut extras = Extras::default();
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert_eq!(s.paths_of("cameras/cam1").len(), 13, "infinite depth: nothing to animate");
    assert!(s.get("cameras/cam1/dof/focus").is_none());
    s.cameras[0].dof = Some(Default::default());
    let paths = s.paths_of("cameras/cam1");
    assert!(paths.contains(&"cameras/cam1/dof/focus".to_string()) && paths.contains(&"cameras/cam1/dof/aperture".to_string()));
    // a rack focus: from 60 % to 140 % of the distance over 4 s
    let mut tl = Timeline::default();
    tl.set_key("cameras/cam1/dof/focus", 0.0, 0.6, Easing::Linear);
    tl.set_key("cameras/cam1/dof/focus", 4.0, 1.4, Easing::Linear);
    tl.apply(2.0, &mut s);
    assert!((s.cameras[0].dof.unwrap().focus - 1.0).abs() < 1e-9, "half way");
    s.cameras[0].dof = None;
    let out = tl.apply(3.0, &mut s);
    assert!(s.cameras[0].dof.is_none(), "turned off: the track does not turn it back on ({out:?})");
}


#[test]
fn a_formula_drives_a_parameter_from_the_time_and_from_other_parameters() {
    let mut stage = preset("plateau").unwrap();
    let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
    let mut extras = Extras::default();
    let mut tl = Timeline::default();
    tl.set_formula("cameras/cam1/fov", "35 + 10 * sin(t)").unwrap();
    {
        let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
        let out = tl.apply(1.0, &mut s);
        assert!(out.errors.is_empty(), "{:?}", out.errors);
        assert!((s.get("cameras/cam1/fov").unwrap() - (35.0 + 10.0 * 1f64.sin())).abs() < 1e-9);
    }
    // a link written as a formula: the camera's target x follows the model's x
    tl.set_formula("cameras/cam1/target/0", "get(\"model/position/0\") * 2").unwrap();
    tl.set_key("model/position/0", 0.0, 0.0, Easing::Linear);
    tl.set_key("model/position/0", 4.0, 8.0, Easing::Linear);
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    tl.apply(2.0, &mut s);
    assert!((s.get("cameras/cam1/target/0").unwrap() - 8.0).abs() < 1e-9, "the model is at 4, twice that");
}

#[test]
fn formulas_are_settled_in_dependency_order_and_loops_are_refused() {
    let mut stage = preset("plateau").unwrap();
    let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
    let mut extras = Extras::default();
    let mut tl = Timeline::default();
    // listed in the wrong order on purpose: target/1 reads target/0 which reads t
    tl.set_formula("cameras/cam1/target/1", "get(\"cameras/cam1/target/0\") + 1").unwrap();
    tl.set_formula("cameras/cam1/target/0", "t * 3").unwrap();
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    let out = tl.apply(2.0, &mut s);
    assert!(out.errors.is_empty());
    assert_eq!(s.get("cameras/cam1/target/1"), Some(7.0));
    // a loop and a self-reference are refused when typed
    assert!(tl.set_formula("cameras/cam1/target/0", "get(\"cameras/cam1/target/1\")").unwrap_err().contains("itself"));
    assert!(tl.set_formula("cameras/cam1/target/0", "get(\"cameras/cam1/target/0\") + 1").unwrap_err().contains("itself"));
    assert_eq!(tl.formula_of("cameras/cam1/target/0"), Some("t * 3"), "the refused text did not replace it");
    // an empty text removes the formula
    tl.set_formula("cameras/cam1/target/0", "  ").unwrap();
    assert!(tl.formula_of("cameras/cam1/target/0").is_none());
}

#[test]
fn a_formula_that_cannot_be_computed_leaves_the_parameter_and_says_why() {
    let mut stage = preset("plateau").unwrap();
    let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
    let mut extras = Extras::default();
    let mut tl = Timeline::default();
    tl.formulas.push(Formula { dest: "cameras/cam1/fov".into(), source: "get(\"nope\")".into() });
    tl.formulas.push(Formula { dest: "cameras/cam1/target/0".into(), source: "1 +".into() });
    tl.formulas.push(Formula { dest: "cameras/none/fov".into(), source: "t".into() });
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    let before = s.get("cameras/cam1/fov");
    let out = tl.apply(1.0, &mut s);
    assert_eq!(out.errors.len(), 3, "{:?}", out.errors);
    assert_eq!(s.get("cameras/cam1/fov"), before, "an error leaves the value alone");
    // and the timeline survives a round trip through JSON, formulas included
    let again = Timeline::from_json(&tl.to_json()).unwrap();
    assert_eq!(again.formulas, tl.formulas);
    // older files have no formulas
    let old = Timeline::from_json("{\"duration\": 5.0, \"fps\": 30.0, \"tracks\": [], \"cuts\": [], \"links\": []}").unwrap();
    assert!(old.formulas.is_empty());
}


#[test]
fn a_muted_object_is_left_alone_by_tracks_and_formulas() {
    let mut stage = preset("plateau").unwrap();
    let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
    let mut extras = Extras::default();
    let mut tl = Timeline::default();
    tl.set_key("cameras/cam1/fov", 0.0, 20.0, Easing::Linear);
    tl.set_formula("cameras/cam1/target/0", "t * 3").unwrap();
    tl.set_key("model/position/0", 0.0, 7.0, Easing::Linear);
    tl.muted.push("cameras/cam1".into());
    assert!(tl.is_muted("cameras/cam1/fov") && !tl.is_muted("cameras/cam10/fov") && !tl.is_muted("model/position/0"));
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    let fov = s.get("cameras/cam1/fov").unwrap();
    tl.apply(2.0, &mut s);
    assert_eq!(s.get("cameras/cam1/fov"), Some(fov), "muted: the track does not apply");
    assert_eq!(s.get("cameras/cam1/target/0"), Some(0.0), "muted: the formula does not apply");
    assert_eq!(s.get("model/position/0"), Some(7.0), "another object still plays");
    tl.muted.clear();
    tl.apply(2.0, &mut s);
    assert_eq!(s.get("cameras/cam1/fov"), Some(20.0));
}

/// EffectCraft's keyframe evaluation gives the same numbers as our own CSS-style Bézier.
#[test]
fn effectcraft_bezier_matches_our_curve() {
    for &(x1, y1, x2, y2) in &[(0.42, 0.0, 0.58, 1.0), (0.25, 0.1, 0.25, 1.0), (0.3, -0.4, 0.7, 1.4), (0.1, 0.9, 0.9, 0.1)] {
        let easing = Easing::Bezier { x1, y1, x2, y2 };
        let (a, b) = (Key { t: 1.0, value: 10.0, easing: Easing::Linear }, Key { t: 3.5, value: -30.0, easing });
        for i in 1..50 {
            let t = 1.0 + 2.5 * i as f64 / 50.0;
            let ours = a.value + (b.value - a.value) * easing.at((t - a.t) / (b.t - a.t));
            let theirs = ec::segment_value(&a, &b, t).expect("bezier is expressible");
            assert!((ours - theirs).abs() < 1e-3, "{easing:?} at t={t}: ours {ours}, effectcraft {theirs}");
        }
    }
}

#[test]
fn effectcraft_linear_and_unsupported_easings() {
    let a = Key { t: 0.0, value: 0.0, easing: Easing::Linear };
    let lin = Key { t: 2.0, value: 8.0, easing: Easing::Linear };
    assert!((ec::segment_value(&a, &lin, 0.5).unwrap() - 2.0).abs() < 1e-9);
    // Named easings stay with our own curve.
    assert!(ec::segment_value(&a, &Key { easing: Easing::BounceOut, ..lin }, 0.5).is_none());
    // A handle at x = 0 has no finite speed: ours.
    assert!(ec::segment_value(&a, &Key { easing: Easing::Bezier { x1: 0.0, y1: 0.5, x2: 0.5, y2: 1.0 }, ..lin }, 0.5).is_none());
}

/// Smoothstep is the Bézier (1/3, 0) (2/3, 1): a scene can carry it as a Bézier, move for move.
#[test]
fn smooth_is_the_third_bezier() {
    let b = Easing::Bezier { x1: 1.0 / 3.0, y1: 0.0, x2: 2.0 / 3.0, y2: 1.0 };
    for i in 0..=100 {
        let s = i as f64 / 100.0;
        assert!((Easing::Smooth.at(s) - b.at(s)).abs() < 1e-9, "s={s}");
    }
}

#[test]
#[ignore]
fn bench_value_at() {
    let mk = |e| Track { path: "x".into(), keys: vec![Key { t: 0.0, value: 0.0, easing: Easing::Linear }, Key { t: 4.0, value: 10.0, easing: e }] };
    let bez = Easing::Bezier { x1: 1.0 / 3.0, y1: 0.0, x2: 2.0 / 3.0, y2: 1.0 };
    for (name, tr) in [("smooth (ours)", mk(Easing::Smooth)), ("bezier (via effectcraft)", mk(bez))] {
        let t0 = std::time::Instant::now();
        let mut acc = 0.0;
        for i in 0..1_000_000 {
            acc += tr.value_at(0.001 + 3.998 * (i % 1000) as f64 / 1000.0).unwrap_or(0.0);
        }
        println!("{name}: {:.0} ns/call ({acc:.0})", t0.elapsed().as_nanos() as f64 / 1e6);
    }
}

#[test]
fn the_assembly_is_an_attribute_of_the_model_and_the_default_changes_nothing() {
    let mut stage = preset("desert").unwrap();
    let mut cams = Vec::new();
    let mut extras = Extras::default();
    assert!(extras.model.assembly.is_identity());
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    for (path, v) in [("model/assembly/progress", 0.25), ("model/assembly/spread", 0.8), ("model/assembly/distance", 3.0), ("model/assembly/stagger", 0.5), ("model/assembly/spin", 360.0), ("model/assembly/mode", 1.0), ("model/assembly/scatter", 2.0), ("model/assembly/order", 1.0), ("model/assembly/unit", 2.0)] {
        assert!(s.set(path, v), "{path}");
        assert_eq!(s.get(path), Some(v), "{path}");
    }
    // listed with the model's other properties, not as an object of their own
    let paths = s.paths_of("model");
    assert!(paths.contains(&"model/assembly/progress".to_string()) && paths.contains(&"model/position/0".to_string()), "{paths:?}");
    assert!(!s.objects().contains(&"assembly".to_string()));
    // the old top-level paths and the explosion number are gone
    assert!(!s.set("assembly/progress", 0.5) && !s.set("model/assembly/explode", 1.0));
    assert!(!extras.model.assembly.is_identity());
    // placing the model is not changed by its assembly
    assert!(extras.model.is_identity());
    // keyed like any property: parts fly in over two seconds
    let mut tl = Timeline::default();
    tl.set_key("model/assembly/progress", 0.0, 0.0, Easing::Linear);
    tl.set_key("model/assembly/progress", 2.0, 1.0, Easing::Linear);
    let mut extras = Extras::default();
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    tl.apply(1.0, &mut s);
    assert_eq!(s.get("model/assembly/progress"), Some(0.5));
    let json = tl.to_json();
    assert_eq!(Timeline::from_json(&json).unwrap().tracks.len(), 1);
}

#[test]
fn the_kinds_of_assembly_are_choices_held_between_keys() {
    assert_eq!(PropKind::of("model/assembly/scatter"), PropKind::Choice);
    assert_eq!(PropKind::options("model/assembly/scatter"), Some(3));
    assert_eq!(PropKind::options("model/assembly/mode"), Some(2));
    assert_eq!(PropKind::options("model/assembly/unit"), Some(3));
    assert_eq!(PropKind::options("model/assembly/progress"), None);
    assert_eq!(PropKind::of("model/assembly/progress"), PropKind::Number);
    // a sky assembly, then an exploded one: the choice flips at the key
    let mut stage = preset("desert").unwrap();
    let mut cams = Vec::new();
    let mut extras = Extras::default();
    let mut tl = Timeline::default();
    tl.set_key("model/assembly/scatter", 0.0, 1.0, Easing::Step);
    tl.set_key("model/assembly/scatter", 4.0, 0.0, Easing::Step);
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    tl.apply(2.0, &mut s);
    assert_eq!(s.get("model/assembly/scatter"), Some(1.0));
    tl.apply(4.5, &mut s);
    assert_eq!(s.get("model/assembly/scatter"), Some(0.0));
}

/// A closed room that offers its own ceiling height: one parameter drives every wall, the ceiling
/// slab and the lamp (at 90% of the height).
fn room() -> StageState {
    use tessera_stage::{ParamSpec, ParamTarget, SolidShape, SolidSpec, WallSpec};
    let mut s = preset("studio").unwrap();
    s.walls = vec![
        WallSpec { id: "w1".into(), angle: 0.0, height: 3.0, ..WallSpec::default() },
        WallSpec { id: "w2".into(), angle: 270.0, height: 3.0, ..WallSpec::default() },
    ];
    let mut ceiling = SolidSpec::new("plafond", SolidShape::Box);
    ceiling.position = [0.0, 3.0, 0.0];
    s.solids = vec![ceiling, SolidSpec::new("meuble", SolidShape::Cone)];
    s.lighting.push(tessera_stage::LightSpec::new("lampe", LightKind::Point { position: [0.0, 2.7, 0.0] }));
    s.params = vec![ParamSpec {
        id: "ceiling".into(),
        label: "Ceiling height".into(),
        min: 2.0,
        max: 6.0,
        default: 3.0,
        targets: vec![
            ParamTarget::new("walls/*/height"),
            ParamTarget::new("solids/plafond/position/1"),
            ParamTarget { path: "lights/lampe/position/1".into(), scale: 0.9, offset: 0.0 },
        ],
        ..ParamSpec::default()
    }];
    s
}

#[test]
fn a_param_writes_its_targets_wildcards_scale_and_offset_included() {
    let mut stage = room();
    let (mut cams, mut extras) = (Vec::new(), Extras::default());
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert_eq!(s.get("params/ceiling"), Some(3.0), "an untouched param reads its default");
    assert!(s.set("params/ceiling", 5.0));
    assert_eq!(s.get("params/ceiling"), Some(5.0));
    assert_eq!(s.get("walls/w1/height"), Some(5.0));
    assert_eq!(s.get("walls/w2/height"), Some(5.0));
    assert_eq!(s.get("solids/plafond/position/1"), Some(5.0));
    assert_eq!(s.get("solids/meuble/position/1"), Some(0.0), "only what is targeted moves");
    assert!(s.get("lights/lampe/position/1").is_some_and(|y| (y - 4.5).abs() < 1e-9), "scale 0.9 of 5");
    assert!(!s.set("params/nothing", 1.0));
    assert_eq!(s.get("params/nothing"), None);
}

#[test]
fn a_param_can_be_keyed_like_any_property() {
    let mut stage = room();
    let (mut cams, mut extras) = (Vec::new(), Extras::default());
    let mut tl = Timeline::default();
    tl.set_key("params/ceiling", 0.0, 3.0, Easing::Linear);
    tl.set_key("params/ceiling", 2.0, 5.0, Easing::Linear);
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    tl.apply(1.0, &mut s);
    assert_eq!(s.get("walls/w1/height"), Some(4.0), "half way, the walls follow");
    assert_eq!(s.get("solids/plafond/position/1"), Some(4.0));
    assert!(s.objects().contains(&"params".to_string()));
    assert_eq!(s.paths_of("params"), vec!["params/ceiling".to_string()]);
}

#[test]
fn applying_params_brings_the_targets_back_in_line_and_params_never_loop() {
    let mut stage = room();
    stage.params[0].default = 4.0;
    stage.params[0].targets.push(tessera_stage::ParamTarget::new("params/ceiling"));
    let (mut cams, mut extras) = (Vec::new(), Extras::default());
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    s.apply_params();
    assert_eq!(s.get("walls/w2/height"), Some(4.0));
    assert_eq!(s.get("solids/plafond/position/1"), Some(4.0));
}

#[test]
fn the_fog_and_the_mountains_of_a_ground_are_properties() {
    use tessera_stage::{CanyonStyle, TerrainStyle};
    let mut stage = preset("desert").unwrap();
    let g = stage.ground.as_mut().unwrap();
    g.horizon = true;
    g.fog = None; // the defaults (the desert's own fog is set in its scene)
    g.style = Some(TerrainStyle::Canyon(CanyonStyle::default()));
    let (mut cams, mut extras) = (Vec::new(), Extras::default());
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert_eq!(s.get("ground/fog/start"), Some(5.0));
    assert!(s.set("ground/fog/density", 0.4) && s.set("ground/style/depth", 20.0) && s.set("ground/style/roughness", 2.5));
    assert_eq!(s.get("ground/fog/density"), Some(0.4));
    assert_eq!(s.get("ground/style/depth"), Some(20.0));
    // Without a horizon there is no fog to animate, and without a style no mountains.
    let mut flat = preset("studio").unwrap();
    let mut s = SceneProps { stage: &mut flat, cameras: &mut cams, extras: &mut extras };
    assert_eq!(s.get("ground/fog/density"), None);
    assert_eq!(s.get("ground/style/depth"), None);
}

#[test]
fn a_panel_with_only_the_staging_sets_a_param_and_targets_outside_the_setting_are_ignored() {
    let mut stage = room();
    stage.params[0].targets.push(tessera_stage::ParamTarget::new("model/scale"));
    stage.params[0].targets.push(tessera_stage::ParamTarget::new("cameras/*/fov"));
    assert!(set_stage_param(&mut stage, "ceiling", 4.5));
    assert_eq!(stage.params[0].current(), 4.5);
    assert_eq!(stage.walls[0].height, 4.5);
    assert_eq!(stage.solids[0].position[1], 4.5);
    assert!(!set_stage_param(&mut stage, "unknown", 1.0));
    // the timeline sees the same thing: the model is not touched by the param
    let (mut cams, mut extras) = (Vec::new(), Extras::default());
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    s.set("params/ceiling", 2.5);
    assert_eq!(extras.model.scale, 1.0);
}

#[test]
fn a_param_can_be_shown_only_while_another_has_certain_values() {
    use tessera_stage::{is_visible, ParamSpec, ShowWhen};
    let mut stage = room();
    stage.params.push(ParamSpec { id: "shape".into(), options: vec!["a".into(), "b".into(), "c".into()], ..ParamSpec::default() });
    stage.params.push(ParamSpec { id: "opening".into(), show_when: Some(ShowWhen { param: "shape".into(), any_of: vec![2.0] }), ..ParamSpec::default() });
    stage.params.push(ParamSpec { id: "orphan".into(), show_when: Some(ShowWhen { param: "nothing".into(), any_of: vec![1.0] }), ..ParamSpec::default() });
    let visible = |s: &StageState, id: &str| is_visible(&s.params, s.params.iter().find(|p| p.id == id).unwrap());
    assert!(!visible(&stage, "opening"), "hidden while the shape is the first option");
    assert!(visible(&stage, "orphan"), "a condition on a missing param never hides");
    assert!(visible(&stage, "ceiling"));
    let (mut cams, mut extras) = (Vec::new(), Extras::default());
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert!(!s.paths_of("params").contains(&"params/opening".to_string()));
    s.set("params/shape", 2.0);
    assert!(s.paths_of("params").contains(&"params/opening".to_string()), "shown once the shape is the third");
    s.set("params/shape", 1.0);
    assert!(!s.paths_of("params").contains(&"params/opening".to_string()));
}

#[test]
fn the_water_of_a_ground_is_animated_by_path_and_only_when_it_has_any() {
    use tessera_stage::WaterSpec;
    let mut stage = preset("desert").unwrap();
    let (mut cams, mut extras) = (Vec::new(), Extras::default());
    assert_eq!(SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras }.get("ground/water/level"), None, "dry ground: nothing to animate");
    stage.ground.as_mut().unwrap().water = Some(WaterSpec::default());
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert_eq!(s.get("ground/water/level"), Some(0.03));
    assert!(s.set("ground/water/level", 0.2) && s.set("ground/water/color/g", 200.0));
    assert_eq!(s.get("ground/water/level"), Some(0.2));
    assert_eq!(s.get("ground/water/color/g"), Some(200.0));
}

#[test]
fn a_waterfall_is_animated_by_path_and_listed_as_an_object() {
    use tessera_stage::WaterfallSpec;
    let mut stage = preset("desert").unwrap();
    stage.waterfalls.push(WaterfallSpec { id: "chute".into(), ..WaterfallSpec::default() });
    let (mut cams, mut extras) = (Vec::new(), Extras::default());
    let mut tl = Timeline::default();
    tl.set_key("waterfalls/chute/flow", 0.0, 0.0, Easing::Linear);
    tl.set_key("waterfalls/chute/flow", 2.0, 8.0, Easing::Linear);
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert!(s.objects().contains(&"waterfalls/chute".to_string()));
    let paths = s.paths_of("waterfalls/chute");
    for p in ["enabled", "angle", "top", "width", "foam", "flow", "pool"] {
        assert!(paths.contains(&format!("waterfalls/chute/{p}")), "{p} is animatable: {paths:?}");
    }
    tl.apply(1.0, &mut s);
    assert_eq!(s.get("waterfalls/chute/flow"), Some(4.0), "the water runs when keyed");
    assert_eq!(PropKind::of("waterfalls/chute/enabled"), PropKind::Switch);
    assert_eq!(s.get("waterfalls/nothing/flow"), None);
}

#[test]
fn the_trail_and_the_density_of_a_group_of_props_are_animated_by_path() {
    use tessera_stage::{ScatterKind, ScatterSpec, TrailSpec};
    let mut stage = preset("desert").unwrap();
    stage.ground.as_mut().unwrap().trail = Some(TrailSpec::default());
    stage.scatter.clear(); // the desert's own groups are not the subject here
    stage.scatter.push(ScatterSpec { id: "bushes".into(), kind: ScatterKind::Bush, count: 40, ..ScatterSpec::default() });
    stage.scatter.push(ScatterSpec { kind: ScatterKind::Tree, count: 5, ..ScatterSpec::default() }); // no id: not animatable
    let (mut cams, mut extras) = (Vec::new(), Extras::default());
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert!(s.objects().contains(&"scatter/bushes".to_string()));
    assert_eq!(s.objects().iter().filter(|o| o.starts_with("scatter/")).count(), 1, "only groups with an id");
    assert_eq!(s.get("scatter/bushes/count"), Some(40.0));
    assert!(s.set("scatter/bushes/count", 99.6) && s.set("scatter/bushes/max_radius", 30.0));
    assert_eq!(s.get("scatter/bushes/count"), Some(100.0), "a count is a whole number");
    assert!(s.set("scatter/bushes/count", -5.0));
    assert_eq!(s.get("scatter/bushes/count"), Some(0.0), "never negative");
    for p in ["enabled", "angle", "length", "width", "meander", "wave", "clear"] {
        assert!(s.get(&format!("ground/trail/{p}")).is_some(), "{p} is a property of the trail");
    }
    assert!(s.set("ground/trail/meander", 7.0));
    assert_eq!(s.get("ground/trail/meander"), Some(7.0));
    assert_eq!(s.get("scatter/nothing/count"), None);
}

#[test]
fn a_param_target_can_name_a_group_of_ids_by_prefix() {
    use tessera_stage::{ParamSpec, ParamTarget, SolidShape, SolidSpec};
    let mut stage = preset("studio").unwrap();
    for id in ["plafond-0", "plafond-1", "plafond-2", "mur-0"] {
        stage.solids.push(SolidSpec::new(id, SolidShape::Box));
    }
    stage.params = vec![ParamSpec {
        id: "h".into(),
        default: 3.0,
        targets: vec![ParamTarget::new("solids/plafond*/position/1"), ParamTarget { path: "solids/mur*/size/1".into(), scale: 0.5, offset: 1.0 }],
        ..ParamSpec::default()
    }];
    let (mut cams, mut extras) = (Vec::new(), Extras::default());
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert!(s.set("params/h", 5.0));
    for id in ["plafond-0", "plafond-1", "plafond-2"] {
        assert_eq!(s.get(&format!("solids/{id}/position/1")), Some(5.0), "{id} follows");
    }
    assert_eq!(s.get("solids/mur-0/position/1"), Some(0.0), "a name that does not start with the prefix is left alone");
    assert_eq!(s.get("solids/mur-0/size/1"), Some(3.5), "scale and offset work on a group too");
}

#[test]
fn switching_a_camera_to_orbit_keeps_its_positions_at_the_keys_and_plays_one_family() {
    let mut stage = preset("plateau").unwrap();
    let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
    cams[0].target = [0.0; 3];
    cams[0].position = [0.0, 0.0, 4.0];
    let mut extras = Extras::default();
    let mut tl = Timeline::default();
    tl.set_key("cameras/cam1/position/0", 0.0, 0.0, Easing::Smooth);
    tl.set_key("cameras/cam1/position/1", 0.0, 0.0, Easing::Smooth);
    tl.set_key("cameras/cam1/position/2", 0.0, 4.0, Easing::Smooth);
    tl.set_key("cameras/cam1/position/0", 2.0, 4.0, Easing::Smooth);
    tl.set_key("cameras/cam1/position/1", 2.0, 0.0, Easing::Smooth);
    tl.set_key("cameras/cam1/position/2", 2.0, 0.0, Easing::Smooth);
    assert!(!tl.is_orbit("cameras/cam1"));
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert!(tl.set_orbit_mode("cameras/cam1", true, &mut s));
    assert!(tl.is_orbit("cameras/cam1") && tl.track("cameras/cam1/position/0").is_none());
    assert_eq!(tl.track("cameras/cam1/orbit/yaw").unwrap().keys.len(), 2);
    // the camera is at the same place at the keys, and the position keys no longer play
    for (t, want) in [(0.0, [0.0, 0.0, 4.0]), (2.0, [4.0, 0.0, 0.0])] {
        let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
        tl.apply(t, &mut s);
        assert!(dist(cams[0].position, want) < 1e-9, "{t}: {:?}", cams[0].position);
    }
    // and back
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert!(tl.set_orbit_mode("cameras/cam1", false, &mut s));
    assert!(tl.track("cameras/cam1/orbit/yaw").is_none() && tl.track("cameras/cam1/position/0").unwrap().keys.len() == 2);
    assert!(tl.is_inactive_motion("cameras/cam1/orbit/yaw") && !tl.is_inactive_motion("cameras/cam1/position/0"));
}

#[test]
fn an_old_timeline_with_only_orbit_keys_is_in_orbit_mode() {
    let mut tl = Timeline::default();
    tl.set_key("cameras/c/orbit/yaw", 0.0, 0.0, Easing::Smooth);
    assert!(tl.is_orbit("cameras/c"));
    tl.set_key("cameras/c/position/0", 0.0, 0.0, Easing::Smooth);
    assert!(!tl.is_orbit("cameras/c"));
}

#[test]
fn a_bounded_property_is_clamped_in_its_keys_and_in_the_scene() {
    let mut stage = preset("plateau").unwrap();
    let mut cams: Vec<ShotCamera> = Vec::new();
    let mut extras = Extras::default();
    let mut tl = Timeline::default();
    tl.set_key("model/assembly/progress", 1.0, 3.5, Easing::Linear);
    tl.set_key("model/assembly/progress", 2.0, -2.0, Easing::Linear);
    let keys: Vec<f64> = tl.track("model/assembly/progress").unwrap().keys.iter().map(|k| k.value).collect();
    assert_eq!(keys, vec![1.0, 0.0], "keys stay in 0..1");
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert!(s.set("model/assembly/progress", 7.0));
    assert_eq!(s.get("model/assembly/progress"), Some(1.0));
    assert_eq!(PropKind::range("model/assembly/progress"), Some((0.0, 1.0)));
    assert_eq!(PropKind::range("model/position/0"), None);
}

#[test]
fn cleaning_takes_out_the_keys_that_change_nothing_and_keeps_the_ends() {
    let mut tl = Timeline::default();
    // 0 -> 1 -> 2 on a straight line: the middle key is useless; a bend is not
    for (t, v) in [(0.0, 0.0), (1.0, 1.0), (2.0, 2.0), (3.0, 0.0)] {
        tl.set_key("model/scale", t, v, Easing::Linear);
    }
    // a value that is held: 5 5 5 5
    for t in 0..4 {
        tl.set_key("model/position/0", t as f64, 5.0, Easing::Linear);
    }
    tl.set_key("model/position/1", 0.0, 1.0, Easing::Linear);
    tl.set_key("model/position/1", 2.0, 4.0, Easing::Linear);
    let r = tl.clean();
    let scale: Vec<f64> = tl.track("model/scale").unwrap().keys.iter().map(|k| k.t).collect();
    assert_eq!(scale, vec![0.0, 2.0, 3.0], "the key at 1 s was on the line");
    assert!(tl.track("model/position/0").is_none(), "a track that never moves is not an animation");
    assert_eq!(tl.track("model/position/1").unwrap().keys.len(), 2, "two keys that move stay");
    assert_eq!((r.keys, r.constant_tracks), (3, 1), "1 key on the line and 2 held ones in the middle, then the constant track itself");
}

#[test]
fn unused_tracks_are_those_of_cameras_nobody_looks_through_and_of_the_idle_family() {
    let mut tl = Timeline::default();
    tl.set_key("cameras/a/fov", 0.0, 30.0, Easing::Linear);
    tl.set_key("cameras/b/fov", 0.0, 30.0, Easing::Linear);
    tl.set_key("cameras/c/fov", 0.0, 30.0, Easing::Linear);
    tl.set_cut(0.0, "b");
    // camera a is the active one; b has a cut; c is nobody's. c also moves by position while an orbit key makes it an orbiting one
    tl.set_key("cameras/a/position/0", 0.0, 1.0, Easing::Linear);
    tl.set_key("cameras/a/orbit/yaw", 0.0, 1.0, Easing::Linear);
    tl.motion.insert("cameras/a".into(), false);
    let mut unused = tl.unused_tracks(&["a".to_string()]);
    unused.sort();
    assert_eq!(unused, vec!["cameras/a/orbit/yaw".to_string(), "cameras/c/fov".to_string()]);
    assert_eq!(tl.remove_tracks(&unused), 2);
    assert!(tl.track("cameras/c/fov").is_none() && tl.track("cameras/b/fov").is_some());
    // a camera the split screen shows is kept too
    let mut tl = Timeline::default();
    tl.set_key("cameras/c/fov", 0.0, 30.0, Easing::Linear);
    assert_eq!(tl.unused_tracks(&[]), vec!["cameras/c/fov".to_string()]);
    assert!(tl.unused_tracks(&["c".to_string()]).is_empty());
}

#[test]
fn a_cut_moves_changes_camera_and_replaces_the_one_it_lands_on() {
    let mut tl = Timeline::default();
    tl.set_cut(1.0, "a");
    tl.set_cut(3.0, "b");
    assert!(tl.move_cut(1.0, 2.0));
    assert_eq!(tl.camera_at(1.5), None, "nothing before the first cut");
    assert_eq!(tl.camera_at(2.5), Some("a"));
    assert!(tl.set_cut_camera(2.0, "c"));
    assert_eq!(tl.camera_at(2.5), Some("c"));
    // landing on another cut replaces it
    assert!(tl.move_cut(2.0, 3.0));
    assert_eq!(tl.cuts.len(), 1);
    assert_eq!(tl.camera_at(4.0), Some("c"));
    assert!(!tl.move_cut(9.0, 1.0) && !tl.set_cut_camera(9.0, "a"));
}

#[test]
fn an_orbit_is_built_about_the_target_of_the_same_instant_whatever_track_was_keyed_first() {
    // The eye turns about a target that travels from x = 0 to x = 10: at every time the eye stands
    // 4 units from the target, and a seek straight to the end must not leave it at the start's target.
    for orbit_first in [true, false] {
        let mut stage = preset("plateau").unwrap();
        let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
        cams[0].position = [0.0, 0.0, 4.0];
        cams[0].target = [0.0; 3];
        let mut extras = Extras::default();
        let mut tl = Timeline::default();
        let keys = |tl: &mut Timeline, orbit: bool| {
            if orbit {
                for (t, d) in [(0.0, 4.0), (2.0, 4.0)] {
                    tl.set_key("cameras/cam1/orbit/distance", t, d, Easing::Linear);
                }
                for (t, y) in [(0.0, 0.0), (2.0, 0.0)] {
                    tl.set_key("cameras/cam1/orbit/yaw", t, y, Easing::Linear);
                }
            } else {
                tl.set_key("cameras/cam1/target/0", 0.0, 0.0, Easing::Linear);
                tl.set_key("cameras/cam1/target/0", 2.0, 10.0, Easing::Linear);
            }
        };
        keys(&mut tl, orbit_first);
        keys(&mut tl, !orbit_first);
        tl.motion.insert("cameras/cam1".to_string(), true);
        let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
        tl.apply(2.0, &mut s); // a seek straight to the end
        let c = &cams[0];
        assert!((c.target[0] - 10.0).abs() < 1e-9);
        assert!((dist(c.position, c.target) - 4.0).abs() < 1e-9, "the eye is 4 from the target at the end (orbit keyed first: {orbit_first}): {:?} / {:?}", c.position, c.target);
    }
}

#[test]
fn a_point_of_interest_is_an_object_whose_position_can_be_keyed() {
    let mut stage = preset("plateau").unwrap();
    stage.pois.push(tessera_stage::PoiSpec::new("poi1", "Porte", [0.0, 0.0, 0.0]));
    let mut cams: Vec<ShotCamera> = Vec::new();
    let mut extras = Extras::default();
    let mut tl = Timeline::default();
    tl.set_key("pois/poi1/position/0", 0.0, 0.0, Easing::Linear);
    tl.set_key("pois/poi1/position/0", 2.0, 4.0, Easing::Linear);
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert!(s.objects().contains(&"pois/poi1".to_string()));
    assert!(s.paths_of("pois/poi1").contains(&"pois/poi1/position/0".to_string()));
    tl.apply(1.0, &mut s);
    assert!((stage.pois[0].position[0] - 2.0).abs() < 1e-9);
}

#[test]
fn a_camera_can_travel_in_a_straight_line_past_a_fixed_point_and_keep_looking_at_it() {
    // The eye goes from in front of the point (z = +4) to behind it (z = -4), a little to one side, the
    // aim never moving: it turns round the point as it passes and goes on, backing away, still looking at it.
    let mut stage = preset("plateau").unwrap();
    let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
    cams[0].target = [0.0; 3];
    let mut extras = Extras::default();
    let mut tl = Timeline::default();
    for (t, z) in [(0.0, 4.0), (2.0, -4.0)] {
        tl.set_key("cameras/cam1/position/0", t, 0.4, Easing::Linear);
        tl.set_key("cameras/cam1/position/1", t, 0.0, Easing::Linear);
        tl.set_key("cameras/cam1/position/2", t, z, Easing::Linear);
    }
    assert!(!tl.is_orbit("cameras/cam1"), "straight by default");
    let mut last_dir: Option<[f64; 3]> = None;
    for step in 0..=40 {
        let t = 2.0 * step as f64 / 40.0;
        let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
        tl.apply(t, &mut s);
        let c = &cams[0];
        assert_eq!(c.target, [0.0; 3], "the aim never moves");
        let (_, distance, yaw, pitch) = c.orbit(&tessera_stage::ModelContext { center: [0.0; 3], radius: 1.0, ground_y: 0.0 });
        assert!(distance.is_finite() && yaw.is_finite() && pitch.is_finite());
        let dir = [c.target[0] - c.position[0], c.target[1] - c.position[1], c.target[2] - c.position[2]];
        // the view direction always points at the point, never flips by itself except while passing it
        if let Some(prev) = last_dir {
            let dot = prev[0] * dir[0] + prev[1] * dir[1] + prev[2] * dir[2];
            let (a, b) = (dist([0.0; 3], prev), dist([0.0; 3], dir));
            assert!(dot / (a * b) > -0.5 || b < 1.0, "at step {step} the aim turned sharply away from where it was: {prev:?} -> {dir:?}");
        }
        last_dir = Some(dir);
    }
    assert!(cams[0].position[2] < 0.0, "the eye ended behind the point");
}

#[test]
fn the_summary_line_of_an_object_does_not_count_the_keys_of_a_family_it_does_not_use() {
    let mut tl = Timeline::default();
    tl.set_key("cameras/cam1/position/0", 1.0, 0.0, Easing::Linear);
    tl.set_key("cameras/cam1/orbit/yaw", 3.0, 0.0, Easing::Linear); // left by something that used the other family
    tl.set_key("cameras/cam1/fov", 2.0, 30.0, Easing::Linear);
    tl.motion.insert("cameras/cam1".to_string(), false);
    assert_eq!(tl.active_key_times("cameras/cam1"), vec![1.0, 2.0], "no grey dot at 3 s");
    tl.motion.insert("cameras/cam1".to_string(), true);
    assert_eq!(tl.active_key_times("cameras/cam1"), vec![2.0, 3.0]);
}

/// The worst turn of the gaze from one frame to the next (degrees), 30 fps over the 2 s of a pass at `offset` radii from the
/// point looked at, with the gaze softened over `window` seconds (0 = as keyed), and the camera at the end.
fn worst_gaze_turn(offset: f64, window: f64) -> f64 {
    let mut stage = preset("plateau").unwrap();
    let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
    cams[0].target = [0.0; 3];
    let mut extras = Extras::default();
    let mut tl = Timeline::default();
    for (t, z) in [(0.0, 4.0), (2.0, -4.0)] {
        tl.set_key("cameras/cam1/position/0", t, offset, Easing::Linear);
        tl.set_key("cameras/cam1/position/1", t, 0.0, Easing::Linear);
        tl.set_key("cameras/cam1/position/2", t, z, Easing::Linear);
    }
    let mut prev: Option<[f64; 3]> = None;
    let mut worst = 0.0f64;
    for f in 0..=60 {
        let t = f as f64 / 30.0;
        tl.apply(t, &mut SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras });
        tl.soften_gaze(t, window, &mut cams);
        let c = &cams[0];
        let d = [c.target[0] - c.position[0], c.target[1] - c.position[1], c.target[2] - c.position[2]];
        let l = dist([0.0; 3], d).max(1e-9);
        let u = [d[0] / l, d[1] / l, d[2] / l];
        if let Some(p) = prev {
            worst = worst.max((p[0] * u[0] + p[1] * u[1] + p[2] * u[2]).clamp(-1.0, 1.0).acos().to_degrees());
        }
        prev = Some(u);
    }
    worst
}

#[test]
fn softening_the_gaze_spreads_the_pivot_of_a_pass_over_a_few_frames() {
    for offset in [0.0, 0.1, 0.4] {
        let (sharp, soft) = (worst_gaze_turn(offset, 0.0), worst_gaze_turn(offset, 0.5));
        println!("offset {offset}: {sharp:.1} deg/frame -> {soft:.1} deg/frame");
        assert!(soft < sharp * 0.5, "offset {offset}: {sharp:.1} -> {soft:.1}");
        assert!(soft < 25.0, "offset {offset}: the pivot still turns {soft:.1} degrees in one frame");
    }
}

#[test]
fn softening_leaves_a_steady_shot_as_it_was_and_depends_on_the_time_only() {
    // a pan: the eye stands still and the aim slides evenly, the gaze turns at a steady rate: nothing to soften
    let pan = |window: f64| {
        let mut stage = preset("plateau").unwrap();
        let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
        cams[0].position = [0.0, 0.0, 4.0];
        let mut extras = Extras::default();
        let mut tl = Timeline::default();
        for (t, x) in [(0.0, -1.0), (2.0, 1.0)] {
            tl.set_key("cameras/cam1/target/0", t, x, Easing::Linear);
            tl.set_key("cameras/cam1/target/2", t, 0.0, Easing::Linear);
        }
        let mut out = Vec::new();
        for f in 0..=60 {
            let t = f as f64 / 30.0;
            tl.apply(t, &mut SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras });
            tl.soften_gaze(t, window, &mut cams);
            out.push(cams[0].target[0]);
        }
        out
    };
    let (sharp, soft) = (pan(0.0), pan(0.5));
    // (away from its two ends, where the movement starts and stops: those corners are what softening rounds off)
    let gap = sharp.iter().zip(&soft).skip(18).take(25).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert!(gap < 0.01, "a steady pan moved by {gap} radii");
    // the same time gives the same aim, whatever was shown before
    let mut stage = preset("plateau").unwrap();
    let mut extras = Extras::default();
    let mut tl = Timeline::default();
    for (t, z) in [(0.0, 4.0), (2.0, -4.0)] {
        tl.set_key("cameras/cam1/position/0", t, 0.4, Easing::Linear);
        tl.set_key("cameras/cam1/position/2", t, z, Easing::Linear);
    }
    let at = |t: f64, stage: &mut StageState, extras: &mut Extras| {
        let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
        cams[0].target = [0.0; 3];
        tl.apply(t, &mut SceneProps { stage, cameras: &mut cams, extras });
        tl.soften_gaze(t, 0.5, &mut cams);
        cams[0].target
    };
    let first = at(1.0, &mut stage, &mut extras);
    let _ = at(0.2, &mut stage, &mut extras);
    assert_eq!(at(1.0, &mut stage, &mut extras), first);
}

#[test]
fn the_shape_and_the_picture_of_a_backdrop_can_be_animated() {
    use tessera_stage::{WallImage, WallShape, WallSpec};
    let mut stage = preset("studio").unwrap();
    stage.walls = vec![WallSpec { id: "fond".into(), shape: WallShape::Circle, arc: 270.0, image: Some(WallImage { opacity: 1.0, ..Default::default() }), ..WallSpec::default() }];
    let (mut cams, mut extras) = (Vec::new(), Extras::default());
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert_eq!(s.get("walls/fond/arc"), Some(270.0));
    assert!(s.set("walls/fond/arc", 180.0) && s.set("walls/fond/wing", 3.0) && s.set("walls/fond/corner", 0.5));
    assert!(s.set("walls/fond/image/opacity", 0.25) && s.set("walls/fond/image/gap_x", 0.4) && s.set("walls/fond/image/margin_left", 1.5));
    assert_eq!(s.get("walls/fond/image/opacity"), Some(0.25));
    assert_eq!(stage.walls[0].arc, 180.0);
    let i = stage.walls[0].image.as_ref().unwrap();
    assert_eq!((i.gap[0], i.margin[3]), (0.4, 1.5));
    // a backdrop without a picture has no picture to animate
    stage.walls[0].image = None;
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert!(!s.set("walls/fond/image/opacity", 0.5));
}

#[test]
fn a_transition_mixes_the_two_pictures_round_its_cut() {
    let mut tl = Timeline::default();
    tl.set_cut(0.0, "cam1");
    tl.set_cut(4.0, "comp1");
    assert!(tl.set_transition(4.0, Some(Transition { duration: 2.0, easing: Easing::Linear, ..Transition::default() })));
    assert!(!tl.set_transition(3.0, None));
    assert!(tl.transition_at(2.9).is_none());
    let m = tl.transition_at(3.5).unwrap();
    assert_eq!((m.from, m.to, m.progress), ("cam1", "comp1", 0.25));
    assert!(tl.transition_at(5.0).is_none());
    // moving or re-aiming the cut keeps it
    tl.set_cut(4.0, "cam2");
    assert!(tl.move_cut(4.0, 6.0));
    assert_eq!(tl.transition_at(6.0).unwrap().to, "cam2");
    tl.set_transition(6.0, Some(Transition { place: TransitionPlace::After, duration: 1.0, ..Transition::default() }));
    assert!(tl.transition_at(5.9).is_none() && tl.transition_at(6.1).is_some());
    let back = Timeline::from_json(&tl.to_json()).unwrap();
    assert_eq!(back, tl);
}

#[test]
fn a_layer_of_a_composition_is_animated_by_path() {
    let mut stage = tessera_stage::preset("studio").unwrap();
    stage.compositions.push(tessera_stage::Composition::new("comp1", "Duel", tessera_stage::LayoutPreset::Diagonal, &[]));
    let (mut cams, mut extras) = (Vec::new(), Extras::default());
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    assert!(s.objects().iter().any(|o| o == "compositions/comp1/layer2"));
    assert_eq!(s.paths_of("compositions/comp1/layer2").len(), 13);
    assert!(s.set("compositions/comp1/layer2/corner/0/x", 0.25));
    assert!(s.set("compositions/comp1/layer2/opacity", 7.0));
    assert_eq!(s.get("compositions/comp1/layer2/opacity"), Some(1.0), "kept in range");
    assert_eq!(s.get("compositions/comp1/layer2/corner/0/x"), Some(0.25));
}

#[test]
fn the_editor_is_kept_in_the_animation_and_an_old_one_has_none() {
    let tl = Timeline { editor: "Anthony".into(), ..Default::default() };
    let json = serde_json::to_string(&tl).unwrap();
    assert!(json.contains("\"editor\":\"Anthony\""));
    assert_eq!(serde_json::from_str::<Timeline>(&json).unwrap().editor, "Anthony");
    // nobody named: nothing written, and a file from before reads as nobody
    let none = serde_json::to_string(&Timeline::default()).unwrap();
    assert!(!none.contains("editor"));
    assert_eq!(serde_json::from_str::<Timeline>(&none).unwrap().editor, "");
}

#[test]
fn the_look_of_the_model_is_a_choice_held_between_keys() {
    assert_eq!(PropKind::of("model/look"), PropKind::Choice);
    assert_eq!(PropKind::options("model/look"), Some(4));
    let mut tl = Timeline::default();
    // colour, then BFC at 2 s, then facets at 4 s: nothing in between (no clay passing by on the way to BFC)
    tl.set_key("model/look", 0.0, 0.0, Easing::Step);
    tl.set_key("model/look", 2.0, 2.0, Easing::Step);
    tl.set_key("model/look", 4.0, 3.0, Easing::Step);
    let (mut stage, mut cams, mut extras) = (tessera_stage::preset("plateau").unwrap(), Vec::new(), Extras::default());
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    for (t, look) in [(1.9, 0.0), (2.0, 2.0), (3.9, 2.0), (4.5, 3.0)] {
        tl.apply(t, &mut s);
        assert_eq!(s.get("model/look"), Some(look), "at {t} s");
    }
}

#[test]
fn the_edges_of_the_model_are_switches() {
    assert_eq!(PropKind::of("model/edges"), PropKind::Switch);
    assert_eq!(PropKind::of("model/conditional"), PropKind::Switch);
    let mut tl = Timeline::default();
    tl.set_key("model/edges", 0.0, 1.0, Easing::Step);
    tl.set_key("model/edges", 2.0, 0.0, Easing::Step);
    let (mut stage, mut cams, mut extras) = (tessera_stage::preset("plateau").unwrap(), Vec::new(), Extras::default());
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    for (t, v) in [(1.0, 1.0), (2.5, 0.0)] {
        tl.apply(t, &mut s);
        assert_eq!(s.get("model/edges"), Some(v), "at {t} s");
    }
    assert_eq!(s.get("model/conditional"), Some(1.0));
}

#[test]
fn a_camera_aims_by_a_heading_by_a_point_or_by_the_two_mixed() {
    let mut stage = preset("plateau").unwrap();
    let mut cams = vec![ShotCamera::new("cam1", "Cam 1")];
    cams[0].space = tessera_stage::Space::World;
    cams[0].position = [0.0, 0.0, 0.0];
    cams[0].target = [0.0, 0.0, -10.0];
    let mut extras = Extras::default();
    let mut s = SceneProps { stage: &mut stage, cameras: &mut cams, extras: &mut extras };
    let ctx = tessera_stage::ModelContext { center: [0.0; 3], radius: 100.0, ground_y: 0.0 };
    let mut tl = Timeline::default();
    // heading 90 degrees to the left of the point, held, then the weight goes from the heading (0) to the point (1)
    tl.set_key("cameras/cam1/heading/yaw", 0.0, 90.0, Easing::Linear);
    tl.set_key("cameras/cam1/aim/weight", 0.0, 0.0, Easing::Linear);
    tl.set_key("cameras/cam1/aim/weight", 4.0, 1.0, Easing::Linear);
    tl.apply(0.0, &mut s);
    let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-6);
    assert!(near(s.cameras[0].aim_point_world(&ctx), [-10.0, 0.0, 0.0]), "weight 0: along the heading, at the distance of the point");
    tl.apply(4.0, &mut s);
    assert!(near(s.cameras[0].aim_point_world(&ctx), [0.0, 0.0, -10.0]), "weight 1: at the point");
    tl.apply(2.0, &mut s);
    let mid = s.cameras[0].aim_point_world(&ctx);
    assert!((mid[0].powi(2) + mid[2].powi(2)).sqrt() > 9.999 && (mid[0].powi(2) + mid[2].powi(2)).sqrt() < 10.001, "half way: still at that distance");
    assert!(mid[0] < -5.0 && mid[0] > -9.0 && mid[2] < -5.0, "and half way round: {mid:?}");
}

#[test]
fn a_scene_setting_stays_within_what_it_accepts() {
    let mut stage = StageState::from_json(include_str!("../../../scenes/aerial/scene.json")).unwrap();
    let value = |stage: &StageState, id: &str| stage.params.iter().find(|p| p.id == id).unwrap().current();
    // a choice is one of its options, whatever is asked
    assert!(crate::set_stage_param(&mut stage, "planet_count", 1.6));
    assert_eq!(value(&stage, "planet_count"), 2.0);
    crate::set_stage_param(&mut stage, "planet_count", 9.0);
    assert_eq!(value(&stage, "planet_count"), 3.0);
    // a count is whole, a slider keeps its decimals, an angle of a full circle may go round
    crate::set_stage_param(&mut stage, "planet1_pieces", 100.4);
    assert_eq!(value(&stage, "planet1_pieces"), 100.0);
    crate::set_stage_param(&mut stage, "planet1_swirl", 0.375);
    assert_eq!(value(&stage, "planet1_swirl"), 0.375);
    crate::set_stage_param(&mut stage, "planet1_rotation", 540.0);
    assert_eq!(value(&stage, "planet1_rotation"), 540.0);
    // the same property of the sky, keyed on its own
    assert_eq!(PropKind::of("sky/aerial/planet_count"), PropKind::Integer);
    assert_eq!(PropKind::range("sky/aerial/planet_count"), Some((0.0, 3.0)));
    assert_eq!(PropKind::range("lights/sun/azimuth"), None);
}

#[test]
fn a_button_lays_the_ring_square_to_the_axis() {
    let mut stage = StageState::from_json(include_str!("../../../scenes/aerial/scene.json")).unwrap();
    for (tilt, roll) in [(0.0, 19.0), (30.0, -40.0), (-25.0, 10.0), (15.0, 150.0), (90.0, 0.0)] {
        crate::set_stage_param(&mut stage, "planet1_axis_tilt", tilt);
        crate::set_stage_param(&mut stage, "planet1_axis_roll", roll);
        assert!(crate::align_stage_ring(&mut stage, "planet1_align"));
        let value = |id: &str| stage.params.iter().find(|p| p.id == id).unwrap().current().to_radians();
        let (t, l) = (value("planet1_ring_tilt"), value("planet1_ring_roll"));
        let (tilt, roll) = (f64::to_radians(tilt), f64::to_radians(roll));
        // the normal of the ring is the axis, one way or the other
        let ring = [-l.sin() * t.cos(), l.cos() * t.cos(), t.sin()];
        let axis = [roll.sin() * tilt.cos(), roll.cos() * tilt.cos(), tilt.sin()];
        let along: f64 = ring.iter().zip(axis).map(|(a, b)| a * b).sum();
        assert!(along.abs() > 0.999, "{along}");
        assert!(t >= 0.0);
    }
}

#[test]
fn every_scene_setting_reaches_its_targets_at_both_ends() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scenes");
    let mut cut = Vec::new();
    for folder in std::fs::read_dir(dir).unwrap() {
        let name = folder.unwrap().file_name().into_string().unwrap();
        let Ok(text) = std::fs::read_to_string(format!("{dir}/{name}/scene.json")) else { continue };
        let base = StageState::from_json(&text).unwrap();
        for p in base.params.iter().filter(|p| !p.color && !p.is_button()) {
            let ends = if p.options.is_empty() { [p.min, p.max] } else { [0.0, (p.options.len() - 1) as f64] };
            for end in ends {
                let mut stage = base.clone();
                crate::set_stage_param(&mut stage, &p.id, end);
                let (mut cameras, mut extras) = (Vec::new(), crate::Extras::default());
                let mut scene = crate::SceneProps { stage: &mut stage, cameras: &mut cameras, extras: &mut extras };
                for target in &p.targets {
                    let wanted = target.offset + target.scale * p.bounded(end);
                    // a target on a group of objects ("*") has no single value to read back
                    let Some(got) = scene.get(&target.path) else { continue };
                    let switch = matches!(PropKind::of(&target.path), PropKind::Switch);
                    let expected = if switch { f64::from(u8::from(wanted > 0.5)) } else if matches!(PropKind::of(&target.path), PropKind::Integer) { wanted.round() } else { wanted };
                    if (got - expected).abs() > 1e-6 {
                        cut.push(format!("{name} {}={end} -> {} is {got}, not {expected}", p.id, target.path));
                    }
                }
            }
        }
    }
    assert!(cut.is_empty(), "{}", cut.join("\n"));
}
