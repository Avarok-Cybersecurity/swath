//! The oracle cases of docs/spec/oracle, replayed end-to-end through the public API exactly as a
//! `libvips` crate user would call it. Operations whose status (docs/compat/status.json) is
//! `same` must pass every case; the rest are reported.
use swath as libvips;

mod support;

#[test]
fn ops_cases() {
    let _ = libvips::VipsApp::new("ops", false);
    support::replay::replay("ops.json");
}

#[test]
fn resize_cases() {
    support::replay::replay("resize.json");
}

#[test]
fn thumbnail_pixel_cases() {
    support::replay::replay("thumbnail-pixels.json");
}
