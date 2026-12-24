//! Pure operations of swath: image buffers, resampling, convolution, colour and geometry.
//!
//! `no_std` + `alloc`, safe Rust only, no I/O. Work that can run in parallel is handed to an
//! [`Executor`]; [`Sequential`] runs it in order and is what tests and wasm use.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod error;
pub mod exec;
pub mod image;

pub use error::Error;
pub use exec::{Executor, Job, Sequential};
pub use image::{BandFormat, Image, Interpretation, Pixels};

pub mod colour;
pub mod ops;
pub mod resample;
pub mod strip;
