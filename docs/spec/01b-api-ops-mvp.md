# 01b — `libvips::ops` MVP functions (signatures, argument ranges, errors)

All signatures are exactly as docs.rs lists them for crate 2.3.0. Ranges/defaults are the
libvips argument metadata the crate prints ("min / max / default"). Every function returns
`libvips::Result<_>`; on failure it returns the op's unit error variant (column "Err") and the
reason is in `VipsApp::error_buffer()` (exact texts in 04-behaviour-ops.md). `crop` does **not**
exist in the crate (it is a libvips CLI alias of `extract_area`); `smartcrop` does.

## Thumbnail family

| Fn | Signature | Err |
|---|---|---|
| `thumbnail` | `fn thumbnail(filename: &str, width: i32) -> Result<VipsImage>` | `ThumbnailError` |
| `thumbnail_with_opts` | `fn thumbnail_with_opts(filename: &str, width: i32, thumbnail_options: &ThumbnailOptions) -> Result<VipsImage>` | `ThumbnailError` |
| `thumbnail_buffer` | `fn thumbnail_buffer(buffer: &[u8], width: i32) -> Result<VipsImage>` | `ThumbnailBufferError` |
| `thumbnail_buffer_with_opts` | `fn thumbnail_buffer_with_opts(buffer: &[u8], width: i32, thumbnail_buffer_options: &ThumbnailBufferOptions) -> Result<VipsImage>` | same |
| `thumbnail_image` | `fn thumbnail_image(inp: &VipsImage, width: i32) -> Result<VipsImage>` | `ThumbnailImageError` |
| `thumbnail_image_with_opts` | `fn thumbnail_image_with_opts(inp: &VipsImage, width: i32, thumbnail_image_options: &ThumbnailImageOptions) -> Result<VipsImage>` | same |
| `thumbnail_source(_with_opts)` | takes `&VipsSource` (not MVP) | `ThumbnailSourceError` |

`width`: 1..=100000000, default 1. Operation flags: "nocache" for file/buffer forms.
Without the options struct, `height` is unset and the target box is **width x width**
(see 02). With `ThumbnailOptions::default()` the crate passes `height = 1` (measured: 1x1 output).

## Resampling

| Fn | Signature | Notes |
|---|---|---|
| `resize` | `fn resize(inp: &VipsImage, scale: f64) -> Result<VipsImage>` | `scale` 0..=1e7, default 0; flags "sequential" |
| `resize_with_opts` | `fn resize_with_opts(inp: &VipsImage, scale: f64, resize_options: &ResizeOptions) -> Result<VipsImage>` | the crate sends `vscale` literally: default `0.0` gave 400x300 → **200x1** |
| `reduce` | `fn reduce(inp: &VipsImage, hshrink: f64, vshrink: f64) -> Result<VipsImage>` | shrink factors 1..=1e6 (>= 1 means smaller) |
| `reduce_with_opts` | `fn reduce_with_opts(inp: &VipsImage, hshrink: f64, vshrink: f64, reduce_options: &ReduceOptions) -> Result<VipsImage>` | |
| `reduceh` / `reducev` | `fn reduceh(inp: &VipsImage, hshrink: f64) -> Result<VipsImage>` / `fn reducev(inp: &VipsImage, vshrink: f64) -> Result<VipsImage>` | `_with_opts` take `&ReducehOptions` / `&ReducevOptions` (kernel, gap) |
| `shrink` | `fn shrink(inp: &VipsImage, hshrink: f64, vshrink: f64) -> Result<VipsImage>` | box average; fractional factors allowed (see 03 §4) |
| `shrink_with_opts` | `... , shrink_options: &ShrinkOptions)` | `ceil` |
| `shrinkh` / `shrinkv` | `fn shrinkh(inp: &VipsImage, hshrink: i32)` / `fn shrinkv(inp: &VipsImage, vshrink: i32)` | integer factors 1..=1e6; `_with_opts` add `ceil` |
| `affine_with_opts` | `fn affine_with_opts(inp: &VipsImage, a: f64, b: f64, c: f64, d: f64, affine_options: &AffineOptions) -> Result<VipsImage>` | (also `affine` without opts) |
| `similarity(_with_opts)`, `rotate(_with_opts)` | `fn rotate(inp: &VipsImage, angle: f64) -> Result<VipsImage>` (degrees clockwise, -1e7..1e7) | `RotateOptions` |
| `mapim`, `quadratic` | present, not MVP | |

## Geometry

| Fn | Signature | Ranges |
|---|---|---|
| `extract_area` | `fn extract_area(input: &VipsImage, left: i32, top: i32, width: i32, height: i32) -> Result<VipsImage>` | left/top -1e8..1e8, width/height 1..1e8 |
| `smartcrop` | `fn smartcrop(input: &VipsImage, width: i32, height: i32) -> Result<VipsImage>` | 1..1e8 |
| `smartcrop_with_opts` | `... , smartcrop_options: &SmartcropOptions)` | |
| `embed` | `fn embed(inp: &VipsImage, x: i32, y: i32, width: i32, height: i32) -> Result<VipsImage>` | x/y -1e9..1e9, width/height 1..1e9 |
| `embed_with_opts` | `... , embed_options: &EmbedOptions)` | |
| `gravity` | `fn gravity(inp: &VipsImage, direction: CompassDirection, width: i32, height: i32) -> Result<VipsImage>` | `_with_opts`: `&GravityOptions` (extend, background) |
| `flip` | `fn flip(inp: &VipsImage, direction: Direction) -> Result<VipsImage>` | |
| `rot` | `fn rot(inp: &VipsImage, angle: Angle) -> Result<VipsImage>` | `Angle` is D0/D90/D180/D270 |
| `rot45` | `fn rot45(inp: &VipsImage) -> Result<VipsImage>` | square odd-sized images only; `Rot45Options.angle: Angle45` |
| `autorot` | `fn autorot(inp: &VipsImage) -> Result<VipsImage>` | |
| `autorot_with_opts` | `fn autorot_with_opts(inp: &VipsImage, autorot_options: &AutorotOptions) -> Result<VipsImage>` | `AutorotOptions` fields are **outputs** in libvips (angle, flip) |

## Filters and pixel ops

| Fn | Signature | Ranges / defaults |
|---|---|---|
| `sharpen` | `fn sharpen(inp: &VipsImage) -> Result<VipsImage>` | "unsharp masking for print" |
| `sharpen_with_opts` | `fn sharpen_with_opts(inp: &VipsImage, sharpen_options: &SharpenOptions) -> Result<VipsImage>` | |
| `gaussblur` | `fn gaussblur(inp: &VipsImage, sigma: f64) -> Result<VipsImage>` | sigma 0..=1000, default 1.5 |
| `gaussblur_with_opts` | `fn gaussblur_with_opts(inp: &VipsImage, sigma: f64, gaussblur_options: &GaussblurOptions) -> Result<VipsImage>` | |
| `conv` | `fn conv(inp: &VipsImage, mask: &VipsImage) -> Result<VipsImage>` | mask = matrix image (`VipsImage::image_new_matrix_from_array`, or `matrixload`) |
| `conv_with_opts` | `fn conv_with_opts(inp: &VipsImage, mask: &VipsImage, conv_options: &ConvOptions) -> Result<VipsImage>` | also `conva`, `convasep`, `convf`, `convi`, `convsep`, `compass` |
| `colourspace` | `fn colourspace(inp: &VipsImage, space: Interpretation) -> Result<VipsImage>` | |
| `colourspace_with_opts` | `... , colourspace_options: &ColourspaceOptions)` | `source_space` |
| `flatten` | `fn flatten(inp: &VipsImage) -> Result<VipsImage>` | |
| `flatten_with_opts` | `fn flatten_with_opts(inp: &VipsImage, flatten_options: &FlattenOptions) -> Result<VipsImage>` | |
| `invert` | `fn invert(inp: &VipsImage) -> Result<VipsImage>` | |
| `linear` | `fn linear(inp: &VipsImage, a: &mut [f64], b: &mut [f64]) -> Result<VipsImage>` | `a`,`b` must be equal length (wrapper check → `LinearError`); length 1 or one per band |
| `linear_with_opts` | `fn linear_with_opts(inp: &VipsImage, a: &mut [f64], b: &mut [f64], linear_options: &LinearOptions) -> Result<VipsImage>` | `uchar` |
| `cast` | `fn cast(inp: &VipsImage, format: BandFormat) -> Result<VipsImage>` | |
| `cast_with_opts` | `fn cast_with_opts(inp: &VipsImage, format: BandFormat, cast_options: &CastOptions) -> Result<VipsImage>` | `shift` |
| `copy_with_opts` | `fn copy_with_opts(inp: &VipsImage, copy_options: &CopyOptions) -> Result<VipsImage>` | change header fields (interpretation etc.) |
| `premultiply` / `unpremultiply` (+`_with_opts`) | `fn premultiply(inp: &VipsImage) -> Result<VipsImage>` | |
| `stats`, `avg`, `min`, `max`, `getpoint` | statistics (useful for tests) | |

## Load (file / buffer)

| Fn | Signature |
|---|---|
| `jpegload` | `fn jpegload(filename: &str) -> Result<VipsImage>` (suffixes .jpg .jpeg .jpe .jfif, priority 50) |
| `jpegload_with_opts` | `fn jpegload_with_opts(filename: &str, jpegload_options: &JpegloadOptions) -> Result<VipsImage>` |
| `jpegload_buffer` | `fn jpegload_buffer(buffer: &[u8]) -> Result<VipsImage>` |
| `jpegload_buffer_with_opts` | `fn jpegload_buffer_with_opts(buffer: &[u8], jpegload_buffer_options: &JpegloadBufferOptions) -> Result<VipsImage>` |
| `pngload` / `pngload_with_opts` | `fn pngload(filename: &str)`, `(filename: &str, pngload_options: &PngloadOptions)` (.png, priority 200) |
| `pngload_buffer` / `_with_opts` | `fn pngload_buffer(buffer: &[u8])`, `(buffer: &[u8], pngload_buffer_options: &PngloadBufferOptions)` |
| `pngload_source(_with_opts)` | takes `&VipsSource` |
| `webpload` / `webpload_with_opts` | `fn webpload(filename: &str)`, `(filename: &str, webpload_options: &WebploadOptions)` (.webp, priority 200) |
| `webpload_buffer` / `_with_opts` | `fn webpload_buffer(buffer: &[u8])`, `(buffer: &[u8], webpload_buffer_options: &WebploadBufferOptions)` |

There is no `jpegload_source` in 2.3.0's ops list. Errors: `JpegloadError`, `JpegloadBufferError`, etc.

## Save (file / buffer)

| Fn | Signature |
|---|---|
| `jpegsave` | `fn jpegsave(inp: &VipsImage, filename: &str) -> Result<()>` |
| `jpegsave_with_opts` | `fn jpegsave_with_opts(inp: &VipsImage, filename: &str, jpegsave_options: &JpegsaveOptions) -> Result<()>` |
| `jpegsave_buffer` | `fn jpegsave_buffer(inp: &VipsImage) -> Result<Vec<u8>>` |
| `jpegsave_buffer_with_opts` | `fn jpegsave_buffer_with_opts(inp: &VipsImage, jpegsave_buffer_options: &JpegsaveBufferOptions) -> Result<Vec<u8>>` |
| `jpegsave_mime`, `jpegsave_target` (+`_with_opts`) | write to stdout / a `VipsTarget` |
| `pngsave` / `_with_opts` / `_buffer` / `_buffer_with_opts` | same shapes with `PngsaveOptions` / `PngsaveBufferOptions` |
| `webpsave` / `_with_opts` / `_buffer` / `_buffer_with_opts` | same shapes with `WebpsaveOptions` / `WebpsaveBufferOptions`; also `webpsave_mime`, `webpsave_target` |

Saver capabilities as the crate's descriptions state: PNG saver handles "mono rgb alpha";
WebP saver "rgb alpha"; JPEG saver priority 0.

## Generators useful for tests (present in ops)

`black(width, height)`, `xyz(width, height)` (band 0 = x, band 1 = y, uint), `grey`, `identity`,
`gaussnoise(width, height)` (+`mean`, `sigma`, `seed`), `zone`, `sines`, `eye`, `gaussmat`,
`logmat`, `text`, `bandjoin`, `bandjoin_const`, `extract_band`.
