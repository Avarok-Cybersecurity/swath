# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Documentation

- Every shown install line pins the exact version, and [docs/DEPENDENCIES.md](docs/DEPENDENCIES.md) counts the
  dependencies on all levels beside those of libvips. CI checks the pins.

## [0.2.0] - 2026-12-24

### Changed

- Faster on one thread than libvips 8.19 at `VIPS_CONCURRENCY=1` on every benchmarked workload
  (thumbnail, libvips' benchmark shape, decode and re-encode) for JPEG and PNG input; see the
  README's benchmark tables.
- `swath-jpeg` encoder: integer accurate DCT, fixed-point colour conversion, reciprocal
  quantiser and streaming entropy coding; its scan data is byte-identical to libvips' `jpegsave`
  on the benchmark photos and the parity tests.
- `swath-jpeg` decoder: integer accurate IDCT with zero-coefficient shortcuts, DC-only planes at
  1/8, a 12-bit two-coefficient Huffman lookup; output identical to libvips on all 339 recorded
  cases.
- `swath-core`: 16-row strip resampling and register-blocked integer convolution (results
  unchanged); a downscale never shrinks an axis by more than its length, as libvips does.
- `swath-codecs`: a whole-buffer inflater in safe Rust that reads IDAT chunks in place, with
  unfiltering and Adler-32 fused per row.
- `swath`: images are evaluated lazily in row bands where an operation allows it (crop, reduce,
  convolution, JPEG load and save), with identical bytes and 40–70% lower peak memory.

### Dependencies

- `wide` 0.7 (SIMD in safe code) in `swath-jpeg`; `crc32fast` in `swath-codecs`.

## [0.1.0] - 2026-12-23

### Added

- `swath`: `VipsApp`, `VipsImage` and 76 `ops` functions with the paths, signatures, option
  structs, enums and error texts of the `libvips` crate 2.3.0 (thumbnail, resize / reduce /
  shrink, extract_area, smartcrop, embed, gravity, flip, rot, rot45, autorot, gaussblur,
  sharpen, conv, colourspace, flatten, invert, linear, cast, premultiply, JPEG / PNG / WebP load
  and save), behaving like libvips 8.19.0.
- `swath-jpeg`: baseline and progressive JPEG decoder with speculative parallel entropy
  decoding and DCT-domain downscaling; baseline encoder with segment-parallel entropy coding
  and optimised Huffman tables. Parallel output is byte-identical to sequential.
- `swath-codecs`: PNG load and save (parallel filtering and compression) and WebP load and
  save (lossy and lossless) through `png` and `image-webp`.
- `swath-core`: resampling with libvips' eight kernels and rounding rules, thumbnail planning
  with shrink-on-load, geometry, filters, pixel operations and colour conversion, `no_std`.

[Unreleased]: https://github.com/Avarok-Cybersecurity/swath/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/Avarok-Cybersecurity/swath/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/Avarok-Cybersecurity/swath/releases/tag/v0.1.0
