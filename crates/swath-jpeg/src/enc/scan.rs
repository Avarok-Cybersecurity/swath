//! Segment-parallel entropy coding without restart markers.
//!
//! The MCU sequence is cut into ranges. The DC predictors at a range start are read off the
//! quantised coefficients of the MCU before it, so every range can be coded on its own into a
//! raw bit string; the strings are then appended at bit granularity into one stuffing writer.
//! When restart intervals are on, ranges align to them instead: each range starts byte-aligned
//! with reset predictors and is stuffed, padded and joined byte-wise. Either way the bytes are
//! those of coding the whole scan in one pass.
use alloc::boxed::Box;
use alloc::vec::Vec;

use swath_core::{Executor, Job};

use super::bits::{BitString, BitWriter};
use super::blocks::Block;
use super::entropy::{self, Coder, Counter, SLOTS};
use super::frame::Frame;
use super::huff::CodeTable;

/// MCU ranges for at most `parts` jobs, aligned to `restart` when it is non-zero.
pub(crate) fn ranges(frame: &Frame, restart: usize, parts: usize) -> Vec<(usize, usize)> {
    let mcus = frame.mcus();
    let unit = restart.max(1);
    let units = mcus.div_ceil(unit);
    let per = units.div_ceil(parts.clamp(1, units.max(1))) * unit;
    (0..mcus)
        .step_by(per.max(1))
        .map(|first| (first, (first + per).min(mcus)))
        .collect()
}

/// DC predictors in force when coding starts at MCU `m`.
pub(crate) fn preds_at(frame: &Frame, blocks: &[Block], m: usize, restart: usize) -> [i16; 3] {
    let mut preds = [0i16; 3];
    if m == 0 || (restart > 0 && m % restart == 0) {
        return preds;
    }
    let prev = (m - 1) * frame.per_mcu;
    for (c, p) in preds.iter_mut().enumerate().take(frame.comps.len()) {
        *p = blocks[prev + frame.last_block_of(c)][0];
    }
    preds
}

/// Runs `work(range, preds)` for every range as one job each and returns the results in order.
fn per_range<T: Send, E: Executor + ?Sized>(
    exec: &E,
    frame: &Frame,
    blocks: &[Block],
    restart: usize,
    work: &(dyn Fn((usize, usize), [i16; 3]) -> T + Sync),
) -> Vec<T> {
    let rs = ranges(frame, restart, exec.workers());
    let mut out: Vec<Option<T>> = rs.iter().map(|_| None).collect();
    let jobs: Vec<Job<'_>> = out
        .iter_mut()
        .zip(&rs)
        .map(|(slot, &r)| {
            Box::new(move || *slot = Some(work(r, preds_at(frame, blocks, r.0, restart))))
                as Job<'_>
        })
        .collect();
    exec.run(jobs);
    out.into_iter().flatten().collect()
}

/// Symbol counts of the whole scan, per table slot.
pub(crate) fn count<E: Executor + ?Sized>(
    exec: &E,
    frame: &Frame,
    blocks: &[Block],
    restart: usize,
) -> Box<[[u64; 256]; SLOTS]> {
    let parts = per_range(exec, frame, blocks, restart, &|r, preds| {
        let mut c = Box::new(Counter {
            freq: [[0; 256]; SLOTS],
        });
        entropy::mcus(&mut *c, frame, blocks, r, preds, restart);
        c
    });
    let mut total = Box::new([[0u64; 256]; SLOTS]);
    for part in parts {
        for (t, p) in total.iter_mut().zip(&part.freq) {
            for (a, b) in t.iter_mut().zip(p) {
                *a += b;
            }
        }
    }
    total
}

/// The entropy-coded segment of the scan: stuffed, with restart markers, padded at the end.
pub(crate) fn encode<E: Executor + ?Sized>(
    exec: &E,
    frame: &Frame,
    blocks: &[Block],
    restart: usize,
    tables: &[CodeTable; SLOTS],
) -> Vec<u8> {
    let estimate = |r: (usize, usize)| (r.1 - r.0) * frame.per_mcu * 4;
    if restart > 0 {
        let parts = per_range(exec, frame, blocks, restart, &|r, preds| {
            let mut w = BitWriter::new(true, estimate(r));
            w.with_bits(|w| {
                let mut c = Coder { w, tables };
                entropy::mcus(&mut c, frame, blocks, r, preds, restart);
            });
            w.pad_with_ones();
            w.into_bytes()
        });
        return parts.concat();
    }
    let parts = per_range(exec, frame, blocks, restart, &|r, preds| {
        let mut w = BitWriter::new(false, estimate(r));
        w.with_bits(|w| {
            let mut c = Coder { w, tables };
            entropy::mcus(&mut c, frame, blocks, r, preds, restart);
        });
        w.into_bit_string()
    });
    join(&parts)
}

/// Raw bit strings of consecutive ranges joined into one stuffed, padded segment.
pub(crate) fn join(parts: &[BitString]) -> Vec<u8> {
    let total: usize = parts.iter().map(|p| p.bytes.len() + 1).sum();
    let mut w = BitWriter::new(true, total + total / 64);
    for p in parts {
        w.append(p);
    }
    w.pad_with_ones();
    w.into_bytes()
}
