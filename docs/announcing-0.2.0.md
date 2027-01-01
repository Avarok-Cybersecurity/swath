# Announcing swath 0.2.0: a pure-Rust libvips drop-in that is now faster on one thread too

swath 0.2.0, a pure-Rust drop-in for the Rust `libvips` crate 2.3, is faster than libvips 8.19 on every workload measured with one thread each: 1.17× to 2.21× on JPEG and PNG input (`VIPS_CONCURRENCY=1`, Apple M3 Max). Version 0.1.0 ran at 0.5× to 0.9× of libvips' speed on one thread; with default threads, 0.2.0 is 4.5× to 8.9× faster on JPEG pipelines.

By [Thomas Braun](https://thomaspbraun.com), founder of Avarok Cybersecurity and creator of the Citadel Protocol. Published 2026-12-24.

swath is an image-processing library for Rust: thumbnails, resize, crop, rotate, Gaussian blur,
sharpen, colour-space conversion, and JPEG, PNG and WebP in and out. It has the same `VipsApp`,
`VipsImage` and `ops::*` paths, names, signatures, option structs and error texts as the
[`libvips`](https://crates.io/crates/libvips) crate for 76 of its `ops` functions, and its results
follow [libvips](https://www.libvips.org/) 8.19. It links no C library, builds for
`wasm32-unknown-unknown`, needs Rust 1.85 or newer and is licensed MIT OR Apache-2.0
([crates.io](https://crates.io/crates/swath), [docs.rs](https://docs.rs/swath)).

## What changed in 0.2.0?

When 0.1.0 shipped a day earlier, its announcement said plainly that its whole speed-up came from
using several cores on one image, and that on one thread libvips was faster on every workload. That
mattered: a batch server that already keeps every core busy with one image each would have gained
nothing from switching. 0.2.0 removes that caveat. The public API is unchanged, so upgrading is a
version bump:

```diff
 [dependencies]
- libvips = { package = "swath", version = "=0.1.0" }
+ libvips = { package = "swath", version = "=0.2.0" }
```

From the `libvips` crate it is the same one-line rename, `libvips = { package = "swath", version =
"=0.2.0" }`, with no `use` line or call site to change. Code that calls one of the 396 `ops` functions
swath does not implement fails to compile rather than at run time; every function has a row in
[the compatibility notes](https://swath.avarok.net/docs/compat/).

## Is swath faster than libvips on one thread?

Yes, on all eighteen rows measured. With one thread each (`SWATH_CONCURRENCY=1`,
`VIPS_CONCURRENCY=1`, `RAYON_NUM_THREADS=1`), swath 0.2.0 is 1.22× to 1.37× faster on 400 px
thumbnails, 1.17× to 1.28× on libvips' own benchmark shape (crop, shrink 10%, 3×3 sharpen, save),
and 1.24× to 2.21× on decode and re-encode.

| one thread | image | swath 0.2.0 | libvips 8.19.0 | libvips ÷ swath |
|---|---|---:|---:|---:|
| thumbnail 400 px | car-5472 | 43.5 ms | 59.6 ms | 1.37× |
| thumbnail 400 px | square-5664 | 42.8 ms | 53.0 ms | 1.24× |
| thumbnail 400 px | phone-4032 | 17.4 ms | 21.9 ms | 1.26× |
| thumbnail 400 px | car-5472-png | 95.9 ms | 122 ms | 1.27× |
| thumbnail 400 px | square-5664-png | 105 ms | 135 ms | 1.29× |
| thumbnail 400 px | phone-4032-png | 63.6 ms | 77.5 ms | 1.22× |
| crop, shrink, sharpen | car-5472 | 122 ms | 156 ms | 1.28× |
| crop, shrink, sharpen | square-5664 | 139 ms | 161 ms | 1.17× |
| crop, shrink, sharpen | phone-4032 | 63.6 ms | 77.6 ms | 1.22× |
| crop, shrink, sharpen | car-5472-png | 150 ms | 190 ms | 1.27× |
| crop, shrink, sharpen | square-5664-png | 174 ms | 217 ms | 1.25× |
| crop, shrink, sharpen | phone-4032-png | 96.5 ms | 119 ms | 1.23× |
| decode, re-encode | car-5472 | 82.5 ms | 111 ms | 1.34× |
| decode, re-encode | square-5664 | 85.9 ms | 106 ms | 1.24× |
| decode, re-encode | phone-4032 | 41.4 ms | 53.2 ms | 1.29× |
| decode, re-encode | car-5472-png | 641 ms | 1149 ms | 1.79× |
| decode, re-encode | square-5664-png | 823 ms | 1816 ms | 2.21× |
| decode, re-encode | phone-4032-png | 415 ms | 730 ms | 1.76× |

Time per image; a ratio above 1× means swath is faster. Rows ending in `-png` start from the same
photo saved as PNG with libvips' default settings. Every job ends in an encoded JPEG at quality 75,
except PNG decode and re-encode, which writes PNG at libvips' default settings. The margins are
modest: only five of the eighteen rows reach 1.3×, and the slowest is libvips' benchmark shape on
the square photo at 1.17×.

## And with every core?

The multi-core work of 0.1.0 is still there, now on top of faster single-thread kernels. With
default threads, swath is 4.5× to 8.9× faster than libvips on JPEG input and 1.35× to 10.65× on
PNG input.

| default threads | image | swath 0.2.0 | libvips 8.19.0 | libvips ÷ swath |
|---|---|---:|---:|---:|
| thumbnail 400 px | car-5472 | 7.66 ms | 60.1 ms | 7.85× |
| thumbnail 400 px | square-5664 | 7.97 ms | 52.7 ms | 6.61× |
| thumbnail 400 px | phone-4032 | 4.62 ms | 22.2 ms | 4.82× |
| thumbnail 400 px | car-5472-png | 87.7 ms | 118 ms | 1.35× |
| thumbnail 400 px | square-5664-png | 96.2 ms | 138 ms | 1.43× |
| thumbnail 400 px | phone-4032-png | 55.6 ms | 76.5 ms | 1.38× |
| crop, shrink, sharpen | car-5472 | 16.8 ms | 109 ms | 6.47× |
| crop, shrink, sharpen | square-5664 | 21.0 ms | 104 ms | 4.96× |
| crop, shrink, sharpen | phone-4032 | 11.3 ms | 50.8 ms | 4.51× |
| crop, shrink, sharpen | car-5472-png | 97.4 ms | 142 ms | 1.45× |
| crop, shrink, sharpen | square-5664-png | 108 ms | 164 ms | 1.51× |
| crop, shrink, sharpen | phone-4032-png | 63.1 ms | 91.4 ms | 1.45× |
| decode, re-encode | car-5472 | 12.2 ms | 109 ms | 8.91× |
| decode, re-encode | square-5664 | 13.1 ms | 108 ms | 8.21× |
| decode, re-encode | phone-4032 | 7.86 ms | 52.6 ms | 6.69× |
| decode, re-encode | car-5472-png | 143 ms | 1132 ms | 7.92× |
| decode, re-encode | square-5664-png | 165 ms | 1760 ms | 10.65× |
| decode, re-encode | phone-4032-png | 92.8 ms | 727 ms | 7.83× |

PNG thumbnails and the PNG benchmark shape gain less from more cores (1.35× to 1.51×), because
inflating a PNG is one sequential stream. The full tables and charts, with `fast_image_resize` 6.2
and `image` 0.25 as well, are on [the project site](https://swath.avarok.net/#benchmarks) and in
[the benchmark tables](https://swath.avarok.net/docs/benchmarks/).

## Where did 0.1.0 lose on one thread?

Before changing anything, each stage was timed alone on both libraries, starting and ending in a
memory image so that neither could overlap stages, and swath's stages were profiled (the analysis is
in [where the single-thread time goes](https://swath.avarok.net/docs/design/07-single-thread/)).
The parallel Huffman decoding was not the problem: swath's entropy decoder was already faster than
libvips' on one thread (51.6 against 59.3 ms on the car photo). The losses were all on the pixel
side:

- **JPEG encode.** Colour conversion, subsampling, forward DCT and quantisation ran in 32-bit
  floats: 74.5 ms on the car photo against 17.2 ms in libvips.
- **Resampling.** The 10% shrink of libvips' benchmark shape took 94.1 ms against 41.0, mostly
  three-band pixels held in four-lane 32-bit accumulators.
- **Thumbnail shrink-on-load.** At 1/8 size each output sample is just the DC coefficient, yet every
  block with any AC coefficients still went through a matrix product: 18.4 ms against 0.3 ms.
- **JPEG decode pixels.** A float inverse DCT and a colour conversion with per-sample bounds checks
  were about twice as slow as libvips' vectorised versions.

## How did 0.2.0 get faster?

Each change was measured against the previous build, and each kept the output bytes
identical or made them equal to libvips':

- **An integer JPEG encoder.** Fixed-point colour conversion, an integer accurate DCT, quantisation
  by reciprocal multiply and streaming entropy coding. Its scan data is byte-identical to libvips'
  `jpegsave` on the benchmark photos and the parity tests.
- **An integer JPEG decoder.** An integer accurate inverse DCT with shortcuts for zero coefficients,
  DC-only planes at 1/8 size for thumbnails, and a 12-bit Huffman lookup that decodes two
  coefficients at a time. Its output is identical to libvips on all 339 recorded cases.
- **Resampling and convolution in integer strips.** 16-row strip resampling and register-blocked
  integer convolution, with unchanged results.
- **A faster PNG inflater.** A whole-buffer inflater in safe Rust that reads the IDAT chunks in
  place and fuses unfiltering and the Adler-32 check per row.
- **Row bands instead of whole intermediates.** Crop, reduce, convolution and JPEG load and save now
  evaluate lazily, pulling rows through the chain in strips. On this machine that bought only about
  1% on decode and re-encode and 2.5% to 3.7% on the benchmark shape, because memory traffic is
  cheap on it, but it cut peak memory by 40% to 70% (libvips' benchmark shape on the car photo:
  271 MB down to 81 MB at one thread). The design is in
  [the fused pipeline](https://swath.avarok.net/docs/design/08-pipeline/).
- **JPEG to JPEG without a round trip through RGB.** A JPEG loaded and saved as JPEG with nothing
  applied goes straight from the decoder's Y, Cb and Cr planes to the encoder, skipping both colour
  conversions.

SIMD comes from autovectorisation-friendly integer loops and the `wide` crate, so swath's own crates
still forbid `unsafe` code; the multi-core paths of 0.1.0 (speculative parallel Huffman decoding,
DCT-domain downscaling, segment-parallel encoding) are unchanged.

## How was it measured?

Everything ran on one machine: an Apple M3 Max (16 cores, 64 GB), Darwin 27.2.0, rustc 1.100.1. The
contenders are swath 0.2.0, libvips 8.19.0 called in-process through the `libvips` crate 2.3.0,
`fast_image_resize` 6.2.0 with `image` 0.25.10, and `image` 0.25.10, each called the way its
documentation shows. One run gives every contender one thread; a second uses each library's default
threads. The inputs are three CC0 camera photographs from Wikimedia Commons, 12 to 24 megapixels, as
JPEG and as PNG.

Each cell is the median of 5 fresh processes, and each process reports the median of 5 timed runs
after a warm-up. The machine was shared: its 1-minute load was 4.37 to 8.62 during the one-thread
run and 3.15 to 7.19 during the default-threads run. A ratio is the other library's time divided by
swath's. The raw data is one JSON line per cell in
[`bench/results/2026-12-24-apple-m3-max-1thread.jsonl`](https://github.com/Avarok-Cybersecurity/swath/blob/HEAD/bench/results/2026-12-24-apple-m3-max-1thread.jsonl)
and
[`bench/results/2026-12-24-apple-m3-max.jsonl`](https://github.com/Avarok-Cybersecurity/swath/blob/HEAD/bench/results/2026-12-24-apple-m3-max.jsonl);
the README tables and charts are generated from them and CI fails if they drift. The method is in
[the benchmark chapter](https://swath.avarok.net/docs/design/06-bench/).

## What do these numbers not prove?

- **More than 1.3× everywhere.** On one thread, five of the eighteen rows reach 1.3× or more; the
  slowest is libvips' benchmark shape on the square photo at 1.17×. PNG thumbnails are bound by
  inflating the file (1.22× to 1.29×).
- **PNG file size.** swath's PNG output is 5% to 10% larger than libvips' at the same settings (4.8% to 9.9% on these photos; a
  different deflate match finder). On one thread, `image` 0.25 re-encodes these PNGs about 3× faster
  than swath and writes smaller files.
- **Other machines.** Every number comes from one Apple M3 Max with 16 cores. x86 and smaller core
  counts are not yet measured.
- **Other inputs.** Three camera photos (two 4:2:0 JPEGs and one 4:2:2) and the same photos as PNG.
  Progressive JPEGs, WebP and very small images are tested for correctness, not benchmarked.
- **Identical pixels on JPEG to JPEG.** A JPEG saved as JPEG with nothing applied skips colour
  conversion, so its pixels differ from libvips' output (49 to 55 dB PSNR) while staying as close to
  the source as libvips' output is. Whenever an operation is applied first, the encoded data again
  equals what the `vips` tool writes in the tests.
- **Memory parity.** swath holds the entropy-decoded JPEG as planes at load: about 50 to 80 MB peak
  on these photos at one thread.
- **Full coverage.** 76 of the crate's 472 `ops` functions, and no ICC colour management.

## How do we know it still behaves like libvips?

libvips' own test suite is Python driving libvips through pyvips, so it cannot run against a Rust
crate. In its place, [the proof plan](https://swath.avarok.net/docs/design/05-proof/) replays
black-box cases recorded from libvips 8.19.0 through both the internal functions and the public
API, runs live differential tests against the `vips` tool where it is installed, requires every
parallel and every row-band path to produce the same bytes as its sequential, whole-image twin, and
pins every public signature to the crate's. The suite passes on 0.2.0, and the tests for the new
paths each fail when the code they cover is broken on purpose.

## Who builds swath?

[swath](https://swath.avarok.net) is an open-source project of
[Avarok Cybersecurity](https://avarok.net), written by Thomas Braun. Avarok's main product is
[Citadel Workspace](https://work.avarok.net), a post-quantum, peer-to-peer collaborative workspace
built on the Citadel Protocol. swath is an independent implementation, written from a behavioural
specification and the ITU-T T.81, PNG and WebP standards; it owes its interface to the `libvips`
crate and its behaviour to libvips, and credits both projects and their authors.

The source, issues and changelog are on
[GitHub](https://github.com/Avarok-Cybersecurity/swath). Release notes and benchmark updates are
posted on [X at @tbraun96](https://x.com/tbraun96).
