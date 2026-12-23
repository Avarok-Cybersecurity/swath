//! An LSB-first bit reader over a list of byte ranges of one buffer (a PNG's IDAT chunk
//! payloads), so that the stream is never copied into one piece.
//!
//! The 64-bit buffer is refilled a whole word at a time while [`FAST_INPUT`] or more bytes remain in the
//! current range (`refill`); near a range end, or past the last range, it is refilled a byte at
//! a time (`refill_slow`). Past the end it is fed zero bytes, at most [`MAX_OVERRUN`] of them,
//! and every consumer that leaves the bit domain checks that none of those zeros was consumed
//! (they sit above the real bits, so a stream that consumed any has only zeros left in the
//! buffer, and reading its trailer fails).
use core::ops::Range;

use super::InflateError;

/// Input bytes the fast loop needs left in the current range: it refills up to three times
/// (7 bytes each, reading 8) between checks.
pub(super) const FAST_INPUT: usize = 32;

/// Zero bytes fed past the end before decoding gives up as truncated.
const MAX_OVERRUN: u32 = 8;

pub(super) struct Bits<'a> {
    pub(super) data: &'a [u8],
    ranges: &'a [Range<usize>],
    next_range: usize,
    pub(super) pos: usize,
    pub(super) end: usize,
    /// Unconsumed bits, LSB first. Bits at and above `left` are either zero or the stream's
    /// next bits (a word refill may read ahead without advancing past them), never anything else.
    pub(super) buf: u64,
    pub(super) left: u32,
    overrun: u32,
}

impl<'a> Bits<'a> {
    /// A reader over `ranges` of `data`; every range must lie inside `data`.
    pub(super) fn new(data: &'a [u8], ranges: &'a [Range<usize>]) -> Result<Self, InflateError> {
        if ranges.iter().any(|r| r.start > r.end || r.end > data.len()) {
            return Err(InflateError::BadRange);
        }
        Ok(Self {
            data,
            ranges,
            next_range: 0,
            pos: 0,
            end: 0,
            buf: 0,
            left: 0,
            overrun: 0,
        })
    }

    /// Whether the fast loop may run: its refills can read whole words.
    #[inline(always)]
    pub(super) fn fast(&self) -> bool {
        self.pos + FAST_INPUT <= self.end
    }

    /// Tops the buffer up to at least 56 bits from a whole word. Needs [`Bits::fast`].
    #[inline(always)]
    pub(super) fn refill(&mut self) {
        if let Some(word) = self.data.get(self.pos..self.pos + 8) {
            let mut w = [0u8; 8];
            w.copy_from_slice(word);
            self.buf |= u64::from_le_bytes(w) << self.left;
            self.pos += ((63 - self.left) >> 3) as usize;
            self.left |= 56;
        }
    }

    fn next_byte(&mut self) -> Option<u8> {
        while self.pos >= self.end {
            let r = self.ranges.get(self.next_range)?;
            self.next_range += 1;
            (self.pos, self.end) = (r.start, r.end);
        }
        let b = self.data.get(self.pos).copied();
        self.pos += 1;
        b
    }

    /// Tops the buffer up to at least 56 bits, feeding zeros past the end.
    pub(super) fn refill_slow(&mut self) -> Result<(), InflateError> {
        if self.fast() {
            self.refill();
            return Ok(());
        }
        while self.left < 56 {
            let b = match self.next_byte() {
                Some(b) => b,
                None if self.overrun < MAX_OVERRUN => {
                    self.overrun += 1;
                    0
                }
                None => return Err(InflateError::Truncated),
            };
            self.buf |= u64::from(b) << self.left;
            self.left += 8;
        }
        Ok(())
    }

    #[inline(always)]
    pub(super) fn consume(&mut self, n: u32) {
        self.buf >>= n;
        self.left -= n;
    }

    /// Reads `n` (at most 32) bits; for headers, not the hot loop.
    pub(super) fn take(&mut self, n: u32) -> Result<u32, InflateError> {
        if self.left < n {
            self.refill_slow()?;
        }
        let v = (self.buf & ((1u64 << n) - 1)) as u32;
        self.consume(n);
        Ok(v)
    }

    /// Drops the bits up to the next byte boundary.
    pub(super) fn align(&mut self) {
        self.consume(self.left & 7);
    }

    /// Copies `out.len()` whole bytes, after [`Bits::align`]: first those in the buffer, then
    /// straight from the ranges.
    pub(super) fn bytes(&mut self, out: &mut [u8]) -> Result<(), InflateError> {
        let mut filled = 0;
        while filled < out.len() && self.left >= 8 {
            if self.left / 8 <= self.overrun {
                return Err(InflateError::Truncated);
            }
            out[filled] = self.buf as u8;
            self.consume(8);
            filled += 1;
        }
        if filled < out.len() {
            // Bits above `left` may hold a copy of bytes about to be taken directly.
            self.buf = 0;
        }
        while filled < out.len() {
            if self.pos >= self.end {
                self.next_byte().ok_or(InflateError::Truncated)?;
                self.pos -= 1;
            }
            let n = (self.end - self.pos).min(out.len() - filled);
            let src = self.data.get(self.pos..self.pos + n);
            out[filled..filled + n].copy_from_slice(src.ok_or(InflateError::Truncated)?);
            (self.pos, filled) = (self.pos + n, filled + n);
        }
        Ok(())
    }

    /// Whether any input remains after what has been consumed (bytes in the buffer included).
    pub(super) fn trailing(&mut self) -> bool {
        if self.left / 8 > self.overrun {
            return true;
        }
        if self.overrun > 0 {
            return false;
        }
        self.next_byte().is_some()
    }
}
