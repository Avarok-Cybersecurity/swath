//! `reduce` as a [`RowSource`]: bands of output rows from the bands of input rows their
//! vertical windows cover, through the same 16-row strip kernel the whole-image path uses
//! (docs/design/08-pipeline.md).
use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::resample::axis::{reduce_axis, AxisPlan, BoxStep};
use crate::resample::fast_u8::takes;
use crate::resample::kernel::Kernel;
use crate::resample::pipeline::{window, Plan2};
use crate::resample::sample::{Sample, StripIn};
use crate::resample::table::Precision;
use crate::strip::{Cursor, RowSource, Rows, Window};
use crate::Error;

/// The plan of [`reduce`](crate::resample::reduce) for a `w × h` image of precision `p`.
pub(crate) fn reduce_plan(
    (w, h): (usize, usize),
    (hshrink, vshrink): (f64, f64),
    kernel: Kernel,
    gap: f64,
    p: Precision,
) -> Result<Plan2, Error> {
    Ok(Plan2 {
        h: reduce_axis(w, hshrink, kernel, gap, p)?,
        v: reduce_axis(h, vshrink, kernel, gap, p)?,
    })
}

/// The plan of [`reduceh`](crate::resample::reduceh).
pub(crate) fn reduceh_plan(
    (w, h): (usize, usize),
    hshrink: f64,
    kernel: Kernel,
    gap: f64,
    p: Precision,
) -> Result<Plan2, Error> {
    Ok(Plan2 {
        h: reduce_axis(w, hshrink, kernel, gap, p)?,
        v: AxisPlan::identity(h),
    })
}

/// A reduced uchar source, computed a band at a time.
#[derive(Debug)]
pub struct ReduceRows {
    src: Arc<dyn RowSource>,
    plan: Plan2,
}

impl ReduceRows {
    /// [`reduce`](crate::resample::reduce) of `src`: its errors, at once. `Ok(None)` when the
    /// plan has a step the strip kernel does not take (box pre-shrink, enlarging, wide
    /// windows); the caller then runs the whole-image operation.
    pub fn new(
        src: Arc<dyn RowSource>,
        (hshrink, vshrink): (f64, f64),
        kernel: Kernel,
        gap: f64,
    ) -> Result<Option<Self>, Error> {
        let dims = (src.width(), src.height());
        let plan = reduce_plan(dims, (hshrink, vshrink), kernel, gap, Precision::Uchar)?;
        Ok(Self::eligible(src, plan))
    }

    /// [`reduceh`](crate::resample::reduceh) of `src`, as [`ReduceRows::new`].
    pub fn new_h(
        src: Arc<dyn RowSource>,
        hshrink: f64,
        kernel: Kernel,
        gap: f64,
    ) -> Result<Option<Self>, Error> {
        let dims = (src.width(), src.height());
        let plan = reduceh_plan(dims, hshrink, kernel, gap, Precision::Uchar)?;
        Ok(Self::eligible(src, plan))
    }

    fn eligible(src: Arc<dyn RowSource>, plan: Plan2) -> Option<Self> {
        let plain = |a: &AxisPlan| a.boxing == BoxStep::None && a.interp.is_none();
        let ok =
            plain(&plan.h) && plain(&plan.v) && takes(plan.v.table.as_ref(), plan.h.table.as_ref());
        ok.then_some(Self { src, plan })
    }
}

/// What a reduce cursor computes with.
struct Strips<'a> {
    up: Box<dyn Cursor + 'a>,
    plan: &'a Plan2,
    bands: usize,
    in_row: usize,
    tb: Vec<u8>,
    cols: Vec<usize>,
}

impl Strips<'_> {
    /// Output rows `r0 ..` into `out` (whole rows).
    fn compute(&mut self, r0: usize, out: &mut [u8]) {
        let (v, h) = (self.plan.v.table.as_ref(), self.plan.h.table.as_ref());
        let out_row = self.plan.h.out_len * self.bands;
        let (b0, b1) = window(v, r0, r0 + out.len() / out_row);
        let rows = self.up.rows(b0, b1);
        let job = StripIn {
            rows: rows.data(),
            first: rows.first(),
            row: self.in_row,
            stride: rows.stride(),
            offset: rows.offset(),
            bands: self.bands,
            v,
            h,
            r0,
        };
        let taken = u8::reduce_strip(&job, out, (&mut self.tb, &mut self.cols));
        debug_assert!(taken, "`eligible` admits only plans the strip kernel takes");
    }
}

struct ReduceCursor<'a> {
    k: Strips<'a>,
    win: Window,
}

impl Cursor for ReduceCursor<'_> {
    fn rows(&mut self, y0: usize, y1: usize) -> Rows<'_> {
        let k = &mut self.k;
        self.win.get(y0, y1, |r0, out| k.compute(r0, out))
    }

    fn rows_into(&mut self, y0: usize, _y1: usize, out: &mut [u8]) {
        self.k.compute(y0, out);
    }
}

impl RowSource for ReduceRows {
    fn width(&self) -> usize {
        self.plan.h.out_len
    }
    fn height(&self) -> usize {
        self.plan.v.out_len
    }
    fn bands(&self) -> usize {
        self.src.bands()
    }
    fn cursor(&self) -> Box<dyn Cursor + '_> {
        let bands = self.src.bands();
        Box::new(ReduceCursor {
            k: Strips {
                up: self.src.cursor(),
                plan: &self.plan,
                bands,
                in_row: self.src.width() * bands,
                tb: Vec::new(),
                cols: Vec::new(),
            },
            win: Window::new(self.plan.h.out_len * bands),
        })
    }
}
