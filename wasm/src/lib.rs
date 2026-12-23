//! swath for the browser: encoded image bytes in, a JPEG thumbnail out.
//!
//! Glue only, and no `#![forbid(unsafe_code)]`: the `#[wasm_bindgen]` macro expands to `unsafe`
//! ABI shims, so the lint cannot be set here. Every pixel is handled by the `swath` crate, which
//! forbids unsafe code. On wasm32-unknown-unknown the facade's pool sees one hardware thread
//! (`available_parallelism` is unsupported there) and runs every job inline on the calling
//! thread; no thread is spawned.
use swath::ops::{self, JpegsaveBufferOptions};
use wasm_bindgen::prelude::*;

/// Thumbnails `bytes` (JPEG, PNG or WebP) into a `size × size` box and encodes the result as a
/// baseline JPEG at quality `quality` (1..=100), without an embedded ICC profile.
#[wasm_bindgen]
pub fn thumbnail(bytes: &[u8], size: u32, quality: u8) -> Result<Vec<u8>, JsError> {
    thumbnail_jpeg(bytes, size, quality).map_err(|e| JsError::new(&e))
}

/// [`thumbnail`] with the error as text.
fn thumbnail_jpeg(bytes: &[u8], size: u32, quality: u8) -> Result<Vec<u8>, String> {
    let size = i32::try_from(size).map_err(|_| format!("size {size} is too large"))?;
    let image = ops::thumbnail_buffer(bytes, size).map_err(|e| e.to_string())?;
    let options = JpegsaveBufferOptions {
        q: i32::from(quality),
        profile: None,
        ..JpegsaveBufferOptions::default()
    };
    ops::jpegsave_buffer_with_opts(&image, &options).map_err(|e| e.to_string())
}
