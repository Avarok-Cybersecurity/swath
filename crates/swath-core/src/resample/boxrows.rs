//! The box steps of the pipeline, one row at a time: the vertical average (or subsample) of a
//! block of source rows, then the horizontal one along the row.
use alloc::vec::Vec;

use crate::resample::axis::BoxStep;
use crate::resample::pipeline::Src;
use crate::resample::sample::{block_px, Sample};

/// Row `b` after the vertical box step; borrows the source row when no averaging is needed.
pub(crate) fn vertical_box<'a, S: Sample>(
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

pub(crate) fn horizontal_box<S: Sample>(row: &[S], bands: usize, step: BoxStep, dst: &mut [S]) {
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
