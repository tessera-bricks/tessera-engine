# Building instructions

The steps come from the model (`0 STEP` lines, read by `tessera-core`). What the author decides — views, arrows, highlights, chapters, page layout — is a `Notice` (`tessera-stage`, JSON). `tessera-render` draws the pictures and composes the pages.

```rust
use tessera_stage::Notice;

let mut notice = Notice::default();
notice.layout.steps_per_page = 2;
notice.spec_mut(3).no_arrows = true;
let back = Notice::from_json(&notice.to_json())?;
assert!(back.spec(3).no_arrows && !back.spec(4).no_arrows);
# Ok::<(), String>(())
```

## Pages

A booklet can have a cover (classic or full frame), chapter pages, step pages with the box of the parts to pick, and a parts list as pictures or as a table.

```rust,no_run
use tessera_core::{ColorTable, DirSource, GeometryBuilder, ModelData};
use tessera_render::{build_notice_pages, encode_pdf, BuildOptions, Renderer};
use tessera_stage::Notice;

fn export(renderer: &mut Renderer, builder: &mut GeometryBuilder<DirSource>, colors: &ColorTable, model: &ModelData) -> Result<(), String> {
    let pages = build_notice_pages(renderer, builder, colors, model, &Notice::default(), &BuildOptions::default())?;
    let pdf = encode_pdf(&pages, 150.0)?;
    std::fs::write("notice.pdf", pdf).map_err(|e| e.to_string())
}
```

`build_notice_pages` blocks and is not available in the browser. `NoticeBuild` draws the same pages a few at a time (`poll`), drawing first those asked for with `want`; `PdfWriter` takes pages one by one, so a long booklet never holds all its pixels.

`BuildOptions::max_bytes` caps the memory of the finished pages: a larger booklet is drawn smaller.

Pages are composed on the CPU (`notice_page/`); only the pictures of the model use the GPU.
