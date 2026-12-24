# 4. Proof plan

What "drop-in" and "same behaviour" rest on, and the test that backs each claim.

## The reference's own test suite

libvips' comprehensive suite is Python (pytest) driving libvips through pyvips, plus shell and C
tests (`docs/spec/00-recon.md`). It cannot run against a Rust crate without a pyvips-compatible
binding, which swath 0.1 does not have. It is LGPL; it is neither vendored nor read. This is a
stated limit in the README and COMPAT.md. In its place:

## 1. Oracle replay (`docs/spec/oracle/`)

288 black-box cases recorded by the spec author from libvips 8.19.0: each has the command line,
a generator for the input, and measured outputs (dimensions, exact pixels, per-band statistics).
Tests in `swath-core` replay every case through the pure functions and `crates/swath/tests`
replay them through the public, `libvips`-crate-shaped API. Integer outputs must match within
±1 where the spec allows it, exactly elsewhere; floats within 1e-4 relative.

## 2. Live differential tests against libvips

Where `vips` is on PATH (CI installs `libvips-tools` on Ubuntu; locally Homebrew 8.19.0), tests
generate synthetic inputs, run the same operation through `vips` and through swath, and compare:
exact dimensions, pixel tolerance per op, PSNR ≥ 45 dB for decoders, and that libvips accepts
every file swath writes with the header swath meant to write.

## 3. Sequential and parallel give the same bytes

Every parallel path has a sequential twin through `swath_core::Sequential`. Property tests run
both (and a test executor that runs jobs in reverse order) over random inputs and require
identical output bytes: speculative JPEG entropy decoding, segment-parallel encoding, every
band-parallel kernel.

## 4. Never panic on hostile input

Every parser (JPEG markers and entropy data, EXIF, ICC chunk assembly, PNG, WebP) has a
cargo-fuzz target, and property tests feed mutated valid files and require an `Err` or a valid
image, never a panic. Dimensions are checked against an explicit pixel limit before allocation.

## 5. API shape

A compile-level test assigns every public function of the MVP surface to a fn pointer with the
signature `docs/spec/01b-api-ops-mvp.md` records, and checks option-struct fields and enum
discriminants, so a signature drift fails the build.

## Negative controls

Each new check is shown to fail once against deliberately broken code (an off-by-one centre, a
dropped DC predictor, a swapped band) before it is trusted; the PR that adds it says how.
