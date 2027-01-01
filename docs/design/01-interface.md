# 1. The interface swath matches

## Which interface, and why

libvips is reached through many bindings: sharp (npm, about 192 million downloads a week),
pyvips, wasm-vips, and the `libvips` crate on crates.io (about 510,000 downloads in 90 days).
swath matches **the `libvips` crate 2.3.0** (`docs/spec/01*.md`), for the subset of operations
listed below, and behaves like **libvips 8.19.0** underneath (`docs/spec/02`–`05`).

The alternative was a sharp-compatible JavaScript API compiled to wasm. It was rejected for
0.1: sharp users on Node run libvips natively, with libjpeg-turbo's hand-written SIMD and every
core, and a wasm build without threads cannot be faster than that; a drop-in that makes its
users slower would contradict the reason to switch. Rust users of the `libvips` crate, on the
other hand, gain on every axis that the crate's own documentation and our recon list
(`docs/spec/00-recon.md`, "Weak spots"): no C toolchain, no system libvips and its dozens of
format libraries, no LGPL relinking obligation for static binaries, `Send + Sync` images, a
`wasm32-unknown-unknown` build, and (chapter 3) speed. A sharp-shaped JS binding over the same
core is a later, separate decision (`docs/spec/06-sharp-surface.md` is kept for it).

## Migration

```toml
[dependencies]
-libvips = "2.3"
+libvips = { package = "swath", version = "=0.2.0" }
```

Code keeps `use libvips::{ops, VipsApp, VipsImage};`. Every item swath provides has the same
path, name, signature, option struct fields, enum variants and discriminants as the crate.

## The MVP surface

| group | operations |
|---|---|
| app | `VipsApp::new`, `default`, `concurrency_set/get`, `version_string`, `error_buffer`, `error_clear`, `error`, `freeze_error_buffer`, `error_thaw`, cache setters/getters (accepted, no cache) |
| image | `new_from_file`, `new_from_buffer`, `new_from_memory`, `new_from_memory_copy`, `image_new_matrix_from_array`, getters (`get_width/height/bands/format/interpretation/orientation/xres/yres`), `image_hasalpha`, `image_write_to_file`, `image_write_to_buffer`, `image_write_to_memory` |
| thumbnail | `thumbnail`, `thumbnail_buffer`, `thumbnail_image` (+ `_with_opts`) |
| resample | `resize`, `reduce`, `reduceh`, `reducev`, `shrink`, `shrinkh`, `shrinkv` (+ `_with_opts`) |
| geometry | `extract_area`, `smartcrop`, `embed`, `gravity`, `flip`, `rot`, `rot45`, `autorot` (+ `_with_opts`) |
| filters | `gaussblur`, `sharpen`, `conv` (+ `_with_opts`) |
| pixels | `colourspace`, `flatten`, `invert`, `linear`, `cast`, `premultiply`, `unpremultiply` (+ `_with_opts`) |
| load | `jpegload`, `pngload`, `webpload` and their `_buffer` forms (+ `_with_opts`) |
| save | `jpegsave`, `pngsave`, `webpsave` and their `_buffer` forms (+ `_with_opts`) |

Everything else in the crate's 472 `ops` functions is **absent** in 0.1 (not stubbed): code that
calls it does not compile, which is more honest than a runtime error. `docs/COMPAT.md` has one
row per function, generated from `docs/spec/ops-list.txt`.

## Decisions where matching the crate exactly is questionable

| # | the crate does | swath does | why |
|---|---|---|---|
| D1 | `ThumbnailOptions::default()` has `height: 1` (1×1 output) | the same | drop-in means the same result for the same code; documented in COMPAT with the fix (`height: width`) |
| D2 | `ResizeOptions::default()` has `vscale: 0.0` (height 1) | the same | as D1 |
| D3 | `*_with_opts` savers default `profile: Some("sRGB")` | the same: embeds the sRGB profile | as D1 |
| D4 | `VipsImage` is `!Send + !Sync` | `Send + Sync` | a superset: code written for the crate compiles unchanged |
| D5 | errors are unit variants; the message is in a global error buffer | the same variants for the MVP ops, the same buffer text and accumulation | interface |
| D6 | one global `VipsApp` must outlive all images | `VipsApp` is still required to exist (its constructor sets concurrency and the buffer), but images do not borrow it | nothing breaks |

## Native API

Alongside the compatible surface, `swath::image::Image` with `swath_core` operations taking an
explicit executor is public, for callers who want no globals.
