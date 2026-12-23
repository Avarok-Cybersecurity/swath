//! Thumbnail planning and execution (docs/spec/02-behaviour-thumbnail.md).
//!
//! [`plan`] is pure arithmetic on sizes: from the source geometry and the request it decides the
//! shrink-on-load factor, the residual `resize` scales, the output size and the crop window.
//! [`thumbnail_image`] runs a plan on decoded pixels (premultiplying alpha around the resize).
mod plan;
mod run;

pub use plan::{plan, Crop, Rect, Size, ThumbnailPlan, ThumbnailRequest};
pub use run::{extract, needs_premultiply, thumbnail_image, thumbnail_resize};
