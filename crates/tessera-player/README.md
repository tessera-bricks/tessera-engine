# tessera-player

The live scene that every viewer shares: view camera, shooting cameras, setting, animation, captures, scene files and `.tsra` archives. No UI and no window; it runs natively and in the browser.

```rust
use tessera_player::stage::Stage;

let mut stage = Stage::default();
assert!(stage.use_preset("plateau"));
```

| Module | Contents |
|---|---|
| `frame` | What happens before each picture |
| `stage`, `shots`, `timeline` | The live state |
| `compose` | Compositions and transitions |
| `assembly` | Parts flying apart and together |
| `scene_file`, `archive`, `exchange` | Saving and sharing, including the part stock of an archive |

Guides: [Player](../../docs/PLAYER.md), [Files](../../docs/ARCHIVE.md).
