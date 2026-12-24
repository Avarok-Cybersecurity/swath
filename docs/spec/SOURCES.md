# Sources consulted by the spec author (all accessed 2026-12-23)

Clean-room rule followed: no libvips, wasm-vips, sharp C++ or `libvips`-crate implementation
source was opened; nothing in this spec is copied code. Documentation prose is paraphrased; only
API names, option names, defaults and error strings are reproduced.

## Public documentation (read)

| source | what was taken |
|---|---|
| docs.rs `libvips` 2.3.0 — crate index, `struct.VipsApp`, `struct.VipsImage`, `struct.VipsInterpolate`, `error/enum.Error`, `ops/` module index, every `ops/fn.*` and `ops/struct.*Options` and `ops/enum.*` page for the MVP operations (signature/rendered pages only, never the "source" view) | 01*, ops-list.txt (472 op function names) |
| docs.rs crate index example program | read for orientation, **not reproduced** |
| crates.io API `api/v1/crates/libvips` (+ `/versions`, `/reverse_dependencies`), index.crates.io `li/bv/libvips` | 00-recon download counts, versions, licence field |
| GitHub API, olxgroup-oss/libvips-rust-bindings: repo metadata, LICENSE blob 0876556dfde3a0aecfa79673c0c464e1df39cd22, master ff505e3dae5bd8ce2ff15da3f5008ac7bffd0c06 | licence = MIT |
| GitHub API, libvips/libvips: repo metadata, tag v8.19.0 → commit 137905684a6826c2a52430a5e513f87f52c524a6, LICENSE blob 4362b49151d7b34ef83b3067a8f9c9f877d72a0e, README.md, ChangeLog (8.19 and 8.18 entries), `test/test-suite` directory listing (file names only), open-issue search | 00-recon, upscale-centre note (03 §6) |
| github.com/libvips/libvips/wiki/Speed-and-memory-use | 00-recon benchmark table, 07 §1 |
| github.com/libvips/vips-bench, commit c4dbb24ae3dc78f030c4bdfd6ea7e4bfcda0503f: README.md, vips.sh, benchmark.sh, vips.py (no licence; read only to learn the workload, nothing copied) | 07 §1 recipe |
| libvips.org API reference `method.Image.sharpen.html` | sharpen parameter semantics (04) |
| `vips <op> --help` / `vips -l` output of the installed 8.19.0 CLI (interface: option names, defaults, ranges) | 01c, 02–05 |
| sharp.pixelplumbing.com: `api-constructor`, `api-input`, `api-resize`, `api-operation`, `api-output`, `performance` | 06, 07 §2 |
| npm registry API (`registry.npmjs.org/sharp`, `api.npmjs.org/downloads/point/last-week/sharp`, same for wasm-vips), pypistats.org API (`pyvips` recent) | 00-recon popularity |
| Standards (by name, from general knowledge): ITU-T T.81, JFIF 1.02, EXIF 2.32 (CIPA DC-008), PNG 3rd ed. (W3C), RFC 9649 (WebP), IEC 61966-2-1 (sRGB), CIE 15 (Lab), Mitchell & Netravali 1988, Keys 1981, Costella "Magic Kernel Sharp" (2013, 2021 papers) | kernel formulas, colour formulas |

## Black-box tools (run on self-generated images only)

| tool | version | use |
|---|---|---|
| `vips`, `vipsheader`, `vipsthumbnail` | 8.19.0 (Homebrew, /opt/homebrew/bin) | all measured behaviour in 02–05, oracle/*.json |
| sharp (npm, installed in scratch) | 0.35.6, bundling libvips 8.18.8 | 06, sharp rows of 07 |
| `libvips` crate 2.3.0 compiled into a probe binary (Cargo, `-L /opt/homebrew/lib`), against libvips 8.19.0 | | defaults of `*Options`, error variants/messages (01, 01c); only public API called, generated code never opened |
| Python 3.13.3 + numpy 2.3.5 | | test-image generation, model fitting |
| Node.js 22.23.2 | | sharp runs |

Machine: Apple M3 Max, 16 cores, 64 GB, macOS Darwin 27.2.0.
All generated images and benchmark data lived in the author's scratch directory and were deleted
at the end; no binary image is committed.
