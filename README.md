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
[![speed](https://img.shields.io/badge/multi--core%20thumbnails-up%20to%206.3%C3%97%20faster%20than%20libvips-0e7490?style=flat-square)](#benchmarks)

[Quick start](#quick-start) · [Migrating from the libvips crate](#migrating-from-the-libvips-crate) ·
[Benchmarks](#benchmarks) · [Limits](#what-this-does-not-prove) · [FAQ](#questions-people-ask) · Website:
[swath.avarok.net](https://swath.avarok.net)

</div>

---

**Status.** Version 0.1.0, released 2026-12-23 on [crates.io](https://crates.io/crates/swath).

**What it is.** swath is an image-processing library for Rust: thumbnails, resize/reduce/shrink with libvips' eight
kernels, crop, embed, rotate, Gaussian blur, sharpen, convolution, colour-space conversion, and JPEG, PNG and WebP in
and out. Its public API is a drop-in for the [`libvips`](https://crates.io/crates/libvips) crate's operations in that
set, and its results follow libvips 8.19 (exact or within one level per sample, see [COMPAT](docs/COMPAT.md)).

**Why it exists.** The `libvips` crate binds the libvips C library, which must be installed with its dozens of format
libraries, links dynamically in practice (it is LGPL-2.1-or-later), gives `!Send` images, and does not build for
`wasm32-unknown-unknown`. swath is an independent implementation, written from a behavioural specification and the
ITU-T T.81, PNG and WebP standards, with none of those constraints.

**How fast.** With default threads on an Apple M3 Max, a 400 px thumbnail of a 12–24-megapixel camera JPEG is **3.9×–6.3×
faster than libvips 8.19** and 5.4×–8.0× faster than `fast_image_resize` 6.2 with `image`; libvips' own benchmark
shape (crop, shrink, sharpen, save) is 2.5×–3.2× faster. The speed comes from decoding one JPEG on every core
(speculative parallel Huffman decoding), downscaling in the DCT domain, and encoding in parallel segments. **On one
thread libvips is faster** (swath runs at 0.5×–0.9× its speed), so for batch jobs that already keep every core busy,
expect no gain. Details in [Benchmarks](#benchmarks).

```toml
[dependencies]
swath = "0.1"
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
+ libvips = { package = "swath", version = "0.1" }
```

What a caller can notice ([docs/COMPAT.md](docs/COMPAT.md) has one row per function):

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
Machine: Apple M3 Max, 16 cores, 64 GB, Darwin 27.2.0, rustc 1.100.1 (20ddd0171 2026-11-25); 1-minute load 6.01–9.6 during the run. Versions: swath 0.1.0; libvips vips-8.19.0 (libvips crate 2.3.0); fast_image_resize 6.2.0 + image 0.25.10; image 0.25.10. Each cell is the median of 5 fresh processes; each process reports the median of 5 timed runs after a warm-up. "÷ swath" is the other library's time divided by swath's (above 1× means swath is faster). Raw data: [`bench/results/2026-12-23-apple-m3-max.jsonl`](bench/results/2026-12-23-apple-m3-max.jsonl), [`bench/results/2026-12-23-apple-m3-max-1thread.jsonl`](bench/results/2026-12-23-apple-m3-max-1thread.jsonl).

### Thumbnail into a 400 px box, then JPEG Q75

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/bench-thumbnail-400-dark.svg">
  <img src="assets/bench-thumbnail-400.svg" alt="Thumbnail into a 400 px box, then JPEG Q75: milliseconds per image for each library, as in the table below" width="100%">
</picture>

| image | swath 0.1.0 | libvips 8.19.0 | fast_image_resize 6.2 + image | image 0.25 | libvips ÷ swath | fast_image_resize ÷ swath | image ÷ swath |
|---|---:|---:|---:|---:|---:|---:|---:|
| car-5472 | 9.84 ms | 62.3 ms | 78.7 ms | 191 ms | 6.3× | 8.0× | 19.4× |
| square-5664 | 9.96 ms | 53.1 ms | 72.6 ms | 248 ms | 5.3× | 7.3× | 24.9× |
| phone-4032 | 5.84 ms | 22.7 ms | 31.3 ms | 102 ms | 3.9× | 5.4× | 17.5× |

One thread each (`SWATH_CONCURRENCY=1`, `VIPS_CONCURRENCY=1`, `RAYON_NUM_THREADS=1`):

| image | swath 0.1.0 | libvips 8.19.0 | fast_image_resize 6.2 + image | image 0.25 | libvips ÷ swath | fast_image_resize ÷ swath | image ÷ swath |
|---|---:|---:|---:|---:|---:|---:|---:|
| car-5472 | 70.3 ms | 62.2 ms | 97.5 ms | 190 ms | 0.9× | 1.4× | 2.7× |
| square-5664 | 63.8 ms | 53.4 ms | 93.7 ms | 211 ms | 0.8× | 1.5× | 3.3× |
| phone-4032 | 27.4 ms | 22.6 ms | 41.3 ms | 104 ms | 0.8× | 1.5× | 3.8× |

### libvips' benchmark shape: crop, shrink 10%, 3×3 sharpen, JPEG Q75

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/bench-vips-bench-dark.svg">
  <img src="assets/bench-vips-bench.svg" alt="libvips' benchmark shape: crop, shrink 10%, 3×3 sharpen, JPEG Q75: milliseconds per image for each library, as in the table below" width="100%">
</picture>

| image | swath 0.1.0 | libvips 8.19.0 | fast_image_resize 6.2 + image | image 0.25 | libvips ÷ swath | fast_image_resize ÷ swath | image ÷ swath |
|---|---:|---:|---:|---:|---:|---:|---:|
| car-5472 | 34.5 ms | 109 ms | 333 ms | 534 ms | 3.2× | 9.6× | 15.5× |
| square-5664 | 41.3 ms | 106 ms | 393 ms | 637 ms | 2.6× | 9.5× | 15.4× |
| phone-4032 | 21.2 ms | 52.4 ms | 195 ms | 313 ms | 2.5× | 9.2× | 14.8× |

One thread each (`SWATH_CONCURRENCY=1`, `VIPS_CONCURRENCY=1`, `RAYON_NUM_THREADS=1`):

| image | swath 0.1.0 | libvips 8.19.0 | fast_image_resize 6.2 + image | image 0.25 | libvips ÷ swath | fast_image_resize ÷ swath | image ÷ swath |
|---|---:|---:|---:|---:|---:|---:|---:|
| car-5472 | 271 ms | 157 ms | 418 ms | 526 ms | 0.6× | 1.5× | 1.9× |
| square-5664 | 310 ms | 163 ms | 490 ms | 625 ms | 0.5× | 1.6× | 2.0× |
| phone-4032 | 148 ms | 78.1 ms | 244 ms | 311 ms | 0.5× | 1.7× | 2.1× |

### Decode, then JPEG Q75

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/bench-transcode-dark.svg">
  <img src="assets/bench-transcode.svg" alt="Decode, then JPEG Q75: milliseconds per image for each library, as in the table below" width="100%">
</picture>

| image | swath 0.1.0 | libvips 8.19.0 | fast_image_resize 6.2 + image | image 0.25 | libvips ÷ swath | fast_image_resize ÷ swath | image ÷ swath |
|---|---:|---:|---:|---:|---:|---:|---:|
| car-5472 | 22.8 ms | 112 ms | 213 ms | 212 ms | 4.9× | 9.4× | 9.3× |
| square-5664 | 39.6 ms | 111 ms | 244 ms | 245 ms | 2.8× | 6.1× | 6.2× |
| phone-4032 | 13.8 ms | 54.3 ms | 129 ms | 127 ms | 3.9× | 9.3× | 9.2× |

One thread each (`SWATH_CONCURRENCY=1`, `VIPS_CONCURRENCY=1`, `RAYON_NUM_THREADS=1`):

| image | swath 0.1.0 | libvips 8.19.0 | fast_image_resize 6.2 + image | image 0.25 | libvips ÷ swath | fast_image_resize ÷ swath | image ÷ swath |
|---|---:|---:|---:|---:|---:|---:|---:|
| car-5472 | 169 ms | 110 ms | 211 ms | 210 ms | 0.7× | 1.3× | 1.2× |
| square-5664 | 182 ms | 109 ms | 245 ms | 244 ms | 0.6× | 1.4× | 1.3× |
| phone-4032 | 89.8 ms | 53.3 ms | 126 ms | 128 ms | 0.6× | 1.4× | 1.4× |

<!-- bench:end -->

### How it compares

| | swath 0.1 | libvips crate 2.3 (libvips 8.19) | fast_image_resize 6.2 + image | image 0.25 |
|---|---|---|---|---|
| language | Rust, no `unsafe` | C library + Rust bindings | Rust (SIMD, `unsafe`) | Rust |
| licence | MIT OR Apache-2.0 | LGPL-2.1-or-later (library), MIT (bindings) | MIT OR Apache-2.0 | MIT OR Apache-2.0 |
| one JPEG decoded on several cores | yes | no | no | no |
| shrink-on-load for thumbnails | yes (1/2, 1/4, 1/8) | yes | no | no |
| `wasm32-unknown-unknown` | yes | no | yes | yes |
| `ops` functions | 76 | 472 | resize only | basic operations |

## What this does not prove

- **Batch throughput.** With one thread each, libvips is faster on every workload here (swath at 0.5×–0.9×). A server
  that already runs one image per core will not get the multi-core speed-up.
- **Other machines.** Measured on one Apple M3 Max (16 cores); x86 and smaller core counts are not yet measured.
- **Other inputs.** Three baseline 4:2:0 camera JPEGs; progressive JPEGs, PNG- and WebP-heavy pipelines and very small
  images are tested for correctness, not benchmarked.
- **Memory.** swath holds the decoded image (at the reduced size for thumbnails) where libvips streams regions; peak
  memory is not yet measured.
- **Exact pixels.** Results match libvips 8.19 exactly or within one level per sample on the recorded oracle cases;
  residual cases are listed in [docs/design/resample-residuals.md](docs/design/resample-residuals.md).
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

**Is swath faster than libvips?** For one image at a time on a multi-core machine, yes: 3.9×–6.3× on thumbnails and
2.5×–3.2× on libvips' own benchmark shape on an Apple M3 Max. On a single thread libvips is faster (swath at
0.5×–0.9×), so batch servers that already use every core should measure before switching.

**Can I use it in a commercial or closed-source project?** Yes. swath is licensed MIT OR Apache-2.0 at your option,
links no C library, and depends on no copyleft crate, so static linking places no obligation on your code.

**How do I migrate from the libvips crate?** Change `libvips = "2.3"` to `libvips = { package = "swath", version =
"0.1" }` in Cargo.toml. Code that uses operations outside swath's 76 will not compile; COMPAT lists them.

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
Enjoy superior, free, open-source, non-GPL licensed software? Consider following Thomas Braun
([GitHub](https://github.com/tbraun96) ◆ [thomaspbraun.com](https://thomaspbraun.com) ◆ [LinkedIn](https://linkedin.com/in/tpbraun) ◆ [Medium Blog](https://blog.thomaspbraun.com/)).
Here's a list of more software: [heic-rs](https://heic-rs.avarok.net) (HEIC codec) ◆ [vortex](https://vortex.avarok.net) (worker pool) ◆ [perennial](https://perennial.avarok.net) (persistent collections) ◆ [glance](https://glance.avarok.net) (accessibility checker) ◆ [heapdex](https://heapdex.avarok.net) (indexed priority queue) ◆ [zstd-rs](https://github.com/Avarok-Cybersecurity/zstd-rs) (Zstandard codec) ◆ [rsadb](https://github.com/tbraun96/rsadb) (Android Debug Bridge client)
