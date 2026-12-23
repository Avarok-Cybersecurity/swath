//! Thin adapters from the facade to the pure crates, one module per operation family. Each
//! function takes core images and plain parameters and returns a core result, so wiring a new
//! backend changes one function.
pub(crate) mod codecs;
mod encode;
mod enums;
pub(crate) mod filters;
pub(crate) mod geometry;
pub(crate) mod matrix;
pub(crate) mod pixels;
pub(crate) mod resample;
pub(crate) mod thumbnail;
