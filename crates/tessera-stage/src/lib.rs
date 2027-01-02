//! tessera-stage: what surrounds a model. Sky, ground and lights as plain data, plus the procedural
//! generators behind them (noise, dunes, stones, earth texture). No GPU and no UI: the renderer
//! draws what this crate describes.
// Drawing code passes many values and nested arrays around.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

pub mod wall_image;
mod bodies;
pub mod daylight;
pub mod params;
pub mod camera;
pub mod poi;
pub use poi::{next_poi_id, PoiSpec};
pub mod cavern;
pub mod landscape;
pub mod layout;
pub mod lights;
pub mod mesh;
pub mod noise;
pub mod paint;
pub mod notice;
pub mod notice_custom;
pub mod presets;
pub mod clear;
pub mod scatter;
pub mod sky;
pub mod solids;
pub mod state;
pub mod terrain;
pub mod trail;
pub mod waterfall;
pub mod texture;

pub use daylight::{Daylight, Moment};
pub use camera::{file_stem, look_angles, look_direction, focal_of_fov, fov_of_focal, FOCAL_PRESETS, SENSOR_HEIGHT_MM, sheet_cell, sheet_grid, CameraDof, ShotCamera, SheetLayout};
pub use layout::{builtin_mask, next_composition_id, CameraSource, Cell, Composition, Framing, LayoutPreset, MaskImage, Placed, Shape, ViewLayout, BUILTIN_MASKS, CELL_NUMBERS, MASK_MAX};
pub use landscape::{canyon_color, canyon_height, CanyonStyle, TerrainStyle};
pub use lights::{direction_from_angles, directional_shadow_fit, lighting_preset, LightKind, LightSpec, ShadowFit, Space, LIGHTING_PRESETS};
pub use notice_custom::{parse_rich, plain_text, tokens, Look, Span, Styler, Tag, Token, Block, BlockArrow, BlockBackground, BlockCrop, BlockLook, BlockOutline, LookStyle, BlockKind, BlockShape, CustomPage, CustomPlace, ImageSource, TextBlock};
pub use notice::{scope_steps, MissingPlace, MissingWords, Arrow, AttachShare, PageChoice, PageSplit, CoverLayout, CoverStyle, Notice, NoticeLayout, Orientation, Scope, StepSpec, StepView};
pub use presets::{environment, lamp_solids, preset, PRESET_NAMES};
pub use clear::{Footprint, Obstacles};
pub use scatter::{scatter_mesh, scatter_mesh_at, scatter_mesh_clear, scatter_mesh_avoiding, scatter_points, scatter_points_avoiding, scatter_points_on_trail, ScatterKind, ScatterSpec};
pub use sky::{AerialSky, CloudSky, DeepObject, SpaceSky, ExtraSun, drawn_colors, Planet, PlanetKind, SkyMood, SkySpec};
pub use cavern::{cavern_mesh, CavernSpec};
pub use trail::{near_trail, trail_grade, trail_paint, trail_points, TrailGrade, TrailPaint, TrailPoint, TrailSpec};
pub use waterfall::{waterfall_mesh, waterfall_path, WaterfallSpec};
pub use paint::{paint_batches, PaintBatch, PaintShape, PaintSpec};
pub use params::{is_visible, ParamSpec, ParamTarget, ShowWhen, Shuffle, Align, ring_square_to};
pub use state::{StageAnchor, StagePlacement, FogSpec, MaterialKind, MaterialSpec, WaterSpec, Follow, GroundShape, GroundSpec, ModelContext, PlatformSpec, RocksSpec, SolidShape, SolidSpec, SpotSpec, RollSpec, StageState, TextureSpec, Repeat, WallImage, WallShape, WallSide, WallSpec};
pub use texture::Procedural;
pub use terrain::{rock_matrices, rock_matrices_buried, rock_matrices_on, terrain_height, terrain_tint, Bake, TerrainMesh, TerrainParams};

// The examples of the README and of docs/ are compiled and run with the tests.
#[cfg(doctest)]
mod guides {
    #[doc = include_str!("../README.md")]
    pub struct Readme;
    #[doc = include_str!("../../../docs/STAGING.md")]
    pub struct Staging;
}
