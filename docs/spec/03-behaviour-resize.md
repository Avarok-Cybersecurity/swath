# 03 — Observable behaviour of `resize`, `reduce`, `shrink` (libvips 8.19.0)

Everything here was derived black-box: impulse responses (an N x N identity image, one impulse
per row, through `reduceh` / `resize --vscale 1`) were fitted against candidate models until the
residual was at float rounding level (≤ 3e-8 for float, ≤ 1e-14 for double). The model below is
therefore *exact* for float/double images; integer images match it to ±1 (§5). Exact small
tables: `03b-resize-tables.md`; 2-D cases: `oracle/resize.json`.

## 1. Output size

`resize(scale, vscale)`: `out_w = max(1, round_half_up(W * scale))`,
`out_h = max(1, round_half_up(H * vscale))`, `vscale` defaulting to `scale` when not supplied.
Checked on 105 (N, scale) pairs, N ∈ {3,7,99,100,101,333,1000}, scale 0.1..3.3; e.g.
101x0.5 → 51, 7x0.5 → 4, 7x2.5 → 18, 3x1.5 → 5, 101x0.333 → 34, 3x0.1 → 1.
`reduce(hshrink, vshrink)`: `out = round_half_up(N / shrink)` (41/2 → 21, 43/2 → 22, 40/1.5 → 27).
`shrink` (box, integer factor k): `floor(N / k)`; with `ceil`: `ceil(N / k)`.

## 2. The reduce kernel (one axis, shrink factor `s >= 1`, input length N, output length M)

For output sample j:

```
centre c_j = (j + 0.5) * s - 0.5 + (N - M * s) / 2          (input pixel coordinates)
weight of input pixel p = K((p - c_j) / s)                   (kernel stretched by s)
```

- pixel centres are at integer coordinates, the grid is half-pixel aligned, and the extra term
  re-centres the grid when `N / s` is not an integer (the left and right margins are equal).
  Examples: N=41, s=2, M=21 → centres 2j; N=40, s=1.5, M=27 → centres 1.5j; N=60, s=3.7, M=16 →
  3.7j + 1.75.
- taps cover every p with `|p - c_j| < support(K) * s`; weights are **normalised to sum 1**.
- **edges: clamp** — a tap outside [0, N-1] uses the nearest edge pixel (its weight is added to the
  edge pixel), i.e. "copy" extension.
- **phase quantisation**: for uchar/char/ushort/short/uint/int **and float** images the centre is
  rounded to the nearest 1/64 pixel before the weights are computed (`c = round(c*64)/64`); for
  **double** images the exact centre is used. (N=4, s=4/3, j=0: exact 0.16667 → 0.171875 = 11/64;
  float result 17.68661 vs double 17.45455 for input [0,64,128,255].)

Kernels K(x) (all published formulas; support = |x| beyond which K = 0):

| kernel | K(x), x ≥ 0 (K is even) | support |
|---|---|---|
| nearest | see §7 (special) | – |
| linear | 1 − x | 1 |
| cubic | Keys / Catmull-Rom, a = −0.5 (Mitchell–Netravali B=0, C=0.5) | 2 |
| mitchell | Mitchell–Netravali B = C = 1/3 | 2 |
| lanczos2 | sinc(x)·sinc(x/2) | 2 |
| lanczos3 (**default**) | sinc(x)·sinc(x/3) | 3 |
| mks2013 | Magic Kernel Sharp 2013 (Costella): 17/16 − 7/4·x² (x ≤ ½); (1−x)(7/4−x) (½..3/2); −⅛(x−5/2)² (3/2..5/2) | 2.5 |
| mks2021 | Magic Kernel Sharp 2021: 577/576 − 239/144·x² (≤ ½); (140x² − 379x + 239)/144 (½..3/2); −(24x² − 113x + 130)/144 (3/2..5/2); (4x² − 27x + 45)/144 (5/2..7/2); −(2x − 9)²/1152 (7/2..9/2) | 4.5 |

with sinc(x) = sin(πx)/(πx), sinc(0) = 1, and the Mitchell–Netravali family
`K(x) = ((12−9B−6C)x³ + (−18+12B+6C)x² + (6−2B))/6` for x < 1,
`((−B−6C)x³ + (6B+30C)x² + (−12B−48C)x + (8B+24C))/6` for 1 ≤ x < 2.
All seven matched the measured float weights to < 3e-8 for (N, s) ∈ {(40,1.5),(60,3.7),(41,2),
(30,1.1),(64,2.5)} (VIPS_INFO also reports the tap count, e.g. lanczos3 at s=2.5 "17 point mask").

`reduceh` / `reducev` apply this on one axis. `reduce(h, v)` (and `resize`) run the **vertical
pass first, then horizontal**, each rounding to the image format in between (for uchar the
V-then-H order matched 899/899 minus 1 pixel; H-then-V mismatched 248).

## 3. `resize` downscale = box shrink + reduce

For an axis with total factor `S = 1 / scale > 1` and output length M (from §1):

1. Integer box factor `k = floor((N / M) / gap)` when `gap > 0` (default gap 2.0), else 1.
   Note it uses the *achieved* ratio N/M, not S: 99 px at 0.1 (M=10) → k = floor(9.9/2) = 4,
   while 101 px at 0.1 → k = 5. (Verified on 15 (N, scale, gap) cases.)
2. If k > 1: box-average blocks of k pixels starting at pixel 0; output `ceil(N / k)` pixels;
   a partial last block is padded by **repeating the last input pixel** (so it is a full-k average).
3. Reduce the box output with factor `r = S / k` and M outputs, but with centres derived from the
   original grid: `x_j = (j + 0.5) * S - 0.5 + (N - M * S) / 2` in input pixels, then
   `c_j = (x_j - (k - 1) / 2) / k` in box pixels (the box pixel b sits at input coordinate
   `k*b + (k-1)/2`). Weights, normalisation, clamping and 1/64 phase rounding as §2 (box-output
   length used for clamping).
4. When k = 1 this is exactly §2 with `s = S`.

`gap = 0` → pure reduce (slow, highest quality). Larger gap → less box shrinking.

## 4. `shrink(hshrink, vshrink)` with fractional factors

`shrink 2.5` on 12 px gave 5 px whose weights are those of a lanczos3 reduce — i.e. shrink with a
non-integer factor = integer box part plus a residual lanczos3 reduce. Integer factors are pure
box averages (12 px, k = 5 → [0.2 × 5] blocks; with `ceil`, third block = 0.2·p10 + 0.8·p11).

## 5. Integer arithmetic (uchar etc.)

- Reduce weights become integers `trunc(w * 4096)` (12-bit fixed point; truncation toward zero, so
  rows need not sum to 4096 — e.g. linear s=4/3 gives 1131, 2602, 361 = 4094).
- Output = `(Σ pixel·weight_int + 2048) >> 12`, clamped to the type's range.
  On random uchar rows this matched 100 % (linear) and 99.3 % (lanczos3, mitchell; others ±1).
- Float and double outputs are not clamped (cubic upscaling of [0..255] reaches −4.5 and 263.9).
- Integer → output keeps the input format (uchar in, uchar out).

## 6. `resize` upscale (scale > 1)

- Kernel mapping: `nearest` → nearest; `linear` → bilinear; **every other kernel (cubic, mitchell,
  lanczos2, lanczos3, mks2013, mks2021) → bicubic Catmull-Rom** (a = −0.5). Measured: all six give
  identical outputs at 1.5x and 2x.
- Mapping (8.19.0): `x_in = (j + 0.5) / scale − 0.5`, **no** re-centring term (unlike reduce); taps
  at floor(x_in)−1 .. floor(x_in)+2 for bicubic, floor, floor+1 for bilinear; edge clamp.
- Phase: bicubic float output matches with the fraction rounded to 1/64; bilinear float matches the
  exact fraction. Double images: exact. uchar: bicubic = 1/64 phase with fixed-point weights
  (12-bit truncated weights reproduce 40/40 samples), bilinear ±1.
- Mixed axes are independent (`--vscale` < 1 with scale > 1 works; oracle `resize_vscale`).
- **Version skew**: sharp 0.35.6 (libvips 8.18.8) upsamples 4 px → 8 px as
  linear [0,0,32,64,96,128,192,255], cubic [0,0,28,64,92,128,196,255], i.e. `x_in = j / scale`
  (corner-aligned), while 8.19.0 gives linear [0,16,48,80,112,160,223,255]. The 8.19.0 ChangeLog
  entry "better centre sampling on resize upscale" explains it. Choose 8.19 semantics; document
  the difference for sharp-compatibility mode.

## 7. `nearest`

- Downscale with integer-friendly ratios picks `floor((j + 0.5) * S)`: [0,64,128,255] × 0.5 →
  [64, 255]; 100 → 10 picks 5, 15, …, 95. When a box factor k applies (§3 step 1) it subsamples
  instead of averaging: 99 px × 0.1 → indices [0,12,20,32,40,52,60,72,80,92].
- Upscale index sequences were measured but no closed form was found (tables in 03b §7).
- Error: if an axis becomes < 1 px (e.g. height 3 × 0.1) libvips fails with
  `subsample: parameter yfac not set` (and a GLib warning that 2147483647 is out of range).

## 8. Other observations

- `resize` does **not** premultiply alpha (02 §5) — callers must premultiply themselves.
- `resize 0` and `resize 0.01` on 10x10 both give 1x1 (no error).
- Output interpretation and format are those of the input.
- Performance (VIPS_INFO): "using vector path" for uchar reduce/shrink (SIMD), "sequential line
  cache" for the vertical pass.
