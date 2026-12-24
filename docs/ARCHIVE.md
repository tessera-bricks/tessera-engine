# Files

## Scene file

A JSON file with the setting, the shooting cameras, the animation and the assembly choices (`scene_file::SceneFile`). It does not hold the model.

```rust
use tessera_player::scene_file::SceneFile;
use tessera_player::stage::Stage;

let stage = Stage::with_preset("studio").unwrap();
let text = SceneFile::capture(&stage, &Default::default(), &Default::default(), Some("car.mpd")).to_json();
assert_eq!(SceneFile::from_json(&text)?.preset, "studio");
# Ok::<(), String>(())
```

## What each file holds

| File | Written by | Holds |
|---|---|---|
| `<model>.mpd` / `.ldr` | the editor | The model, in LDraw. Edits, sub-models, steps, groups and its `0 !TESSERA ...` metadata live here and nowhere else |
| `<name>.scene.json` | Viewer > Save | The scene: setting, cameras, animation, how the model is drawn. Not the model |
| `<name>.tsra` | Save as | A composition: any of the parts below, in one zip |
| `<model>.notice.json` | Notice mode | The assembly instructions' settings, beside the model |
| `<model>.stock.csv`, `<model>.stock-links.txt` | the editor | The parts list the model is built from, and its substitutions |
| `stage.json`, `cameras.json`, `animation.json` | Export (Viewer) | One part of a scene, to exchange (see below) |

Each item below says what a file keeps, so that you know what is lost when a part is left out of a save.

### Scene file (`*.scene.json`)

| Field | Holds |
|---|---|
| `version` | Format version (1); a later one is refused |
| `model` | Name of the model it was made for (informational) |
| `stage`, `stage_enabled`, `preset` | The setting (see `stage.json`), whether it is drawn, the preset it started from |
| `cameras`, `output` | The shooting cameras and the picture size in pixels (default 1920 x 1080) |
| `timeline` | The animation (see `animation.json`) |
| `assembly` | The model's starting choices, see [How the model is drawn](#how-the-model-is-drawn) |

### `manifest.json`

| Field | Holds |
|---|---|
| `format`, `version` | `tessera` and the format version (1) |
| `name` | What the composition is called |
| `app` | The program that wrote it (`tessera <version>`) |
| `model_name`, `model_file` | The model it was made for, and its path inside the archive (`model/<file>`) when included |
| `author`, `description`, `license`, `keywords`, `url` | What the author says of the composition (File > Properties). Free text, all optional, written only when filled in |

The author of the **animation** is not here: it is `editor` in `animation.json` (credited in the videos), and the author of the **model** is in the model's own header. Opening an archive that has no author leaves the scene's own.

```rust
use tessera_player::archive::{Archive, ArchiveMeta, Include};
use tessera_player::timeline::TimelineState;

let mut timeline = TimelineState::default();
timeline.meta = ArchiveMeta { author: "Anne".into(), license: "CC BY 4.0".into(), ..Default::default() };
let archive = Archive::capture("Film", None, None, None, &Default::default(), &Default::default(), &timeline, Include::ALL);
assert_eq!(Archive::from_bytes(&archive.to_bytes()?)?.meta.author, "Anne");
# Ok::<(), String>(())
```

### `stage.json`

The setting. `StagePart { stage, enabled, preset }`: `enabled` is whether it is drawn (else the plain backdrop), `preset` the name it started from. `stage` is a `StageState`:

| Field | Holds |
|---|---|
| `placement` | Anchor (world origin or model) and scale of the setting |
| `exposure`, `environment_intensity`, `smooth_normals` | Brightness, how much the sky lights the model, normal smoothing |
| `lighting`, `sky`, `ground`, `walls`, `platform`, `solids` | The lights, sky, ground, walls, raised stage and other solids |
| `scatter`, `cavern`, `waterfalls` | Trees and rocks, the closed chamber, waterfalls |
| `params` | The settings the scene offers, animatable as `params/<id>` |
| `pois`, `compositions` | Points the cameras look at, and the multi-camera pictures (they belong to the shot, not to the look) |
| `decorator` | Who made the setting (credited in videos) |

### `cameras.json`

`CamerasPart { cameras, output }`. A camera keeps `id`, `name`, `position`, `target`, `fov` (degrees), `space` (model radii or world units), an optional depth of field (`focus`, `aperture`) and `locked`. The view's own camera is not kept: opening an archive puts the view back on it.

### `animation.json`

`AnimationPart { timeline, assembly, objects }`.

| Field | Holds |
|---|---|
| `timeline.duration`, `fps` | Length in seconds and frame rate |
| `timeline.tracks` | Keys (`t`, `value`, `easing`) by property path (`cameras/cam1/fov`, `model/position/0`, `lights/key/color/r`...) |
| `timeline.cuts` | The camera or composition shown from each time, with its optional transition |
| `timeline.links`, `formulas` | Properties driven by another one, or by an expression |
| `timeline.muted`, `motion` | Objects whose animation is off; how each camera or light moves (orbit or position) |
| `timeline.editor` | Who edited the animation |
| `assembly` | The model's starting choices, see below |
| `objects` | The cameras, points and lights the animation names, as they were, so a scene that lacks one can create it |

Opening an animation puts the playhead at 0 s.

### How the model is drawn

`assembly` (in the scene file and in `animation.json`) holds the choices the model starts with, before the animation changes them:

| Field | Holds | Default |
|---|---|---|
| `mode`, `scatter`, `order`, `unit` | How the exploded parts spread, where they start, in what order they arrive, what flies | explode / steps / parts |
| `look` | Surfaces: 0 colour, 1 clay, 2 BFC, 3 facets | 0, left out |
| `hide_edges`, `hide_conditional` | The edge lines and the conditional lines are hidden (the Model panel's checkboxes) | false, left out |

### `notice.json`

A `Notice`: `layout` (page size, margins, safe zone, grid columns and gutter), `steps` (the per-step choices, sparse), chapter titles, starts and orientations, the cover (style, layout, orientation, edges, staging), `pages` (pages set by hand), `notes` (free text by step and language) and `custom` (pages laid out by hand: blocks, their place as fractions of the page, their crop, background and text in each language). Beside the model it is `<model>.notice.json`; from an archive it is extracted next to the extracted model, and what the notice mode changes there is kept as long as the archive still holds the notice it was extracted from.

### Pictures and preview

`images/<file>` holds the files the setting's backdrops name, as given (PNG or JPEG). `thumbnail.png` is the picture the Finder shows; `thumbnail.json` is the pose it was framed with (`target`, `distance`, `yaw`, `pitch`, `fov`, angles in radians), which is not a shooting camera and is never animated.

## `.tsra` archive

A composition as one file: a zip holding a manifest and any of these parts.

| Entry | Contents |
|---|---|
| `manifest.json` | Format (`tessera`), version, name, program, model, and what the author says of it |
| `model/<file>` | The model (`.mpd` / `.ldr`) |
| `stage.json` | The setting, and whether it is drawn |
| `cameras.json` | Shooting cameras and picture size |
| `animation.json` | Timeline, assembly choices, and the cameras, points and lights it moves |
| `notice.json` | Instruction settings |
| `stock.csv` | The parts list the model is built from |
| `stock-links.txt` | Parts used in the place of some of that list |
| `images/<file>` | Pictures of the backdrops |
| `thumbnail.png`, `thumbnail.json` | Preview picture and the pose it was framed with |

Every part but the manifest is optional, and opening applies only the parts that are there.

```rust
use tessera_player::archive::{Archive, Include, ModelFile};
use tessera_player::stage::Stage;

let stage = Stage::with_preset("studio").unwrap();
let model = ModelFile { file_name: "car.ldr".into(), bytes: b"0 car\n".to_vec() };
let archive = Archive::capture("My car", Some("car"), Some(model), None, &stage, &Default::default(), &Default::default(), Include::ALL)
    .with_stock(Some("part,color_code,count\n3001,4,2\n".into()), Some("3001old.dat\t3001.dat\n".into()));

let back = Archive::from_bytes(&archive.to_bytes()?)?;
assert_eq!(back.stock, archive.stock);
assert!(back.has_scene_parts());
# Ok::<(), String>(())
```

An archive is refused if it is not a Tessera one, comes from a later version, has a part that does not parse, or weighs more than `MAX_UNPACKED` (512 MiB) once decompressed.

## The stock

`stock.csv` and `stock-links.txt` let a model that is still being built travel with the list it is built from, typically the inventory of a set.

| | |
|---|---|
| Beside a model on disk | `<model>.stock.csv`, `<model>.stock-links.txt` |
| In an archive | `stock.csv`, `stock-links.txt`, as they are |

`stock.csv` has a header line; columns are found by name.

| Column | Names accepted | |
|---|---|---|
| Part | `ldraw_part`, `part`, `part_num` | required |
| LDraw colour code | `ldraw_color`, `color_code` | required |
| Quantity | `quantity`, `count`, `qty` | required |
| Element number | `element_id`, `element` | optional |
| Names and colour value | `name`, `color_name`, `color_rgb` | optional |
| Spare part | `is_spare`, `spare` | optional |

A bare `color` column is refused, because other catalogues number colours differently from LDraw. Reading and converting lists is the job of `tessera-core` (`parse_stock`, `stock_import`).

`stock-links.txt` has one substitution per line: the part of the list, a tab, the part used instead.

```text
3001pr0001.dat	3001.dat
```

Rules:

- The stock goes **with the model**: an archive without a model keeps neither file, and links without a list are dropped.
- The archive only requires them to be text and does not parse them: a malformed list is reported by the editor, not by `from_bytes`.
- `apply` does not touch the live scene with them, and the web viewer ignores them.
- An archive with a list and no scene part is a model under construction: the studio opens it in its editor.
- The model itself also records substitutions, as `0 !TESSERA SUBSTITUTE` comments, so a model sent alone still says what it is built with.

## Exchanging parts of a scene

`exchange` writes one part (`stage.json`, `cameras.json`, `animation.json`) and puts chosen elements of another file into the live scene, renaming what the animation moves to fit.
