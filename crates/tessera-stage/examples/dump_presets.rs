//! Writes every built-in preset as a scene JSON: `cargo run -p tessera-stage --example dump_presets -- <dir>`.
fn main() {
    let dir = std::env::args().nth(1).expect("usage: dump_presets <dir>");
    std::fs::create_dir_all(&dir).unwrap();
    for name in tessera_stage::PRESET_NAMES {
        let state = tessera_stage::preset(name).unwrap();
        std::fs::write(format!("{dir}/{name}.json"), state.to_json()).unwrap();
    }
}
