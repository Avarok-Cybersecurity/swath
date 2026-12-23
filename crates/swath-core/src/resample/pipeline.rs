//! Runs a two-axis plan: vertical box, horizontal box, vertical reduce, horizontal reduce
//! (03 §2: vertical before horizontal), then the enlarging stage, horizontal before vertical
//! (black-box: that order reproduces every uchar bicubic sample, the other leaves ±1). Each
//! step rounds to the sample type. Work is split into
//! bands of output rows through [`for_each_band`]; inside a band every stage is fused per strip
//! of rows, so intermediates stay in cache and nothing image-sized is allocated twice.
use alloc::vec;
use alloc::vec::Vec;

use crate::exec::for_each_band;
use crate::resample::axis::{AxisPlan, BoxStep};
use crate::resample::bilinear::is_joint;
use crate::resample::sample::{block_px, Sample};
use crate::resample::table::Table;
use crate::Executor;

/// Output rows computed together inside one band.
const STRIP_ROWS: usize = 16;

/// A plan for both axes.
pub(crate) struct Plan2 {
    pub h: AxisPlan,
    pub v: AxisPlan,
}

/// Source samples and geometry.
pub(crate) struct Src<'a, S> {
    pub px: &'a [S],
    pub width: usize,
    pub height: usize,
    pub bands: usize,
}

/// Resamples `src` by `plan` and returns the output samples (`h.out_len × v.out_len × bands`).
pub(crate) fn run<S: Sample, E: Executor + ?Sized>(
    src: &Src<'_, S>,
    plan: &Plan2,
    exec: &E,
) -> Vec<S> {
    let out_row = plan.h.out_len * src.bands;
    let mut out = vec![S::default(); out_row * plan.v.out_len];
    let parts = exec.workers().max(1) * 2;
    for_each_band(exec, &mut out, out_row, parts, &|first, rows| {
        let mut scratch = Scratch::default();
        for (i, strip) in rows.chunks_mut(STRIP_ROWS * out_row).enumerate() {
            let r0 = first + i * STRIP_ROWS;
            run_strip(src, plan, r0, strip, &mut scratch);
        }
    });
    out
}

#[derive(Default)]
struct Scratch<S> {
    boxed: Vec<S>,
    vrow: Vec<S>,
    hrow: Vec<S>,
    stage: Vec<S>,
}

/// Rows `[r0, r1)` of a table's output read rows `[start(r0), start(r1 - 1) + taps)`.
fn window(t: Option<&Table>, r0: usize, r1: usize) -> (usize, usize) {
    t.map_or((r0, r1), |t| (t.start[r0], t.start[r1 - 1] + t.taps))
}

/// Applies an optional vertical table then an optional horizontal one to output row `r` of
/// a stage whose input rows `[first, ..)` of width `row` are in `rows`.
#[allow(clippy::too_many_arguments)]
fn rows_out<S: Sample>(
    rows: &[S],
    first: usize,
    row: usize,
    v: Option<&Table>,
    h: Option<&Table>,
    bands: usize,
    r: usize,
    tmp: &mut Vec<S>,
    dst: &mut [S],
) {
    let vrow: &[S] = match v {
        Some(t) => {
            let at = (t.start[r] - first) * row;
            tmp.resize(row, S::default());
            S::vpass(&rows[at..at + t.taps * row], row, t, r, tmp);
            tmp
        }
        None => &rows[(r - first) * row..(r - first + 1) * row],
    };
    match h {
        Some(t) => S::hpass(vrow, bands, t, dst),
        None => dst.copy_from_slice(vrow),
    }
}

fn run_strip<S: Sample>(
    src: &Src<'_, S>,
    plan: &Plan2,
    r0: usize,
    out: &mut [S],
    sc: &mut Scratch<S>,
) {
    let bands = src.bands;
    let out_row = plan.h.out_len * bands;
    let r1 = r0 + out.len() / out_row;
    let (vt, ht) = (plan.v.table.as_ref(), plan.h.table.as_ref());
    let (vi, hi) = (plan.v.interp.as_ref(), plan.h.interp.as_ref());
    let (a0, a1) = window(vi, r0, r1);
    let (b0, b1) = window(vt, a0, a1);
    let src_row = src.width * bands;
    let boxed_w = plan.h.boxing.out_len(src.width);
    let boxed_row = boxed_w * bands;
    let no_box = plan.h.boxing == BoxStep::None && plan.v.boxing == BoxStep::None;
    let boxed: &[S] = if no_box {
        &src.px[b0 * src_row..b1 * src_row]
    } else {
        sc.boxed.resize((b1 - b0) * boxed_row, S::default());
        sc.vrow.resize(src_row, S::default());
        for (b, dst) in (b0..b1).zip(sc.boxed.chunks_exact_mut(boxed_row)) {
            let row = vertical_box(src, plan.v.boxing, b, &mut sc.vrow);
            horizontal_box(row, bands, plan.h.boxing, dst);
        }
        &sc.boxed
    };
    if vi.is_none() && hi.is_none() {
        for (r, dst) in (r0..r1).zip(out.chunks_exact_mut(out_row)) {
            rows_out(boxed, b0, boxed_row, vt, ht, bands, r, &mut sc.hrow, dst);
        }
        return;
    }
    if S::JOINT_BILINEAR && is_joint(vi, hi) {
        return joint_strip(
            boxed,
            b0,
            (boxed_row, bands),
            plan,
            (r0, r1, a0, a1),
            out,
            (&mut sc.hrow, &mut sc.stage),
        );
    }
    let stage_row = out_row;
    let mut stage = core::mem::take(&mut sc.stage);
    let mut reduced = core::mem::take(&mut sc.vrow);
    reduced.resize(ht.map_or(boxed_w, |t| t.out_len) * bands, S::default());
    stage.resize((a1 - a0) * stage_row, S::default());
    for (a, dst) in (a0..a1).zip(stage.chunks_exact_mut(stage_row)) {
        match hi {
            Some(t) => {
                rows_out(
                    boxed,
                    b0,
                    boxed_row,
                    vt,
                    ht,
                    bands,
                    a,
                    &mut sc.hrow,
                    &mut reduced,
                );
                S::hpass(&reduced, bands, t, dst);
            }
            None => rows_out(boxed, b0, boxed_row, vt, ht, bands, a, &mut sc.hrow, dst),
        }
    }
    for (r, dst) in (r0..r1).zip(out.chunks_exact_mut(out_row)) {
        rows_out(&stage, a0, stage_row, vi, None, bands, r, &mut sc.hrow, dst);
    }
    sc.vrow = reduced;
    sc.stage = stage;
}

/// Reduces rows `[a0, a1)`, then enlarges them with the joint bilinear step into rows
/// `[r0, r1)` of `out`.
fn joint_strip<S: Sample>(
    boxed: &[S],
    b0: usize,
    (boxed_row, bands): (usize, usize),
    plan: &Plan2,
    (r0, r1, a0, a1): (usize, usize, usize, usize),
    out: &mut [S],
    (hrow, stage): (&mut Vec<S>, &mut Vec<S>),
) {
    let (vt, ht) = (plan.v.table.as_ref(), plan.h.table.as_ref());
    let (Some(vi), Some(hi)) = (plan.v.interp.as_ref(), plan.h.interp.as_ref()) else {
        return;
    };
    let stage_row = hi.in_len * bands;
    stage.resize((a1 - a0) * stage_row, S::default());
    for (a, dst) in (a0..a1).zip(stage.chunks_exact_mut(stage_row)) {
        rows_out(boxed, b0, boxed_row, vt, ht, bands, a, hrow, dst);
    }
    let out_row = plan.h.out_len * bands;
    for (r, dst) in (r0..r1).zip(out.chunks_exact_mut(out_row)) {
        let top = (vi.start[r] - a0) * stage_row;
        let rows = [
            &stage[top..top + stage_row],
            &stage[top + stage_row..top + 2 * stage_row],
        ];
        S::bilinear(rows, &vi.wf[2 * r..2 * r + 2], hi, bands, dst);
    }
}

/// Row `b` after the vertical box step; borrows the source row when no averaging is needed.
fn vertical_box<'a, S: Sample>(
    src: &'a Src<'_, S>,
    step: BoxStep,
    b: usize,
    tmp: &'a mut [S],
) -> &'a [S] {
    let row_len = src.width * src.bands;
    let row = |y: usize| &src.px[y * row_len..(y + 1) * row_len];
    match step {
        BoxStep::None => row(b),
        BoxStep::Subsample { k } => row(b * k),
        BoxStep::Average { k, .. } => {
            let mut rows: [&[S]; 16] = [&[]; 16];
            if k <= rows.len() {
                for (i, slot) in rows.iter_mut().take(k).enumerate() {
                    *slot = row(block_px(b, k, i, src.height));
                }
                S::vbox(&rows[..k], tmp);
            } else {
                let many: Vec<&[S]> = (0..k).map(|i| row(block_px(b, k, i, src.height))).collect();
                S::vbox(&many, tmp);
            }
            tmp
        }
    }
}

fn horizontal_box<S: Sample>(row: &[S], bands: usize, step: BoxStep, dst: &mut [S]) {
    match step {
        BoxStep::None => dst.copy_from_slice(row),
        BoxStep::Subsample { k } => {
            for (b, px) in dst.chunks_exact_mut(bands).enumerate() {
                px.copy_from_slice(&row[b * k * bands..(b * k + 1) * bands]);
            }
        }
        BoxStep::Average { k, .. } => S::hbox(row, k, bands, dst),
    }
}
