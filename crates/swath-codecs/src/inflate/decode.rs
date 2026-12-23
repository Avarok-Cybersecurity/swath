//! Huffman-block decoding: the dispatcher between the fast loop (`fast.rs`) and the careful
//! one-symbol-at-a-time path used near the ends of the input and output.
use super::bits::Bits;
use super::table::{END, INVALID, LITERAL, SUBTABLE};
use super::{InflateError, Inflater};

/// Output bytes the fast loop keeps free after its position: two literals, a 258-byte match
/// and a 16-byte copy overrun, rounded up.
pub(super) const MARGIN: usize = 320;

/// The entry for the next code, through a subtable if needed; consumes only the main-table
/// bits of a subtable pointer.
#[inline(always)]
pub(super) fn lookup(table: &[u32], bits: &mut Bits<'_>, main_mask: u64) -> u32 {
    let e = table.get((bits.buf & main_mask) as usize).copied();
    let e = e.unwrap_or(INVALID);
    if e & SUBTABLE == 0 {
        return e;
    }
    bits.consume(e & 0x1F);
    let idx = (e >> 16) as usize + (bits.buf & ((1u64 << ((e >> 8) & 0xF)) - 1)) as usize;
    table.get(idx).copied().unwrap_or(INVALID)
}

/// The entry's value plus its extra bits; consumes codeword and extra bits.
#[inline(always)]
pub(super) fn value(e: u32, bits: &mut Bits<'_>) -> usize {
    let (n, cw) = (e & 0x1F, (e >> 8) & 0xF);
    let extra = (bits.buf & ((1u64 << n) - 1)) >> cw;
    bits.consume(n);
    (e >> 16) as usize + extra as usize
}

impl Inflater<'_> {
    /// Decodes symbols of the current block until it ends (`true`) or `stop` bytes are out.
    pub(super) fn decode(&mut self, out: &mut [u8], stop: usize) -> Result<bool, InflateError> {
        let fast_end = out.len().saturating_sub(MARGIN).min(stop);
        while self.pos < stop {
            if self.bits.fast() && self.pos < fast_end {
                if self.fast(out, fast_end)? {
                    return Ok(true);
                }
            } else if self.slow_symbol(out)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn slow_symbol(&mut self, out: &mut [u8]) -> Result<bool, InflateError> {
        let bits = &mut self.bits;
        bits.refill_slow()?;
        let e = lookup(&self.litlen[..], bits, (1 << super::table::LITLEN_BITS) - 1);
        if e & LITERAL != 0 {
            bits.consume(e & 0x1F);
            *out.get_mut(self.pos).ok_or(InflateError::OutputFull)? = (e >> 16) as u8;
            self.pos += 1;
            return Ok(false);
        }
        if e & END != 0 {
            bits.consume(e & 0x1F);
            return Ok(true);
        }
        if e & INVALID != 0 {
            return Err(InflateError::BadSymbol);
        }
        let len = value(e, bits);
        bits.refill_slow()?;
        let d = lookup(&self.dist[..], bits, (1 << super::table::DIST_BITS) - 1);
        if d & INVALID != 0 {
            return Err(InflateError::BadSymbol);
        }
        let dist = value(d, bits);
        let pos = self.pos;
        if dist > pos {
            return Err(InflateError::BadDistance);
        }
        if out.len() - pos < len {
            return Err(InflateError::OutputFull);
        }
        for i in pos..pos + len {
            out[i] = out[i - dist];
        }
        self.pos += len;
        Ok(false)
    }
}

/// For distances below 8, a multiple of the distance that is at least 8 (and below
/// distance + 8); index 8 stands for every distance from 8 up.
const PERIOD: [usize; 9] = [8, 8, 8, 9, 8, 10, 12, 14, 0];
/// The low `8·d` bits of a word (all of it for index 8).
const KEEP: [u64; 9] = [
    0,
    0xFF,
    0xFFFF,
    0xFF_FFFF,
    0xFFFF_FFFF,
    0xFF_FFFF_FFFF,
    0xFFFF_FFFF_FFFF,
    0xFF_FFFF_FFFF_FFFF,
    u64::MAX,
];
/// `(v & KEEP[d]) * SPREAD[d]` repeats the low `d` bytes of `v` across a word (`v` itself
/// for index 8).
const SPREAD: [u64; 9] = [
    0,
    0x0101_0101_0101_0101,
    0x0001_0001_0001_0001,
    0x0001_0000_0100_0001,
    0x0000_0001_0000_0001,
    0x0000_0100_0000_0001,
    0x0001_0000_0000_0001,
    0x0100_0000_0000_0001,
    1,
];

#[inline(always)]
fn word(out: &[u8], at: usize) -> [u8; 8] {
    let mut w = [0u8; 8];
    w.copy_from_slice(&out[at..at + 8]);
    w
}

/// Copies a `len`-byte match from `dist` back, a word at a time without a branch on the
/// distance: the first word is the source word, or for distances below 8 its first `dist`
/// bytes repeated; every later word copies from one period back (the distance, or a multiple
/// of it of at least 8, which starts inside the pattern). Needs `0 < dist <= pos` and
/// `pos + max(len, 16) + 8 <= out.len()`; writes up to 15 scratch bytes after the match.
#[inline(always)]
pub(super) fn copy_match(out: &mut [u8], pos: usize, dist: usize, len: usize) {
    let d = dist.min(8);
    let v = u64::from_le_bytes(word(out, pos - dist)) & KEEP[d];
    out[pos..pos + 8].copy_from_slice(&v.wrapping_mul(SPREAD[d]).to_le_bytes());
    let period = PERIOD[d].max(dist);
    let w = word(out, pos + 8 - period);
    out[pos + 8..pos + 16].copy_from_slice(&w);
    let mut i = 16;
    while i < len {
        let w = word(out, pos + i - period);
        out[pos + i..pos + i + 8].copy_from_slice(&w);
        i += 8;
    }
}
