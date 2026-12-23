//! Speculative, self-synchronising decoding of a sequential scan without restart markers
//! (Klein & Wiseman 2003; Weißenberger & Schmidt 2018).
//!
//! The destuffed data is cut into chunks at byte boundaries. Phase A: each chunk is decoded
//! from a *guessed* state (first block of an MCU, DC predictors 0), and the state before every
//! block — bit position, block-in-MCU, predictors — is recorded. Phase B: the decoder of chunk k
//! carries on past its end into chunk k+1 until its state (bit position, block-in-MCU) equals a
//! state chunk k+1 recorded; decoding is deterministic, so from there on chunk k+1's blocks are
//! exactly the sequential decoder's, up to a constant DC offset per component that the caller
//! resolves with a running sum over the chunks.
use alloc::vec::Vec;

use super::bits::BitReader;
use super::block::decode_block;
use super::geom::Geometry;
use super::huffman::Huff;

/// The decoder state before one block.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rec {
    pub(crate) bit: u64,
    pub(crate) slot: u8,
    pub(crate) preds: [i16; 4],
}

/// What phase A produced for one chunk.
pub(crate) struct Spec<'a> {
    pub(crate) blocks: Vec<[i16; 64]>,
    pub(crate) recs: Vec<Rec>,
    /// Record indices at which decoding restarted one bit later after an undecodable block.
    pub(crate) skips: Vec<usize>,
    /// A block ran past the end of the data.
    pub(crate) overran: bool,
    /// The state at the end of the chunk, where phase B starts.
    end: (BitReader<'a>, usize, [i16; 4]),
}

/// What phase B produced: the blocks between the end of chunk k and the synchronisation point
/// in chunk k+1, the record index there (`None` when the states never coincided, or a block
/// could not be decoded), and the predictors (in chunk k's numbering) before it.
pub(crate) struct Sync {
    pub(crate) blocks: Vec<[i16; 64]>,
    pub(crate) at: Option<usize>,
    pub(crate) preds: [i16; 4],
}

/// The tables of each slot of the scan, resolved once.
pub(crate) fn slot_tables<'h>(
    geo: &Geometry,
    huffs: &'h [Huff],
) -> Option<Vec<(&'h Huff, &'h Huff, usize)>> {
    geo.slots
        .iter()
        .map(|s| Some((huffs.get(s.dc)?, huffs.get(s.ac)?, s.scomp)))
        .collect()
}

fn reader_at(data: &[u8], bit: u64) -> BitReader<'_> {
    let mut r = BitReader::new(data, (bit / 8) as usize);
    r.consume((bit % 8) as u32);
    r
}

/// Phase A for the chunk of `data` starting at byte `start` and ending at bit `end_bit`;
/// decodes at most `max_blocks` blocks.
pub(crate) fn speculate<'a>(
    data: &'a [u8],
    tables: &[(&Huff, &Huff, usize)],
    start: usize,
    end_bit: u64,
    max_blocks: usize,
) -> Spec<'a> {
    let nslots = tables.len();
    let total_bits = data.len() as u64 * 8;
    let est = max_blocks.min((end_bit.saturating_sub(start as u64 * 8) / 64) as usize + 64);
    let mut blocks: Vec<[i16; 64]> = Vec::with_capacity(est);
    let (mut recs, mut skips, mut overran) = (Vec::with_capacity(est), Vec::new(), false);
    let (mut r, mut slot, mut preds) = (BitReader::new(data, start), 0usize, [0i16; 4]);
    loop {
        let bit = r.bit_pos();
        if bit >= end_bit || bit >= total_bits || blocks.len() >= max_blocks {
            break;
        }
        recs.push(Rec {
            bit,
            slot: slot as u8,
            preds,
        });
        blocks.push([0; 64]);
        let (dc, ac, scomp) = tables[slot];
        let blk = blocks.last_mut().map(|b| b as &mut [i16; 64]);
        let ok = blk.is_some_and(|b| decode_block(&mut r, dc, ac, &mut preds[scomp], b).is_ok());
        if !ok {
            blocks.pop();
            recs.pop();
            skips.push(recs.len());
            r = reader_at(data, bit + 1);
            slot = 0;
            continue;
        }
        if r.overrun() {
            overran = true;
            break;
        }
        slot = (slot + 1) % nslots;
    }
    Spec {
        blocks,
        recs,
        skips,
        overran,
        end: (r, slot, preds),
    }
}

/// Phase B: continues chunk k (`prev`) into chunk k+1 (`next`, ending at bit `next_end`) until
/// the states coincide, decoding at most `max_blocks` blocks.
pub(crate) fn synchronise(
    prev: &Spec<'_>,
    next: &Spec<'_>,
    tables: &[(&Huff, &Huff, usize)],
    next_end: u64,
    max_blocks: usize,
) -> Sync {
    let nslots = tables.len();
    let (mut r, mut slot, mut preds) = (prev.end.0, prev.end.1, prev.end.2);
    let mut blocks = Vec::new();
    let mut j = 0usize;
    if prev.overran {
        return Sync {
            blocks,
            at: None,
            preds,
        };
    }
    loop {
        let bit = r.bit_pos();
        while next.recs.get(j).is_some_and(|rec| rec.bit < bit) {
            j += 1;
        }
        if let Some(rec) = next.recs.get(j) {
            if rec.bit == bit && rec.slot as usize == slot {
                return Sync {
                    blocks,
                    at: Some(j),
                    preds,
                };
            }
        }
        if bit >= next_end || j >= next.recs.len() || blocks.len() >= max_blocks {
            return Sync {
                blocks,
                at: None,
                preds,
            };
        }
        let (dc, ac, scomp) = tables[slot];
        let mut blk = [0i16; 64];
        let saved = preds;
        if decode_block(&mut r, dc, ac, &mut preds[scomp], &mut blk).is_err() || r.overrun() {
            return Sync {
                blocks,
                at: None,
                preds: saved,
            };
        }
        blocks.push(blk);
        slot = (slot + 1) % nslots;
    }
}
