//! tessera-player: the live scene that every viewer shares.
//!
//! The desktop viewer, the editors and the web viewer all show the same thing: a model seen by a
//! view camera, in a setting (sky, ground, lights), with shooting cameras, an animation and the
//! ability to take pictures. That state and the rules that move it live here, with no egui and no
//! window, so there is one viewer to maintain; the applications only add a way to drive it (panels,
//! a mouse, a JavaScript API).
//!
//! Anything the user reads (texts) stays outside: this crate hands out plain data and message keys.
// Drawing code passes many values and nested arrays around.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

pub mod archive;
pub mod assembly;
pub mod compose;
pub mod exchange;
pub mod frame;
pub mod performance;
pub mod scene_file;
pub mod shots;
pub mod stage;
pub mod timeline;

// The examples of the README and of docs/ are compiled and run with the tests.
#[cfg(doctest)]
mod guides {
    #[doc = include_str!("../README.md")]
    pub struct Readme;
    #[doc = include_str!("../../../docs/PLAYER.md")]
    pub struct Player;
    #[doc = include_str!("../../../docs/ARCHIVE.md")]
    pub struct Files;
}
