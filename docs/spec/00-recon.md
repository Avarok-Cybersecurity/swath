# 00 — Recon (phase 0)

Written by the spec author (dirty side) on 2026-12-23. Everything here is from public pages,
registry metadata and black-box runs; no implementation source was opened. Sources: SOURCES.md.

## Versions matched

| Thing | Version | Notes |
|---|---|---|
| libvips (oracle) | **8.19.0** (Homebrew `/opt/homebrew/bin/vips`, `vips --version` = `vips-8.19.0`) | tag `v8.19.0` = commit `137905684a6826c2a52430a5e513f87f52c524a6`, released 2026-11-30 |
| `libvips` crate (crates.io) | **2.3.0** (latest, published 2026-06-19) | docs.rs build used for all signatures; it reports `version_string()` = `8.19.0` when linked to the Homebrew library |
| sharp (npm) | **0.35.6** | bundles its own prebuilt libvips **8.18.8** (not 8.19.0); `sharp.versions` also lists mozjpeg, libpng 1.6.59, libwebp 1.6.0, lcms 2.20, highway 1.4.0 |
| pyvips (PyPI) | 3.2.0 | MIT |
| wasm-vips (npm) | 0.0.20 | MIT, repo kleisauke/wasm-vips (902 stars) |

Version skew that matters: sharp's 8.18.8 and the CLI's 8.19.0 sample **upscaling** differently
(8.19.0 ChangeLog: "better centre sampling on resize upscale"). See 03-behaviour-resize.md §6.
Downscaling matched in every case tried.

## Licences

| Package | Licence (registry field) | Licence file read | Verdict |
|---|---|---|---|
| libvips | GitHub API: `LGPL-2.1`; README at v8.19.0 says **LGPL-2.1-or-later** | `LICENSE` at tag v8.19.0, blob sha `4362b49151d7b34ef83b3067a8f9c9f877d72a0e` — the GNU LGPL version 2.1 text | weak copyleft → **full clean room** (clean-room.md §1). The stricter reading (README's or-later + LGPL text) is the same class. |
| `libvips` crate | `MIT` (every recent version) | `LICENSE` in olxgroup-oss/libvips-rust-bindings, blob sha `0876556dfde3a0aecfa79673c0c464e1df39cd22`, "MIT License, Copyright (c) 2019-2024 OLX"; master commit at retrieval `ff505e3dae5bd8ce2ff15da3f5008ac7bffd0c06` | permissive, but it is a generated wrapper whose docs restate libvips' own parameter text; we copied only signatures, names and defaults (interface) |
| sharp | `Apache-2.0` | not read (only its docs site) | permissive; only the docs and black-box behaviour were used |
| vips-bench (benchmark harness) | **no licence** (GitHub reports none) | n/a | all rights reserved: its scripts were read only to learn the command lines; nothing is copied, the recipe is re-described in 07-benchmarks.md |

The crate's docs.rs pages embed a short example program from the crate's repository
(`examples/png_to_jpeg.rs`); it was seen but is **not** reproduced anywhere in this spec.

## Popularity (retrieved 2026-12-23)

| Package | Metric | Number |
|---|---|---|
| `libvips` crate | all-time downloads (crates.io API) | **1,539,418** |
| `libvips` crate | "recent" (90-day) downloads | **509,820** |
| `libvips` crate 2.3.0 | downloads of that version | 61,310 |
| `libvips` crate repo | GitHub stars | 136 (last push 2026-12-19) |
| sharp | npm downloads, week 2026-12-16..22 | **192,138,150** |
| sharp repo | stars | 32,953 |
| pyvips | PyPI downloads last week / month | **357,838** / 1,339,915 |
| wasm-vips | npm downloads, same week | **235,646** |
| libvips repo | stars | 11,910 |

The crates.io API answered normally (no 429) with a generic User-Agent.

## What libvips claims about speed

Source: the libvips wiki page "Speed and memory use" (edited 2026-04-12), README.

- Claim: libvips is "demand-driven, horizontally threaded"; compared to similar libraries it runs
  quickly and uses little memory.
- Benchmark workload (vips-bench): load an uncompressed **tiled TIFF, 10,000 x 10,000, 8-bit RGB**;
  crop 100 px off every edge; shrink by 10 % with **bilinear** (libvips: `reduce` by 1/0.9 with
  kernel linear); sharpen with a **3x3 convolution** (centre 16, the eight neighbours -1, scale 8,
  integer precision); save as TIFF. Some entries use JPEG or strip TIFF instead (noted per row).
- Hardware: **AMD Ryzen Threadripper PRO 3955WX, 16 cores, Ubuntu 25.04**; libvips 8.18;
  tests run 12 August 2025. Timing = fastest real time of five runs on a quiet machine, disc cache
  warm; peak memory by sampling RES with `ps` (units not stated on the page; MB by context).
- Selected rows (time s, peak mem, x slower than vips-c):

| program | version | time | peak mem | ratio |
|---|---|---|---|---|
| ppm-vips-c (PPM I/O) | 8.18 | 0.28 | 338.23 | 0.49 |
| tiffcp (copy only) | 4.4 | 0.54 | 582.71 | 0.95 |
| vips-cc (C++) | 8.18 | 0.55 | 94.77 | 0.96 |
| **vips-c** | 8.18 | **0.57** | **94.28** | 1.00 |
| vips.py (pyvips) | 8.18 | 0.69 | 109.08 | 1.21 |
| 1thr-vips-c (one worker) | 8.18 | 0.77 | 52.53 | 1.35 |
| jpg-vips-c (JPEG I/O) | 8.18 | 0.82 | 285.95 | 1.44 |
| vips-cli (vips command, temp files) | 8.18 | 1.25 | 330.76 | 2.19 |
| pillow-simd (single-threaded) | 9.5.0 | 1.51 | 1040.11 | 1.96 |
| gm (GraphicsMagick) | 1.4 | 2.05 | 1975.81 | 3.60 |
| ffmpeg | 7.1.1 | 2.06 | 1338.36 | 3.61 |
| opencv | 4.10 | 3.15 | 797.67 | 5.53 |
| oiio | 2.5.18 | 3.46 | 2236.57 | 6.07 |
| convert / magick (ImageMagick) | 7.1.1 | 4.44 / 4.41 | ~1500 | 7.79 / 7.74 |
| imagick (PHP) | 7.1.1 | 10.53 | 1527.00 | 18.47 |
| gmic | 2.9.4 | 11.63 | 2996.87 | 20.40 |

(The page's "x slower" column is not always time/0.57; it is reproduced as published.)

The page itself notes the test is I/O-heavy with little processing, which flatters libvips, and that
single-threaded libraries rank lower on a 16-core box. Our own reproduction on this machine is in
07-benchmarks.md.

## Test suite

- README: `meson test` runs a small C/shell suite; the "more comprehensive" suite is run with
  `pytest` from the source root after install. Listing of `test/` at v8.19.0 (names only):
  `test-suite/` (Python, pytest, driving libvips **through pyvips**), shell scripts
  `test_cli.sh`, `test_formats.sh`, `test_keep.sh`, `test_seq.sh`, `test_stall.sh`,
  `test_threading.sh`, `test_thumbnail.sh`, `test_token.sh`, C tests `test_connections.c`,
  `test_descriptors.c`, `test_timeout_gifsave.c`, `test_timeout_webpsave.c`, `test_token.c`.
- Licence: part of the LGPL repository. Per clean-room.md §2 it may be *run* against our package
  from CI at a pinned tag (it needs a pyvips-compatible binding, which swath will not have at first),
  never committed, and implementers see only pass/fail and assertion messages. Not read here.
- The repo also has `fuzz/` (OSS-Fuzz badge in README).

## Hardware it benchmarks on

Only the Threadripper PRO 3955WX (16C) result table is published on the wiki; no ARM/Apple numbers.
This spec's measurements: Apple M3 Max (12 workers reported by `sharp.concurrency()`; libvips
logged "threadpool completed with 4 workers" for a small thumbnail).

## Weak spots (opportunities for a pure-Rust library)

1. **C toolchain and system libraries.** The `libvips` crate links `-lvips -lglib-2.0 -lgobject-2.0`
   and needs libvips installed; on this Mac a plain `cargo build` failed with
   `ld: library 'vips' not found` until `RUSTFLAGS="-L /opt/homebrew/lib"` was set. Every format
   is a further system dependency (libjpeg/mozjpeg, libpng/libspng, libwebp, lcms2, libexif, ...).
   README lists dozens of optional dependencies discovered via pkg-config.
2. **LGPL static-linking constraints.** Static linking into a closed binary requires allowing users
   to relink (LGPL-2.1 §6); many shippers therefore dynamic-link or avoid libvips. sharp works
   around it by shipping prebuilt shared libvips per platform.
3. **WebAssembly.** wasm-vips exists but is an Emscripten build needing SharedArrayBuffer/pthreads
   (cross-origin isolation) for threads; the module is large. A pure-Rust `wasm32-unknown-unknown`
   build with no threads requirement is a clear differentiator.
4. **Thread safety in the Rust crate.** docs.rs: `VipsImage` is `!Send` and `!Sync`, and its doc says
   it is not thread safe; one global `VipsApp` must outlive all use.
5. **Error reporting in the crate.** Errors are bare unit variants (`ExtractAreaError`, ...); the
   message lives in a global error buffer (`app.error_buffer()`), which accumulates across calls
   until `error_clear()`. Measured: two failing extract_area calls leave the message twice.
6. **Footguns in the crate's `Default` option structs** (measured, see 01b): `ThumbnailOptions::default()`
   has `height: 1` (so `thumbnail_with_opts(path, 200, &Default::default())` returns a **1x1** image)
   and `ResizeOptions::default()` has `vscale: 0.0` (so `resize_with_opts(img, 0.5, &default)` turned
   400x300 into **200x1**). Save option defaults carry `profile: Some("sRGB")`, so `*_with_opts`
   saves embed an sRGB ICC profile while the plain `jpegsave` does not.
7. **Known issue themes** (most-commented open issues): HEIF colour management/clean aperture,
   animated HEIC/AVIF, EXIF handling, JXL memory use, `vips_find_trim` performance, `VIPS_INIT`
   occasionally hanging ~6 s, odd TIFF variants. 66 open issues at retrieval.
8. **Nearest-neighbour edge case** (measured): `resize --kernel nearest` errors with
   `subsample: parameter yfac not set` when an axis would shrink below one pixel (e.g. height 3 by 0.1).

## Patents

JPEG baseline (ITU-T T.81), PNG and WebP (RFC 9649) have no known active patent encumbrance for
the features in scope. HEIF/HEVC is out of scope (an existing pure-Rust HEIC decoder is reused).
The NOTICE should still state that the licence grants no patent licence for any standard.
