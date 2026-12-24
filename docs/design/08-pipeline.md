# 8. The fused pipeline

Lever 4 of chapter 7: stop materialising every intermediate. An operation with a *row form*
returns a lazy image whose rows are computed on demand, and the consumer at the end of the chain
(a JPEG save, `image_write_to_memory`, or any operation without a row form) pulls them through
the whole chain in strips that stay in cache. Results are byte-identical to the eager path; the
public API is unchanged.

## What was measured first

The three options of the brief were prototyped against the core API with `Sequential` and every
output asserted equal to the eager bytes, before any facade code (scratch harness, car / phone /
square JPEG, median of 15):

| image | transcode eager → fused (ms) | vips-bench eager → fused (ms) |
|---|---|---|
| car-5472 | 102.1 → 101.2 | 131.8 → 128.7 |
| phone-4032 | 54.9 → 53.9 | 70.8 → 68.2 |
| square-5664 | 110.5 → 110.0 | 148.5 → 144.9 |

Fusion buys about 1% on transcode and 2.5–3.7% on vips-bench at one thread, because memory
traffic is nearly free on this machine (Apple M3 Max): a fresh 60 MB allocation written once
costs 0.95 ms, a rewrite 0.70 ms, and per-pixel cost on 64-row tiles that fit in L2 was no lower
than on the full image. libvips' fusion advantage in chapter 7 (−16 to −27 ms) is therefore not
mostly memory traffic; it is the compute levers (IDCT, colour, encoder, resample), which this
lever does not touch. Zero-copy views (option 1) are the crop part of the chain; option 3
(transcode streamed per MCU row) is the JPEG source and sink below. All three ship, because the
same mechanism gives them, and the memory saving (below) is large even where the time is not.

## The row interface (`swath_core::strip`)

- `RowSource` — width, height, bands (uchar, interleaved), `cursor()`, and an optional
  `crop()` that pushes a window down into the source. `Send + Sync`: a source is shared by the
  parallel consumers, a cursor is not.
- `Cursor::rows(y0, y1) -> Rows` — rows `y0..y1`, with `y0` never decreasing between calls (so a
  cursor only ever moves down and keeps at most a halo). `Rows` is a borrowed view: `data`,
  `first`, `stride`, `offset`, `len`, so a crop is a view and never a copy. `rows_into` writes
  straight into a caller's buffer (materialisation uses it to skip the window).
- `Window` — the rows a cursor holds: on a request it keeps the overlap (moved to the front)
  and computes only the new rows. Computing the same row twice never happens inside one cursor.
- `materialise(src, exec)` — the eager image: `for_each_band` over `2 × workers` bands, each band
  with its own cursor reading 16-row chunks into the output. This is the only place a lazy image
  meets the `Executor` when it is read whole (SBIO: the executor stays injected).

Sources:

| source | computes | reads upstream |
|---|---|---|
| `ImageRows` | nothing: rows of an `Arc<Image>` in place | — |
| `CropRows` | nothing: a view (left/top/width/height); a crop of a crop folds into one | the window's rows |
| `ReduceRows` | `reduce` / `reduceh` in 16-row strips with the existing strip kernel (`fast_u8::reduce_strip`) | the vertical taps of the strip |
| `ConvRows` | integer uchar `conv` with the existing kernel (`RowKernel`, a ring of padded rows) | the mask's halo |
| `swath_jpeg::PlanarRows` | upsampling and YCbCr→RGB of decoded planes, for any column window | — (the planes) |

A row form exists only where the eager operation would use the same kernel: `ReduceRows::new`
returns `None` for plans the strip kernel does not take (boxing, interpolated taps, more than 32
taps), `ConvRows::new` returns `None` for `Float` precision and masks without a
narrow integer kernel (approximate precision is the eager operation's error). `None` means the
facade runs the eager operation; nothing is reimplemented, so the arithmetic is the eager one by
construction (the strip kernel and the conv kernel were refactored to take strided, offset rows
and a row getter; the eager operations call the same code). `reducev` stays eager.

Errors are raised when the node is built, not when it is read: the row forms validate their
arguments with the eager operation's own checks (`reduce_plan` / `reduceh_plan`, shared by
`reduce` and `ReduceRows`; `check_window`, shared by `extract_area` and the facade's crop;
conv's precision check). Reading a lazy image cannot fail.

## JPEG at both ends

- **Decode.** `decode_planar` does the entropy decoding and the IDCT — every error and the
  `truncated` flag are known when it returns, exactly as from `decode` — and keeps the component
  planes. `PlanarRows` assembles RGB (or grey) rows per band from them; a crop becomes a column
  window and a row offset, so the cropped-away columns are never upsampled or converted.
  `decode` is now `decode_planar(..).assemble(exec)`.
- **Encode.** `encode_rows(&EncodeRows { colour, source, meta }, opts, exec)` reads a
  `RowSource` one MCU row at a time (`8 × vmax` rows, the last row repeated below the image as
  before). `encode` and `encode_rows` share one body over an internal `Source` (a slice or a
  `RowSource`); the checks and their texts are the same (a band count that does not match the
  colour is "pixel count does not match the dimensions"). Each parallel part of the encoder
  opens its own cursor, so a fused chain is computed in parallel by the encoder's own split.

## The facade

`VipsImage` holds `Pix::Ready(Arc<Image>)` or `Pix::Lazy(Arc<Lazy>)`; `Lazy` carries the rows,
the interpretation, the metadata and a `OnceLock` cache. Header getters read the rows' shape.

- A JPEG loaded without autorotation is lazy (`PlanarRows`); everything else loads eagerly.
- `extract_area`, `reduce`, `reduceh` and `conv` on a uchar input return a lazy image built on
  `inp.rows()` (the pending chain, or `ImageRows` over a computed image) through one helper,
  `ops::check::fused`: lazy result, error pushed to the buffer as the eager path does, or the
  eager operation when there is no row form.
- Any other operation calls `as_image()`, which materialises once (on `ThreadPool::current()`)
  and caches. `image_write_to_memory` returns the cache or materialises without keeping it.
- Saving a pending lazy image with 1 or 3 bands as JPEG streams it into `encode_rows`; other
  savers take `as_image()`.

## Bytes, errors, parallelism

Byte identity rests on two facts, each tested with a negative control (the tests fail when the
code they cover is broken on purpose: crop offsets, the strip kernel's row offset, the conv
halo, the window's kept rows, the encoder's MCU-row range, the planar column window, the lazy
interpretation, the facade's error push, the streaming save):

- The kernels are the eager ones, fed the same rows (`crates/swath-core/tests/strip_chain.rs`:
  every reduce kernel and `reduceh`, conv masks of every kernel path — exact 3×3, 5×5, 1×n, n×1,
  i32 lanes, 81 taps, offsets, fractional — sizes 1×1 to 129×150 on and off the 16-row strips,
  chains in both orders, crops of computed sources; upstream served by a strict source that
  holds only the rows asked for, so an over-read fails).
- Any split into bands gives the same rows: every check reads each chain whole on `Sequential`,
  on 4 threads and in reverse job order, and also in bands of 1, 16 and 3/17/8 rows.

`crates/swath-jpeg/tests/strip_rows.rs`: `PlanarRows` equals `decode` for 4:2:0, 4:4:4, grey,
1×1, odd sizes and the bench photographs, at 1/1–1/8, in every window and band size, on four
executors; `encode_rows` equals `encode` with strided offset rows from a strict source, 4:2:0
and 4:4:4, restart intervals, optimised coding, sizes across MCU edges; the errors are equal.
`crates/swath/tests/lazy.rs`: the bench chain lazy equals the same steps run on computed images
(JPEG and PNG output, pixels, header) at 1, 3 and 8 workers; crop+reduce equals the core
operations on the decoded pixels; bad crops, bad shrinks and approximate conv leave the same
buffer texts and errors on a lazy input as on a computed one. Every A/B run below also compared
the output bytes of the old and new binaries: identical in every cell.

## Memory

A chain holds the decoded planes (1.5 bytes/pixel at 4:2:0, 2 at 4:2:2) and a few strips per
stage instead of every intermediate. Peak RSS, one process, one thread:

| | transcode before → after | vips-bench before → after |
|---|---|---|
| car-5472 | 134 → 78 MB | 271 → 81 MB |
| phone-4032 | 81 → 52 MB | 161 → 49 MB |

## Time

Interleaved A/B of the old (HEAD) and new bench binaries: 7 processes each, alternating order,
median of process medians of 5 reps; ms, Δ = new/old − 1. 1-minute load during each cell shown.

One thread (`SWATH_CONCURRENCY=1`), load 10.9–13.2:

| workload | car | phone | square |
|---|---|---|---|
| vips-bench jpeg | 130.4 → 127.1 (−2.5%) | 70.0 → 66.0 (−5.7%) | 146.1 → 140.8 (−3.6%) |
| transcode jpeg | 97.8 → 98.0 (+0.2%) | 51.1 → 52.3 (+2.4%) | 108.5 → 107.9 (−0.6%) |
| thumbnail-400 jpeg | 47.0 → 44.6 | 18.8 → 18.8 | 43.1 → 43.2 |
| vips-bench png | 155.7 → 153.5 (−1.4%) | 99.1 → 98.2 (−0.9%) | |

Phone transcode's +2.4% is noise: its stage breakdown, three interleaved pairs, reads
50.2/50.3, 50.9/50.3, 50.6/50.1 ms (old/new). The encoder alone at first lost 10% to the row
feed (`Strip::fill` stopped being inlined into the MCU loop); `#[inline(always)]` restored it
(25.2 vs 25.3 ms, phone; 34.4 vs 34.4, car).

Default threads (16), load 9.5–12.8:

| workload | car | phone | square |
|---|---|---|---|
| vips-bench jpeg | 21.8 → 20.0 (−8.1%) | 13.6 → 12.0 (−11.7%) | 25.5 → 23.6 (−7.3%) |
| transcode jpeg | 15.6 → 15.1 (−3.5%) | 10.5 → 10.3 (−2.4%) | 18.5 → 17.8 (−3.6%) |
| thumbnail-400 jpeg | 8.8 → 8.9 | 5.6 → 5.1 | 9.3 → 9.1 |
| vips-bench png | 102.0 → 99.9 | 64.8 → 63.5 | 110.8 → 110.0 |
| transcode png | 156.7 → 159.8 | 100.1 → 101.6 | 176.4 → 177.4 |

Multi-thread does not get slower; the JPEG chains get faster (the materialised intermediates
were a larger share of the shorter parallel time). PNG input never takes the lazy path except
for its reduce and conv, and its rows move within noise.

The official run `node bench/drive.mjs 2026-12-23-perf-fuse-1t --threads=1
--contenders=swath,libvips` (bench/results/2026-12-23-perf-fuse-1t.jsonl) ran under a 1-minute
load of 9.0–17.9 that moved single cells by up to 2× for both contenders (libvips thumbnail car
PNG 118 → 243 ms, swath thumbnail square JPEG 42 → 72 ms, neither path touched here): its
ratios are noisier than the A/B above, which is what decisions were taken on. Every row still
beats libvips (lowest: transcode square JPEG 1.05). Ratios against 2026-12-23-st-check, for the
rows whose cells moved by less than the noise: vips-bench car JPEG 1.25 → 1.24, square 1.11 →
1.16, phone PNG 1.19 → 1.26, square PNG 1.24 → 1.25; transcode car 1.14 → 1.52 (libvips cell
inflated), phone 1.08 → 1.10, square 1.06 → 1.05. Fusion does not close the 1.3× target on its
own: the interleaved −2.5 to −5.7% on vips-bench JPEG moves car to about 1.28, phone to 1.21,
square to 1.15; transcode is unchanged.

## Transcode: the planes pass through (round 2)

A JPEG loaded without autorotation and saved as JPEG with nothing applied (the facade's
`Lazy` remembers the decoded `Planar` only when the loader built it; every operation makes a
new image without it) goes to `swath_jpeg::enc::encode_planar`: the encoder's MCU rows are
filled from the decoder's Y, Cb and Cr planes (`enc/planes.rs`), level-shifted, with no
YCbCr→RGB on load and no RGB→YCbCr on save. Chroma at the frame's own sampling is copied;
chroma finer than the 4:2:0 frame is averaged down in the plane domain with the RGB path's
rules (2×2 boxes, bias 1, 2 alternating; for 4:2:2 and 4:4:0, pairs with the IJG 2:1 bias 0, 1
alternating). Grey stays grey. It applies only to grey and JFIF YCbCr files (not RGB, CMYK or
YCCK), with Y at full size and every plane the size its sampling gives; anything else, and a
4:2:0 source saved at 4:4:4, returns `None` and takes the RGB path. Save options that matter
(`profile`, `keep`) only choose metadata, which goes through as before; errors are `encode`'s.

The bytes are not libvips' (the RGB path's are; its entropy-coded data still equals the `vips`
CLI's whenever anything is applied first: `crates/swath/tests/transcode.rs`). Quality, PSNR of
the decoded output against the decoded source:

| fixture | libvips (= old swath) | planes | planes vs libvips output |
|---|---|---|---|
| car-5472 (4:2:2 → 4:2:0) | 41.85 dB | 41.87 dB | 55.1 dB |
| phone-4032 (4:2:0) | 35.05 dB | 35.06 dB | 49.9 dB |
| square-5664 (4:2:0) | 39.81 dB | 39.93 dB | 49.2 dB |

Over the parity sizes (64×48, 77×45, 255×257, 130×9; sources at Q50/75/90/95 from swath and
`cjpeg`, 4:2:0, 4:2:2, 4:4:0, 4:4:4, grey, restart intervals; outputs 4:2:0, 4:4:4, auto,
restarts, optimised) the mean margin over the RGB path is ≥ 0 for every source kind (4:2:0
+1.12 dB, 4:4:4 +0.17, 4:4:0 +0.09, 4:2:2 +0.05, grey 0: identical) and the worst single case
is −0.031 dB (130×9, 4:4:4 Q90 → 4:2:0): rounding, which goes either way by a few hundredths
because the RGB path re-derives YCbCr from exactly the pixels it is measured against.
`crates/swath-jpeg/tests/planes.rs` holds both bounds (mean ≥ 0, every case ≥ −0.05 dB) and
that the pass-through applies exactly where the frame takes the planes, gives the same bytes on
every executor and raises `encode`'s errors; each check fails under a negative control.

Transcode, interleaved A/B against round 1 (7 processes, median of process medians):

| | one thread, load 11.3–11.9 | default threads, load 15–21 |
|---|---|---|
| car-5472 | 97.6 → 85.1 ms (−12.8%) | 19.7 → 15.4 ms (−21.7%) |
| phone-4032 | 50.7 → 42.3 ms (−16.5%) | 13.6 → 11.1 ms (−18.7%) |
| square-5664 | 105.0 → 87.8 ms (−16.4%) | 49.9 → 39.8 ms (−20.3%) |

A second one-thread run at load 21–26 read −7.3% (car, noisy), −18.8%, −16.3%. vips-bench and
thumbnail are untouched (same bytes, within 1%). Against libvips' transcode (107.9 / 52.2 /
107.8 ms in 2026-12-23-st-check) the ratio becomes about 1.27 / 1.23 / 1.23: short of 1.3.
What is left is codec kernels: entropy decode 29%, entropy coding 25%, FDCT and quantisation
20%, IDCT 18% of phone's transcode. The next step is coefficient-domain transcode where the
sampling matches (requantise each stored coefficient with the encoder's quantiser, skipping
IDCT and FDCT).

## Left on the table

- **The compute levers** (chapter 7, levers 1, 5 and 6: IDCT, YCbCr↔RGB, encoder FDCT and
  coding, resample). They are where the remaining 1.3× gap is; fusion cannot reach them.
- **Crop before the IDCT.** `decode_planar` inverse-transforms every block; a crop could skip
  the blocks it removes (a few columns on the bench, so small here, large for real crops).
- **Coefficient-domain transcode** (measured, not built). Keeping the decoder's quantised
  coefficients costs no time at one thread (two-pass decode vs the fused one: -1.3% to +2.5%,
  noise) but 2 bytes a sample next to the planes' 1: peak RSS at one thread goes 75 -> 151 MB
  (car), 52 -> 87 (phone), 78 -> 147 (square) for transcode and the same for vips-bench, and
  even without the planes the coefficients alone exceed round 1's peak plus 10% on all three.
  It needs a compact coefficient store (non-zeros only, from the entropy decoder) as the one
  representation between entropy decoding and a band-wise inverse DCT.
- **A PNG row source** (swath-codecs, outside this lever's scope): PNG decodes eagerly, so a PNG
  chain fuses only from the first operation on.
- **More row forms**: `reducev`, non-uchar formats, `sharpen`, colour operations, the thumbnail
  pipeline (which has its own shrink-on-load path and was not changed).
