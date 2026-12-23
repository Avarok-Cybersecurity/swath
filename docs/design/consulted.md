# Permissive sources consulted

Project, licence, what for. Ideas only; no code copied.

- `png` 0.18.1 (MIT OR Apache-2.0): public API signatures and doc comments (DecodeOptions, Limits, Writer::write_chunk), and that `Writer::write_image_data` does not interlace — swath-codecs.
- `image-webp` 0.2.5 (MIT OR Apache-2.0): public API signatures (WebPDecoder, WebPEncoder, EncoderParams incl. its lossy encoder) — swath-codecs.
- `flate2` 1.1 (MIT OR Apache-2.0): which backends provide `Compress::set_dictionary` — swath-codecs.
- `fast_image_resize` 6.2.0 (MIT OR Apache-2.0): public API signatures only (`images::Image::from_vec_u8`, `Resizer::resize`, `ResizeOptions`, the `rayon` feature), to drive it in `crates/swath-core/examples/resample_bench.rs` — swath-core resample.
- libjpeg-turbo 3.2.2 (IJG / BSD-3-Clause / zlib): `jpeglib.h` API declarations (`jpeg_read_coefficients`, `jpeg_write_coefficients`, `jpeg_copy_critical_parameters`, `access_virt_barray`) for the throwaway requantisation experiment `bench/experiments/requant.c`, and `tjbench` / `djpeg` usage text; its exported/local symbol names as they appear in profiles — docs/design/07-single-thread.md.
- mozjpeg 4.1.5 (IJG / BSD-3-Clause / zlib), the libjpeg libvips links (seen with `otool -L`, not from libvips' source): `djpeg` and `cjpeg -revert` profiled with samply; only its symbol names (`decode_mcu`, `jsimd_idct_islow_neon`, `jsimd_ycc_extrgb_convert_neon`, ...) were read — docs/design/07-single-thread.md.
- fdeflate 0.3.7, zlib-rs 0.6.10 (via flate2), miniz_oxide 0.8.9 (all MIT/Apache/Zlib): public API signatures only, to time their inflaters in `bench/experiments/inflate`.
- IJG libjpeg / libjpeg-turbo technique knowledge (IJG / BSD-3-Clause; no source file opened): the accurate-integer ("islow") forward DCT's constants and two-pass structure, the fixed-point JFIF RGB→YCbCr constants and rounding, the alternating 1/2 bias of h2v2 downsampling, the quantiser's round-half-away rule, dummy blocks (zero AC, previous DC) for MCUs that overhang a component, and padding the downsampled plane by repeating its last row — swath-jpeg enc (`fdct.rs`, `colour.rs`, `quant.rs`, `blocks.rs`), checked black-box against `vips jpegsave`.
- Granlund & Montgomery, "Division by Invariant Integers using Multiplication" (PLDI 1994), Thm 4.2: the exact reciprocal quantiser in swath-jpeg `enc/quant.rs`.
