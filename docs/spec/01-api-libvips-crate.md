# 01 — Public API of the `libvips` crate 2.3.0 (part 1: types, app, image, errors)

Source: docs.rs listing for `libvips` 2.3.0 (signature pages only, never the "source" view), plus a
black-box probe program compiled against the crate and linked to libvips 8.19.0 (outputs quoted
are what it printed). Continuation files: `01b-api-ops-mvp.md` (MVP functions),
`01c-api-options.md` (option structs), `01d-api-enums.md` (enums), and `ops-list.txt` (all 472
`ops::` functions, one per line).

## Crate layout

- Modules: `bindings` (raw FFI, thousands of glib/vips items — not part of the useful surface),
  `error`, `ops`.
- Top-level structs: `VipsApp`, `VipsImage`, `VipsBlob`, `VipsConnection`, `VipsInterpolate`,
  `VipsSource`, `VipsTarget`.
- `pub type Result<T> = std::result::Result<T, error::Error>;`
- Dependencies of the crate itself: `num-derive ^0.4.2`, `num-traits ^0.2.19` (enums implement
  `FromPrimitive`/`ToPrimitive`).
- `ops` has 472 free functions (generated, one or two per libvips operation: `name` taking only
  required arguments and `name_with_opts` taking an extra `&NameOptions`), 183 `*Options` structs
  and 44 enums.

## `VipsApp`

`pub struct VipsApp;` — a unit-like handle that initialises the library; implements `Drop`
(shuts the library down) and is `Send + Sync`. Exactly one should exist and it must outlive all
image work.

| Method | Signature | Notes |
|---|---|---|
| `new` | `fn new(name: &str, detect_leak: bool) -> Result<VipsApp>` | initialise; `detect_leak` turns on leak reporting |
| `default` | `fn default(name: &str) -> Result<VipsApp>` | same with leak detection off (an inherent fn, not the `Default` trait) |
| `progress_set` | `fn progress_set(&self, flag: bool)` | |
| `get_disc_threshold` | `fn get_disc_threshold(&self) -> u64` | |
| `version_string` | `fn version_string(&self) -> Result<&str>` | probe printed `Ok("8.19.0")` |
| `thread_shutdown` | `fn thread_shutdown(&self)` | |
| `error_buffer` | `fn error_buffer(&self) -> Result<&str>` | accumulated messages, each ending `\n` |
| `error` | `fn error(&self, domain: &str, error: &str) -> Result<()>` | append a message |
| `error_system` | `fn error_system(&self, code: i32, domain: &str, error: &str) -> Result<()>` | |
| `freeze_error_buffer` / `error_thaw` | `fn (&self)` | stop / resume recording |
| `error_clear` | `fn error_clear(&self)` | probe: buffer becomes `""` |
| `error_exit` | `fn error_exit(&self, error: &str) -> Result<()>` | |
| `cache_print` | `fn cache_print(&self)` | |
| `cache_set_max` / `cache_get_max` | `(&self, max: i32)` / `-> i32` | operation cache entries |
| `cache_set_max_mem` / `cache_get_max_mem` | `(&self, max: u64)` / `-> u64` | |
| `cache_get_size` | `-> i32` | |
| `cache_set_max_files` / `cache_get_max_files` | `(&self, max: i32)` / `-> i32` | |
| `vips_cache_set_dump` / `vips_cache_set_trace` | `(&self, flag: bool)` | |
| `concurrency_set` | `fn concurrency_set(&self, max: i32)` | worker threads |
| `concurrency_get` | `fn concurrency_get(&self) -> i32` | probe on M3 Max: `12` |
| `tracked_get_mem` / `tracked_get_mem_highwater` | `-> u64` | |
| `tracked_get_allocs` | `-> i32` | |
| `pipe_read_limit_set` | `fn pipe_read_limit_set(&self, limit: i64)` | |

## `VipsImage`

`pub struct VipsImage { /* private */ }` — implements `Clone`, `Debug`, `Drop`; **`!Send`, `!Sync`**.
Operations never mutate their input; each returns a new image.

Constructors:

| Fn | Signature |
|---|---|
| `new` | `fn new() -> VipsImage` |
| `new_memory` | `fn new_memory() -> Result<VipsImage>` |
| `new_from_file` | `fn new_from_file(filename: &str) -> Result<VipsImage>` (format sniffed from content; `filename` may carry `[options]`, libvips convention) |
| `new_from_file_rw` | `fn new_from_file_rw(filename: &str) -> Result<VipsImage>` |
| `new_from_file_raw` | `fn new_from_file_raw(filename: &str, x_size: i32, y_size: i32, bands: i32, offset: u64) -> Result<VipsImage>` |
| `new_from_file_access` | `fn new_from_file_access(filename: &str, access: Access, memory: bool) -> Result<VipsImage>` |
| `new_from_buffer` | `fn new_from_buffer(buffer: &[u8], option_str: &str) -> Result<VipsImage>` (probe: a JPEG buffer with `""` loads) |
| `new_from_memory` | `fn new_from_memory(buffer: &[u8], width: i32, height: i32, bands: i32, format: BandFormat) -> Result<VipsImage>` (probe: 2x2x3 uchar → interpretation `Srgb`) |
| `new_from_memory_copy` | same arguments; copies the buffer |
| `image_new_matrix` | `fn image_new_matrix(width: i32, height: i32) -> Result<VipsImage>` |
| `image_new_matrix_from_array` | `fn image_new_matrix_from_array(width: i32, height: i32, array: &[f64]) -> Result<VipsImage>` |
| `new_from_image` | `fn new_from_image(image: &VipsImage, array: &[f64]) -> Result<VipsImage>` (constant image shaped like `image`) |
| `new_from_image1` | `fn new_from_image1(image: &VipsImage, c: f64) -> Result<VipsImage>` |
| `image_new_temp_file` | `fn image_new_temp_file(format: &str) -> Result<VipsImage>` |
| `image_copy_memory` | `fn image_copy_memory(image: VipsImage) -> Result<VipsImage>` |

Getters: `get_filename(&self) -> Result<&str, Utf8Error>`, `get_width -> i32`, `get_height -> i32`,
`get_xoffset -> i32`, `get_yoffset -> i32`, `get_scale -> f64`, `get_offset -> f64`,
`get_xres -> f64`, `get_yres -> f64` (pixels per mm), `get_bands -> i32`, `get_page_height -> i32`,
`get_n_pages -> i32`, `get_coding -> Result<Coding>`, `get_format -> Result<BandFormat>`,
`guess_format -> Result<BandFormat>`, `get_orientation -> i32`,
`get_interpretation -> Result<Interpretation>`, `guess_interpretation -> Result<Interpretation>`,
`get_as_string(&self, name: &str) -> Result<String>` (any metadata field as text),
`image_hasalpha -> bool`, `image_iskilled`, `image_isMSBfirst`, `image_isfile`, `image_ispartial` (all `-> bool`).

Writers / misc: `image_write_to_file(&self, filename: &str) -> Result<()>` (format from suffix),
`image_write_to_buffer(&self, suffix: &str) -> Result<Vec<u8>>` — probe: `".png"` works,
`"png"` (no dot) fails with `IOError("VipsImage:image_write_to_buffer - Cannot write content to buffer")`;
`image_write_to_memory(&self) -> Vec<u8>` (raw pixels), `image_write(&self) -> Result<VipsImage>`,
`image_write_prepare`, `image_wio_input(&mut self)`, `image_pio_input(&mut self)`,
`image_pio_output(&mut self)`, `image_inplace(&self)` (all `-> Result<()>`),
`image_decode_predict -> Result<(i32, BandFormat)>`, `image_decode -> Result<VipsImage>`,
`image_encode(&self, coding: Coding) -> Result<VipsImage>`, `image_set_delete_on_close(&mut self, bool)`,
`image_invalidate_all`, `image_minimise_all`, `image_set_kill(bool)`, `image_set_progress(bool)`.

## `VipsInterpolate`

`new() -> VipsInterpolate` (nearest), `new_from_neasest_static()` (sic), `new_from_bilinear_static()`,
`new_from_name(name: &str) -> Result<VipsInterpolate>` (libvips names: `nearest`, `bilinear`,
`bicubic`, `lbb`, `nohalo`, `vsqbs`), `get_window_size -> i32`, `get_windows_offset -> i32`.
Used by `AffineOptions`/`RotateOptions.interpolate`.

## `VipsBlob`, `VipsSource`, `VipsTarget`, `VipsConnection`

Opaque handles (`VipsBlob { /* private */ }` has only trait impls). `*_source` / `*_target`
operations take them; not in the MVP.

## Errors — `error::Error`

`pub enum Error` with 292 variants; implements `Debug`, `Display`, `std::error::Error`, `Send`, `Sync`.

- Three carry a static message: `InitializationError(&'static str)`, `OperationError(&'static str)`,
  `IOError(&'static str)`.
- All others are unit variants named after the operation in UpperCamelCase plus `Error`:
  `ThumbnailError`, `ThumbnailBufferError`, `ThumbnailImageError`, `ResizeError`, `ReduceError`,
  `ReducehError`, `ReducevError`, `ShrinkError`, `ExtractAreaError`, `SmartcropError`, `EmbedError`,
  `GravityError`, `FlipError`, `RotError`, `Rot45Error`, `RotateError`, `AutorotError`,
  `SharpenError`, `GaussblurError`, `ConvError`, `ColourspaceError`, `FlattenError`, `InvertError`,
  `LinearError`, `CastError`, `JpegloadError`, `JpegloadBufferError`, `PngloadError`,
  `PngloadBufferError`, `WebploadError`, `WebploadBufferError`, `JpegsaveError`,
  `JpegsaveBufferError`, `PngsaveError`, `PngsaveBufferError`, `WebpsaveError`,
  `WebpsaveBufferError`, ... (full list = one per op family on docs.rs).
- Measured Display strings:
  - unit variant: `vips error: ExtractAreaError. Check error buffer for more details`
  - `new_from_file` on a missing file: Display
    `vips error: InitializationError - VipsImage:new_from_file - Could not initialise VipsImage`,
    Debug `InitializationError("VipsImage:new_from_file - Could not initialise VipsImage")`.
- The detailed reason is in `VipsApp::error_buffer()`, e.g. `"extract_area: bad extract area\n"`.
  Messages accumulate (two failures → the line twice) until `error_clear()`.
- Argument validation done by the wrapper itself sets no buffer text: `linear` with `a.len() != b.len()`
  returned `LinearError` with an empty buffer.

## Conventions a compatible API must keep

- Integer sizes are `i32`, factors `f64`, filenames `&str`, buffers `&[u8]` in / `Vec<u8>` out.
- Every op returns `Result<VipsImage>` (or `Result<()>` for file saves, `Result<Vec<u8>>` for buffer
  saves); the `_with_opts` form takes the options by reference.
- Option structs are plain `pub` fields with `Clone + Debug + Default`, intended to be built with
  `..Default::default()`.
