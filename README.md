<div align="center">

<picture>
<source media="(prefers-color-scheme: dark)" srcset="assets/mark-ondark.svg"> <img src="assets/mark.svg"
alt="swath" height="72">
</picture>

# swath

**A pure-Rust alternative to libvips: a drop-in for the libvips crate 2.3 for thumbnails, resizing and JPEG/PNG/WebP, with no C dependency.**

The same `VipsApp`, `VipsImage` and `ops::*` paths, names, signatures, option structs and error texts as the `libvips`
crate for its thumbnail and resize pipeline, behaving like libvips 8.19, with no C library to install. MIT OR
Apache-2.0, no `unsafe`.

[![crates.io](https://img.shields.io/crates/v/swath?style=flat-square&color=0e7490)](https://crates.io/crates/swath)
[![docs.rs](https://img.shields.io/docsrs/swath?style=flat-square)](https://docs.rs/swath)
[![CI](https://img.shields.io/github/actions/workflow/status/Avarok-Cybersecurity/swath/ci.yml?branch=main&label=CI&style=flat-square)](https://github.com/Avarok-Cybersecurity/swath/actions/workflows/ci.yml)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat-square)](#license)
[![MSRV](https://img.shields.io/badge/MSRV-1.85-6E59A5?style=flat-square)](#compatibility)
[![drop-in](https://img.shields.io/badge/libvips%20differential-suite%20passing-0e7490?style=flat-square)](docs/design/05-proof.md)
[![speed](https://img.shields.io/badge/one%20thread-1.17%C3%97%E2%80%932.21%C3%97%20faster%20than%20libvips-0e7490?style=flat-square)](#benchmarks)

[Quick start](#quick-start) · [Migrating from the libvips crate](#migrating-from-the-libvips-crate) ·
[Benchmarks](#benchmarks) · [Limits](#what-this-does-not-prove) · [FAQ](#questions-people-ask) · Website:
[swath.avarok.net](https://swath.avarok.net)

</div>

---

**Status.** Version 0.2.0, released 2026-12-24 on [crates.io](https://crates.io/crates/swath).

**What it is.** swath is an image-processing library for Rust: thumbnails, resize/reduce/shrink with libvips' eight
kernels, crop, embed, rotate, Gaussian blur, sharpen, convolution, colour-space conversion, and JPEG, PNG and WebP in
and out. Its public API is a drop-in for the [`libvips`](https://crates.io/crates/libvips) crate's operations in that
set, and its results follow libvips 8.19 (exact or within one level per sample, see [COMPAT](docs/COMPAT.md)).

**Why it exists.** The `libvips` crate binds the libvips C library, which must be installed with its dozens of format
libraries, links dynamically in practice (it is LGPL-2.1-or-later), gives `!Send` images, and does not build for
`wasm32-unknown-unknown`. swath is an independent implementation, written from a behavioural specification and the
ITU-T T.81, PNG and WebP standards, with none of those constraints.

**How fast.** **On one thread each, swath is faster than libvips 8.19 on every workload measured**, for JPEG and PNG
input: 1.22×–1.37× on 400 px thumbnails, 1.17×–1.28× on libvips' own benchmark shape (crop, shrink, sharpen, save) and
1.24×–2.21× on decode and re-encode (Apple M3 Max, 12–24-megapixel camera photos, `VIPS_CONCURRENCY=1`). So batch
servers that run one image per core gain too. With default threads the JPEG gap widens to 4.5×–8.9×, because swath also
decodes one JPEG on every core (speculative parallel Huffman decoding) and encodes in parallel segments. Details in
[Benchmarks](#benchmarks).

```toml
[dependencies]
swath = "=0.2.0"
```

## Quick start

```rust
use swath::{ops, VipsApp, VipsImage};

fn main() -> swath::Result<()> {
    let _app = VipsApp::new("example", false)?;
    let thumb = ops::thumbnail("photo.jpg", 400)?;          // fits a 400×400 box, EXIF-rotated
    ops::jpegsave(&thumb, "photo-400.jpg")?;                 // quality 75, like libvips

    let img = VipsImage::new_from_file("photo.jpg")?;
    let blurred = ops::gaussblur(&img, 2.0)?;
    let small = ops::resize(&blurred, 0.25)?;                 // lanczos3 by default
    let png: Vec<u8> = small.image_write_to_buffer(".png")?;
    println!("{}×{}, {} bytes", small.get_width(), small.get_height(), png.len());
    Ok(())
}
```

## Migrating from the libvips crate

Rename the dependency; no `use` line or call changes:

```diff
 [dependencies]
- libvips = "2.3"
+ libvips = { package = "swath", version = "=0.2.0" }
```

The pin is exact, so no later version reaches you before you choose it. What a caller can notice ([docs/COMPAT.md](docs/COMPAT.md) has one row per function):

| area | difference |
|---|---|
| coverage | 76 of the crate's 472 `ops` functions (thumbnail, resample, geometry, filters, pixel ops, JPEG/PNG/WebP load and save); the rest are absent, so code that calls them does not compile |
| colour management | no ICC transforms: embedded profiles are kept as metadata; CMYK JPEGs load but cannot be converted to sRGB |
| JPEG save | baseline only: `interlace`, trellis and the other mozjpeg options are errors |
| PNG / WebP save | palette PNG and a few WebP options (`near_lossless`, `smart_subsample`, `target_size`, …) are errors |
| smart crop | `attention` and `entropy` use swath's own saliency measure and can choose a different window |
| threads | `VipsImage` is `Send + Sync`; the default worker count is the number of hardware threads |

The crate's own `Default` values are kept on purpose, including its surprising ones (`ThumbnailOptions::default()`
has `height: 1`); [COMPAT](docs/COMPAT.md#decisions-where-matching-the-crate-exactly-is-questionable) says what to
write instead.

## Benchmarks

Each library is called the way its documentation shows, on three CC0 photographs from Wikimedia Commons
([`bench/fixtures.json`](bench/fixtures.json)), and every job ends in an encoded JPEG. Method:
[docs/design/06-bench.md](docs/design/06-bench.md).

<!-- bench:start (generated by scripts/bench-charts.mjs; do not edit) -->
Machine: Apple M3 Max, 16 cores, 64 GB, Darwin 27.2.0, rustc 1.100.1 (20ddd0171 2026-11-25); 1-minute load 4.37–8.62 during the one-thread run and 3.15–7.19 during the default-threads run (the machine is shared). Versions: swath 0.2.0; libvips vips-8.19.0 (libvips crate 2.3.0); fast_image_resize 6.2.0 + image 0.25.10; image 0.25.10. One thread means `SWATH_CONCURRENCY=1`, `VIPS_CONCURRENCY=1`, `RAYON_NUM_THREADS=1`. Each cell is the median of 5 fresh processes; each process reports the median of 5 timed runs after a warm-up. "÷ swath" is the other library's time divided by swath's (above 1× means swath is faster). Inputs: three CC0 camera photos as JPEG and as PNG (`-png`, written with libvips' default PNG settings). Tables with fast_image_resize and image as well: [docs/BENCHMARKS.md](docs/BENCHMARKS.md). Raw data: [`bench/results/2026-12-24-apple-m3-max.jsonl`](bench/results/2026-12-24-apple-m3-max.jsonl), [`bench/results/2026-12-24-apple-m3-max-1thread.jsonl`](bench/results/2026-12-24-apple-m3-max-1thread.jsonl).

### Thumbnail into a 400 px box, then JPEG Q75

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/bench-thumbnail-400-dark.svg">
  <img src="assets/bench-thumbnail-400.svg" alt="Thumbnail into a 400 px box, then JPEG Q75: milliseconds per image for each library, as in the table below" width="100%">
</picture>

| image | swath, 1 thread | libvips, 1 thread | libvips ÷ swath | swath, all cores | libvips, all cores | libvips ÷ swath |
|---|---:|---:|---:|---:|---:|---:|
| car-5472 | 43.5 ms | 59.6 ms | **1.37×** | 7.66 ms | 60.1 ms | **7.85×** |
| square-5664 | 42.8 ms | 53.0 ms | **1.24×** | 7.97 ms | 52.7 ms | **6.61×** |
| phone-4032 | 17.4 ms | 21.9 ms | **1.26×** | 4.62 ms | 22.2 ms | **4.82×** |
| car-5472-png | 95.9 ms | 122 ms | **1.27×** | 87.7 ms | 118 ms | **1.35×** |
| square-5664-png | 105 ms | 135 ms | **1.29×** | 96.2 ms | 138 ms | **1.43×** |
| phone-4032-png | 63.6 ms | 77.5 ms | **1.22×** | 55.6 ms | 76.5 ms | **1.38×** |

### libvips' benchmark shape: crop, shrink 10%, 3×3 sharpen, JPEG Q75

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/bench-vips-bench-dark.svg">
  <img src="assets/bench-vips-bench.svg" alt="libvips' benchmark shape: crop, shrink 10%, 3×3 sharpen, JPEG Q75: milliseconds per image for each library, as in the table below" width="100%">
</picture>

| image | swath, 1 thread | libvips, 1 thread | libvips ÷ swath | swath, all cores | libvips, all cores | libvips ÷ swath |
|---|---:|---:|---:|---:|---:|---:|
| car-5472 | 122 ms | 156 ms | **1.28×** | 16.8 ms | 109 ms | **6.47×** |
| square-5664 | 139 ms | 161 ms | **1.17×** | 21.0 ms | 104 ms | **4.96×** |
| phone-4032 | 63.6 ms | 77.6 ms | **1.22×** | 11.3 ms | 50.8 ms | **4.51×** |
| car-5472-png | 150 ms | 190 ms | **1.27×** | 97.4 ms | 142 ms | **1.45×** |
| square-5664-png | 174 ms | 217 ms | **1.25×** | 108 ms | 164 ms | **1.51×** |
| phone-4032-png | 96.5 ms | 119 ms | **1.23×** | 63.1 ms | 91.4 ms | **1.45×** |

### Decode, then re-encode (JPEG Q75; PNG at libvips' default settings)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/bench-transcode-dark.svg">
  <img src="assets/bench-transcode.svg" alt="Decode, then re-encode (JPEG Q75; PNG at libvips' default settings): milliseconds per image for each library, as in the table below" width="100%">
</picture>

| image | swath, 1 thread | libvips, 1 thread | libvips ÷ swath | swath, all cores | libvips, all cores | libvips ÷ swath |
|---|---:|---:|---:|---:|---:|---:|
| car-5472 | 82.5 ms | 111 ms | **1.34×** | 12.2 ms | 109 ms | **8.91×** |
| square-5664 | 85.9 ms | 106 ms | **1.24×** | 13.1 ms | 108 ms | **8.21×** |
| phone-4032 | 41.4 ms | 53.2 ms | **1.29×** | 7.86 ms | 52.6 ms | **6.69×** |
| car-5472-png | 641 ms | 1149 ms | **1.79×** | 143 ms | 1132 ms | **7.92×** |
| square-5664-png | 823 ms | 1816 ms | **2.21×** | 165 ms | 1760 ms | **10.65×** |
| phone-4032-png | 415 ms | 730 ms | **1.76×** | 92.8 ms | 727 ms | **7.83×** |

<!-- bench:end -->

### How it compares

| | swath 0.2 | libvips crate 2.3 (libvips 8.19) | fast_image_resize 6.2 + image | image 0.25 |
|---|---|---|---|---|
| language | Rust, no `unsafe` | C library + Rust bindings | Rust (SIMD, `unsafe`) | Rust |
| licence | MIT OR Apache-2.0 | LGPL-2.1-or-later (library), MIT (bindings) | MIT OR Apache-2.0 | MIT OR Apache-2.0 |
| one JPEG decoded on several cores | yes | no | no | no |
| shrink-on-load for thumbnails | yes (1/2, 1/4, 1/8) | yes | no | no |
| `wasm32-unknown-unknown` | yes | no | yes | yes |
| [dependencies](docs/DEPENDENCIES.md), all levels | 28 | 7, and the C library libvips with its own | not counted | not counted |
| `ops` functions | 76 | 472 | resize only | basic operations |

## What this does not prove

- **More than 1.3× everywhere.** On one thread, five of the eighteen rows reach 1.3× or more; the slowest is libvips'
  benchmark shape on the square photo at 1.17×. PNG thumbnails are bound by inflating the file (1.22×–1.29×).
- **PNG file size.** swath's PNG output is 5%–10% larger than libvips' at the same settings (a different deflate match
  finder). `image` 0.25 re-encodes these PNGs about 3× faster than swath and writes smaller files.
- **Other machines.** Measured on one Apple M3 Max (16 cores); x86 and smaller core counts are not yet measured.
- **Other inputs.** Three camera photos (two 4:2:0 JPEGs and one 4:2:2), and the same photos as PNG; progressive JPEGs,
  WebP and very small images are tested for correctness, not benchmarked.
- **Memory.** swath streams row bands where an operation allows it, but holds the entropy-decoded JPEG (as planes) at
  load: about 50–80 MB peak on these photos at one thread ([pipeline design](docs/design/08-pipeline.md)).
- **Exact pixels.** Results match libvips 8.19 exactly or within one level per sample on the recorded oracle cases;
  residual cases are listed in [docs/design/resample-residuals.md](docs/design/resample-residuals.md). A JPEG saved
  as JPEG with nothing applied skips colour conversion: its pixels differ from libvips' (49–55 dB PSNR) while staying
  as close to the source as libvips' output is.
- **The libvips test suite.** It is Python driving libvips through pyvips and cannot run against a Rust crate; the
  black-box oracle and the live differential tests stand in for it ([proof plan](docs/design/05-proof.md)).

## Compatibility

Rust 1.85 or newer. `swath-core` and `swath-jpeg` are `no_std` + `alloc`; the whole library builds for
`wasm32-unknown-unknown`. Tested on Linux, macOS and Windows in CI. API: the `libvips` crate 2.3.0; behaviour:
libvips 8.19.0. Item-by-item status: [docs/COMPAT.md](docs/COMPAT.md).

## How it works

A JPEG's entropy-coded data is one long Huffman bit stream, which libjpeg-style decoders read on one thread. swath cuts
it into chunks, decodes each chunk on its own core from a guessed starting state, and uses the fact that Huffman codes
resynchronise to find where each guess becomes exact; the result is byte-identical to a sequential decode, which the
tests check. For thumbnails the inverse DCT keeps only the low frequencies (1/2, 1/4 or 1/8 size). Resampling,
blur, sharpen and colour conversion run in parallel bands with fixed-point arithmetic that matches libvips' rounding,
and the JPEG and PNG encoders compress in parallel segments. Design: [docs/DESIGN.md](docs/DESIGN.md).

## Questions people ask

**Is swath faster than libvips?** Yes, on every workload measured, on one thread and on all cores. With one thread
each it is 1.17×–2.21× faster; with default threads 4.5×–8.9× on JPEG and 1.35×–10.7× on PNG pipelines (Apple M3
Max). Other machines are not yet measured.

**Can I use it in a commercial or closed-source project?** Yes. swath is licensed MIT OR Apache-2.0 at your option,
links no C library, and depends on no copyleft crate, so static linking places no obligation on your code.

**How do I migrate from the libvips crate?** Change `libvips = "2.3"` to `libvips = { package = "swath", version =
"=0.2.0" }` in Cargo.toml. Code that uses operations outside swath's 76 will not compile; COMPAT lists them.

**Is it a Rust alternative to sharp (Node.js)?** Not yet: swath has no JavaScript API. Its wasm build runs in browsers;
the reasons for starting with Rust are in [docs/design/01-interface.md](docs/design/01-interface.md).

**Does it run in WebAssembly?** Yes: it builds for `wasm32-unknown-unknown` with no C toolchain and runs on the
calling thread there ([`wasm/`](wasm)). In Chromium it starts faster than wasm-vips and downloads less, but once warm it
is slightly slower, because the multi-core decode is not available; [bench/browser](bench/browser) has the numbers.

**Does it handle HEIC?** No. For HEIC/HEIF decoding in pure Rust see [heic-rs](https://github.com/tbraun96/heic-rs).

## Contributing and security

See [CONTRIBUTING.md](CONTRIBUTING.md) (clean-room rules apply: never consult libvips' source) and report
vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in swath by you, as
defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions. See
[NOTICE](NOTICE) for how it was written.

---
<!-- more-software:begin -->Enjoy superior, free, open-source, non-GPL licensed software? Consider following Thomas Braun
([GitHub](https://github.com/tbraun96) ◆ [thomaspbraun.com](https://thomaspbraun.com) ◆ [LinkedIn](https://linkedin.com/in/tpbraun) ◆ [Medium Blog](https://blog.thomaspbraun.com/)).
Here's a list of more software: [leafmark](https://leafmark.avarok.net) (PDF to Markdown) ◆ [scribal](https://scribal.avarok.net) (HTML to Markdown) ◆ [perennial](https://perennial.avarok.net) (persistent collections) ◆ [tinto](https://tinto.avarok.net) (terminal colours) ◆ [heic-rs](https://heic-rs.avarok.net) (HEIC codec) ◆ [heapdex](https://heapdex.avarok.net) (indexed priority queue) ◆ [glance](https://glance.avarok.net/) (accessibility checker) ◆ [contourist](https://contourist.avarok.net) (bitmap to SVG tracing) ◆ [figtrim](https://figtrim.avarok.net) (short float formatting) ◆ [hueline](https://hueline.avarok.net) (ANSI to HTML) ◆ [spanwise](https://spanwise.avarok.net) (intervals for Python) ◆ [vtgrid](https://vtgrid.avarok.net) (terminal screen for Python) ◆ [geocrumb](https://geocrumb.avarok.net) (geohashes for Python) ◆ [flintstack](https://flintstack.avarok.net) (flame graphs) ◆ [leaptick](https://leaptick.avarok.net) (time scales and epochs) ◆ [atlas](https://atlasinference.io) (LLM inference engine) ◆ [dgx-vllm](https://github.com/Avarok-Cybersecurity/dgx-vllm) (vLLM for DGX) ◆ [Citadel Workspace](https://work.avarok.net) (post-quantum workspace) ◆ [Citadel Protocol SDK](https://avarok.net) (post-quantum encryption SDK) ◆ [vortex](https://vortex.avarok.net) (worker pool) ◆ [zstd-rs](https://zstd-rs.avarok.net) (Zstandard codec) ◆ [rsadb](https://rsadb.avarok.net) (Android Debug Bridge client) ◆ [lattice-db](https://avarok-cybersecurity.github.io/lattice-db/) (graph and vector database) ◆ [rillz](https://github.com/Avarok-Cybersecurity/rillz) (small-frame lossless codec) ◆ [geoharness](https://geo.avarok.net) (site build and deploy) ◆ [ccox](https://github.com/Avarok-Cybersecurity/ccox) (code compliance checks) ◆ [atsgate](https://ats.express) (resume scorer)<!-- more-software:end -->
