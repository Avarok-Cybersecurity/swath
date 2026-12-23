//! Option structs of the MVP operations: the reference's `pub` fields and types, and `Default`
//! values equal to what the reference crate's `Default` gives (docs/spec/01c-api-options.md),
//! including its surprises (decisions D1-D3 in docs/design/01-interface.md).
/// Declares an options struct (or a file/buffer pair with the same fields and a `From`
/// from the buffer one to the file one), each `Clone + Debug` with a
/// `Default` impl from the listed values.
macro_rules! options {
    ($(#[$m:meta])* $name:ident { $($(#[$fm:meta])* $f:ident : $t:ty = $d:expr),* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Debug)]
        pub struct $name { $($(#[$fm])* pub $f: $t),* }

        impl Default for $name {
            fn default() -> Self {
                Self { $($f: $d),* }
            }
        }
    };
    ($(#[$m:meta])* $name:ident, $alias:ident {
        $($(#[$fm:meta])* $f:ident : $t:ty = $d:expr),* $(,)?
    }) => {
        options!($(#[$m])* $name { $($(#[$fm])* $f : $t = $d),* });
        options!($(#[$m])* $alias { $($(#[$fm])* $f : $t = $d),* });

        impl From<&$alias> for $name {
            #[allow(clippy::clone_on_copy)]
            fn from(o: &$alias) -> Self {
                Self { $($f: o.$f.clone()),* }
            }
        }
    };
}

mod filters;
mod io;
mod resample;

pub use filters::*;
pub use io::*;
pub use resample::*;
