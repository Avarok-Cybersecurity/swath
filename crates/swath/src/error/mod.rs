//! `error::Error`, shaped exactly like the reference crate's: three variants carrying a static
//! message and one unit variant per operation family. The detailed reason of a failed operation
//! is in the global error buffer ([`crate::VipsApp::error_buffer`]), as in the reference.
use core::fmt;

macro_rules! op_errors {
    ($($v:ident),* $(,)?) => {
        /// Every way a call can fail. Unit variants name the operation; the reason is in the
        /// error buffer.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[allow(missing_docs)]
        pub enum Error {
            /// Construction of an image or the library failed.
            InitializationError(&'static str),
            /// An operation failed outside any single op family.
            OperationError(&'static str),
            /// Reading or writing failed.
            IOError(&'static str),
            $($v,)*
        }

        impl Error {
            /// The variant's name for unit variants, `None` for the message variants.
            fn unit_name(&self) -> Option<&'static str> {
                match self {
                    $(Error::$v => Some(stringify!($v)),)*
                    _ => None,
                }
            }

            /// Every unit variant, in declaration order (used by the compatibility table).
            pub fn unit_variants() -> &'static [Error] {
                &[$(Error::$v,)*]
            }
        }
    };
}

include!("variants.rs");

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InitializationError(m) => write!(f, "vips error: InitializationError - {m}"),
            Error::OperationError(m) => write!(f, "vips error: OperationError - {m}"),
            Error::IOError(m) => write!(f, "vips error: IOError - {m}"),
            other => write!(
                f,
                "vips error: {}. Check error buffer for more details",
                other.unit_name().unwrap_or("Error")
            ),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn there_are_292_variants() {
        assert_eq!(Error::unit_variants().len() + 3, 292);
    }

    #[test]
    fn unit_display_matches_the_measured_text() {
        assert_eq!(
            Error::ExtractAreaError.to_string(),
            "vips error: ExtractAreaError. Check error buffer for more details"
        );
    }
}
