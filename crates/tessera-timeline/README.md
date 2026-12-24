# tessera-timeline

Which value each property of a staged scene has at a given time: keyframe tracks on named properties, camera cuts with transitions, links and formulas. Plain data, no drawing.

```rust
use tessera_timeline::{Easing, Timeline};

let mut tl = Timeline::default();
tl.set_key("stage/exposure", 0.0, 0.0, Easing::Linear);
tl.set_key("stage/exposure", 2.0, 1.0, Easing::Linear);
assert_eq!(tl.track("stage/exposure").and_then(|t| t.value_at(1.0)), Some(0.5));
```

| File | Contents |
|---|---|
| `lib.rs` | `Timeline`, tracks, keys, cuts, links, easings |
| `props.rs` | The property paths of a scene |
| `expr.rs` | Formulas |
| `ec.rs` | Bridge to the EffectCraft keyframe evaluation |

Guide: [Animation](../../docs/ANIMATION.md).
