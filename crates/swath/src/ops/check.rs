//! Argument handling shared by every operation, as the reference does it: a required argument
//! out of range fails with `"<op>: parameter <name> not set"`; an optional one out of range is
//! ignored (libvips prints a GLib warning and keeps the default).
use std::sync::Arc;

use swath_core::strip::RowSource;
use swath_core::Image;

use crate::error::Error;
use crate::foreign::Failed;
use crate::pool::ThreadPool;
use crate::{errbuf, Result, VipsImage};

/// Checks a required argument (`NaN` is out of range).
pub(crate) fn required<T: PartialOrd + Copy>(
    op: &str,
    name: &str,
    v: T,
    min: T,
    max: T,
) -> std::result::Result<(), Failed> {
    if v >= min && v <= max {
        Ok(())
    } else {
        errbuf::push(op, &format!("parameter {name} not set"));
        Err(Failed)
    }
}

/// An optional argument: `v` when in range, else `default`.
pub(crate) fn optional<T: PartialOrd + Copy>(v: T, min: T, max: T, default: T) -> T {
    if v >= min && v <= max {
        v
    } else {
        default
    }
}

/// Runs a core operation on the current thread pool, turning a core error into `err` with
/// its text in the error buffer.
pub(crate) fn run(
    err: Error,
    f: impl FnOnce(&ThreadPool) -> std::result::Result<Image, swath_core::Error>,
) -> Result<VipsImage> {
    f(&ThreadPool::current()).map(VipsImage::from).map_err(|e| {
        errbuf::push_core(&e);
        err
    })
}

/// The result of a fused operation's row form: the rows, or `None` when it has none for
/// these arguments.
pub(crate) type Fused = std::result::Result<Option<Arc<dyn RowSource>>, swath_core::Error>;

/// Runs an operation that has a row form (docs/design/08-pipeline.md): on uchar input,
/// `rows` builds the lazy result (raising the operation's errors at once); otherwise, or when
/// `rows` declines, `eager` computes it as [`run`] does.
pub(crate) fn fused(
    err: Error,
    inp: &VipsImage,
    rows: impl FnOnce(Arc<dyn RowSource>) -> Fused,
    eager: impl FnOnce(&ThreadPool) -> std::result::Result<Image, swath_core::Error>,
) -> Result<VipsImage> {
    match inp.rows().map(rows) {
        Some(Ok(Some(out))) => Ok(VipsImage::lazy(out, inp.interp(), inp.meta().clone())),
        Some(Err(e)) => {
            errbuf::push_core(&e);
            Err(err)
        }
        Some(Ok(None)) | None => run(err, eager),
    }
}

/// Maps a [`Failed`] (text already in the buffer) to `err`.
pub(crate) fn or(err: Error) -> impl Fn(Failed) -> Error {
    move |_| err
}
