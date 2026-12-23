//! The fast loop: runs while [`FAST_INPUT`] input bytes remain in the current range and
//! [`MARGIN`] output bytes remain, so that refills read whole words and match copies may
//! overrun. A refill leaves at least 56 bits. Each entry's bits are consumed as soon as it is
//! loaded (the pre-consume buffer is kept for extra bits), and the next literal/length entry
//! is loaded before the match copy and the refill, so that its latency overlaps them.
//!
//! Bit budget per iteration, from a refill (56): up to three literals of at most 11 bits
//! (main-table entries), or two and then a length of at most 11 + 5 bits or a subtable
//! literal or length of at most 15 + 5; then a distance after a second refill (at most
//! 15 + 13), and the next entry's 11 bits.
use super::decode::copy_match;
use super::table::{
    DIST_BITS, DIST_ENOUGH, END, EXCEPTIONAL, INVALID, LITERAL, LITLEN_BITS, LITLEN_ENOUGH,
    SUBTABLE,
};
#[cfg(doc)]
use super::{bits::FAST_INPUT, decode::MARGIN};
use super::{InflateError, Inflater};

const LIT_MASK: u64 = (1 << LITLEN_BITS) - 1;
const DIST_MASK: u64 = (1 << DIST_BITS) - 1;

/// The entry of a second-level table; `buf` has the main-table bits consumed.
#[inline(always)]
fn sub(table: &[u32], e: u32, buf: u64) -> u32 {
    let idx = (e >> 16) as usize + (buf & ((1u64 << ((e >> 8) & 0xF)) - 1)) as usize;
    table.get(idx).copied().unwrap_or(INVALID)
}

/// The entry's value plus its extra bits, read from the buffer as it was before the entry's
/// bits were consumed.
#[inline(always)]
fn extra(e: u32, saved: u64) -> usize {
    (e >> 16) as usize + ((saved & ((1u64 << (e & 0x1F)) - 1)) >> ((e >> 8) & 0xF)) as usize
}

impl Inflater<'_> {
    /// Decodes until the block ends (`true`), or the input or output margin runs out, or
    /// `out_end` is passed (`false`). Needs `pos < out_end` and the input margin on entry.
    pub(super) fn fast(&mut self, out: &mut [u8], out_end: usize) -> Result<bool, InflateError> {
        let litlen: &[u32; LITLEN_ENOUGH] = &self.litlen;
        let dists: &[u32; DIST_ENOUGH] = &self.dist;
        let (data, in_end) = (self.bits.data, self.bits.end);
        let (mut buf, mut left, mut ip) = (self.bits.buf, self.bits.left, self.bits.pos);
        let mut pos = self.pos;
        let mut outcome = Ok(false);
        macro_rules! refill {
            () => {
                if let Some(word) = data.get(ip..ip + 8) {
                    let mut w = [0u8; 8];
                    w.copy_from_slice(word);
                    buf |= u64::from_le_bytes(w) << (left & 63);
                    ip += 7 - ((left >> 3) & 7) as usize;
                    left |= 56;
                }
            };
        }
        // Bits 5..=7 of an entry are zero: `& 63` is the hardware shift's own mask.
        macro_rules! consume {
            ($e:expr) => {{
                buf >>= $e & 63;
                left = left.wrapping_sub($e);
            }};
        }
        macro_rules! next {
            () => {{
                if ip + super::bits::FAST_INPUT > in_end || pos >= out_end {
                    break;
                }
                continue;
            }};
        }
        refill!();
        let mut e = litlen[(buf & LIT_MASK) as usize];
        loop {
            let mut saved = buf;
            consume!(e);
            if e & LITERAL != 0 {
                out[pos] = (e >> 16) as u8;
                e = litlen[(buf & LIT_MASK) as usize];
                saved = buf;
                consume!(e);
                if e & LITERAL != 0 {
                    out[pos + 1] = (e >> 16) as u8;
                    e = litlen[(buf & LIT_MASK) as usize];
                    saved = buf;
                    consume!(e);
                    if e & LITERAL != 0 {
                        out[pos + 2] = (e >> 16) as u8;
                        pos += 3;
                        e = litlen[(buf & LIT_MASK) as usize];
                        refill!();
                        next!();
                    }
                    pos += 1;
                }
                pos += 1;
            }
            if e & EXCEPTIONAL != 0 {
                if e & SUBTABLE != 0 {
                    e = sub(litlen, e, buf);
                    saved = buf;
                    consume!(e);
                    if e & LITERAL != 0 {
                        out[pos] = (e >> 16) as u8;
                        pos += 1;
                        e = litlen[(buf & LIT_MASK) as usize];
                        refill!();
                        next!();
                    }
                }
                if e & END != 0 {
                    outcome = Ok(true);
                    break;
                }
                if e & INVALID != 0 {
                    outcome = Err(InflateError::BadSymbol);
                    break;
                }
            }
            let len = extra(e, saved);
            refill!();
            let mut d = dists[(buf & DIST_MASK) as usize];
            if d & SUBTABLE != 0 {
                consume!(d);
                d = sub(dists, d, buf);
            }
            if d & INVALID != 0 {
                outcome = Err(InflateError::BadSymbol);
                break;
            }
            saved = buf;
            consume!(d);
            let dist = extra(d, saved);
            if dist > pos {
                outcome = Err(InflateError::BadDistance);
                break;
            }
            e = litlen[(buf & LIT_MASK) as usize];
            refill!();
            copy_match(out, pos, dist, len);
            pos += len;
            next!();
        }
        // An END entry's bits were consumed above; every other exit consumed nothing extra
        // except the entries it decoded, so the state is consistent.
        (self.bits.buf, self.bits.left, self.bits.pos) = (buf, left & 63, ip);
        self.pos = pos;
        outcome
    }
}
