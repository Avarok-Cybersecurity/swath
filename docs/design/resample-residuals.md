# Resampling: rules measured, and what still differs from vips 8.19

Every rule here was measured with the `vips` binary as a black box (commands are in
`crates/swath-core/tests/resample_vips.rs` and `resample_common/mod.rs`), or comes from
docs/spec/03 and 03b. No libvips source was read.

## Rules measured beyond the spec

- **uchar box average.** For n samples, `(sum + n/2) >> log2 n` when n is a power of two,
  otherwise `(sum + n/2 - 1) / n`. A 2D box is vertical first, then horizontal, and rounds in
  between. ushort uses `(sum + n/2) / n`. float uses the plain mean.
- **shrink size.** For an integer factor, a box without `ceil` has `round(N / k)` samples
  (53/2 is 27) and with `ceil` has `ceil(N / k)`. A fractional factor box-shrinks by its integer
  part, keeping the padded partial block. Then a lanczos3 reduce whose centres come from the
  original grid gives `round(N / s)` samples. The vertical axis finishes before the horizontal
  one starts. `shrink 4 1.5` equals `reducev 1.5` followed by `shrinkh 4 --ceil` bit for bit.
- **reduce by 1** is the identity for every kernel.
- **Enlarging.** One stage runs after both axes are reduced: horizontal first, then vertical.
  With that order every uchar bicubic sample matches; the other order leaves ±1 errors.
  - Bilinear in one dimension (03b tables) uses the exact fraction t, with
    `w1 = trunc(t·4096)` and `w0 = 4096 - w1`.
  - A uchar linear enlarge on both axes is one joint 2D step. Each of the four neighbours gets
    `trunc(fx·fy·4096)`, the top-left takes the remainder, and the result is
    `(Σ + 2048) >> 12`. This matches 99.6 % of samples at 1.3×, where two separable passes
    match 79 %. Float formats use the same joint form with exact products.
  - ushort bicubic uses float weights on the 1/64 grid, then truncates and clamps.
- **Mixed axes** (one enlarges, the other shrinks). The shrunk axis is reduced, then passed
  through the enlarging kernel at `x = j + (S - 1)/2`. Its impulse responses factor this way
  with a residual of 4e-16.
- **Nearest shrink.** Subsample by `k = floor((N/M)/gap)`, or by `floor(S)` when gap is 0.
  Then take `floor(c + 0.5)` on the subsampled grid of `Nb = floor(N/k)`, which has
  `round(Nb·k/S)` samples. When that is below 1, vips fails with "subsample: parameter yfac
  not set", and so do we.
- **Shrinks beyond the axis.** Outside nearest, `resize` never shrinks an axis by more than its
  length: below `1/n` the scale becomes `1/n` (VIPS_INFO: 3 px at 0.2 reports "residual reduceh
  by 0.333333", 5 px at 0.15 reports 0.2, 10 px at 0.12 keeps 0.12; 8 px at 0.05 with gap 2 is
  "shrinkh by 4" and a 13-point mask, i.e. r = 8/4). A 1-sample axis is then a shrink by 1, the
  identity. `reduce` does not clamp (3 px reduceh 19.68 is still a 119-point mask), nor does
  nearest (it fails instead, 03 §7).
- **thumbnail.** The residual scale is `1/f` on each axis of the loaded image, not
  `out / loaded`.

## Residuals

| Case | Measured | Bound held by the tests |
|------|----------|-------------------------|
| nearest enlarge index table (03b §7) | 83 of 109 indices match with `ceil(x - 0.5)`; every miss is one lower in vips; no closed form found | pinned at 83 in resample_tables |
| nearest shrink at tie phases (e.g. 1.3) | 98.3 % of indices match; ties appear to break on floating-point noise that we do not reproduce | reported only |
| uchar joint bilinear enlarge | 39 of 10971 samples at ±1 (1.3×); 197 of 5022 on mixed axes (0.5 × 1.5) | ±1, and at least 99 % exact at 1.3× and 1.7 × 0.4 |
| ushort linear enlarge | about 60 % exact, up to ±2; no separable, joint, integer or float form explains it; separable kept | ≤ 32 |
| ushort linear reduce at some phases (2.7 × 1.9; resize 0.3 with gap 1.2) | up to 27/65535 | ≤ 32 |
| ushort `resize 0.2 --gap 0` with mks2013 | about 28/65535 everywhere; the uchar result scaled by 257 does not match either | ≤ 32 |
| ushort tiny-axis resize, mitchell and cubic (constant images, 1–8 px, scale ≤ 0.5) | 211 of 7168 sweep cases, up to 64/65535 (4×4 mitchell: vips weights 1167 880 880 1167, ours 1166 …; one tap sits within float noise of −27/4096); uchar 0 of 7168 | reported only |
| nearest shrink to under one sample (1–8 px at 0.02–0.5) | both fail, with different messages ("image has shrunk to nothing", "xfac not set"); a 5 px axis at 0.1 with gap 2 (other axis ≥ 5 px) gives 1 px in vips (VIPS_INFO "subsample by 2", residual 0.5) where we fail | reported only |
| uchar resize with a box pre-shrink (lanczos2 or mks2013 at 0.3, gap 1.2) | 1 sample of 576 at ±2 | ≤ 2 on at most 0.5 % of samples |
| thumbnail pixels | 10 supported cases, all within ±1; 16–21 of 21 probes exact | ±1 |
| double reduce | within 1e-4 relative, not bit-exact | 1e-4 |
| crop modes entropy, attention, all | not implemented | they return "crop mode unsupported" |
