//! The settings every `scenes/<theme>/scene.json` declares are well formed and really drive something: ids are unique and follow the
//! shared `<block>_<name>` scheme, every tab is known, every `show_when` points at an existing parameter, and moving each parameter
//! changes the scene (a path that does not exist would leave a dead slider).
use std::path::Path;
use tessera_stage::StageState;
use tessera_timeline::set_stage_param;

const TABS: [&str; 5] = ["sky", "ground", "structure", "render", "place"];
/// The ids of the shared base: any scene that has these offers them under these names.
const OLD_PREFIXES: [&str; 8] = ["m_", "i_", "s_", "sea_", "g_", "v_", "t_", "c_"];

#[test]
fn every_scene_parameter_is_well_formed_and_drives_the_scene() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenes");
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        for file in ["scene.json", "scene.light.json"] {
            let path = entry.path().join(file);
            if !path.is_file() {
                continue;
            }
            let state = StageState::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let name = path.display().to_string();
            let ids: Vec<&str> = state.params.iter().map(|p| p.id.as_str()).collect();
            for (i, id) in ids.iter().enumerate() {
                assert!(!ids[..i].contains(id), "{name}: id `{id}` twice");
                assert!(!OLD_PREFIXES.iter().any(|p| id.starts_with(p)), "{name}: `{id}` uses an old prefix");
            }
            for p in &state.params {
                assert!(TABS.contains(&p.panel_tab()), "{name}: `{}` has the unknown tab `{}`", p.id, p.panel_tab());
                if let Some(c) = &p.show_when {
                    assert!(ids.contains(&c.param.as_str()), "{name}: `{}` is shown by the missing `{}`", p.id, c.param);
                }
                let mut s = state.clone();
                let from = p.current();
                let to = if p.options.is_empty() && (p.max - from).abs() > (from - p.min).abs() { p.max } else if p.options.is_empty() { p.min } else { (from + 1.0) % p.options.len() as f64 };
                if (to - from).abs() > 1e-9 {
                    assert!(set_stage_param(&mut s, &p.id, to), "{name}: `{}` moves nothing (a target path does not exist?)", p.id);
                }
            }
        }
    }
}

#[test]
fn a_colour_parameter_writes_the_channels_of_its_target() {
    use tessera_stage::{ParamSpec, ParamTarget, ScatterSpec};
    let mut state = tessera_stage::preset("desert").unwrap();
    state.params.clear();
    state.scatter.clear();
    state.scatter.push(ScatterSpec { id: "rocks".into(), ..ScatterSpec::default() });
    state.params.push(ParamSpec { id: "rocks_color".into(), color: true, default: 0xffffff as f64, targets: vec![ParamTarget::new("scatter/rocks/tint")], ..ParamSpec::default() });
    state.params.push(ParamSpec { id: "rocks_dust".into(), color: true, default: 0xffffff as f64, targets: vec![ParamTarget::new("scatter/rocks/snow_color")], ..ParamSpec::default() });
    assert!(set_stage_param(&mut state, "rocks_color", 0x4a2e1e as f64));
    assert!(set_stage_param(&mut state, "rocks_dust", 0x8a6c48 as f64));
    assert_eq!((state.scatter[0].tint, state.scatter[0].snow_color), (0x4a2e1e, 0x8a6c48));
}

#[test]
fn the_start_lights_come_on_column_by_column() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenes/racetrack/scene.json");
    let mut state = StageState::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    let lit = |s: &StageState| (0..5).map(|k| s.solids.iter().filter(|x| x.id.starts_with(&format!("start-red{k}-"))).all(|x| x.visible)).collect::<Vec<_>>();
    assert_eq!(lit(&state), [true; 5]);
    for n in [0, 2, 5] {
        assert!(set_stage_param(&mut state, "start_lights", n as f64));
        assert_eq!(lit(&state), (0..5).map(|k| k < n).collect::<Vec<_>>(), "{n} columns");
    }
}
