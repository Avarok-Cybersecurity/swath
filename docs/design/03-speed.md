# 3. Where the speed comes from

## What libvips already does well

libvips is fast because it is demand-driven: an operation pulls small regions through the
pipeline, several worker threads compute different regions at once, and intermediate images are
never materialised. For `thumbnail` it also asks the JPEG decoder for a 1/2, 1/4 or 1/8 scale
decode ("shrink-on-load"), so most of the inverse DCT, the chroma upsampling and the colour
conversion of a large photograph never happen. A pure-Rust port of the same ideas would at best
tie it. The gain has to come from somewhere libvips does not go.

## Black-box probe (2026-12-23, Apple M3 Max, libvips 8.19.0 from Homebrew)

| input (CC0, `bench/fixtures.json`) | `vipsthumbnail -s 400` | `vips copy` to `.v` (full decode) | `vips --version` |
|---|---|---|---|
| car-5472 (5472×3648, 8.3 MB, 4:2:0) | 120–130 ms | 140–150 ms | 60 ms |
| square-5664 (5664×4248, 7.3 MB) | 110–120 ms | 130 ms | |
| phone-4032 (4032×3024, 2.5 MB) | 80–90 ms | 100 ms | |

Process start-up is about 60 ms of every row, so in-process the 8 MB thumbnail is roughly
60–70 ms. Two things follow:

1. **Shrink-on-load only saves about 15–20%** on these files: the time is in entropy decoding,
   which every scale must do in full.
2. **Threads do not help libvips here.** `--vips-concurrency=1` gives the same 130 ms: a single
   JPEG's entropy-coded segment is decoded by one thread.

## The mechanisms

1. **Parallel entropy decoding of one JPEG (speculative, self-synchronising).** Huffman codes
   resynchronise: a decoder started at an arbitrary bit position falls back into step with the
   true symbol boundaries within a few codewords. Applied to JPEG (where a decoder must also
   agree on the position inside the 8×8 block and on which component it is in), the scan is cut
   into N chunks; each worker decodes its chunk from a guessed start, and a second short pass
   from each chunk's predecessor finds the point where the two agree, after which the speculative
   result is exact. DC differences are then resolved with a prefix sum over chunks. Literature:
   Klein & Wiseman (2003) on Huffman self-synchronisation; Weißenberger & Schmidt (2018, 2021)
   on parallel Huffman and JPEG decoding. Files with restart markers (RSTn) split exactly with no
   speculation at all. The output is bit-identical to a sequential decode and is tested against
   one.
2. **DCT-domain downscaling.** When the target is ≤ 1/2, 1/4 or 1/8 of the source, the inverse
   DCT keeps only the low-frequency 4×4, 2×2 or 1×1 coefficients (ITU-T T.81 defines the DCT; the
   reduced-size inverse is the same basis evaluated at fewer points). Upsampling and colour
   conversion then run on the reduced image.
3. **Segment-parallel entropy encoding.** The encoder quantises in parallel bands, then encodes
   MCU ranges on separate workers into bit buffers that are concatenated at bit granularity (the
   DC predictor at each boundary is known before encoding starts). Output equals a sequential
   encode byte for byte; no restart markers are added unless asked for.
4. **Band-parallel, fused kernels.** Resize, blur, sharpen and colour conversion split the output
   into horizontal bands, one job each; 8-bit data uses 16.16 fixed-point weights; inner loops are
   straight `chunks_exact` loops that LLVM vectorises for NEON, AVX2 and wasm simd128.

## Predicted numbers (to be replaced by measured ones in chapter 6)

| workload | libvips 8.19 (in-process, estimated) | swath target | mechanism |
|---|---|---|---|
| thumbnail 400 px of car-5472 | ~65 ms | ≤ 25 ms (≥ 2.5×) | 1 + 2 + 4 |
| load, crop, shrink 0.9, sharpen, save (libvips' own benchmark shape, JPEG) | measured in phase 5 | ≥ 2× | 1 + 3 + 4 |
| same workloads vs `image` 0.25 / fast_image_resize | — | ≥ 3× | 1 + 2 + 3 |

## Honest limits, stated before the first line of code

- **Batch throughput.** When many images are processed at once, libvips (and sharp) keep every
  core busy with different images, and per-image parallelism stops helping. swath's advantage
  there is only its single-thread efficiency, which is not expected to reach 2× libjpeg-turbo's
  hand-written SIMD. The README will measure and publish it.
- **Memory.** swath materialises the decoded image (at the reduced scale for thumbnails);
  libvips streams. Peak RSS is measured and published.
- **wasm.** In a browser without cross-origin isolation there are no threads, so only mechanisms
  2 and 4 apply. The live demo is built only if the measurement wins (references/live-demo.md).

## Stopping rule

If, after the codec and kernels are in, the headline (thumbnail of the 5–6 k photographs vs
libvips in-process) is below 2×, the native claim is dropped and the fallback claim is measured
instead: ≥ 2× over the fastest pure-Rust pipeline (`image` + `fast_image_resize`) natively and
over photon-rs in wasm. If that is also below 2× after two structural A/B attempts that each move
the result by less than 5%, the project stops and REFRESH.md records the numbers.
