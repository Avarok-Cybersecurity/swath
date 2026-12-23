//! Huffman coding of one scan (T.81 F.1.2): DC differences and AC run/size symbols, delivered
//! to a [`Sink`] that either writes codes or counts symbols for optimal tables.
use crate::tables;

use super::bits::Bits;
use super::blocks::Block;
use super::frame::Frame;
use super::huff::CodeTable;

/// Table slots: `2 · table_set + (0 = DC, 1 = AC)`.
pub(crate) const SLOTS: usize = 4;

/// Receives coded symbols.
pub(crate) trait Sink {
    /// Symbol `sym` from table `slot`, followed by `extra_len` extra bits `extra`.
    fn sym(&mut self, slot: usize, sym: u8, extra: u32, extra_len: u32);
    /// A restart marker `RST<index>` is due.
    fn restart(&mut self, index: u8);
}

/// Writes codes through a writer's working state.
pub(crate) struct Coder<'b, 't> {
    pub(crate) w: &'b mut Bits,
    pub(crate) tables: &'t [CodeTable; SLOTS],
}

impl Sink for Coder<'_, '_> {
    #[inline(always)]
    fn sym(&mut self, slot: usize, sym: u8, extra: u32, extra_len: u32) {
        let t = &self.tables[slot];
        let size = u32::from(t.size[sym as usize]);
        debug_assert!(size > 0, "symbol {sym:#x} has no code in slot {slot}");
        let extra = extra & ((1u32 << extra_len) - 1);
        self.w.put(
            (u32::from(t.code[sym as usize]) << extra_len) | extra,
            size + extra_len,
        );
    }

    fn restart(&mut self, index: u8) {
        self.w.pad_with_ones();
        self.w.marker(tables::RST0 + index);
    }
}

/// Counts symbols per slot.
pub(crate) struct Counter {
    pub(crate) freq: [[u64; 256]; SLOTS],
}

impl Sink for Counter {
    #[inline(always)]
    fn sym(&mut self, slot: usize, sym: u8, _extra: u32, _extra_len: u32) {
        self.freq[slot][sym as usize] += 1;
    }

    fn restart(&mut self, _index: u8) {}
}

/// Magnitude category SSSS of `v` (Table F.1 / F.2).
#[inline(always)]
pub(crate) fn category(v: i32) -> u32 {
    32 - v.unsigned_abs().leading_zeros()
}

/// The extra bits of `v` (F.1.2.1: negative values are coded as `v − 1`, low bits kept).
#[inline(always)]
fn extra_bits(v: i32) -> u32 {
    (v + (v >> 31)) as u32
}

/// Codes one block; `pred` is the component's DC predictor and is updated.
///
/// The categories and extra bits of all 63 AC terms, and the mask of the non-zero ones, are
/// computed first in loops without branches (they vectorise); the serial part then visits
/// only the non-zero terms.
#[inline(always)]
pub(crate) fn block<S: Sink>(sink: &mut S, set: usize, blk: &Block, pred: &mut i16) {
    let dc = i32::from(blk[0]);
    let diff = dc - i32::from(*pred);
    *pred = blk[0];
    let s = category(diff);
    sink.sym(2 * set, s as u8, extra_bits(diff), s);

    let mut cat = [0u8; 64];
    let mut extra = [0u16; 64];
    for ((c, e), &v) in cat.iter_mut().zip(&mut extra).zip(blk) {
        *c = (16 - v.unsigned_abs().leading_zeros()) as u8;
        *e = (v + (v >> 15)) as u16;
    }
    let mut nz: u64 = 0;
    for (k, &c) in cat.iter().enumerate() {
        nz |= u64::from(c != 0) << k;
    }
    nz &= !1;

    let mut last = 0u32;
    while nz != 0 {
        let k = nz.trailing_zeros();
        nz &= nz - 1;
        let mut run = k - last - 1;
        while run >= 16 {
            sink.sym(2 * set + 1, 0xF0, 0, 0);
            run -= 16;
        }
        let s = u32::from(cat[k as usize]);
        sink.sym(
            2 * set + 1,
            ((run << 4) | s) as u8,
            u32::from(extra[k as usize]),
            s,
        );
        last = k;
    }
    if last != 63 {
        sink.sym(2 * set + 1, 0x00, 0, 0);
    }
}

/// Codes MCUs `first..end` of `blocks`, starting from DC predictors `preds`. With
/// `restart > 0`, every MCU index that is a positive multiple of it is preceded by a restart
/// (which also resets the predictors). Returns the predictors in force after `end`. Inlined, so that a [`Coder`]'s writer state stays in
/// the caller's registers.
#[inline(always)]
pub(crate) fn mcus<S: Sink>(
    sink: &mut S,
    frame: &Frame,
    blocks: &[Block],
    (first, end): (usize, usize),
    mut preds: [i16; 3],
    restart: usize,
) -> [i16; 3] {
    let comps = frame.block_comps();
    for m in first..end {
        if restart > 0 && m > 0 && m % restart == 0 {
            sink.restart(((m / restart - 1) % 8) as u8);
            preds = [0; 3];
        }
        let mcu = &blocks[m * frame.per_mcu..(m + 1) * frame.per_mcu];
        for (blk, &c) in mcu.iter().zip(&comps) {
            block(sink, frame.comps[c].table, blk, &mut preds[c]);
        }
    }
    preds
}
