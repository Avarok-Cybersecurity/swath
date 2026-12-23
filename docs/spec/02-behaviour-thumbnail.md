# 02 — Observable behaviour of `thumbnail` (libvips 8.19.0)

Measured with `vips thumbnail in out W [--height H --size S --crop C --no-rotate --linear]` and
`VIPS_INFO=1` (which logs the plan libvips chooses at run time). Oracles: `oracle/thumbnail-dims.json`
(125 dimension cases, all reproduced by the rule below), `oracle/thumbnail-pixels.json`.

## 1. Target box and output size

1. Box = `width x height`. If `height` is not given, **the box is `width x width`** (a square), not
   "width, keep aspect": 333x777 at width 200 → 86x200; 750x1000 at 200 → 150x200.
   Through the Rust crate: `thumbnail(path, w)` leaves height unset (square box);
   `ThumbnailOptions::default()` sets height 1 (→ 1x1 output). A compatible API should treat
   "height absent" as `height = width`.
2. Orientation is applied **before** fitting (unless `no_rotate`): a 60x40 JPEG with EXIF
   orientation 6 into box 30x100 gives 30x45; with `--no-rotate`, 30x20.
3. Shrink factors per axis: `hs = W / box_w`, `vs = H / box_h` (doubles, on the post-rotation size).
   - `crop = none`: `f = max(hs, vs)` (fit inside).
   - `crop != none`: `f = min(hs, vs)` (fill the box).
   - `size = down`: `f = max(f, 1)` (never enlarge). `size = up`: `f = min(f, 1)` (never shrink).
   - `size = force`: output is exactly `box_w x box_h`, aspect ignored, no crop.
4. Output size before cropping: `w = max(1, round_half_up(W / f))`, `h = max(1, round_half_up(H / f))`
   computed in IEEE double (floor(x + 0.5)). Note the double arithmetic: 2x1 into width 99 gives
   `1 / (2/99) = 49.4999…` → **99x49**, while 10x5 into box 9 gives 4.5000…04 → 9x5. Reproduce by
   dividing by the factor, exactly as written.
5. With a crop mode the image is then cropped to `min(w, box_w) x min(h, box_h)`.

Measured pairs (input → box → output; `both`, no crop unless stated):

| in | box | out | | in | box | out |
|---|---|---|---|---|---|---|
| 1000x750 | 200 | 200x150 | | 4000x3000 | 99 | 99x74 |
| 1000x750 | 200x100 | 133x100 | | 333x777 | 2000 | 857x2000 |
| 1001x667 | 99 | 99x66 | | 10x1000 | 200 | 2x200 |
| 1001x667 | 200x100 | 150x100 | | 10x1000 | 200x100 | 1x100 |
| 640x480 | 2000 | 2000x1500 | | 1000x10 | 200x100 | 200x2 |
| 3x2 | 2000 | 2000x1333 | | 1000x10 | 99 | 99x1 |
| 3x2 | 50, size up | 50x33 | | 100x100 | 200x100 | 100x100 |
| 4000x3000 | 2000, size down | 2000x1500 | | 1000x750 | 2000, size down | 1000x750 |
| 1000x750 | 50, size up | 1000x750 | | 1000x750 | 200x100 force | 200x100 |
| 1000x750 | 200 crop centre | 200x200 | | 1000x750 | 123x45 crop centre | 123x45 |
| 10x5 | 3x3 | 3x2 | | 10x3 | 5x5 | 5x2 |
| 2x1 | 3x3 | 3x2 | | 2x1 | 99 | 99x49 |

## 2. Crop modes (where the kept window lies)

After resizing to `w x h` (step 4), a window of `box_w x box_h` is cut:

- `centre`: offset `floor((w - box_w) / 2)` and `floor((h - box_h) / 2)`. Measured with an
  identity-coordinate image (pixel = its x): 10x5 → 5x5 keeps x 2..6; 11x5 keeps x 3..7.
- `low`: offset 0 (left / top). `high`: offset `w - box_w` / `h - box_h` (right / bottom).
- `entropy`: window with the highest Shannon entropy; `attention`: window chosen by a saliency
  measure (edges, skin tones, saturation in libvips' docs). On a horizontal-gradient test both
  differed from centre (entropy → left edge, attention → right edge or centre); exact choice is
  content dependent — see oracle `thumbnail_50_height_50_crop_entropy` / `_attention`.
- `all` (crate enum value): libvips' "all" mode — combination; untested here.
- 8.19 adds `specific` with `interesting-x`/`interesting-y` (point of interest) — not in crate 2.3.0.

## 3. Processing pipeline visible from outside (`VIPS_INFO=1`)

For a 4000x3000 JPEG thumbnailed to 200:

```
input size is 4000 x 3000
pre-shrunk size is 500 x 375          <- JPEG decoded at 1/8 (DCT scaling)
converting to processing space srgb
residual reducev by 0.4               <- vertical first
reducev: 17 point mask
residual reduceh by 0.4
```

- **Shrink-on-load, JPEG**: the decoder's 1/2, 1/4, 1/8 scaling is used with the largest power
  of two `s ∈ {1,2,4,8}` such that `s <= f / 2` (f = total shrink factor); i.e. at least a 2x
  residual reduce is always left. Measured on 4000 wide: target 2000 (f=2) → no pre-shrink;
  1000 (f=4) → 2000; 600 (f=6.67) → 2000; 500 (f=8) → 1000; 300 → 1000; 250 (f=16) → 500; 200 → 500.
  Pre-shrunk size = `floor(W / s) x floor(H / s)`: 1001x667 → 500x333 (s=2), 250x166 (s=4);
  `jpegload --shrink 8` of it → 125x83.
- **Shrink-on-load, WebP**: libwebp scaled decoding straight to the target size (pre-shrunk 200x150
  for target 200, no residual reduce logged).
- **PNG, TIFF, raw .v, thumbnail_image**: no shrink-on-load; the whole image goes through `resize`
  logic (integer box `shrink` by `floor(f/2)` then `reduce`), e.g. 4000→200: shrink 10 then
  reduce 0.05 overall.
- The residual is done with `resize` semantics (03): kernel **lanczos3**, gap 2, vertical pass
  before horizontal. Per-axis scales are chosen so that the final size is exactly step 4's size.
- Visible consequence: thumbnailing the JPEG differs from thumbnailing its fully decoded pixels
  (max |diff| 5, mean |diff| 0.44 on a 4000x3000 noise+gradient image, target 200). Wall time
  for that thumbnail: JPEG 0.16 s, the same pixels as PNG 0.16 s (decode-bound, no pre-shrink),
  as an uncompressed `.v` 0.07 s.
- `--linear`: switches processing space to **scRGB** (linear light), **disables JPEG
  shrink-on-load** (pre-shrunk = full size), converts back to sRGB at the end. A 1-px checkerboard
  0/255 thumbnailed 64→8 gives 128 (gamma space) vs 188 (linear: sRGB-encode of 0.5).

## 4. Orientation

- EXIF orientations 1..8 are honoured exactly as the EXIF/TIFF spec defines (oracle in 04 §autorot).
  Output has `orientation = 1`. With `no_rotate` the pixels are untouched and the orientation
  field is passed through (2..8 kept).
- Dimensions are fitted on the rotated size (§1).

## 5. Alpha, colour, bit depth

- **Alpha is premultiplied before resampling and unpremultiplied after** (`VIPS_INFO`:
  "premultiplying alpha" / "unpremultiplying alpha"). Measured: 16x8 image, left half opaque red,
  right half alpha 0 but RGB green; thumbnail to 4 gives boundary pixels `[254,0,0,241]`,
  `[255,0,0,14]` — no green bleeds. Plain `resize` does **not** premultiply (same input gives
  `[241,14,0,241]`, `[14,241,0,14]`).
- Output is 8-bit: an rgb16 PNG gives a uchar sRGB thumbnail; a grey16 image gives uchar `b-w`.
  1-band stays 1-band; RGBA stays RGBA.
- Colour management: images with an embedded ICC profile are imported with it and exported to
  sRGB (or `output_profile`); CMYK JPEG (no profile) → 3-band sRGB using libvips' built-in CMYK
  fallback profile; the output carries **no** ICC profile in that case. `input_profile` is the
  fallback when the image has none. Default intent `relative`.
- Interpretation after thumbnail: `srgb` for colour, `b-w` for grey.

## 6. Upscaling

- `size = both` (default) enlarges freely (100x100 → 2000x2000). The enlarge path uses the
  upsampling interpolator of `resize` (03 §6: bicubic for lanczos3).
- `size = down` never enlarges; `size = up` never shrinks (returns the input size).

## 7. `thumbnail_image` vs `thumbnail` / `thumbnail_buffer`

Same sizing rules; `thumbnail_image` starts from decoded pixels (no shrink-on-load, so slower on
large JPEGs and slightly different pixels). `thumbnail_buffer` = `thumbnail` on in-memory bytes
(crate probe: 4000x3000 JPEG buffer, width 300 → 300x225; crop centre 300x100 → 300x100).

## 8. Errors

- Missing file: `VipsForeignLoad: file "nonexistent.jpg" does not exist`.
- Unknown bytes: `VipsForeignLoad: "g.jpg" is not a known file format`.
- `width 0` from the CLI: `thumbnail: parameter width not set` (range check, min 1).
- Truncated JPEG: default `fail_on = none` → succeeds with warnings
  `VipsJpeg: premature end of JPEG image`; with `fail_on=truncated` the load fails
  (`VipsJpeg: premature end of JPEG image`, then `jpegload: load error`).
