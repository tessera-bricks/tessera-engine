# tessera-stage

What surrounds a model, as plain data: sky, ground, lights, water, vegetation, backdrops, shooting cameras, compositions and instruction settings, with the procedural generators behind them. No GPU, no UI; everything reads and writes JSON.

```rust
use tessera_stage::{preset, PRESET_NAMES};

let stage = preset(PRESET_NAMES[0]).unwrap();
assert!(!stage.lighting.is_empty());
```

| Module | Contents |
|---|---|
| `state`, `presets`, `params` | The setting, the ready-made ones, the numbers a scene offers to change |
| `lights`, `sky`, `terrain`, `landscape`, `noise`, `texture` | Light and ground |
| `scatter`, `solids`, `cavern`, `trail`, `waterfall`, `mesh`, `wall_image` | What stands on it |
| `camera`, `poi`, `layout` | Shooting cameras, points of interest, compositions |
| `notice` | Settings of the building instructions |

Guide: [Staging](../../docs/STAGING.md). `tests/reference*.json` pin the output of the generators.
