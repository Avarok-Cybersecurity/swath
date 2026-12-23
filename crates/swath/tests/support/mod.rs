//! Shared helpers of the drop-in tests: the oracle cases (docs/spec/oracle), a replay of their
//! `vips` command lines through the public API, and comparisons.
#![allow(dead_code)]
pub mod cli;
pub mod cli_ops;
pub mod compare;
pub mod oracle;
pub mod replay;

use std::sync::{Mutex, MutexGuard, PoisonError};

/// The error buffer is process-global: tests that read it take this lock.
pub fn buffer_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// True when the last failure was a backend that is not wired yet.
pub fn not_wired(app: &swath::VipsApp) -> bool {
    app.error_buffer().unwrap_or("").contains("not yet wired")
}

/// A scratch directory for files a test writes, under the target dir.
pub fn scratch(test: &str) -> std::path::PathBuf {
    let base = std::env::var_os("CARGO_TARGET_TMPDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("swath-tests").join(test);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

/// A `w × h` sRGB test image with varied samples.
pub fn rgb(w: i32, h: i32) -> swath::VipsImage {
    let px: Vec<u8> = (0..w * h * 3).map(|i| ((i * 7) % 251) as u8).collect();
    swath::VipsImage::new_from_memory(&px, w, h, 3, swath::ops::BandFormat::Uchar).unwrap()
}

/// What `f` leaves in the error buffer, which is cleared before and after.
pub fn buffer_after(app: &swath::VipsApp, f: impl FnOnce()) -> String {
    app.error_clear();
    f();
    let text = app.error_buffer().unwrap().to_string();
    app.error_clear();
    text
}

/// The platform's text for an I/O error, as the error buffer's `system error` line prints it
/// (libvips prints strerror(), so it differs between Unix and Windows).
pub fn system_text(err: std::io::Error) -> String {
    let full = err.to_string();
    full.split(" (os error").next().unwrap().to_string()
}
