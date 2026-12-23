//! Per-pixel arithmetic: `invert`, `linear`, `cast`, `flatten`, `premultiply`, `unpremultiply`.
mod alpha;
mod arith;
mod cast;

pub use alpha::{default_max_alpha, flatten, premultiply, unpremultiply};
pub use arith::{invert, linear};
pub use cast::cast;
pub(crate) use cast::widen_shift;
