# Dependencies

Every other package that reaches your machine with swath 0.2.0: all levels, run-time and build-time, default features, 64-bit Linux.
Both counted in the same way on 1 January 2027:

| | packages besides itself |
|---|---:|
| swath 0.2.0 | 28 |
| libvips 2.3.0 | 7 |

swath has more than the libvips crate. That crate is a binding: it also needs the C library libvips on the system, which
by its own documentation needs at least GLib and Expat and lists 26 more as optional, for file formats, text and
speed. Those are not registry packages and are not in the 7. swath needs no library on the system.

| Package | What it does here | Contains | Published by |
|---|---|---|---|
| `adler2` 2.0.1 | Checksum, inside miniz_oxide | neither | oyvindln |
| `autocfg` 1.5.2 | Build script helper of num-traits | neither | Josh Stone, Alex Kladov |
| `bitflags` 2.13.4 | Part of png | `unsafe` | Ashley Mannix |
| `bytemuck` 1.25.2 | Part of wide and safe_arch | `unsafe` | Lokathor |
| `byteorder-lite` 0.1.0 | Part of image-webp | neither | fintelia (image-rs) |
| `cfg-if` 1.0.5 | Part of crc32fast | neither | The Rust project |
| `crc32fast` 1.5.6 | Checksums of PNG chunks | `unsafe`, build script | Sam Reis |
| `fdeflate` 0.3.7 | Fast decompression in png | neither | fintelia (image-rs) |
| `flate2` 1.2.0 | Compression streams for PNG | `unsafe` | The Rust project |
| `image-webp` 0.2.5 | Reads and writes WebP | neither | fintelia (image-rs) |
| `libm` 0.2.16 | Floating-point functions for resizing, colour and the JPEG codec | `unsafe`, build script | The Rust project |
| `miniz_oxide` 0.8.9 | Decompression inside png and flate2, in two versions | neither | oyvindln, Frommi |
| `miniz_oxide` 0.9.1 | Decompression inside png and flate2, in two versions | neither | oyvindln, Frommi |
| `num-derive` 0.4.2 | Writes those implementations | procedural macro | Josh Stone |
| `num-traits` 0.2.19 | The traits `FromPrimitive` and `ToPrimitive`, which the public enums implement as those of libvips do | `unsafe`, build script | Josh Stone |
| `png` 0.18.1 | Reads and writes PNG | neither | fintelia (image-rs), Aurelia Molzer |
| `proc-macro2` 1.0.113 | Part of num-derive | `unsafe`, build script | David Tolnay |
| `quick-error` 2.0.1 | Part of image-webp | neither | Paul Colomiets |
| `quote` 1.0.47 | Part of num-derive | build script | David Tolnay |
| `safe_arch` 0.7.4 | Part of wide | `unsafe` | Lokathor |
| `simd-adler32` 0.3.10 | Checksum of compressed PNG data | `unsafe` | Marvin Countryman |
| `swath-codecs` 0.2.0 | Our own: PNG and WebP | neither | Thomas Braun |
| `swath-core` 0.2.0 | Our own: the operations | neither | Thomas Braun |
| `swath-jpeg` 0.2.0 | Our own: the JPEG codec | neither | Thomas Braun |
| `syn` 2.0.119 | Part of num-derive | `unsafe` | David Tolnay |
| `unicode-ident` 1.0.27 | Part of num-derive | `unsafe` | David Tolnay |
| `wide` 0.7.33 | Vector arithmetic in the JPEG codec | `unsafe` | Lokathor |
| `zlib-rs` 0.6.10 | The engine of flate2 | `unsafe` | Ruben Nijveld, Folkert de Vries |

An exact pin (`"=0.2.0"`) means that no later version reaches you before you choose it. It does not fix the packages
swath itself needs; your `Cargo.lock` does.
