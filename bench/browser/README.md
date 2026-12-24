# Browser benchmark: swath (wasm) against wasm-vips and photon

Is swath compiled to WebAssembly faster, in a browser, than what web developers use there to make
a JPEG thumbnail? The two packages they use:

| Package | Pinned | Weekly npm downloads (2026-12-16 to 2026-12-22) | Licence |
|---|---|---|---|
| [wasm-vips](https://www.npmjs.com/package/wasm-vips) | 0.0.20 (libvips 8.19.0, Emscripten 7.0.1) | 235,646 | MIT wrapper; bundles LGPL-2.1-or-later libvips |
| [@silvia-odwyer/photon](https://www.npmjs.com/package/@silvia-odwyer/photon) | 0.3.3 | 2,345,446 | Apache-2.0 |

Both are called only through their published API (`lib/vips.d.ts`, `photon_rs.d.ts`); their
sources are not read (swath is a clean-room implementation, see `NOTICE`).

## Workload

Thumbnail into a 400 px box, JPEG quality 75, from `bench/fixtures/phone-4032.jpg` (4032×3024,
2.5 MB) and `bench/fixtures/car-5472.jpg` (5472×3648, 8.3 MB), both CC0 from Wikimedia Commons
(authors and sources in `bench/fixtures.json`).

- **swath**: `wasm/` (`thumbnail(bytes, 400, 75)` = `ops::thumbnail_buffer` +
  `ops::jpegsave_buffer_with_opts`, no ICC profile embedded), built by `wasm/build.sh simd`
  (wasm SIMD, wasm-opt -O3). One thread: wasm32-unknown-unknown has no threads, and swath's pool
  runs every job inline on the calling thread.
- **wasm-vips**: `vips.Image.thumbnailBuffer(bytes, 400)` then `writeToBuffer('.jpg', { Q: 75 })`,
  loaded from `lib/vips-es6.js` with `dynamicLibraries: []` (the HEIF/JXL/SVG side modules are not
  needed for JPEG; leaving them out only shortens its cold start). It needs `SharedArrayBuffer`, so
  the page is served cross-origin isolated (`Cross-Origin-Opener-Policy: same-origin`,
  `Cross-Origin-Embedder-Policy: require-corp`), as its README tells a web developer to deploy
  it; every contender gets the same headers. Measured twice: with its default concurrency
  (`wasm-vips`) and with `vips.concurrency(1)` (`wasm-vips-1thread`). Its README gives no way to
  run it without cross-origin isolation, so there is no non-isolated single-thread variant.
- **photon**: `PhotonImage.new_from_byteslice`, `resize(…, SamplingFilter.Lanczos3)` into the same
  box (long side 400, short side rounded), `get_bytes_jpeg(75)`.

## Method

- Chromium (Playwright's build, pinned in `package.json`) headless. Each contender runs in its own
  module Web Worker that loads its library with dynamic `import()` on the first message
  (`workers/`). One worker works at a time, in a fresh random order (Fisher-Yates) every round.
- **Cold**: from `new Worker()` to the first JPEG back: worker start, the library's download
  (served `Cache-Control: no-store`, so every cold run downloads and compiles it again), compile,
  start-up and one thumbnail. "Start-up" is the import + initialisation part, timed in the worker.
- **Warm**: bytes in, JPEG bytes out, timed in the worker around the one call, in a worker that has
  run before. One warm-up discarded, then the rounds.
- **Payload**: what the browser downloads for the contender (glue JS + wasm + its worker files),
  raw and gzip -9.
- **Equivalence**: each contender's JPEG decoded by the browser (`createImageBitmap`, no colour
  conversion) and compared over RGB with swath's: PSNR in dB.

## Results

Raw data: `results/2026-12-23-apple-m3-max.jsonl` (one JSON object per measurement, each with its
`runId`, browser, CPU and versions). Two runs on 2026-12-23, the second with 9 rounds:

| Image | Contender | Version | Cold (median) | of which start-up | Warm (median) | Payload (gzip) | Output | PSNR vs swath |
|---|---|---|---|---|---|---|---|---|
| phone-4032.jpg | swath | 0.1.0 | 70.1 ms | 3.5 ms | 38.1 ms (n=9) | 852 KB (337 KB) | 400×300 | (reference) |
| phone-4032.jpg | wasm-vips | 0.0.20 | 100.8 ms | 40.5 ms | 36.2 ms (n=9) | 4912 KB (1962 KB) | 400×300 | 43.9 dB |
| phone-4032.jpg | wasm-vips-1thread | 0.0.20 | 100.9 ms | 40.6 ms | 36.1 ms (n=9) | 4912 KB (1962 KB) | 400×300 | 43.9 dB |
| phone-4032.jpg | photon | 0.3.3 | 554.6 ms | 5.7 ms | 440.0 ms (n=9) | 1976 KB (679 KB) | 400×300 | 35.8 dB |
| car-5472.jpg | swath | 0.1.0 | 153.0 ms | 3.6 ms | 98.1 ms (n=9) | 852 KB (337 KB) | 400×267 | (reference) |
| car-5472.jpg | wasm-vips | 0.0.20 | 154.4 ms | 39.5 ms | 96.8 ms (n=9) | 4912 KB (1962 KB) | 400×267 | 44.2 dB |
| car-5472.jpg | wasm-vips-1thread | 0.0.20 | 157.7 ms | 47.7 ms | 96.8 ms (n=9) | 4912 KB (1962 KB) | 400×267 | 44.2 dB |
| car-5472.jpg | photon | 0.3.3 | 927.6 ms | 5.6 ms | 764.4 ms (n=9) | 1976 KB (679 KB) | 400×267 | 33.1 dB |

The first run (7 rounds, an earlier swath tree whose wasm was 789 KB) agrees: swath warm 39.3 /
102.6 ms against wasm-vips' 35.9 / 96.1 ms. Print every run with `node bench/browser/summary.mjs`.

**Verdict.** Warm, swath is **slower than wasm-vips** on both images (38.1 against 36.2 ms, 5%;
98.1 against 96.8 ms, 1%; on the phone image every swath run is slower than every run of wasm-vips at its default concurrency) and 8 to 12 times
faster than photon. Cold, swath is faster (70 against 101 ms; 153 against 154 ms), because its
module starts in 3.5 ms against wasm-vips' 40 ms, and its payload is a sixth of wasm-vips'
(337 KB against 1962 KB gzip). wasm-vips gains nothing from its threads here (default and
`concurrency(1)` are equal): a JPEG thumbnail with shrink-on-load is one sequential decode. swath
natively wins by decoding one JPEG on several threads; in the browser it has one, and on one
thread it is behind libvips natively too (`bench/summary.json`, `thumbnail-400` `single`: 0.83 to
0.89×). The site therefore has **no live comparison** until swath is faster
warm in the browser.

**Equivalence.** swath and wasm-vips agree at 43.9 and 44.2 dB (≥ 40 dB). photon is 35.8 and
33.1 dB from both: it resamples the full-size image with one Lanczos3 pass, where swath and libvips
first shrink in the JPEG decoder and then reduce, so its thumbnail is a different
image, not an error.

## Hardware

Apple M3 Max (12 performance + 4 efficiency cores, `navigator.hardwareConcurrency` 16), 64 GB,
macOS 27.2 (Darwin 27.2.0), Chromium 161.0.8219.4 (Playwright 1.66.1), rustc 1.100.1,
wasm-bindgen 0.2.129, binaryen wasm-opt 123. Shared machine: load average about 4 at the first
run and about 11 at the second (other builds running); the warm medians of the two runs agree within
4%.

## Re-running

From the repository root, Node 22:

```sh
node bench/fetch-fixtures.mjs                 # CC0 inputs, sha1-checked
wasm/build.sh simd                            # wasm/pkg/
npm ci --prefix bench/browser                 # pinned Playwright, wasm-vips, photon (lockfile)
(cd bench/browser && npx playwright install chromium)
node bench/browser/run.mjs 9                  # appends to results/<date>-<machine>.jsonl
node bench/browser/summary.mjs
npm test --prefix bench/browser               # the harness's pure helpers
node --test wasm/test/*.test.mjs              # the wasm module itself
```
