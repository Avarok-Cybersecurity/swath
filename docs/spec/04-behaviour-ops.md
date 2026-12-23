# 04 — Behaviour of the other MVP operations (libvips 8.19.0)

All examples are self-generated; full input/output arrays are in `oracle/ops.json` (102 cases, each
with its command line). Arrays below are rows of pixels. Errors are the exact text on stderr; the
same text lands in the Rust crate's `error_buffer()`.

## gaussblur(sigma, min_ampl = 0.2, precision = integer)

- Mask: 1-D Gaussian `g(x) = exp(-x² / (2σ²))` for integer x, kept while `g(x) >= min_ampl`
  (σ=1 → x ∈ [−1,1]; σ=1.5 → [−2,2]; σ=2 → [−3,3]; σ=0.5 → just x=0, i.e. identity).
  `vips gaussmat out σ 0.2 --separable` prints it; float mask σ=1: 0.60653 1 0.60653 (scale 2.21306).
- `precision=integer` (default): taps are `round(20·g(x))` with scale = their sum — σ=1: 12 20 12 /44;
  σ=1.5: 8 16 20 16 8 /68; σ=2: 6 12 18 20 18 12 6 /92. This integer mask is used **even for float
  images** (float impulse, σ=1: centre 0.2066 = (20/44)², neighbour 0.1240 = 12·20/44²).
  `precision=float`: normalised exact Gaussian (σ=1 centre 0.2042, neighbour 0.1238).
- Applied separably, same output size and format, **edges copy-extended**
  (float ramp 0,20,40,… blurred σ=1 float → first pixel 5.4814 = 0.274·0 + 0.452·0 + 0.274·20).
- uchar 9x9 impulse 255, σ=1: centre row `0 0 0 32 53 32 0 0 0` (sum of image 257); σ=2:
  `0 4 7 11 12 11 7 4 0`. Corner impulse (0,0)=255, σ=1: [[134,51],[51,19]]. Integer rounding is
  approximately round-half-up per pass; allow ±1.
- sigma 0 is accepted and returns the input unchanged; the CLI range is 0..1000.

## sharpen(sigma 0.5, x1 2, y2 10, y3 20, m1 0, m2 3)

- Works on the L channel in LabS (signed-short Lab): blur L with a Gaussian of `sigma`, take
  `d = L − blur(L)`, map d through a curve, add back, convert back. Curve (libvips docs, described):
  slope `m1` for |d| ≤ x1 (flat areas), slope `m2` beyond (edges), result capped at +y2
  (brightening) and −y3 (darkening); units are L* (0..100).
- Output keeps the input's **interpretation and format** (sRGB uchar in → sRGB uchar out; b-w → b-w;
  grey16 → grey16). Chroma untouched (all three bands of a grey sRGB input stay equal).
- Input must have a colour interpretation: a `multiband` image fails with
  `vips_colourspace: no known route from 'labs' to 'multiband'`. sigma 0 → range error.
- Measured on a 12-wide sRGB grey step 100|150 (row): default → `100 100 100 100 100 98 152 150 …`;
  sigma 2 → `100 100 100 100 84 59 177 167 150 150 150 150`; m2=1 → `… 99 151 …`;
  m1=1, x1=100 → `… 95 156 …`; y2=y3=2 → same as default (overshoot already < 2 L*). Small step
  120|122 is unchanged (|d| < x1, m1 = 0). grey16 0..65535 step 100|150 → 97…|149… (precision of
  the LabS round trip at the dark end). These are tuning targets; exact curve parity can be
  checked against the oracle.

## conv(mask, precision = float)

- Mask = matrix image (text format `W H scale offset` then rows). Output = Σ mask·pixel / scale +
  offset; same size; edges copy-extended.
- uchar input, `precision=float` → **float output, no clamping** (3x3 sharpen mask scale 8 on a
  0,30,…,210 ramp: −11.25 at x=0, 221.25 at x=7, 420 at an impulse 255).
- uchar input, `precision=integer` → uchar, rounded and clamped (−11.25 → 0, 39.375 → 39, 420 → 255).
- float input → float.

## extract_area / crop / smartcrop

- `extract_area(left, top, width, height)`: area must lie inside the image, else
  `extract_area: bad extract area` (also for `crop`, which is the same operation). Width/height 0
  is rejected by the range check (`extract_area: parameter width not set` from the CLI).
  6x5 image with values 0..29 row-major, extract (1,2,3,2) → [[13,14,15],[19,20,21]].
- `smartcrop(width, height)`: larger than the image → `smartcrop: bad extract area`; default
  `interesting = attention`.

## embed(x, y, width, height, extend = black, background)

Input [[1,2,3],[4,5,6]], embed at x=2, y=1 into 8x5:

| extend | row 0 | row 1 | row 3 |
|---|---|---|---|
| black | 0 0 0 0 0 0 0 0 | 0 0 1 2 3 0 0 0 | 0 … |
| white | 255 … | 255 255 1 2 3 255 255 255 | 255 … |
| background=9 | 9 … | 9 9 1 2 3 9 9 9 | 9 … |
| copy (edge replicate) | 1 1 1 2 3 3 3 3 | 1 1 1 2 3 3 3 3 | 4 4 4 5 6 6 6 6 |
| repeat (tile, phase keeps input at x,y) | 5 6 4 5 6 4 5 6 | 2 3 1 2 3 1 2 3 | 2 3 1 2 3 1 2 3 |
| mirror (edge pixel repeated: … 2 1 │ 1 2 3 │ 3 2 1 …) | 2 1 1 2 3 3 2 1 | 2 1 1 2 3 3 2 1 | 5 4 4 5 6 6 5 4 |

`white` is 255 for uchar (the format maximum). `gravity(direction, w, h)` places the image with offsets
`floor((w − W)/2)` for centre; north = top-centre, south-east = bottom-right, west = left-middle
(oracle `gravity_*`). Width 0 → `embed: parameter width not set`.

## flip / rot / rot45 / autorot

- flip horizontal (mirror left-right): [[3,2,1],[6,5,4]]; vertical: [[4,5,6],[1,2,3]].
- rot is **clockwise**: d90 [[4,1],[5,2],[6,3]]; d180 [[6,5,4],[3,2,1]]; d270 [[3,6],[2,5],[1,4]].
  Bad enum: `rot: enum 'VipsAngle' has no member 'd45', should be one of: d0, d90, d180, d270`.
- rot45: only odd, square images: `rot45: images must be odd and square`.
- autorot: applies EXIF orientation and sets it to 1. 60x40 test card (TL yellow, TR green,
  BL red, BR black) → corners after autorot (TL TR / BL BR) and size:

| orientation | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 |
|---|---|---|---|---|---|---|---|---|
| result | YG/RK 60x40 | GY/KR | KR/GY | RK/YG | YR/GK 40x60 | RY/KG 40x60 | KG/RY 40x60 | GK/YR 40x60 |

  (= EXIF semantics: 2 mirror, 3 rotate 180, 4 flip, 5 transpose, 6 rotate 90 CW, 7 transverse,
  8 rotate 270 CW.)

## invert / linear / cast

- invert: uchar `255 − x`; ushort `65535 − x`; char and float `−x` (signed/float types negate).
- linear(a, b) = a·x + b per band (a, b length 1 or #bands); uchar in → **float out** unless `uchar`
  is set; with `uchar`, the value is **truncated** toward zero and clamped: 100·1 + 0.9 → 100;
  [0,100,200,255]·1.5 + 0.4 → [0,150,255,255].
- cast to an integer type truncates toward zero and clamps: double [−3.7, −0.5, 0.5, 1.5, 2.5, 254.6,
  255.5, 300.2, 70000] → uchar [0,0,0,1,2,254,255,255,255]; char [−3,0,0,1,2,127,127,127,127];
  ushort [0,0,0,1,2,254,255,300,65535]; short […,300,32767]; int keeps 70000.
- cast `--shift` rescales by bit shifts: uchar→ushort [0,1,128,255] → [0,511,32768,65535]
  (measured; note 1 → 511 but 128 → 32768, so it is not a plain x·257 or x<<8);
  ushort→uchar [0,255,256,65535] → [0,0,1,255] (shift right 8); uchar→char [0,1,128,255] →
  [0,1,−128,−1] (reinterpret).

## colourspace (sRGB in, D65)

| sRGB | b-w (uchar) | lab (float) | xyz | scrgb |
|---|---|---|---|---|
| 0 0 0 | 0 | 0 0 0 | 0 0 0 | 0 0 0 |
| 255 255 255 | 255 | 100 0.0052 −0.0106 | 95.05 100 108.9 | 1 1 1 |
| 255 0 0 | 127 | 53.2329 80.1093 67.22 | 41.24 21.26 1.93 | 1 0 0 |
| 0 255 0 | 220 | 87.737 −86.1847 83.1811 | 35.76 71.52 11.92 | 0 1 0 |
| 0 0 255 | 76 | 32.3026 79.1967 −107.8639 | 18.05 7.22 95.05 | 0 0 1 |
| 128 128 128 | 128 | 53.585 0.0032 −0.0064 | 20.5175 21.5861 23.5072 | 0.2159 ×3 |
| 10 200 90 | 173 | 70.9476 −64.8992 43.0479 | 22.6249 42.1113 16.6087 | 0.003 0.5776 0.1022 |

- scRGB = linear sRGB via the IEC 61966-2-1 curve (128 → 0.21586). XYZ is 0..100 scale with white
  95.05/100/108.9; Lab is CIE 1976 against that white.
- **b-w is luminance in linear light re-encoded with the sRGB curve**, not Rec.601 luma:
  Y = 0.2126R + 0.7152G + 0.0722B (linear) → red 127, green 220, blue 76.
- grey16 = same luminance at 16 bit (red 32665); rgb16 = x·256 (128 → 32768, 10 → 2560, 255 → 65535).
- labs (short): L·327.67, a/b ·256 (white 32767 1 −2). lch, hsv (uchar, hue 0..255), oklab,
  cmyk (uchar 4 bands, via a built-in CMYK profile: black → 23 0 162 255) in the oracle.
- Round trips sRGB→lab→sRGB and sRGB→scRGB→sRGB are exact on these colours. b-w → sRGB copies
  the grey into 3 bands; b-w → scRGB [0,64,128,255] → [0, 0.05127, 0.21586, 1].
- A 1-band `multiband` image is treated as b-w by colourspace (→ lab works).

## flatten(background = black, max_alpha = 255)

- Last band is alpha: out = colour·α/max + background·(1 − α/max).
  RGBA [255,0,0,128] → black bg [128,0,0]; white bg [255,127,127]; green bg [128,127,0];
  [0,0,255,64] on white → [191,191,255]. grey+alpha [200,128] on 100 → 150.
- 16-bit interpretations use max_alpha 65535 automatically (rgb16 [65535,0,0,32768] → [32768,0,0]).
- Caution: libvips treats the last band as alpha **whenever** flatten is called: a 3-band sRGB
  JPEG becomes **2 bands**. Check `image_hasalpha` (bands 2 or 4 with a colour interpretation)
  before flattening.

## Loader errors

- missing: `VipsForeignLoad: file "nonexistent.jpg" does not exist`
- unrecognised bytes: `VipsForeignLoad: "g.jpg" is not a known file format`
- wrong loader: `VipsJpeg: Not a JPEG file: starts with 0x89 0x50` (jpegload on a PNG)
- truncated JPEG (default fail_on none): succeeds, warnings `read gave 2 warnings`,
  `VipsJpeg: premature end of JPEG image`.

## Argument range errors (all operations)

An argument outside its documented range is rejected before the operation runs; libvips prints a
GLib warning (`value "-1.000000" of type 'gdouble' is invalid or out of range for property
'sigma'`) and fails with `<op>: parameter <name> not set` — e.g. `gaussblur: parameter sigma not set`
for sigma −1 or 1001, `extract_area: parameter width not set` for width 0. The Rust crate reports
the op's unit error variant.
