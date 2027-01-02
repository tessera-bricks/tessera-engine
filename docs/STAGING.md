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

## Ground paint

`ground.paint` is a list of flat markings that follow the relief. Each has a `shape`, a `color`, a `roughness`, a `wear` (0 new, 1 almost gone: the ground shows through) and a `layer` (higher lies over lower). Coordinates and sizes are model radii on the ground plane `[x, z]`; angles are in degrees, 0 toward +Z, 90 toward +X. Markings of one colour, roughness, wear and layer are drawn together.

| Shape | Fields |
|---|---|
| `rect` | `at` (centre), `size` (across, along), `angle` |
| `line` | `points`, `width`, optional `dash` (painted, gap) |
| `arrow` | `at` (centre), `angle`, `length`, `width` (shaft), `head` (width, length) |
| `chevron` | `at` (point), `angle`, `width`, `depth`, `thickness` |
| `zebra` | `at`, `size`, `angle`, `stripe`, `gap`, `slant`: hatching clipped to a rectangle |
| `bays` | `at` (centre), `angle` (into the bay), `count`, `width`, `depth`, `line`, `back_line` |

```json
{ "id": "bays", "shape": { "bays": { "at": [3.0, 0.0], "angle": 90, "count": 6, "width": 1.0, "depth": 1.8, "line": 0.04 } },
  "color": 12171950, "roughness": 0.6, "wear": 0.4, "layer": 1, "visible": true }
```

A hills `roll` keeps one rectangle level (`flat`), and any number of discs (`pads`, `[x, z, radius]`).

## Materials

A texture (`ground.texture`, a wall's `texture`) and a solid may carry a `material`: concrete or asphalt worked out point by point from the position. There is no picture, so nothing repeats, and the grain is in model radii, so it follows the size of the model. It replaces the procedural pattern; `color` still tints it.

| Field | Meaning |
|---|---|
| `kind` | `"concrete"`, `"asphalt"` or `"grass"` |
| `wear` | 0 to 1: polished patches, small pits |
| `wet` | 0 to 1: puddles that darken and, on a ground with `reflection`, mirror |
| `joints` | side of the slabs in model radii (grass: width of the mowing stripes), 0 for none |
| `cracks` | 0 to 1 |
| `stains` | 0 to 1: oily blotches |

Ground paint takes the puddles and stains of the ground under it, unless it has a `material` of its own: a wide `line` with asphalt is a road laid on grass. A scene setting can drive `ground/texture/material/wear`, `wet`, `joints`, `cracks` and `stains`.

A `checker` material is a chequered flag in the surface's colour: `joints` is the side of a cell, `diamond` stretches the squares to lozenges, `wave` ripples it like a flag in the wind, `angle` turns it and `contrast` goes from one grey (0) to black and the full colour (1). A solid's `material/joints|diamond|wave|angle|contrast` can be animated.

## Spots

`spots` lists places of the setting where the model can stand, and `spot` picks one by its number (a scene setting can drive it with the path `stage/spot`). Each has an `id`, a position `at` (`[x, z]` in model radii) and an `angle`, the direction the model faces there. A spot with a `path` (a list of `[x, z, angle]`) travels it instead, as far as its `along` says (0 to 100, path `spots/<id>/along`); the path closes on itself unless the spot is `open`. A spot with a `height` (a podium step) puts the model that high above the setting's ground. A solid whose top is there can mirror the model like the platform (`reflection`, 0-1). The setting moves and turns so that the chosen spot comes under the model: solids, ground paint and lamps (spot, point, area and ring lights) follow; the sun, the sky, the walls and the randomly scattered props stay. A scatter group with `points` (`[x, z]`) puts its props exactly there, and they move too. An upright solid keeps its axes, so a box of a setting with turned spots needs an `aim_at`.

## Hills

`ground.roll` gives soft hills that belong to the setting: `height` (the most the ground rises or sinks), `length` (from one hill to the next), `seed`, and `flat` (`[x0, z0, x1, z1]`, a part kept level). Unlike `relief`, they move with the chosen spot, and solids standing on the ground, lamps and paint follow them. The ground under the model stays level. A scene setting can drive `ground/roll/height`.

## Limits

A group of scattered objects, or the stones of a ground, holds at most `scatter::MAX_PROPS`. A group asking for more room than its ring has stops when it can no longer place any.

## Bodies and space over any painted sky

A setting whose sky is painted (`SkySpec::Clouds`) can be given suns, neighbour planets, a galaxy, a pulsar, a black hole, and space behind them: `StageState::add_bodies` adds them to the sky (nothing shows until asked for) with their settings (`params/<id>`), `carry_bodies` takes them to another setting, `remove_planet` and `remove_sun` take one out. Their starting values come from `scenes/sky_bodies.json`, written by `scenes/tools/bodies.py`.

## One sky for every hour

A painted sky whose `aerial.follow` is 1 follows its sun (`tessera_stage::daylight`). Two numbers drive it, both keyable on the
timeline: `sky/sun_elevation` (day, dusk, night) and `sky/aerial/atmosphere` (1 as on the ground, 0 space).

- The colours of the scene are those of its day: a high sun with a full atmosphere changes nothing.
- A low sun turns the light and the horizon orange; a set one darkens the sky, and a faint moonlight takes over the shadow.
- As the air thins the sky goes to black, clouds and haze fade, and the stars and the nebula show through.
- `StageState::under_the_sky` returns the state as it is lit; the renderer applies it, the saved scene keeps the day values.

A sky without `follow` draws as before.

The moon (`sky/aerial/moon/*`) is a body like the planets. The suns light it from where they stand, which gives its phase
(`auto_phase` 0 sets `phase` and `tilt` by hand). Up at night, it lights the scene from where it stands, more when it
is fuller; with no moon a faint glimmer keeps the model readable.

A setting marks its night lamps (`night` on a light, `night_emissive` on a solid). Under a sky that follows its sun they come on
after sunset, or as `sky/aerial/lamps` says (0 automatic, 1 off, 2 on). The race circuit works this way.
