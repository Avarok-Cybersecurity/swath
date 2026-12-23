# 7. Where the single-thread time goes

The owner's gate: swath at one thread beats libvips at `VIPS_CONCURRENCY=1` on every headline
row, JPEG and PNG input; ≥ 1.0× required, 1.3× targeted (ratio = libvips ms ÷ swath ms). This
is the measurement every optimisation is driven by. Nothing here changes the library.

## Method

- **Stages, each alone.** `swath-bench stages <contender> <workload> <input> <n> [stage]`
  (bench/src/stages/) runs the same libvips-crate calls on swath and on libvips 8.19: every stage
  starts from a materialised memory image and ends in one (`image_write_to_memory`), so libvips
  cannot overlap stages; its operation cache is off (a control with it on: same times). The
  copy is in every stage for both (`materialise` row: 0.6–1.4 ms full size). `end-to-end` is
  the headline cell's code.
- **Sub-stages.** swath: samply at 4 kHz over the timed window of one stage
  (bench/split-profile.mjs, samples attributed by the source file of the innermost inlined
  frame). libvips: no profiling of libvips itself (clean room); the shares come from profiling
  the mozjpeg 4.1.5 `djpeg`/`cjpeg -revert` that libvips links (permissive), applied to libvips'
  own stage ms. libjpeg-turbo 3.2.2 `tjbench` gives in-memory codec-only references.
- **Runs.** `node bench/stages.mjs 2026-12-23-stages-1thread`: 5 cold processes × 5 timed reps
  per cell, median of process medians; cells in random order. Apple M3 Max (12P+4E), shared,
  1-minute load **8.7–25.0 (median 14.5)** during timing, 8.7–12.8 during profiling. macOS may
  put a single thread on an E-core under load: treat ±10% as noise (swath's JPEG decode read
  81–90 ms across workloads for identical work). Raw data:
  `bench/results/2026-12-23-stages-1thread.jsonl` (247 lines).
- **Inputs.** car-5472 (JPEG 4:2:2, h2v1) and phone-4032 (4:2:0); PNGs derived by
  `bench/make-png-fixtures.mjs` (vips pngsave defaults: 8-bit RGB, zlib 6, filter none).

## Stage table (ms, swath / libvips, one thread)

| workload | input | image | decode | shrink-on-load | crop | resample | sharpen | encode | end-to-end | ratio |
|---|---|---|---|---|---|---|---|---|---|---|
| thumbnail-400 | jpeg | car-5472 | 90.3 / 80.0 | 67.9 / 59.6 | – | 2.8 / 2.3 | – | 0.5 / 0.4 | 71.3 / 62.4 | 0.88 |
| thumbnail-400 | jpeg | phone-4032 | 32.4 / 31.7 | 24.4 / 20.8 | – | 3.0 / 1.9 | – | 0.5 / 0.5 | 28.0 / 23.4 | 0.84 |
| thumbnail-400 | png | car-5472 | 105 / 115 | – | – | 18.2 / 17.5 | – | 0.5 / 0.5 | 124 / 125 | 1.01 |
| thumbnail-400 | png | phone-4032 | 65.2 / 73.2 | – | – | 13.9 / 12.3 | – | 0.5 / 0.5 | 78.9 / 80.1 | 1.02 |
| vips-bench | jpeg | car-5472 | 81.3 / 82.4 | – | 3.0 / 2.5 | 94.1 / 41.0 | 31.1 / 32.8 | 66.4 / 24.8 | 272 / 156 | 0.58 |
| vips-bench | jpeg | phone-4032 | 32.2 / 30.9 | – | 1.9 / 1.5 | 56.1 / 24.9 | 18.4 / 19.9 | 43.3 / 16.9 | 150 / 77.8 | 0.52 |
| vips-bench | png | car-5472 | 113 / 115 | – | 3.0 / 2.3 | 102 / 41.1 | 31.5 / 33.4 | 67.0 / 25.0 | 296 / 192 | 0.65 |
| vips-bench | png | phone-4032 | 65.0 / 73.2 | – | 1.9 / 1.5 | 57.0 / 24.6 | 18.8 / 19.1 | 43.9 / 17.1 | 184 / 119 | 0.65 |
| transcode | jpeg | car-5472 | 87.9 / 79.6 | – | – | – | – | 94.0 / 31.8 | 193 / 111 | 0.57 |
| transcode | jpeg | phone-4032 | 32.7 / 31.1 | – | – | – | – | 58.5 / 22.5 | 89.8 / 52.8 | 0.59 |
| transcode | png | car-5472 | 105 / 115 | – | – | – | – | 588 / 1062 | 691 / 1173 | 1.70 |
| transcode | png | phone-4032 | 64.6 / 73.6 | – | – | – | – | 370 / 680 | 434 / 753 | 1.73 |

There is no separate colour/cast stage on these inputs: both libraries keep 8-bit sRGB through
every workload (YCbCr↔RGB lives inside decode and encode, below). swath does no ICC transform;
libvips' end-to-end on phone-4032 (ICC profile embedded) shows none either.

**Fusion.** libvips' end-to-end is faster than the sum of its isolated stages where the
intermediates are large: vips-bench 183.5 → 156.5 ms (car JPEG, −27), 94.1 → 77.8 (phone, −16),
216.8 → 192.2 (car PNG, −25); PNG thumbnail 133.1 → 124.7 (−8). swath's end-to-end equals its
stage sum (it materialises every intermediate), and on car transcode exceeds it by 11 ms.

### JPEG decode sub-stages (ms; transcode rows, full size)

| | swath car | libvips car | swath phone | libvips phone |
|---|---:|---:|---:|---:|
| entropy decode (Huffman, coefficient store) | 51.6 | 59.3 | 15.6 | 20.9 |
| IDCT | 21.1 | 13.6 | 8.3 | 5.7 |
| upsample + YCbCr→RGB | 11.4 | 5.6 | 6.6 | 3.7 |
| copy / alloc | 3.8 | 1.1 | 2.1 | 0.7 |
| libjpeg-turbo 3.2.2 tjbench decode (reference) | | 73.5 | | 29.2 |

swath's entropy decoder is already **faster** than libvips' (mozjpeg's `decode_mcu`); its pixel
side (IDCT f32 `idct8`, `ycc_row` with bounds checks: `checked_sub` alone is 11% of decode) is
2× slower than mozjpeg's NEON `jsimd_idct_islow_neon` / `jsimd_ycc_extrgb_convert_neon`.

### Shrink-on-load at 1/8 (thumbnail)

| | swath car | libvips car | swath phone | libvips phone |
|---|---:|---:|---:|---:|
| entropy decode | 47.8 | 58.7 | 15.5 | 20.0 |
| reduced IDCT | **18.4** | 0.3 | **7.9** | 0.4 |
| other | 1.7 | 0.6 | 1.0 | 0.5 |
| tjbench 1/8 (reference) | | 54.3 | | 19.4 |

At 1/8 the output sample is the DC term alone (`M1` in `dec/idct_reduced.rs` is DC-only), yet
every block with any AC goes through `rect()` (8 columns × matrix product) and the AC
coefficients are stored into full 64-coefficient planes first. This is the whole thumbnail gap.

### JPEG encode sub-stages (ms)

| | swath car transcode | libvips | swath car vips-bench | libvips | swath phone transcode | libvips |
|---|---:|---:|---:|---:|---:|---:|
| RGB→YCbCr, subsample, FDCT, quantise | 74.5 | 17.2 | 51.1 | 13.4 | 42.1 | 11.1 |
| Huffman | 19.1 | 14.2 | 14.9 | 11.1 | 16.1 | 10.7 |
| tjbench encode Q75 4:2:0 (reference) | | 32.8 | | | | 23.9 |

The pixel side is float: `fill` converts in f32, `gather` averages 2×2 in f32, `fdct::forward`
is an f32 AAN on 4-lane vectors, then a per-coefficient quantise. The split between colour and
FDCT moves with inlining (18/62% on one image, 42/34% on another), so only the sum is quoted.
Huffman is 1.3–1.5× libjpeg's.

### Resample, sharpen

vips-bench reduce (linear, ×0.9): 94.1 vs 41.0 ms on car. 68% of it is `hpass_n::<3, 4>`
(3-band pixels in 4-lane i32 accumulators: one NEON register of useful work per tap), 14% the
`step_by` loop of `vpass`, 13% `memset_pattern16` re-filling scratch rows, and copy/alloc 14%
(13.4 ms) writing the full intermediate. The 3×3 integer sharpen is at parity (31.1 vs 32.8).

### PNG

swath decode: 94% `fdeflate` inflate. Inflating the IDAT stream alone (`bench/experiments/inflate`,
one thread): fdeflate 0.3.7 101.2 / 60.8 ms (car / phone),
zlib-rs 0.6.10 106.4 / 65.3, miniz_oxide 0.8.9 159.4 / 93.3, the system zlib 1.2.12 libvips
links 93.3 / 55.2. No faster pure-Rust inflater exists in the tree; libvips loses its lead in
libpng's row handling (115 − 93 = 22 ms on car). Encode is 96% deflate (zlib-rs), 1.8× faster
than libvips' zlib — but writes **6.2% (car) / 9.9% (phone) more bytes** at the same nominal
level 6 (33.2 vs 31.2 MB, 22.0 vs 20.0 MB): part of that 1.7× is compression not done.

## Levers, ranked by total ms saved across the failing rows

Savings are per row in ms (car / phone), from the sub-stage numbers above with the target set
to libvips' (mozjpeg NEON) figure for the same sub-stage unless stated.

| # | lever | rows | saves (car / phone) | basis |
|---|---|---|---|---|
| 1 | **Integer encoder**: RGB→YCbCr in i16/i32 fixed point fused with 2×2 subsample, LLM/islow-style 16-bit FDCT on 8-lane rows, quantise by reciprocal multiply | every JPEG output: vips-bench, transcode (thumbnail output is 0.5 ms) | transcode 57 / 31, vips-bench 37 / 23 (to libvips' pixel-side ms) + Huffman 5 / 5 | encode table |
| 2 | **Resample in 16-bit lanes**: 3-band rows processed as flat i16×8/16 lanes (weights ≤ 12 bit fit i16×i16→i32 pairs), `chunks_exact` instead of `step_by`, scratch allocated once per band | vips-bench | 56 / 33 (JPEG), 64 / 34 (PNG) to ~38 / 23 | resample split |
| 3 | **Shrink-on-load 1/8 DC-only**: output `DC·q₀/8` directly (no `has_ac`, no `rect`); entropy decoder decodes AC and drops it, storing only DC (no 64-coefficient planes) | thumbnail JPEG | 18 + ~5 / 7.5 + ~2 | shrink table; the storage part is estimated |
| 4 | **Fused strip pipeline**: decode → crop as a window → reduce → conv → encode per band of rows, intermediates in L2-sized strips | vips-bench, transcode, PNG thumbnail | vips-bench 8 / 4.5 measured copies, up to 25 / 15 if it gains what libvips' fusion gains; transcode ~5 / 2; PNG thumbnail ~8 / 5 | fusion paragraph |
| 5 | **Decoder pixel side**: IDCT in 16-bit fixed point on 8-lane rows; upsample + YCbCr→RGB in i16 without per-sample bounds checks | every JPEG input at full size | 15 / 7 | decode table |
| 6 | **3×3 integer conv on i16 lanes** (currently at parity, not optimised) | vips-bench | ~18 / 11 (estimate: 9 i16 MACs/sample) | sharpen column |
| 7 | **Coefficient-domain transcode** when nothing touches the pixels and input sampling = output sampling (4:2:0): entropy decode → requantise (reciprocal multiply) → Huffman | transcode JPEG (phone, square; not car: 4:2:2) | phone 89.8 → ~30 | measured below |
| 8 | Own inflater (libdeflate-style: 64-bit bit buffer, multi-symbol table) | PNG decode | unmeasured; needed only for PNG thumbnail ≥ 1.3 | PNG paragraph |

**Coefficient-domain transcode, measured** (`bench/experiments/requant.c`, libjpeg-turbo
API, requantise to the IJG Q75 tables, baseline Huffman): output vs libvips' decode+encode
output: PSNR 42.6 dB (phone) / 45.4 dB (car) — not identical, re-encoding-noise level. Against
the source: 35.06 vs 35.05 dB (phone), 42.21 vs 41.85 dB (car): equal or better. Size +0.3%
(phone), +6.5% (car: chroma stays 4:2:2, so it also *reports* a different subsampling from
libvips' 4:2:0 output — a behavioural difference). libjpeg-turbo's own coefficient path is slow
(car: 89 ms copy-only, 147 ms with a naive divide), so the estimate for swath is built from
swath's numbers: entropy 15.6 + requantise ~2 + Huffman 11 (after lever 1) + ~2 = ~30 ms.

## Predicted ratios

Current (this run) → after levers 1–5 at the targets above (lever 4 counted at the measured
copies only) → also lever 6 and lever 4 gaining what libvips' own fusion gains. Arithmetic, car
vips-bench JPEG: 272 − 41.5 (1) − 56 (2) − 8 (4) − 15 (5) = 151.5 ms → 156.5 / 151.5 = 1.03;
− 17 (more fusion) − 18 (6) = 116.5 → 1.34.

| row | car now | car predicted | phone now | phone predicted |
|---|---:|---:|---:|---:|
| thumbnail-400 jpeg | 0.88 | 1.17 (lever 3 IDCT only) → **1.30** (+ DC-only storage, resample) | 0.84 | 1.14 → **1.35** |
| thumbnail-400 png | 1.01 | 1.11 (levers 2, 4) | 1.02 | 1.12 |
| vips-bench jpeg | 0.58 | 1.03 → **1.34** | 0.52 | 0.99 → **1.36** |
| vips-bench png | 0.65 | 1.06 → **1.31** | 0.65 | 1.01 → 1.23 |
| transcode jpeg (pixel path) | 0.57 | 0.99 | 0.59 | 1.18 |
| transcode jpeg (lever 7) | – | not eligible (4:2:2) | – | **1.76** |
| transcode png | 1.70 | 1.70 (size caveat) | 1.73 | 1.73 |

## Rows where the target is out of reach, and why

- **transcode JPEG, car (4:2:2 in, 4:2:0 out).** Any pixel path pays entropy decode (51.6,
  already below libvips' 59.3) + Huffman (≥ 14, libjpeg's) = 65.6 ms before a single pixel
  stage; IDCT 13 + upsample/colour 6 + colour/subsample/FDCT/quant 17 at libjpeg-NEON parity
  give ~102–111 ms against libvips' 110.5: **≈ 1.0×, not 1.3×** (1.3× needs ≤ 85 ms). Reaching
  1.3 needs coefficient-domain luma (2/3 of the blocks) with only chroma through pixels
  (vertical 2:1 in the pixel domain), est. ~80 ms → ~1.38, or an entropy decoder ~25% faster
  than today. Neither is measured.
- **thumbnail PNG (both).** Inflate alone is 101 / 61 ms with the best pure-Rust inflater
  against libvips' whole 124.7 / 80.1: 1.3× needs ≤ 96 / 62 ms end to end, below the inflate
  floor. ≥ 1.0 holds today only by 1–2% (within noise); levers 2 and 4 give ~1.11. 1.3× needs
  lever 8 (an inflater ~35% faster than zlib), unproven.
- **vips-bench** passes 1.0 only marginally on levers 1–5 (car 1.03, phone 0.99 JPEG; 1.06 /
  1.01 PNG): 1.3 needs lever 4 to gain what libvips' fusion gains (25 / 15 ms) *and* lever 6,
  i.e. resample, conv and encode beating libvips outright. PNG on phone still stops at ~1.23.
- **transcode PNG** passes, but on bytes: matching libvips' size would need swath's level 6 to
  compress like zlib's (its banded deflate loses ratio); the ratio at equal size is unmeasured.

## SIMD without `unsafe`

The crates are `#![forbid(unsafe_code)]`, MSRV 1.85.

- **Autovectorisation-friendly loops** (what `fast_u8` and `idct.rs` do today): fixed-size
  arrays (`[i16; 8]`, `[i32; 8]`), `chunks_exact`, no bounds checks inside the loop, integer
  rather than f32 so each NEON register holds 8 lanes, not 4. Works for NEON, AVX2 and simd128;
  no MSRV change. Levers 1, 2, 3, 5, 6 are all expressible this way; it is the first choice.
- **`wide` / `safe_arch`**: safe SIMD types implemented with `unsafe` inside the dependency
  (permitted: the rule binds our crates, and zlib-rs already uses `unsafe`). Portable, explicit
  lane control; costs a dependency and a per-target audit.
- **`core::arch` with Rust ≥ 1.87**: arithmetic intrinsics are safe to call inside a matching
  `#[target_feature]` function (and NEON is baseline on aarch64), but the load/store intrinsics
  take raw pointers and remain `unsafe`, so a forbid-unsafe crate still cannot move data into
  vector registers without a wrapper crate. Using it at all raises MSRV 1.85 → 1.87 and needs
  per-architecture code paths (aarch64, x86_64, wasm32) with identical results.
- `core::simd` is nightly-only: not an option.

## Reproduce

```sh
node bench/fetch-fixtures.mjs && node bench/make-png-fixtures.mjs
CARGO_TARGET_DIR=target/profile CARGO_PROFILE_RELEASE_DEBUG=line-tables-only \
  RUSTFLAGS="-L /opt/homebrew/lib" cargo build --release --manifest-path bench/Cargo.toml
node bench/stages.mjs 2026-12-23-stages-1thread   # ~12 min; --skip=profile,codec for timings only
```
