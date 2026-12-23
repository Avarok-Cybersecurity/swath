# 2. Architecture

swath is a Cargo workspace. `swath-core` and `swath-jpeg` are `no_std` + `alloc`; every crate is `#![forbid(unsafe_code)]`;
files, threads and clocks live only in the facade.

## Crates

| crate | `no_std` | role |
|---|---|---|
| `swath-core` | yes | image buffers, band formats, interpretations, and the pure operations: resize kernels, box shrink, separable and general convolution, sharpen, colour conversion, flatten, flip, rotate, extract, embed, cast, linear |
| `swath-jpeg` | yes | JPEG decoder (baseline and progressive, Huffman, DCT-domain downscaling at 1/2, 1/4, 1/8) and encoder (baseline, optimised Huffman tables, 4:4:4 / 4:2:0), both written from ITU-T T.81 and JFIF |
| `swath-codecs` | no (`std`, for `std::io` inside `png` and `image-webp`; it still does no file or network I/O) | PNG and WebP through permissive pure-Rust crates (`png`, `image-webp`, `flate2` with `zlib-rs`), format sniffing, the codec option structs |
| `swath` | no (`std`) | the public API: `VipsApp`, `VipsImage`, `ops::*` shaped like the `libvips` crate, file and buffer I/O, the thread pool, error type and error buffer |
| `swath-wasm` | yes (wasm32-unknown-unknown) | wasm-bindgen entry points used by the site demo and the browser benchmark |

## SBIO: where I/O and concurrency enter

- **Bytes in, bytes out.** Decoders take `&[u8]`; encoders write into `Vec<u8>`. The facade reads
  files into memory (or maps nothing: a plain `std::fs::read`) and writes the result. No codec or
  operation touches a file.
- **Parallelism is injected.** `swath-core` defines

  ```rust
  pub trait Executor {
      fn workers(&self) -> usize;
      fn run<T: Send>(&self, jobs: &mut [Job<'_, T>]);  // runs every job, returns when all are done
  }
  ```

  The pure crates split work into independent jobs (entropy-decode segments, IDCT bands, resize
  bands, encode segments) and hand them to the executor. `Sequential` (in `swath-core`, used by
  wasm and by tests) runs them in order; `ThreadPool` (in `swath`) runs them on scoped std
  threads. Every parallel path therefore has a sequential twin that the tests compare it with,
  and the result is byte-identical by construction (jobs write disjoint slices).
- **Configuration is explicit (PCND).** Thread count comes from `VipsApp::concurrency_set` or the
  `SWATH_CONCURRENCY` environment variable read once in the facade; the default (the number of
  available cores) is the documented behaviour of the API being matched, recorded in COMPAT.md.

## Data model

- `Image { width, height, bands, format: BandFormat, interpretation: Interpretation, data }`,
  interleaved, row-major. `BandFormat` covers `UChar`, `UShort`, `Float` for the MVP (others are
  listed in COMPAT.md as not supported).
- Operations are functions `fn op(&Image, &Opts, &dyn Executor) -> Result<Image, Error>`. A
  `VipsImage` in the facade holds an `Arc<Image>` plus its metadata (EXIF orientation, ICC bytes,
  original format), so cloning and chaining are cheap.
- Lazy pipeline where it pays: `thumbnail` plans before it decodes (reads the header, picks the
  DCT scale, then decodes straight at the reduced size), and `resize` fuses its vertical and
  horizontal passes per band so the intermediate never exists at full height.

## Where each speed mechanism lives

See chapter 3 for the numbers. The mechanisms are: speculative parallel entropy decoding and
segment-parallel entropy encoding (`swath-jpeg`), DCT-domain downscaling (`swath-jpeg`),
band-parallel separable kernels with fixed-point integer arithmetic for 8-bit data and
auto-vectorisable inner loops (`swath-core`).

## `unsafe`

None. Inner loops are written over `chunks_exact` slices so LLVM vectorises them for NEON, SSE/AVX2
and wasm simd128 without intrinsics. If a measured hot loop needs intrinsics later, it goes in
its own module with the measurement recorded here first.

## Files

Each source file stays at or under 250 lines (CI line guard, `scripts/guards.sh`).
