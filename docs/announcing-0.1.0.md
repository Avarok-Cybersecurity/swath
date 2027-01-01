# Announcing swath 0.1.0: a pure-Rust drop-in for the libvips crate with up to 6.3× faster thumbnails

swath 0.1.0 is a pure-Rust drop-in for the Rust `libvips` crate 2.3 whose 400 px JPEG thumbnails are 3.9× to 6.3× faster than libvips 8.19 with default threads (9.84 ms against 62.3 ms on a 5472-pixel camera photo, Apple M3 Max, 16 cores); on one thread libvips is faster.

By [Thomas Braun](https://thomaspbraun.com), founder of Avarok Cybersecurity and creator of the Citadel Protocol. Published 2026-12-23.

swath is an image-processing library for Rust: thumbnails, resize, crop, rotate, Gaussian blur,
sharpen, colour-space conversion, and JPEG, PNG and WebP in and out. It has the same `VipsApp`,
`VipsImage` and `ops::*` paths, names, signatures, option structs and error texts as the
[`libvips`](https://crates.io/crates/libvips) crate for 76 of its `ops` functions, and its results
follow [libvips](https://www.libvips.org/) 8.19. It links no C library, contains no `unsafe` code,
builds for `wasm32-unknown-unknown`, needs Rust 1.85 or newer and is licensed MIT OR Apache-2.0
([crates.io](https://crates.io/crates/swath), [docs.rs](https://docs.rs/swath)).

## What is swath?

swath covers the thumbnail and resize pipeline of the `libvips` crate: `thumbnail` with
shrink-on-load, resize, reduce and shrink with libvips' eight kernels, crop and smart crop, embed,
flip and rotate, Gaussian blur, sharpen and convolution, colour-space conversion and pixel
operations, and JPEG, PNG and WebP load and save. Results match libvips 8.19 exactly or within one
level per sample.

swath is an independent implementation. It was written from a behavioural specification and the
ITU-T T.81 (JPEG), PNG and WebP standards; its authors never consulted libvips' source. It owes its
interface to the `libvips` crate and its behaviour to libvips and their authors.

```rust
use swath::{ops, VipsApp, VipsImage};

fn main() -> swath::Result<()> {
    let _app = VipsApp::new("example", false)?;
    let thumb = ops::thumbnail("photo.jpg", 400)?;   // fits a 400×400 box, EXIF-rotated
    ops::jpegsave(&thumb, "photo-400.jpg")?;          // quality 75, like libvips

    let img = VipsImage::new_from_file("photo.jpg")?;
    let small = ops::resize(&ops::gaussblur(&img, 2.0)?, 0.25)?; // lanczos3 by default
    let png: Vec<u8> = small.image_write_to_buffer(".png")?;
    println!("{}×{}, {} bytes", small.get_width(), small.get_height(), png.len());
    Ok(())
}
```

## How do I switch from the libvips crate to swath?

Rename the dependency in Cargo.toml. No `use` line or call site has to change:

```diff
 [dependencies]
- libvips = "2.3"
+ libvips = { package = "swath", version = "=0.1.0" }
```

swath implements 76 of the crate's 472 `ops` functions; code that calls one of the others does not
compile, so nothing fails at run time. Other differences a caller can notice: no ICC colour
transforms (embedded profiles are kept as metadata), baseline-only JPEG save, a few PNG and WebP
save options that return errors, its own saliency measure for `attention` and `entropy` smart
crops, and `VipsImage` is `Send + Sync`. Every function has a row in
[the compatibility notes](https://swath.avarok.net/docs/compat/).

## How much faster is swath than libvips?

With default threads, a thumbnail into a 400 px box is 3.9× to 6.3× faster than libvips 8.19.0,
libvips' own benchmark shape (crop, shrink 10%, 3×3 sharpen, save) is 2.5× to 3.2× faster, and a
plain decode and re-encode is 2.8× to 4.9× faster. Every job ends in an encoded JPEG at quality 75.

| default threads | image | swath 0.1.0 | libvips 8.19.0 | libvips ÷ swath |
|---|---|---:|---:|---:|
| thumbnail 400 px | car-5472 | 9.84 ms | 62.3 ms | 6.3× |
| thumbnail 400 px | square-5664 | 9.96 ms | 53.1 ms | 5.3× |
| thumbnail 400 px | phone-4032 | 5.84 ms | 22.7 ms | 3.9× |
| crop, shrink, sharpen | car-5472 | 34.5 ms | 109 ms | 3.2× |
| crop, shrink, sharpen | square-5664 | 41.3 ms | 106 ms | 2.6× |
| crop, shrink, sharpen | phone-4032 | 21.2 ms | 52.4 ms | 2.5× |
| decode, re-encode | car-5472 | 22.8 ms | 112 ms | 4.9× |
| decode, re-encode | square-5664 | 39.6 ms | 111 ms | 2.8× |
| decode, re-encode | phone-4032 | 13.8 ms | 54.3 ms | 3.9× |

Time per image; a ratio above 1× means swath is faster. Against `fast_image_resize` 6.2 with
`image` 0.25 for decoding and encoding, the thumbnail is 5.4× to 8.0× faster, and against `image`
0.25 alone 17.5× to 24.9×. The full tables and charts, with all four libraries, are on
[the project site](https://swath.avarok.net/#benchmarks).

## Is swath faster on one thread?

No. With one thread each (`SWATH_CONCURRENCY=1`, `VIPS_CONCURRENCY=1`, `RAYON_NUM_THREADS=1`),
libvips is faster on every workload measured: swath runs at 0.5× to 0.9× its speed.

| one thread | image | swath 0.1.0 | libvips 8.19.0 | libvips ÷ swath |
|---|---|---:|---:|---:|
| thumbnail 400 px | car-5472 | 70.3 ms | 62.2 ms | 0.9× |
| thumbnail 400 px | phone-4032 | 27.4 ms | 22.6 ms | 0.8× |
| crop, shrink, sharpen | car-5472 | 271 ms | 157 ms | 0.6× |
| crop, shrink, sharpen | square-5664 | 310 ms | 163 ms | 0.5× |
| decode, re-encode | car-5472 | 169 ms | 110 ms | 0.7× |

The whole speed-up comes from using several cores on one image. A batch server that already keeps
every core busy with one image each will gain nothing from switching, and should measure before it
does. swath's single-thread thumbnail is still 1.4× to 1.5× faster than `fast_image_resize` with
`image`.

## Does swath run in the browser?

Yes. swath builds for `wasm32-unknown-unknown` with no C toolchain, and there it runs on the
calling thread. In headless Chromium, making a 400 px JPEG thumbnail of a 4032×3024 photo, against
[wasm-vips](https://www.npmjs.com/package/wasm-vips) 0.0.20 (libvips 8.19.0 compiled with
Emscripten):

| phone-4032.jpg, Chromium | swath 0.1.0 | wasm-vips 0.0.20 |
|---|---:|---:|
| cold, worker start to first JPEG (median) | 70.1 ms | 100.8 ms |
| of which module start-up | 3.5 ms | 40.5 ms |
| warm, one thumbnail (median of 9) | 38.1 ms | 36.2 ms |
| download, gzip | 337 KB | 1962 KB |

swath starts faster and downloads about a sixth as much, but once warm it is slightly slower: 5%
on this photo and 1% on the 5472×3648 one (98.1 against 96.8 ms), because the multi-core decode is
not available on one thread. The two outputs agree at 43.9 dB PSNR. The method, the second photo and
[photon](https://www.npmjs.com/package/@silvia-odwyer/photon) 0.3.3 for reference are in
[bench/browser](https://github.com/Avarok-Cybersecurity/swath/tree/HEAD/bench/browser).

## Why is it faster?

libvips is already fast: it streams small regions through the pipeline on several threads and, for
thumbnails, asks the JPEG decoder for a reduced-size decode. What it does not do is decode one JPEG
on more than one core, and for a camera photo that entropy decode is most of the time.

- **Speculative parallel Huffman decoding.** A JPEG's entropy-coded data is one long Huffman bit
  stream. swath cuts it into chunks, decodes each chunk on its own core from a guessed starting
  state, and uses the fact that Huffman codes resynchronise to find where each guess becomes exact.
  The result is byte-identical to a sequential decode, and the tests check that.
- **DCT-domain downscaling.** For thumbnails, the inverse DCT keeps only the low frequencies, for a
  1/2, 1/4 or 1/8 size image, so upsampling and colour conversion run on the reduced image.
- **Segment-parallel encoding.** The JPEG and PNG encoders compress separate segments on separate
  cores and join them, with output identical to a sequential encode.
- **Band-parallel kernels.** Resampling, blur, sharpen and colour conversion run in parallel bands
  with fixed-point arithmetic that matches libvips' rounding.

The design is written up in [the design notes](https://swath.avarok.net/docs/design/) and
[where the speed comes from](https://swath.avarok.net/docs/design/03-speed/).

## How was it measured?

Everything ran on one machine: an Apple M3 Max (16 cores, 64 GB), Darwin 27.2.0, rustc 1.100.1. The
contenders are swath 0.1.0, libvips 8.19.0 called in-process through the `libvips` crate 2.3.0,
`fast_image_resize` 6.2.0 with `image` 0.25.10, and `image` 0.25.10, each called the way its
documentation shows and each with its own default threads. A second run uses one thread for every
contender. The inputs are three CC0 camera photographs from Wikimedia Commons, 12 to 24 megapixels.

Each cell is the median of 5 fresh processes, and each process reports the median of 5 timed runs
after a warm-up. The machine was shared: its 1-minute load was 6.01 to 9.6 during the run. A ratio
is the other library's time divided by swath's. The raw data is one JSON line per cell in
[`bench/results/2026-12-23-apple-m3-max.jsonl`](https://github.com/Avarok-Cybersecurity/swath/blob/HEAD/bench/results/2026-12-23-apple-m3-max.jsonl)
and
[`bench/results/2026-12-23-apple-m3-max-1thread.jsonl`](https://github.com/Avarok-Cybersecurity/swath/blob/HEAD/bench/results/2026-12-23-apple-m3-max-1thread.jsonl);
the README tables and charts are generated from it and CI fails if they drift. The method is in
[the benchmark chapter](https://swath.avarok.net/docs/design/06-bench/).

## How do we know it behaves like libvips?

libvips' own test suite is Python driving libvips through pyvips, so it cannot run against a Rust
crate. In its place, [the proof plan](https://swath.avarok.net/docs/design/05-proof/) has four
checks: black-box cases recorded from libvips 8.19.0 are replayed through both the internal
functions and the public, `libvips`-crate-shaped API; where the `vips` tool is installed, live
differential tests run the same operation through libvips and swath and compare the pixels; property
tests require every parallel path to produce the same bytes as its sequential twin; and a
compile-level test pins every public signature to the crate's.

## What do these numbers not prove?

- **Batch throughput.** On one thread libvips is faster on every workload here (swath at 0.5× to
  0.9×). A server that already runs one image per core will not see the multi-core speed-up.
- **Warm speed in the browser.** In Chromium, swath starts faster and is smaller than wasm-vips but
  is 1% to 5% slower once warm.
- **Other machines.** Every number comes from one Apple M3 Max with 16 cores. x86 and smaller core
  counts are not yet measured; since the gain comes from using several cores, it depends on how
  many there are.
- **Other inputs.** Three baseline 4:2:0 camera JPEGs. Progressive JPEGs, PNG- and WebP-heavy
  pipelines and very small images are tested for correctness, not benchmarked.
- **Memory.** swath holds the decoded image (at the reduced size for thumbnails) where libvips
  streams regions. Peak memory is not yet measured.
- **Full coverage.** 76 of the crate's 472 `ops` functions, and no ICC colour management.

## Who builds swath?

[swath](https://swath.avarok.net) is an open-source project of
[Avarok Cybersecurity](https://avarok.net), written by Thomas Braun. Avarok's main product is
[Citadel Workspace](https://work.avarok.net), a post-quantum, peer-to-peer collaborative workspace
built on the Citadel Protocol. swath owes its interface to the `libvips` crate and its behaviour to
libvips, and credits both projects and their authors.

The source, issues and changelog are on
[GitHub](https://github.com/Avarok-Cybersecurity/swath). Release notes and benchmark updates are
posted on [X at @tbraun96](https://x.com/tbraun96).
