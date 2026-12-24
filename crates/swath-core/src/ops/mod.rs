//! Non-resampling operations: geometry, filters and per-pixel arithmetic, compatible in
//! behaviour with libvips 8.19 (docs/spec/04-behaviour-ops.md).
//!
//! Filters (`gaussblur`, `conv`, `sharpen`) take an [`Executor`](crate::Executor) last; bands of
//! output rows are independent, so sequential and parallel executors give identical bytes.
//! Geometry and per-pixel operations are memory-bound copies and run on the calling thread.
mod enums;
pub mod filter;
pub mod geometry;
pub mod pixel;
pub(crate) mod sample;
pub mod smartcrop;

pub use enums::{Angle, CompassDirection, Direction, Extend, Interesting, Precision};
pub use filter::{conv, gaussblur, gaussmat, sharpen, ConvRows, Mask, Sharpen};
pub use geometry::{
    autorot, check_window, embed, extract_area, flip, gravity, rot, rot45, Autorot,
};
pub use pixel::{cast, default_max_alpha, flatten, invert, linear, premultiply, unpremultiply};
pub use smartcrop::{smartcrop, Smartcrop};
