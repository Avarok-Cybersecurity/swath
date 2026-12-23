# 01c — Option structs (MVP) — fields, types, defaults

All structs: `pub` fields, `#[derive]`-style `Clone`, `Debug`, `Default`. Rule observed by the
probe: **`Default` gives each field the libvips argument default shown on docs.rs**; `Vec<_>`
fields default to empty; `Option<String>` fields default to `None` **except** the savers'
`profile`, which is `Some("sRGB")` (so `*_with_opts` saves embed an sRGB ICC profile; plain
`jpegsave` does not — measured). Lines marked (probe) were printed by the probe program.

Value ranges are inclusive. "→ out" marks fields that libvips treats as outputs.

## ThumbnailOptions (also ThumbnailImageOptions; ThumbnailBufferOptions adds `option_string`)
(probe) `ThumbnailOptions { height: 1, size: Both, no_rotate: false, crop: None, linear: false, input_profile: None, output_profile: None, intent: Relative, fail_on: None }`

| Field | Type | Default | Meaning |
|---|---|---|---|
| `option_string` (Buffer only) | `Option<String>` | None | options passed to the loader, e.g. `"shrink=2"` |
| `height` | `i32` | 1 (1..1e8) | box height; **set it** — default 1 makes a 1-pixel-high box |
| `size` | `Size` | Both | only upsize, only downsize, both, or force exact size |
| `no_rotate` | `bool` | false | ignore EXIF orientation |
| `crop` | `Interesting` | None | fill the box then crop (`Centre`, `Entropy`, `Attention`, `Low`, `High`, `All`) |
| `linear` | `bool` | false | reduce in linear light |
| `input_profile` | `Option<String>` | None | fallback input ICC profile |
| `output_profile` | `Option<String>` | None | fallback output ICC profile |
| `intent` | `Intent` | Relative | rendering intent |
| `fail_on` | `FailOn` | None | error level to fail on |

libvips 8.19 also has `crop=specific` plus `interesting-x`/`interesting-y` for thumbnail and
`smartcrop`; crate 2.3.0's `Interesting` enum lacks `Specific` and the struct lacks those fields.

## ResizeOptions / ReduceOptions / ShrinkOptions
(probe) `ResizeOptions { kernel: Lanczos3, gap: 2.0, vscale: 0.0 }`

| Struct.field | Type | Default | Meaning |
|---|---|---|---|
| ResizeOptions.kernel | `Kernel` | Lanczos3 | resampling kernel |
| ResizeOptions.gap | `f64` | 2.0 (0..1e6) | "reducing gap": integer box-shrink first while the remaining reduce stays >= gap; 0 = no box shrink |
| ResizeOptions.vscale | `f64` | 0.0 (0..1e7) | vertical scale; in libvips 0/unset means "same as scale", but the crate passes the 0.0 through (output height 1) — always set it |
| ReduceOptions.kernel | `Kernel` | Lanczos3 | |
| ReduceOptions.gap | `f64` | 0.0 | |
| ShrinkOptions.ceil | `bool` | false | round output size up (partial last block is padded by repeating the edge pixel) |

## SmartcropOptions
(probe) `SmartcropOptions { attention_x: 0, attention_y: 0, interesting: Attention, premultiplied: false }`
`attention_x`, `attention_y`: `i32` (0..1e8) → out (centre of attention found); `interesting:
Interesting` default **Attention** (note: thumbnail's crop default is None); `premultiplied: bool`.

## EmbedOptions / GravityOptions
(probe) `EmbedOptions { extend: Black, background: [] }`
`extend: Extend` default Black; `background: Vec<f64>` (used with `Extend::Background`; the probe
got `EmbedError` for `Background` with an empty vec).

## AffineOptions / RotateOptions
AffineOptions: `interpolate: VipsInterpolate`, `oarea: Vec<i32>`, `odx, ody, idx, idy: f64`
(-1e7..1e7, default 0), `background: Vec<f64>`, `premultiplied: bool` (false), `extend: Extend`
(default **Background**). RotateOptions: `interpolate`, `background: Vec<f64>`, `odx, ody, idx, idy: f64`.

## AutorotOptions
`angle: Angle` (D0) → out, `flip: bool` (false) → out: what autorot did.

## SharpenOptions
(probe) `SharpenOptions { sigma: 0.5, x1: 2.0, y2: 10.0, y3: 20.0, m1: 0.0, m2: 3.0 }`

| Field | Range | Default | Meaning |
|---|---|---|---|
| `sigma` | 0.000001..10 | 0.5 | Gaussian sigma |
| `x1` | 0..1e6 | 2 | flat/jaggy threshold |
| `y2` | 0..1e6 | 10 | max brightening |
| `y3` | 0..1e6 | 20 | max darkening |
| `m1` | 0..1e6 | 0 | slope for flat areas |
| `m2` | 0..1e6 | 3 | slope for jaggy areas |

## GaussblurOptions / ConvOptions
(probe) `GaussblurOptions { min_ampl: 0.2, precision: Integer }`, `ConvOptions { precision: Float, layers: 5, cluster: 1 }`
Gaussblur: `min_ampl: f64` (0.001..1, 0.2), `precision: Precision` (Integer).
Conv: `precision` (**Float** — differs from gaussblur), `layers: i32` (1..1000, 5), `cluster: i32`
(1..100, 1) — the last two only for `Approximate`.

## ColourspaceOptions / FlattenOptions / LinearOptions / CastOptions
- ColourspaceOptions.`source_space: Interpretation` (default Srgb; libvips guesses from the image when unset).
- (probe) `FlattenOptions { background: [], max_alpha: 255.0 }` — `background: Vec<f64>` (empty = black),
  `max_alpha: f64` (0..1e8, 255; libvips uses 65535 automatically for 16-bit interpretations, measured).
- LinearOptions.`uchar: bool` (false) — output uchar instead of float.
- CastOptions.`shift: bool` (false) — shift integer values when changing bit depth.

## Loader options (JPEG / PNG / WebP; `_Buffer` variants have the same fields)
(probe) `JpegloadOptions { shrink: 1, autorotate: false, unlimited: false, flags: None, memory: false, access: Random, fail_on: None, revalidate: false }`

| Field | JPEG | PNG | WebP | Type, default |
|---|---|---|---|---|
| `shrink` | yes | – | – | `i32` 1..8, 1 (decode at 1/1,1/2,1/4,1/8) |
| `autorotate` | yes | – | – | `bool` false |
| `page` | – | – | yes | `i32` 0..100000, 0 |
| `n` | – | – | yes | `i32` -1..100000, 1 (-1 = all frames) |
| `scale` | – | – | yes | `f64` 0..1024, 1 |
| `unlimited` | yes | yes | – | `bool` false (remove DoS limits) |
| `flags` | yes | yes | yes | `ForeignFlags` None → out |
| `memory` | yes | yes | yes | `bool` false |
| `access` | yes | yes | yes | `Access` Random |
| `fail_on` | yes | yes | yes | `FailOn` None |
| `revalidate` | yes | yes | yes | `bool` false |

## JpegsaveOptions (= JpegsaveBufferOptions)
(probe) `JpegsaveOptions { q: 75, optimize_coding: false, interlace: false, trellis_quant: false, overshoot_deringing: false, optimize_scans: false, quant_table: 0, subsample_mode: Auto, restart_interval: 0, keep: All, background: [], page_height: 0, profile: Some("sRGB") }`

| Field | Type | Range | Default |
|---|---|---|---|
| `q` | i32 | 1..100 | 75 |
| `optimize_coding` | bool | | false |
| `interlace` | bool | | false (progressive) |
| `trellis_quant`, `overshoot_deringing`, `optimize_scans` | bool | | false (mozjpeg features) |
| `quant_table` | i32 | 0..8 | 0 |
| `subsample_mode` | ForeignSubsample | | Auto |
| `restart_interval` | i32 | 0..i32::MAX | 0 |
| `keep` | ForeignKeep | | All |
| `background` | Vec<f64> | | [] (used when flattening alpha) |
| `page_height` | i32 | 0..1e8 | 0 |
| `profile` | Option<String> | | Some("sRGB") |

## PngsaveOptions (= PngsaveBufferOptions)
(probe) `PngsaveOptions { compression: 6, interlace: false, filter: None, palette: false, q: 100, dither: 1.0, bitdepth: 8, effort: 7, keep: All, background: [], page_height: 0, profile: Some("sRGB") }`
`compression` 0..9 (6); `interlace` bool; `filter: ForeignPngFilter` (None = no filtering);
`palette` bool (quantise to <= 8-bit palette); `q` 0..100 (100, palette quality); `dither` 0..1 (1.0);
`bitdepth` 1..16 (8). Measured on an rgb16 ushort image: plain `pngsave` writes a **16-bit** PNG
(libvips picks the depth from the image when the option is absent), but `pngsave_with_opts(..,
&PngsaveOptions::default())` writes **8-bit** because the crate passes `bitdepth = 8`; `effort` 1..10 (7, quantiser effort); `keep`, `background`, `page_height`, `profile` as JPEG.

## WebpsaveOptions (= WebpsaveBufferOptions)
(probe) `WebpsaveOptions { q: 75, lossless: false, exact: false, preset: Default, smart_subsample: false, near_lossless: false, alpha_q: 100, min_size: false, kmin: 2147483646, kmax: 2147483647, effort: 4, target_size: 0, mixed: false, smart_deblock: false, passes: 1, keep: All, background: [], page_height: 0, profile: Some("sRGB") }`
`q` 0..100 (75); `lossless`; `exact` (keep RGB under alpha 0); `preset: ForeignWebpPreset`;
`smart_subsample`; `near_lossless` (uses q); `alpha_q` 0..100 (100); `min_size`; `kmin`, `kmax`
(animation keyframe spacing); `effort` 0..6 (4); `target_size` bytes (0 = off); `mixed`;
`smart_deblock`; `passes` 1..10 (1); `keep`, `background`, `page_height`, `profile`.
