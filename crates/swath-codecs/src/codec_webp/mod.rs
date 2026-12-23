//! WebP through `image-webp` (RFC 9649). Both directions are sequential: the crate decodes and
//! encodes a frame in one call.
mod load;
mod save;

pub use load::{webp_load, WebpLoaded};
pub use save::webp_save;
