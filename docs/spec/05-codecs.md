# 05 — JPEG / PNG / WebP load and save (libvips 8.19.0 CLI unless stated)

Codecs themselves are specified by the standards (ITU-T T.81 + JFIF/EXIF for JPEG, W3C PNG 3rd
edition / RFC 2083, RFC 9649 for WebP); this file records the *policy* libvips layers on top:
defaults, chosen modes and metadata handling. Byte-exact parity with libjpeg/mozjpeg/libpng/libwebp
encoders is **not** a goal; decoded pixels of a lossless format must match exactly.

## Patent status

JPEG baseline/progressive (Huffman), PNG (DEFLATE) and WebP VP8/VP8L: no known active patent
encumbrance for these features. Arithmetic-coded JPEG is not used by libvips by default.
HEIF/HEVC/AVIF are out of scope (an existing pure-Rust HEIC decoder will be reused).
NOTICE must still say no patent licence is granted for any standard.

## JPEG load

- Loaders: file (`.jpg .jpeg .jpe .jfif`), buffer, source. Detects JPEG by content.
- Output: uchar; 1 band `b-w` for greyscale, 3 bands `srgb` for YCbCr, **4 bands `cmyk`** for CMYK
  / YCCK files.
- Progressive files load normally; metadata `jpeg-multiscan = 1` (0 for baseline).
  `jpeg-chroma-subsample` reports `4:2:0`, `4:4:4`, etc.
- `shrink` 1/2/4/8 = DCT-domain scaled decoding; output size `floor(W/s) x floor(H/s)`
  (1001x667 with shrink 8 → 125x83).
- `autorotate` (default false) applies EXIF orientation at load.
- Metadata attached: `exif-data` (blob) plus parsed `exif-ifd*-*` strings, `orientation`,
  `xres`/`yres` (pixels per **mm**), `resolution-unit`, `icc-profile-data` when present, XMP, IPTC.
- Truncated data: default `fail_on = none` → image loads with warnings (`premature end of JPEG
  image`); `fail_on=truncated` or stricter → error. sharp's default is `failOn: 'warning'`.

## JPEG save

| option | default | observed behaviour |
|---|---|---|
| `Q` | 75 | |
| `subsample_mode` | auto | **auto = 4:2:0 for Q < 90, 4:4:4 for Q >= 90** (measured Q 1/50/75/89 → 4:2:0; 90/91/100 → 4:4:4). `on` forces 4:2:0 (Q95), `off` forces 4:4:4 (Q50) |
| `interlace` | false | true → progressive (`jpeg-multiscan: 1`) |
| `optimize_coding` | false | optimal Huffman tables |
| `trellis_quant`, `overshoot_deringing`, `optimize_scans`, `quant_table` | false/0 | mozjpeg extensions; ignored by plain libjpeg |
| `restart_interval` | 0 | |
| `keep` | all | `none` strips every APPn marker |
| `background` | (black) | used when flattening alpha |

- Marker layout written by default (`keep=all`): SOI then **APP1 EXIF** (no JFIF APP0 segment);
  with `keep=none`: SOI then DQT directly — **no JFIF APP0 at all**.
- libvips writes an EXIF block even when the source had none (186 bytes, Orientation 1,
  X/YResolution from `xres` (default 1 px/mm → `25400/1000` per inch), ResolutionUnit inch,
  YCbCrPositioning, ExifVersion 2.1, ColorSpace "Uncalibrated", PixelX/YDimension).
- ICC: an attached profile is written (APP2) when `keep` includes icc (measured: kept by default
  through JPEG, PNG and WebP saves; `keep=exif` drops it). The crate's
  `JpegsaveOptions::default()` carries `profile = "sRGB"`, which **embeds libvips' built-in sRGB
  profile** (probe: plain `jpegsave` output has no ICC, `jpegsave_with_opts(default)` has one).
- Input conversion: sRGB+alpha (4 bands, srgb) is flattened against `background` (black default)
  to 3 bands; **4 bands with interpretation multiband/cmyk are written as CMYK**; 16-bit images
  are converted to 8-bit; 1-band b-w writes greyscale JPEG.
- Sizes on a 400x300 noise+gradient image: Q1 2865 B, Q50 28121, Q75 45038, Q89 71825,
  Q90 145828 (jump = 4:4:4), Q100 382555 (informational only).

## PNG load

- 1/2/4 bands (grey, grey+alpha, RGB, RGBA); palette images expand to RGB(A) with metadata
  `palette: 1` and `bits-per-sample` (1/2/4/8).
- 16-bit PNG → **ushort** with interpretation `rgb16` / `grey16`.
- Reads eXIf (and, new in 8.19, EXIF inside zTXt), iCCP, pHYs (→ xres/yres), text chunks.
- No shrink-on-load.

## PNG save

| option | default | observed |
|---|---|---|
| `compression` | 6 | zlib level 0..9 (sizes: 0 → 361147, 1 → 228360, 6 → 202412, 9 → 202412 B) |
| `filter` | none | row filter flags (none/sub/up/avg/paeth/all) |
| `interlace` | false | Adam7 |
| `palette` | false | quantise to a palette (libimagequant-style); `q` 100, `effort` 7, `dither` 1.0 |
| `bitdepth` | from image | uchar → 8, ushort with rgb16/grey16 → **16**. A ushort image still tagged `srgb` is written as 8-bit. `bitdepth 1/2/4` implies palette/grey packing (bitdepth 4 RGB → palette PNG, `bits-per-sample: 4`) |
| `keep` | all | |

- Chunks written by default for an RGB image: IHDR, **eXIf** (EXIF block as above), **pHYs**
  (1000 px/m for the default 1 px/mm), IDAT in 8192-byte chunks, IEND.
- Alpha kept (RGBA → colour type 6). b-w → greyscale PNG.

## WebP load

- `page`, `n` (frame selection, −1 = all; multi-frame layout was **not measured** — animation is
  outside the MVP), `scale` (libwebp scaled
  decode; used by thumbnail to decode straight at target size).
- Lossy and lossless both → uchar 3 or 4 bands sRGB. A greyscale source saved as WebP comes back
  as 3-band sRGB (WebP has no grey mode).

## WebP save

| option | default | observed |
|---|---|---|
| `Q` | 75 | lossy quality |
| `lossless` | false | VP8L |
| `near_lossless` | false | VP8L with pre-quantisation by Q (Q60: 88500 B vs 115776 lossless) |
| `alpha_q` | 100 | alpha plane quality (lossy) |
| `effort` | 4 | 0..6 (libwebp "method"); 0 → 46394 B, 4 → 47388, 6 → 47348 on the test image |
| `smart_subsample`, `smart_deblock`, `exact`, `min_size`, `mixed` | false | |
| `preset` | default | picture/photo/drawing/icon/text |
| `target_size`, `passes` | 0, 1 | |
| `kmin`, `kmax` | 2147483646, 2147483647 | animation keyframes |

- Container: always **VP8X** extended format in practice, because libvips embeds the EXIF block
  by default (`keep=all`); alpha → VP8X with ALPH. sharp (strips metadata) emits plain `VP8 `.
- RGBA kept as alpha.

## Metadata policy summary

| | libvips CLI/crate default | sharp default |
|---|---|---|
| EXIF | kept and **synthesised** if absent | removed (no EXIF in output) |
| ICC | kept if present; crate `_with_opts` saves embed sRGB | removed; output converted to sRGB |
| XMP / IPTC | kept | removed |
| orientation | kept as tag (pixels not rotated unless autorot/thumbnail) | removed; pixels rotated only with `rotate()`/`autoOrient` |
| density | from xres (1 px/mm = 25.4 dpi for synthetic images) | 72 dpi |
