# CLAUDE.md

Guidance for Claude Code in this repository.

## What this is

`tessera-engine`: what is displayed. Crates: `tessera-stage` (sky, ground, lights, presets, shooting cameras; no GPU), `tessera-timeline` (tracks, keyframes, cuts, links; no GPU), `tessera-player` (the living scene shared by every viewer: view camera, shots, setting, animation, captures; no UI or window, runs in a browser too), `tessera-render` (wgpu, `.wgsl` shaders), `tessera-web` (the JavaScript API of the viewer, wasm only).

Dependency rule: `tessera-studio` → `tessera-engine` → `tessera-core`. **Engine never depends on studio.** The standalone viewer (`tessera-web`) must never pull `egui`, `winit` or `egui-wgpu`: `cargo tree -p tessera-web --target wasm32-unknown-unknown` must show none of them. Anything that touches egui lives in `tessera-studio`.

## Commands

- Tests: `cargo test --workspace` (one test: `cargo test -p <crate> <name>`). Wasm-only crates are empty off `wasm32`.
- wasm check: `cargo check -p tessera-web --target wasm32-unknown-unknown`.
- Viewer web: sources in `web/src` (the element, its loader, the iframe bridge, `demo/`), build `web/build.sh` into `web/dist` (served folder and root of the npm package; `--no-ldraw`, `--no-wasm`). Local demo and acceptance scripts: `web/dev.sh`, then <http://127.0.0.1:8000/demo/> (models in `web/src/demo/models/`). npm package `@tessera/viewer` (`web/package.json`, packed from `web/dist`), released by the workflow `.github/workflows/viewer-package.yml` on a `viewer-vX.Y.Z` tag. `wasm-bindgen-cli` must equal the crate's version (see `Cargo.lock`).
- `crates/tessera-serve` is the development web server (no-cache, listing, links followed), used by `web/dev.sh` and by the studio's `make serve-web`. Never published (`publish = false`).
- `make` alone lists the commands (`web`, `dev`, `pack`, `demo-test`, `test`, `check`, `check-wasm`...).
- The whole suite is checked by `scripts/check-all.sh` at the root of the working folder.

## Setting: placement and size

`StageState::placement` (`tessera-stage/src/state.rs`): anchor `Origin` (default: ground at 0/0/0) or `Model`, and `scale`. `StageState::placed(&ctx)` gives the context the setting is built in; the renderer, the light gizmos and `floor_y` use it; cameras and points of interest keep the model's context. New code that places a setting element with a `ModelContext` must go through `placed`.

## Viewer web scripts

Any change to what `<tessera-viewer>` does (`web/src/tessera-viewer.js`: method, attribute, event) must update the acceptance scripts in `web/src/demo/js/scripts.js`, the types in `web/src/tessera-viewer.d.ts` and `RECETTE_RELEASE.md` (root of the working folder) in the same work. `node --test web/test/*.test.mjs` reports what no script covers.

## Documentation

The `docs/*.md` files and the README of each crate are the **source** of the developer documentation published at <https://tessera-bricks.github.io/docs/developer/engine/>. Rust examples in them are compiled by `cargo test`: keep them working.

**When you add, change, rename or delete a file in `docs/` (or a crate README, or the README at the root), rebuild the published copy in the same work:**

1. From `../tessera-bricks.github.io/`: `make import-docs` (script `docs/tools/import-dev-docs.py`). A new page must first be added to the `PAGES` list of that script; a deleted one removed from it.
2. Check the site still builds: `cd docs && npm run build`.
3. Tell the user that the site repository has generated files to commit (`docs/src/content/docs/developer/` and `en/developer/`). Never edit those files by hand.

User-facing documentation (installation, shortcuts, files, command line, MCP) is written on the site itself, in `../tessera-bricks.github.io/docs/src/content/docs/`, not here.

## Git

Ask the user before every commit, even if an earlier one was approved; never commit on your own initiative. Commit messages are in English, in Conventional Commits format (`type(scope): description`: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`; `!` or a `BREAKING CHANGE:` footer for a breaking change). Imperative, lowercase, no final period, 72 characters at most; the body says why. Group related work: one readable change per commit, not one per step.

## Language

Everything in this repository (Markdown, comments, commit messages, `locales/en.txt`) is in **English**. Only `locales/fr.txt` holds French strings. Do not write the word LEGO in texts, say "brick" (except in trademark notices and when naming a third party's file format).
