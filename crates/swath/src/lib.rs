//! swath: pure-Rust image processing with the API of the `libvips` crate 2.3.
//!
//! ```toml
//! [dependencies]
//! libvips = { package = "swath", version = "=0.2.0" }
//! ```
//!
//! Code keeps `use libvips::{ops, VipsApp, VipsImage};`. The supported subset, and where
//! swath differs, is listed in `docs/COMPAT.md`. Unlike the reference, [`VipsImage`] is
//! `Send + Sync`, needs no C library, and the native API ([`image`], [`ThreadPool`]) is public.
#![forbid(unsafe_code)]

mod app;
mod backend;
mod convert;
mod errbuf;
pub mod error;
mod foreign;
mod icc;
pub mod ops;
mod pool;
mod vimage;

pub use app::{VipsApp, MATCHED_LIBVIPS_VERSION};
pub use pool::{parse_workers, ThreadPool, MAX_WORKERS};
pub use vimage::VipsImage;

/// The native image model of swath (no globals, explicit executor).
pub mod image {
    pub use swath_core::image::*;
    pub use swath_core::{exec, Error, Executor, Sequential};
}

/// The result type of every call, as in the reference.
pub type Result<T> = std::result::Result<T, error::Error>;
