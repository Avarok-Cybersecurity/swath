# 06 — The sharp surface most users rely on (for a possible later JS binding)

Source: sharp.pixelplumbing.com API pages (resize, operation, output, input, constructor) read
2026-12-23, and black-box runs of sharp 0.35.6 (bundled libvips 8.18.8). Descriptions are ours.

## Pipeline model

`sharp(input, options)` builds a lazy pipeline; nothing runs until `toBuffer()` / `toFile()` /
`toUint8Array()`. Only one `resize` and one `rotate` per pipeline (later calls replace earlier).
Order constraints stated by the docs: auto-orient runs before any explicit rotate/flip/flop;
flip/flop run before rotation; `extend` runs after resize and extract; `affine` after resize,
extract and rotate; `extract` may be placed before and/or after resize. Output defaults: same
format as input; **all metadata stripped**, pixels converted to sRGB, ICC dropped, density 72.

## Constructor options (defaults)

`failOn: 'warning'` (none | truncated | error | warning), `limitInputPixels: 268402689`
(0x3FFF², `false`/0 = no limit), `unlimited: false`, `autoOrient: false`, `sequentialRead: true`,
`density: 72` (SVG/PDF), `ignoreIcc: false`, `pages: 1` (−1 = all), `page: 0`,
`raw: {width, height, channels 1..4, premultiplied: false, pageHeight}`,
`create: {width, height, channels, background, noise}`.
A 1-channel raw input comes out as 3-channel sRGB unless greyscale output is requested (measured).

## resize(width?, height?, options)

| option | default | meaning |
|---|---|---|
| `fit` | `cover` | `cover` crop to fill both dims; `contain` letterbox inside both (pad with `background`); `fill` stretch, aspect ignored; `inside` largest size within both; `outside` smallest size covering both |
| `position` | `centre` | for cover/contain: `top right bottom left`, `right top`, …; gravities `north … northwest`, `centre`/`center`; cover-only strategies `entropy`, `attention` |
| `background` | `{r:0,g:0,b:0,alpha:1}` | letterbox colour |
| `kernel` | `lanczos3` | nearest, linear, cubic, mitchell, lanczos2, lanczos3, mks2013, mks2021; when upsampling they map to nearest / linear / cubic (others → cubic) |
| `withoutEnlargement` | false | never upscale (≈ libvips `size=down`) |
| `withoutReduction` | false | never downscale (≈ `size=up`) |
| `fastShrinkOnLoad` | true | JPEG/WebP decode-time shrink (may cause slight moiré or rounding-down of the auto dimension) |

Mapping onto libvips (measured): `resize(200)` of a 4000x3000 JPEG is **pixel-identical** to
`vips thumbnail big.jpg 200` (max |diff| 0) — same shrink-on-load, same lanczos3 reduce, same
rounding. Dimension rules (measured): auto dimension = `round_half_up` of the scaled size
(101x51 → width 50 → 50x25; 1001x667 → 99 → 99x66; 10x5 inside 3x3 → 3x2). `fill` with one dim
missing keeps the source size on that axis (1001x667, fill, width 99 → 99x667). `cover` matches
libvips' thumbnail crop sizes but the pixels differ slightly from `thumbnail --crop centre`
(max 15, mean 1.5 on the 4000x3000 test), so cover's crop window/order is not identical to
thumbnail's. Dimension table (in → target → cover | contain | fill | inside | outside):

| in | target | cover | contain | fill | inside | outside |
|---|---|---|---|---|---|---|
| 1000x750 | 200x100 | 200x100 | 200x100 | 200x100 | 133x100 | 200x150 |
| 333x777 | 200x200 | 200x200 | 200x200 | 200x200 | 86x200 | 200x467 |
| 10x5 | 3x3 | 3x3 | 3x3 | 3x3 | 3x2 | 6x3 |
| 3x2 | 200x– | 200x133 | 200x133 | 200x2 | 200x133 | 200x133 |
| 640x480 | –x100 | 133x100 | 133x100 | 640x100 | 133x100 | 133x100 |

`withoutEnlargement` on 3x2 → 200 wide returns 3x2.

Upscale caveat: sharp 0.35.6/libvips 8.18.8 samples upscales corner-aligned (03 §6); a binding
targeting sharp parity needs a "legacy upscale" switch.

## extract / extend / trim

- `extract({left, top, width, height})` — all required ints; may be used before and/or after
  resize. ≈ libvips `extract_area`.
- `extend(n | {top, left, bottom, right, extendWith: 'background'|'copy'|'repeat'|'mirror',
  background})` — ≈ `embed` with extend background/copy/repeat/mirror.
- `trim({background: top-left pixel, threshold: 10, lineArt: false, margin: 0})` — libvips has
  `find_trim` + `extract_area` for this (mapping not stated by the docs).

## Orientation and flips

- `rotate()` with no angle = auto-orient from EXIF (then the tag is removed). `rotate(angle,
  {background: '#000000'})`: angles normalised to 0..359; multiples of 90 use `rot`, others an
  arbitrary rotation (60x40 by 30° → 72x65 canvas). `autoOrient()` / constructor `autoOrient`
  always run first. Measured: orientation-6 JPEG `resize(30)` without rotate → 30x20, output has
  no orientation tag (so it displays sideways); `rotate().resize(30)` → 30x45.
- `flip()` = vertical mirror (libvips `flip vertical`); `flop()` = horizontal mirror.

## Filters

| sharp | defaults | libvips equivalent |
|---|---|---|
| `sharpen()` | no args: fast mild sharpen | (docs do not say; presumably a small `conv`) |
| `sharpen({sigma, m1, m2, x1, y2, y3})` | m1 **1.0**, m2 **2.0**, x1 2.0, y2 10.0, y3 20.0; sigma 0.000001..10 | `sharpen` (note libvips' own defaults are m1 0, m2 3, sigma 0.5) |
| `blur()` | no args: 3x3 box mean (impulse 255 → 28 in a 3x3 block, measured) | `conv` with 3x3 ones /9 |
| `blur(sigma)` / `blur({sigma, precision: 'integer', minAmplitude: 0.2})` | sigma 0.3..1000 | `gaussblur` (measured identical: σ=1 impulse → 32 53 32) |
| `median(size = 3)` | | rank filter |
| `flatten({background: black})` | | `flatten` (only when alpha present) |
| `greyscale()` / `grayscale()` | | colourspace b-w (output 1 channel when written raw) |
| `negate({alpha: true})` | | `invert` |
| `linear(a, b)` | | `linear` |
| `convolve({width, height, kernel, scale = sum, offset = 0})` | | `conv` |
| `gamma(2.2, gammaOut)` | disables shrink-on-load | `gamma` around resize |
| `normalise({lower: 1, upper: 99})`, `clahe`, `threshold(128)`, `modulate`, `recomb`, `affine` | | various |

## Output options (defaults)

- `jpeg()`: quality **80**, progressive false, chromaSubsampling **'4:2:0'** at every quality
  (measured 4:2:0 even at quality 95 — unlike libvips' auto rule), optimiseCoding **true**, mozjpeg
  false (true = trellis + overshoot deringing + optimise scans + progressive + quant table 3),
  quantisationTable 0.
- `png()`: progressive false, compressionLevel 6, adaptiveFiltering false, palette false (setting
  quality 100 / effort 7 / colours 256 / dither 1.0 enables palette).
- `webp()`: quality **80**, alphaQuality 100, lossless false, nearLossless false, smartSubsample
  false, smartDeblock false, preset 'default', effort 4; output is a simple `VP8 ` file (no
  metadata → no VP8X).
- Metadata: `keepMetadata()` keeps EXIF/ICC/XMP/IPTC; `withMetadata({orientation, density})`
  keeps EXIF/XMP/IPTC and attaches an sRGB profile; `keepExif()`, `keepIccProfile()`.
- `toBuffer({resolveWithObject: true})` → `{data, info: {format, size, width, height, channels,
  premultiplied, cropOffsetLeft/Top, attentionX/Y …}}`.

## metadata() and stats()

`metadata()` reads the header only: `format, size, width, height` (EXIF orientation **not**
applied), `space, channels, depth, density, chromaSubsampling, isProgressive, isPalette,
bitsPerSample, hasProfile, hasAlpha, orientation, exif, icc, iptc, xmp, pages, pageHeight, loop,
delay, background, …`. `stats()`: per channel `min, max, sum, squaresSum, mean, stdev, minX, minY,
maxX, maxY`, plus `isOpaque, entropy, sharpness, dominant {r,g,b}`.

## Global

`sharp.concurrency()` → 12 on the M3 Max (libvips threads); `sharp.cache()` defaults memory 50 MB,
files 20, items 100; `sharp.simd()` true.
