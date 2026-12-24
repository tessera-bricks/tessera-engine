//! Every `scenes/<theme>/scene.json` must load as a `StageState`, and a re-write must read back the same.
use std::path::Path;
use tessera_stage::StageState;

#[test]
fn every_scene_file_loads() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenes");
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        let file = entry.path().join("scene.json");
        if !file.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        let state = StageState::from_json(&text).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        assert_eq!(state, StageState::from_json(&state.to_json()).unwrap(), "{}", file.display());
        count += 1;
    }
    assert!(count >= 3, "expected the pilot scenes, found {count}");
}
