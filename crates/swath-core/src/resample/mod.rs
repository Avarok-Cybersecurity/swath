//! Resampling: `reduce`, `shrink`, `resize` and thumbnail planning, compatible in behaviour
//! with libvips 8.19 (docs/spec/03-behaviour-resize.md, 02-behaviour-thumbnail.md).
//!
//! Every operation takes an [`Executor`](crate::Executor); bands of output rows are independent,
//! so sequential and parallel executors give identical bytes.
mod api;
mod axis;
mod bilinear;
mod boxrows;
mod downscale;
mod enlarge;
mod fast_u8;
mod kernel;
mod pipeline;
mod rows;
mod sample;
mod table;
pub mod thumbnail;

pub use api::{reduce, reduceh, reducev, resize, shrink, shrinkh, shrinkv, Resize};
pub use kernel::Kernel;
pub use rows::ReduceRows;
