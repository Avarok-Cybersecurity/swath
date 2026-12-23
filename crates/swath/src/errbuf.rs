//! The process-global error buffer: each failure appends `"<domain>: <message>\n"`, the text
//! accumulates until cleared, and recording can be frozen (docs/spec/01, "Errors").
use std::sync::{Mutex, MutexGuard, PoisonError};

struct Buffer {
    text: String,
    frozen: bool,
    /// The last text handed out by [`snapshot`], so that unchanged text is not leaked again.
    last: &'static str,
}

static BUFFER: Mutex<Buffer> = Mutex::new(Buffer {
    text: String::new(),
    frozen: false,
    last: "",
});

fn lock() -> MutexGuard<'static, Buffer> {
    BUFFER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Appends one line, unless recording is frozen.
pub(crate) fn push(domain: &str, message: &str) {
    let mut b = lock();
    if !b.frozen {
        b.text.push_str(domain);
        b.text.push_str(": ");
        b.text.push_str(message);
        b.text.push('\n');
    }
}

/// Appends a [`swath_core::Error`] as one line.
pub(crate) fn push_core(e: &swath_core::Error) {
    push(e.domain, &e.message);
}

/// The accumulated text with a `'static` lifetime, as the reference hands out a pointer into
/// its buffer. Each distinct text that is asked for is kept alive for the rest of the process
/// (bounded by how often the buffer is read after it changed).
pub(crate) fn snapshot() -> &'static str {
    let mut b = lock();
    if b.text != b.last {
        b.last = if b.text.is_empty() {
            ""
        } else {
            Box::leak(b.text.clone().into_boxed_str())
        };
    }
    b.last
}

/// Empties the buffer.
pub(crate) fn clear() {
    lock().text.clear();
}

/// Stops (`true`) or resumes (`false`) recording.
pub(crate) fn set_frozen(frozen: bool) {
    lock().frozen = frozen;
}
