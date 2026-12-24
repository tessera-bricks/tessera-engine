# Animation

A `Timeline` is plain data: **tracks** of keyframes on named properties, **cuts** between cameras or compositions, **links** and **formulas**. `apply(t, target)` writes the state at time `t` into anything `Animatable`.

Every property is one number (a position is three tracks, a switch is 0 or 1), so each curve is keyed, eased and linked on its own.

## Property paths

| Prefix | What it moves |
|---|---|
| `model/` | Position, rotation, scale, build step, assembly |
| `view/` | The orbit camera |
| `stage/`, `sky/`, `ground/`, `walls/`, `platform/`, `solids/` | The setting |
| `lights/<id>/` | A light |
| `cameras/<id>/` | A shooting camera; `orbit/yaw|pitch|distance` turns it about its target |
| `pois/<id>/` | A point of interest |
| `compositions/<id>/<layer>/` | A cell of a composition |
| `params/<id>` | A setting the scene declares |

The full list is at the top of `crates/tessera-timeline/src/props.rs`.

## Keys, cuts, formulas

```rust
use tessera_stage::{preset, ShotCamera};
use tessera_timeline::{Easing, Extras, SceneProps, Timeline};

let mut tl = Timeline::default();
tl.set_key("model/rotation/1", 0.0, 0.0, Easing::Linear);
tl.set_key("model/rotation/1", 4.0, 360.0, Easing::Linear);
tl.set_formula("cameras/cam1/fov", r#"30 + get("model/rotation/1") / 36"#)?;
tl.set_cut(0.0, "cam1");
tl.set_cut(2.0, "cam2");

let mut stage = preset("studio").unwrap();
let mut cameras = vec![ShotCamera::new("cam1", "A"), ShotCamera::new("cam2", "B")];
let mut extras = Extras::default();
let out = tl.apply(1.0, &mut SceneProps { stage: &mut stage, cameras: &mut cameras, extras: &mut extras });

assert_eq!(extras.model.rotation[1], 90.0);
assert_eq!(cameras[0].fov, 32.5);
assert_eq!(out.camera.as_deref(), Some("cam1"));
assert!(out.errors.is_empty());
# Ok::<(), String>(())
```

A cut may carry a `Transition` (fade, wipe, iris, push, bands, clock, or a grey-level mask).

Expressions know `t`, `dt`, `pi`, `get("path")` and mathematical functions. They cannot read files or loop. A link is the case `source * scale + offset`.

## Saving

`to_json` and `from_json`. Loading checks the frame rate, the duration and the keys, puts keys and cuts in order and lengthens the duration to the last one; `normalize` does the same to a timeline read by other means.

```rust
use tessera_timeline::Timeline;

let text = r#"{"duration":1,"fps":30,"cuts":[],"links":[],
  "tracks":[{"path":"stage/exposure","keys":[{"t":2,"value":1},{"t":0,"value":0}]}]}"#;
let tl = Timeline::from_json(text)?;
assert_eq!((tl.duration, tl.tracks[0].keys[0].t), (2.0, 0.0));
# Ok::<(), String>(())
```

Keyframe evaluation comes from [EffectCraft](https://github.com/storytold/effectcraft) (MIT or Apache-2.0).
