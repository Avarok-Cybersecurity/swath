//! Coefficients and entropy coding fused, for the common case of fixed tables and no restart
//! intervals: each job transforms its MCU rows into one reused row of blocks and codes the
//! row at once, while it is still in cache, instead of storing every block of the image.
//!
//! A job's starting DC predictors are those after the MCU row before its first, which it
//! transforms once more for them; the raw bit strings are joined as in `scan`, so the bytes
//! are those of [`super::scan::encode`] over [`super::blocks::coefficients`].
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use swath_core::{Executor, Job};

use super::bits::{BitString, BitWriter};
use super::blocks::Strip;
use super::entropy::{self, Coder, SLOTS};
use super::feed::Source;
use super::frame::Frame;
use super::huff::CodeTable;
use super::quant::Quant;
use super::scan;

/// The entropy-coded segment of the scan, stuffed and padded.
pub(crate) fn encode<E: Executor + ?Sized>(
    exec: &E,
    input: &Source<'_>,
    frame: &Frame,
    quant: &Quant,
    tables: &[CodeTable; SLOTS],
) -> Vec<u8> {
    let parts = exec.workers().clamp(1, frame.mcuy);
    let per = frame.mcuy.div_ceil(parts);
    let firsts: Vec<usize> = (0..frame.mcuy).step_by(per).collect();
    let mut out: Vec<Option<BitString>> = firsts.iter().map(|_| None).collect();
    let jobs: Vec<Job<'_>> = out
        .iter_mut()
        .zip(&firsts)
        .map(|(slot, &first)| {
            let rows = (first, (first + per).min(frame.mcuy));
            Box::new(move || *slot = Some(rows_coded(input, frame, quant, tables, rows))) as Job<'_>
        })
        .collect();
    exec.run(jobs);
    let parts: Vec<BitString> = out.into_iter().flatten().collect();
    scan::join(&parts)
}

/// MCU rows `first..end` as a raw bit string.
fn rows_coded(
    input: &Source<'_>,
    frame: &Frame,
    quant: &Quant,
    tables: &[CodeTable; SLOTS],
    (first, end): (usize, usize),
) -> BitString {
    let mut strip = Strip::new(frame);
    let mut reader = input.reader();
    let mut row = vec![[0i16; 64]; frame.mcux * frame.per_mcu];
    let mut preds = [0i16; 3];
    if first > 0 {
        strip.fill(
            reader.mcu_row(frame, first - 1),
            input.colour,
            frame,
            first - 1,
        );
        strip.transform_row(frame, quant, first - 1, &mut row);
        preds = scan::preds_at(frame, &row, frame.mcux, 0);
    }
    let mut w = BitWriter::new(false, (end - first) * row.len() * 4);
    w.with_bits(|w| {
        let mut c = Coder { w, tables };
        for r in first..end {
            strip.fill(reader.mcu_row(frame, r), input.colour, frame, r);
            strip.transform_row(frame, quant, r, &mut row);
            preds = entropy::mcus(&mut c, frame, &row, (0, frame.mcux), preds, 0);
        }
    });
    w.into_bit_string()
}

#[cfg(test)]
mod tests {
    use super::super::{
        blocks, code_tables,
        huff::HuffSpec,
        options::{EncodeInput, InputColour},
    };
    use super::*;
    use crate::tables;
    use swath_core::image::Metadata;
    use swath_core::Sequential;

    /// Reports `n` workers, runs jobs in order.
    struct Split(usize);

    impl Executor for Split {
        fn workers(&self) -> usize {
            self.0
        }
        fn run<'a>(&self, jobs: Vec<Job<'a>>) {
            jobs.into_iter().for_each(|j| j());
        }
    }

    #[test]
    fn equals_storing_every_block_then_coding() {
        let specs = [
            tables::DC_LUMA,
            tables::AC_LUMA,
            tables::DC_CHROMA,
            tables::AC_CHROMA,
        ];
        let specs: Vec<HuffSpec> = specs.iter().map(HuffSpec::standard).collect();
        let codes = code_tables(&specs).unwrap();
        let meta = Metadata::default();
        for (w, h, sub) in [(77, 45, true), (64, 48, false), (9, 130, true)] {
            let px: Vec<u8> = (0..w * h * 3)
                .map(|i| (i * 7 % 251 + i / 97) as u8)
                .collect();
            let input = EncodeInput {
                width: w as u32,
                height: h as u32,
                colour: InputColour::Rgb,
                pixels: &px,
                meta: &meta,
            };
            let frame = Frame::new(w, h, true, sub);
            let quant = Quant::new(75);
            let input = Source::slice(&input);
            let coefs = blocks::coefficients(&Sequential, &input, &frame, &quant);
            let stored = scan::encode(&Sequential, &frame, &coefs, 0, &codes);
            for parts in [1, 2, 3, 7] {
                let fused = encode(&Split(parts), &input, &frame, &quant, &codes);
                assert_eq!(fused, stored, "{w}x{h} 4:2:0 {sub}, {parts} parts");
            }
        }
    }
}
