# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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

[Unreleased]: https://github.com/Avarok-Cybersecurity/swath/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/Avarok-Cybersecurity/swath/releases/tag/v0.1.0
