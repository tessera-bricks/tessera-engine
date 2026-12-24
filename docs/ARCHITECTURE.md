# Architecture

## Crates

```text
tessera-stage ──┬──> tessera-timeline ──┐
                │                       ├──> tessera-player ──> tessera-web
                └──> tessera-render ────┘
```

All of them but `stage` and `timeline` also use `tessera-core`, which reads the models.

| Crate | Knows about | Does not know about |
|---|---|---|
| `tessera-stage` | What surrounds a model, as serialisable data and generators | GPU, time |
| `tessera-timeline` | Which value a property has at a given time | GPU, drawing |
| `tessera-render` | How to draw a model and a setting, and an instruction page | Time, files, UI |
| `tessera-player` | The live scene: view camera, shooting cameras, setting, animation, captures | Windows, UI, texts |
| `tessera-web` | The JavaScript API of the browser viewer | egui, winit |

## Data flow

```text
LDraw text ──core──> ModelData ──render──> Scene (GPU)
StageState ─────────────────────render──> sky, ground, lights
Timeline ──apply(t)──> StageState, ShotCamera, Extras (view and model)
```

Each frame, `tessera_player::frame::frame` applies the animation and the camera choices; the caller then draws. See [Player](PLAYER.md).

## Rules

- **One-way dependencies**: `studio` → `engine` → `core`.
- **The web viewer stays light**: `cargo tree -p tessera-web --target wasm32-unknown-unknown` must show neither `egui` nor `winit`.
- **Data without a GPU**: settings and animations are tested natively and saved as JSON.
- **No texts below the application**: the player reports messages as keys with arguments (`Msg`).
- **The same scene in every viewer**: what moves the scene lives in `tessera-player`, not in an application.
- **Files from elsewhere are bounded**: object counts in a setting and the unpacked size of an archive have limits.

## Source layout

Large files are split by concern: `renderer/` (scene, staging, draw, capture, lines), `stage_gpu/` (textures, ground, pipelines), `notice_build/` and `notice_page/` (instruction pages), `timeline/` (keys, sequence).

The settings under `scenes/` are written by Python scripts and compiled into `tessera-stage` as presets; see `scenes/README.md`.
