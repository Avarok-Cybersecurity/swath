//! Geometry: `extract_area`, `embed`, `gravity`, `flip`, `rot`, `rot45`, `autorot`.
mod autorot;
mod embed;
mod extract;
mod flip;
mod rot45;

pub use autorot::{autorot, Autorot};
pub use embed::{embed, gravity};
pub use extract::{check_window, extract_area};
pub(crate) use extract::window;
pub use flip::{flip, rot};
pub use rot45::rot45;
