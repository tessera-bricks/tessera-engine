# Staging

`tessera-stage` describes what surrounds a model. A `StageState` holds the exposure, the lights, the sky, the ground, walls, platform and solids, scattered trees and rocks, cavern, waterfalls, the settings a scene declares, points of interest and compositions. It reads and writes JSON.

```rust
use tessera_stage::{preset, StageState, PRESET_NAMES};

assert!(PRESET_NAMES.contains(&"jungle"));
let mut stage = preset("desert").unwrap();
stage.exposure = 1.2;
let back = StageState::from_json(&stage.to_json())?;
assert_eq!(back.exposure, 1.2);
# Ok::<(), String>(())
```

## Placement and size

`StageState::placement` says where the setting stands and how big it is. With `StageAnchor::Origin` (the default) the ground is at the world origin (0 / 0 / 0) whatever the model does; with `StageAnchor::Model` the setting is centred on the model's box with the ground at its foot. `scale` multiplies the size the setting has by default (proportional to the model's radius): a single brick in a realistic setting looks huge until `scale` goes up. `StageState::placed(&ctx)` gives the `ModelContext` the setting is built in; cameras and points of interest keep the model's own context.

## Units

Lights and cameras are placed in one of three spaces (`Space`):

| Space | Meaning |
|---|---|
| `Model` (default) | Model radii from the centre of the model: the same setting fits any model |
| `World` | Absolute LDraw units |
| `Attached` | Like `Model`, in the model's own frame, so it turns with the model |

The renderer gets the size of the model as a `ModelContext` (centre, radius, ground height).

## Lights

`LightKind` is ambient, hemisphere, directional (azimuth and elevation), point, spot, area or ring. Each light has an `id`, a colour, an intensity, and may cast shadows.

## Shooting cameras

A `ShotCamera` is a scene object: name, position, target, field of view, optional depth of field. It is separate from the view camera one orbits.

```rust
use tessera_stage::{fov_of_focal, ShotCamera};

let mut camera = ShotCamera::new("cam1", "Wide");
camera.fov = fov_of_focal(24.0); // a 24 mm lens, in degrees of vertical field
assert!(camera.fov > fov_of_focal(85.0));
```

## Compositions

A `Composition` is a named multi-camera picture: cells, each showing a camera inside a quadrilateral of the view. A grid, a picture in picture and a comic page are the same thing. Corners are fractions of the picture, so they hold at any size.

```rust
use tessera_stage::{Composition, LayoutPreset};

let comp = Composition::new("comp1", "Two angles", LayoutPreset::Diagonal, &["cam1".into(), "cam2".into()]);
assert_eq!(comp.cells.len(), 2);
```

## Scene settings

A scene can declare the few numbers worth changing (`params`): each writes its targets as `offset + scale * value`, and is animated as `params/<id>`.

## Limits

A group of scattered objects, or the stones of a ground, holds at most `scatter::MAX_PROPS`. A group asking for more room than its ring has stops when it can no longer place any.
