# Scenes

A scene is a folder `scenes/<theme>/`:

| File | Role | Versioned |
|---|---|---|
| `scene.py` | Generator: builds the scene (trees, cliffs, beams…) with `tools/stagelib.py` | yes |
| `scene.json` | The result, in the format of `tessera_stage::StageState` (read as is by the viewer and the studio) | yes |
| `palette.json` | Colours only (overall, sky band, ground band, luminance) taken from the references | yes |
| `reference/` | Downloaded inspiration images | **no** (git-ignored, never shipped) |

`themes.json` lists the themes and their search queries.

## Rule about references
Images from the internet serve **only** as inspiration (one looks at them) and as the source of a **palette**
(only colour codes are kept). No pixel and no image is copied into a scene or committed: there is no licence
to manage. The sources are listed in `reference/sources.txt` (local).

## Workflow
```
python3 tools/refs.py <theme>             # downloads ~6 images (Wikimedia Commons) + writes palette.json
python3 tools/refs.py --keep <theme> 1 3 4  # computes the palette again without the off-topic images
python3 tools/refs.py --local <theme> <image>...  # your own images (no entry needed in themes.json)
python3 <theme>/scene.py                  # writes scene.json
tools/render.sh [theme ...]               # renders with the studio (model: LDraw car.ldr) -> _shots/<theme>.png
python3 tools/sheet.py                    # contact sheet: references left, render right -> _shots/sheet.png
```
Variables of `render.sh`: `MODEL`, `LDRAW`, `SIZE`, `YAW`, `PITCH`, `ZOOM`.

To use a scene: `tessera-studio shot <model> out.png --stage <theme>` (also `view`, `edit`).
`--stage` takes a preset, the name of a folder of `scenes/`, a folder or a `.json` (`TESSERA_SCENES`
changes the folder searched).

## Naming
The `cartoon-*` scenes are the first attempts, built with boxes and cones: readable but deliberately
not realistic. The goal is a **realistic** rendering (`desert`, `jungle`...) that shows the model
off: no primitive solids for natural scenery, but terrain and modelled props.

Folder names are identifiers (saved scenes and the application refer to them): they are not translated.

## Settings of a scene (`params`)
A `scene.json` can declare settings of its own (ceiling height of a room, mountains and fog of a valley):
the studio builds its sliders from that list and each one can be animated (`params/<id>` on the timeline).
A parameter writes its targets (`offset + scale × value`): paths of the setting only (ground, sky, walls,
solids, lights, platform), `*` for all walls or solids. In `scene.py`:
`param(id, label, min, max, default, [targets], group=, unit=, tab=, advanced=)` (see `vallee-montagneuse`).

The setting has a single panel with the tabs Sky · Ground · Structure · Render: generic settings first, then
(after a separator, amber dot) the scene's settings of that `tab` (`sky`, `ground` by default, `structure`,
`render`); `advanced=True` folds them under "Advanced".

**Shared ids** `<block>_<name>`: `map_radius`, `sun_az`/`sun_el`, `fog_*` (common base:
`common_params(sun=, map_radius=, fog=)`, to put in every open scene), `relief_*` (`mountain_params`),
`water_*`, `veg_*`, `blocks_*`/`bergs_*`, `cascade_*`/`cascade2_*`, `trail_*`, `cavern_*`, `light_*`.
No old prefixes (`m_`, `i_`, `s_`…): `crates/tessera-timeline/tests/scene_params.rs` checks that, and every
target. Weather is no longer a slider: the Clear / Veiled / Overcast / Stormy moods of the Sky panel set the
sliders (clouds, haze, glow, sky colours).

Options: `options=[...]` (a choice, shown as buttons) and `show_when=(id, [values])` (shown only for some
values of another parameter; the panel and the timeline both respect it).

Fog (`fog`, option `relative`) is there to hide the horizon and the edge of the map: it stays far from the
model (starts at ~50 % of the map radius, full at ~92 %). A scene parameter that drives a property hides the
generic slider of the same name in the Ground panel.

A scene that has been approved can be built in as a preset (see the `/decor` skill, step 6).

## Realistic building blocks
- **Shaped terrain** (`ground.style`): `canyon` (a gorge in a plateau, benches, meander, strata coloured by
  height, dust on the flats). See `tessera-stage/src/landscape.rs`.
- **Scatter** (`scatter`): `conifer` (spruce with tiers of branches, baked shading, snow), `boulder`
  (irregular rock), `palm` (curved trunk, drooping fronds), `bush` (low) and `tree` (broadleaf: trunk, canopy
  in clumps), as real geometry standing on the terrain.
- **Waterfalls** (`waterfalls`): a ribbon of water running down the wall at a given angle, following the
  steepest descent (in stages over the benches), with a pool of foam; opaque, `flow` slides the streaks
  (animatable).
- **Trail** (`ground.trail`): a winding dirt path that starts narrow, crosses the centre, with ragged edges
  (`rough`); it **levels the ground** under it (`level`, banks `shoulder`) and scattered vegetation keeps off
  it; `scatter(on_trail=True)` lays gravel on it.
- **Scatter groups with an `id`**: density and ring can be set and animated
  (`scatter/<id>/count|min_radius|max_radius|size`). `bush`: a small bush of ragged clumps.
- **Canyon scenes** (`desert`, `desert-arctic`, `desert-toundra`, `vallee-montagneuse`, `marecage`, `jungle`):
  built by `tools/canyon_decor.py`; their `scene.py` only holds the theme (colours, starting values, groups
  used). All offer the same props (rocks, gravel, trail gravel, spruces, trees, palms, bushes), with a count
  of 0 when the theme does not use them.
- **Chamber** (`cavern`): a shell of rough rock seen from inside (sphere, ovoid, cylinder under a dome),
  shaded per facet; `glow` = the scene's own light, which does not light the model (`ground.glow` for the floor).
- **Water** (`ground.water`): an opaque glossy plane at a fixed level, visible only in the hollows of the
  relief; dry area round the model. **Swell** from noise (`wave_height`, `wave_scale`, `wave_phase`
  animatable; `calm` = area round the model without waves or foam, so that it shows well; `hole` 0 = no dry
  area, the model floats, `level` = its draught) and **foam** (`foam` on the crests, `shore_foam` = depth of
  the band along the shore); 0 = flat sea. See `tessera-stage/src/scatter.rs`.
- **Baked occlusion and shadows** (`ground.ao`, `ground.self_shadow`): ambient occlusion (by horizon) and the
  sun's shadow on the relief are baked into the terrain colours. An area round the model stays clear so that
  it is always lit.
- **Scale**: a model is about 1 radius long. A realistic ceiling is at ~3 radii, a 1 m wall at ~0.5. Indoors
  the camera has to be inside: `<theme>/camera.env` (e.g. `ZOOM_T=1.6 PITCH_T=12`).
- **Boxes**: unrotated, the width (`size[0]`) is along X and the depth along Z.
- No real-time ambient occlusion and no bloom in the engine: realism comes from shape, vertex colour, light
  and fog (`horizon: true`).

## Writing a scene
- Distances are in **model radii**: the scene fits any model.
- Solids have `on_ground`: height counts from the ground, not from the model's centre.
- Shapes available: `box`, `cylinder`, `cone`, `torus` (flat colour, no rotation about Y for boxes);
  procedural terrain, stones, walls, platform, lights, sky (colour, gradient, clouds).
- Keep the area round the model (≈ 5 radii) clear: the camera orbits.
- `crates/tessera-stage/tests/scenes.rs` checks that every `scene.json` loads.
