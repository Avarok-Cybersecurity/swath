//! Bit input over *destuffed* entropy-coded data (T.81 F.2.2.5 with the 0xFF00 stuffing already
//! removed, see [`super::segment`]). Because stuffing is gone, the position of the next unread bit
//! is simply `8 · bytes loaded − bits buffered`, the same for every reader that reaches it: the
//! speculative parallel decoder relies on that.
//!
//! Past the end of the data the reader supplies zero bits and [`BitReader::overrun`] says so.

/// Reads bits most-significant first from destuffed bytes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BitReader<'a> {
    data: &'a [u8],
    /// Next byte to load (may exceed `data.len()` once zero bits are being supplied).
    pos: usize,
    /// Buffered bits, left-aligned. Bits below the top `count` are either zero or the true
    /// following bits, so OR-ing a later load over them is harmless.
    buf: u64,
    count: u32,
}

impl<'a> BitReader<'a> {
    /// A reader positioned at byte `start` of `data`.
    pub(crate) fn new(data: &'a [u8], start: usize) -> Self {
        let mut r = Self {
            data,
            pos: start,
            buf: 0,
            count: 0,
        };
        r.refill();
        r
    }

    /// The absolute bit position of the next unread bit.
    #[inline(always)]
    pub(crate) fn bit_pos(&self) -> u64 {
        self.pos as u64 * 8 - self.count as u64
    }

    /// True once bits beyond the end of the data have been consumed.
    #[inline(always)]
    pub(crate) fn overrun(&self) -> bool {
        self.bit_pos() > self.data.len() as u64 * 8
    }

    /// Moves to byte `start`, discarding buffered bits (restart markers).
    pub(crate) fn seek(&mut self, start: usize) {
        self.pos = start;
        self.buf = 0;
        self.count = 0;
        self.refill();
    }

    /// Ensures at least 32 bits are buffered (a refill brings the count to 56 or more), enough
    /// for one Huffman code and its extra bits.
    #[inline(always)]
    pub(crate) fn refill(&mut self) {
        if self.count >= 32 {
            return;
        }
        let end = self.pos.wrapping_add(8);
        if let Some(chunk) = self.data.get(self.pos..end) {
            let mut word = [0u8; 8];
            word.copy_from_slice(chunk);
            let x = u64::from_be_bytes(word);
            self.buf |= x >> self.count;
            let bytes = (63 - self.count) >> 3;
            self.pos += bytes as usize;
            self.count += bytes * 8;
        } else {
            (self.pos, self.buf, self.count) =
                refill_slow(self.data, self.pos, self.buf, self.count);
        }
    }

    /// Refills whether or not bits are needed, without branching while 8 bytes remain (whether
    /// a refill is due is unpredictable): afterwards 56 or more bits are buffered.
    #[inline(always)]
    pub(crate) fn refill_always(&mut self) {
        if let Some(chunk) = self.data.get(self.pos..self.pos.wrapping_add(8)) {
            let mut word = [0u8; 8];
            word.copy_from_slice(chunk);
            self.buf |= u64::from_be_bytes(word) >> (self.count & 63);
            self.pos += ((63 - self.count) >> 3) as usize;
            self.count |= 56;
        } else {
            (self.pos, self.buf, self.count) =
                refill_slow(self.data, self.pos, self.buf, self.count);
        }
    }

    /// The next `n` bits (1..=32) without consuming them. Needs a prior [`Self::refill`].
    #[inline(always)]
    pub(crate) fn peek(&self, n: u32) -> u32 {
        (self.buf >> (64 - n)) as u32
    }

    /// Discards `n` bits, `n` ≤ 32 and at most the buffered count (every caller refills first).
    #[inline(always)]
    pub(crate) fn consume(&mut self, n: u32) {
        self.buf <<= n & 63;
        self.count = self.count.saturating_sub(n);
    }

    /// Reads `n` bits (0..=16) as an unsigned value.
    #[inline(always)]
    pub(crate) fn bits(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        self.refill();
        let v = self.peek(n);
        self.consume(n);
        v
    }

    /// Reads one bit.
    #[inline]
    pub(crate) fn bit(&mut self) -> bool {
        self.bits(1) != 0
    }
}

/// Byte-wise refill near the end of the data. By value, so that a reader kept in registers by
/// the hot loops stays there.
#[cold]
#[inline(never)]
fn refill_slow(data: &[u8], mut pos: usize, mut buf: u64, mut count: u32) -> (usize, u64, u32) {
    while count <= 56 {
        let byte = data.get(pos).copied().unwrap_or(0);
        buf |= (byte as u64) << (56 - count);
        pos += 1;
        count += 8;
    }
    (pos, buf, count)
}

/// Sign-extends an `s`-bit magnitude category value (T.81 F.2.2.1, EXTEND).
#[inline]
pub(crate) fn extend(v: u32, s: u32) -> i32 {
    if s == 0 {
        return 0;
    }
    let v = v as i32;
    if v < (1 << (s - 1)) {
        v - (1 << s) + 1
    } else {
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_bits_in_order_and_zeros_past_the_end() {
        let data = [0b1010_1100, 0xFF, 0x01];
        let mut r = BitReader::new(&data, 0);
        assert_eq!(r.bits(3), 0b101);
        assert_eq!(r.bits(5), 0b01100);
        assert_eq!(r.bit_pos(), 8);
        assert_eq!(r.bits(8), 0xFF);
        assert_eq!(r.bits(8), 0x01);
        assert!(!r.overrun());
        assert_eq!(r.bits(16), 0);
        assert!(r.overrun());
    }

    #[test]
    fn long_streams_match_a_bit_by_bit_reference() {
        let data: alloc::vec::Vec<u8> = (0..200u32).map(|i| (i * 37 + 11) as u8).collect();
        let mut r = BitReader::new(&data, 0);
        let mut pos = 0usize;
        for n in (1..=16u32).cycle().take(150) {
            let mut expect = 0u32;
            for i in 0..n as usize {
                let b = pos + i;
                let bit = data.get(b / 8).map_or(0, |&x| (x >> (7 - b % 8)) & 1);
                expect = (expect << 1) | bit as u32;
            }
            assert_eq!(r.bits(n), expect, "at bit {pos}");
            pos += n as usize;
            assert_eq!(r.bit_pos(), pos as u64);
        }
    }

    #[test]
    fn extend_follows_table_f1() {
        assert_eq!(extend(0, 1), -1);
        assert_eq!(extend(1, 1), 1);
        assert_eq!(extend(0b00, 2), -3);
        assert_eq!(extend(0b11, 2), 3);
        assert_eq!(extend(0b0111, 4), -8);
        assert_eq!(extend(0, 0), 0);
    }
}
