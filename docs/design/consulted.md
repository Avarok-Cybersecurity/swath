# Permissive sources consulted

Project, licence, what for. Ideas only; no code copied.

- `png` 0.18.1 (MIT OR Apache-2.0): public API signatures and doc comments (DecodeOptions, Limits, Writer::write_chunk), and that `Writer::write_image_data` does not interlace — swath-codecs.
- `image-webp` 0.2.5 (MIT OR Apache-2.0): public API signatures (WebPDecoder, WebPEncoder, EncoderParams incl. its lossy encoder) — swath-codecs.
- `flate2` 1.1 (MIT OR Apache-2.0): which backends provide `Compress::set_dictionary` — swath-codecs.
- `fast_image_resize` 6.2.0 (MIT OR Apache-2.0): public API signatures only (`images::Image::from_vec_u8`, `Resizer::resize`, `ResizeOptions`, the `rayon` feature), to drive it in `crates/swath-core/examples/resample_bench.rs` — swath-core resample.
