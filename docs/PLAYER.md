# Player

`tessera-player` is the live scene shared by the desktop viewer, the editors and the web viewer. It has no window and no UI.

| State | Holds |
|---|---|
| `stage::Stage` | The setting, whether it is drawn, the pictures of its backdrops |
| `shots::ShotState` | Shooting cameras, what is looked through, split screen, output size |
| `timeline::TimelineState` | The animation, the playhead, playing, a sequence being rendered |
| `tessera_render::Camera` | The view camera, owned by the application |

## A frame

`frame::frame` does, in order: keeps the view above the floor; looks through or adds cameras; advances the animation and writes it into the scene; places the model; renders the next images of a sequence; lays out the split screen; hands a changed setting to the renderer. It returns what is left to draw: pictures to take, split-screen cells, or a composition.

```rust,no_run
use tessera_player::frame::{frame, FrameInput};
use tessera_player::shots::ShotState;
use tessera_player::stage::{stage_context, Stage};
use tessera_player::timeline::TimelineState;
use tessera_render::{Camera, Renderer, Scene};

fn tick(renderer: &mut Renderer, scene: &Scene, camera: &mut Camera, stage: &mut Stage, shots: &mut ShotState, timeline: &mut TimelineState) {
    let Some((lo, hi)) = scene.bounds() else { return };
    let input = FrameInput {
        ctx: stage_context(lo, hi),
        scenes: &[scene],
        backdrop: scene.backdrop(),
        view_rect: [0.0, 0.0, 1280.0, 720.0],
        model: "car.mpd",
        background: [0.1, 0.1, 0.12],
    };
    let out = frame(stage, shots, timeline, renderer, camera, &input, None, &mut |name, png| {
        std::fs::write(name, png).map_err(|e| e.to_string())
    });
    // draw `out.picture`, else `out.cells`, else the view camera; then take `out.capture`
    let _ = out;
}
```

## Pictures and sequences

`shots::capture` photographs one camera, every camera, a sheet of all of them, or compositions. `TimelineState::request_render` renders the animation as numbered PNG files, a few per frame so the window stays responsive. A sequence needs a shooting camera.

## Assembly

`assembly` makes parts fly apart and together. Its choices (how they spread, in what order) are settings of the model; its numbers are animated as `model/assembly/*`.

## Messages

What the player has to tell the user is a `Msg`: a key and arguments. The application translates it.
