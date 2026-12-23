//! The one error type of the pure crates.
//!
//! `domain` is the operation name and `message` the reason, so that the facade can print
//! `"<domain>: <message>"` exactly as the reference library's error buffer does
//! (docs/spec/04-behaviour-ops.md).
use alloc::string::String;
use core::fmt;

/// An operation failed. `domain` names the operation, `message` says why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// The operation that failed, e.g. `"extract_area"`.
    pub domain: &'static str,
    /// The reason, e.g. `"bad extract area"`.
    pub message: String,
}

impl Error {
    /// Builds an error for `domain` with `message`.
    pub fn new(domain: &'static str, message: impl Into<String>) -> Self {
        Self {
            domain,
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.domain, self.message)
    }
}

impl core::error::Error for Error {}
