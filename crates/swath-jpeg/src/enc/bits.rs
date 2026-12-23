//! Bit output for entropy-coded data (T.81 F.1.2.3, F.1.2.4).
//!
//! A [`BitWriter`] either stuffs as it goes (a 0x00 after every 0xFF byte, B.1.1.5) or keeps a
//! raw bit string. Raw strings from independent segments are later appended, at bit
//! granularity, to one stuffing writer — stuffing therefore happens exactly once, on the final
//! byte alignment.
use alloc::vec::Vec;

/// A raw (unstuffed) bit string: whole bytes, then `tail_len < 8` bits right-aligned in `tail`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BitString {
    pub(crate) bytes: Vec<u8>,
    pub(crate) tail: u8,
    pub(crate) tail_len: u32,
}

/// Writes bits most-significant first.
pub(crate) struct BitWriter {
    out: Vec<u8>,
    acc: u64,
    nbits: u32,
    stuff: bool,
}

impl BitWriter {
    /// A writer that stuffs when `stuff`, with room for `capacity` bytes.
    pub(crate) fn new(stuff: bool, capacity: usize) -> Self {
        Self {
            out: Vec::with_capacity(capacity),
            acc: 0,
            nbits: 0,
            stuff,
        }
    }

    /// Appends the low `size` bits of `bits` (`size ≤ 32`, higher bits ignored).
    #[inline(always)]
    pub(crate) fn put(&mut self, bits: u32, size: u32) {
        debug_assert!(size <= 32);
        if size == 0 {
            return;
        }
        let masked = u64::from(bits) & ((1u64 << size) - 1);
        self.acc = (self.acc << size) | masked;
        self.nbits += size;
        if self.nbits >= 32 {
            self.nbits -= 32;
            self.emit_word((self.acc >> self.nbits) as u32);
        }
    }

    #[inline(always)]
    fn emit_word(&mut self, word: u32) {
        let bytes = word.to_be_bytes();
        if self.stuff && bytes.contains(&0xFF) {
            for b in bytes {
                self.out.push(b);
                if b == 0xFF {
                    self.out.push(0);
                }
            }
        } else {
            self.out.extend_from_slice(&bytes);
        }
    }

    fn emit_byte(&mut self, b: u8) {
        self.out.push(b);
        if self.stuff && b == 0xFF {
            self.out.push(0);
        }
    }

    /// Emits every whole byte held in the accumulator.
    fn drain_bytes(&mut self) {
        while self.nbits >= 8 {
            self.nbits -= 8;
            self.emit_byte((self.acc >> self.nbits) as u8);
        }
    }

    /// Pads to a byte boundary with 1-bits (F.1.2.3) and emits everything held.
    pub(crate) fn pad_with_ones(&mut self) {
        let pad = (8 - self.nbits % 8) % 8;
        self.put((1u32 << pad) - 1, pad);
        self.drain_bytes();
    }

    /// Writes a marker `0xFF, code` unstuffed. Call only after [`Self::pad_with_ones`].
    pub(crate) fn marker(&mut self, code: u8) {
        debug_assert_eq!(self.nbits, 0);
        self.out.push(0xFF);
        self.out.push(code);
    }

    /// Appends a raw bit string.
    pub(crate) fn append(&mut self, bits: &BitString) {
        let mut words = bits.bytes.chunks_exact(4);
        for w in &mut words {
            self.put(u32::from_be_bytes([w[0], w[1], w[2], w[3]]), 32);
        }
        for &b in words.remainder() {
            self.put(u32::from(b), 8);
        }
        self.put(u32::from(bits.tail), bits.tail_len);
    }

    /// The bytes written so far. Call after [`Self::pad_with_ones`].
    pub(crate) fn into_bytes(self) -> Vec<u8> {
        debug_assert_eq!(self.nbits, 0);
        self.out
    }

    /// Ends a raw writer, returning its bit string.
    pub(crate) fn into_bit_string(mut self) -> BitString {
        self.drain_bytes();
        let tail_len = self.nbits;
        let tail = (self.acc & ((1u64 << tail_len) - 1)) as u8;
        BitString {
            bytes: self.out,
            tail,
            tail_len,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn stuffs_a_zero_after_every_ff_byte() {
        let mut w = BitWriter::new(true, 0);
        w.put(0xFF, 8);
        w.put(0x12, 8);
        w.put(0xFFFF, 16);
        w.put(0b1111_1111, 8);
        w.pad_with_ones();
        assert_eq!(
            w.into_bytes(),
            vec![0xFF, 0, 0x12, 0xFF, 0, 0xFF, 0, 0xFF, 0]
        );
    }

    #[test]
    fn pads_with_ones_and_the_pad_may_need_stuffing() {
        let mut w = BitWriter::new(true, 0);
        w.put(0b1_1111, 5);
        w.pad_with_ones();
        assert_eq!(w.into_bytes(), vec![0xFF, 0]);
        let mut w = BitWriter::new(true, 0);
        w.put(0b010, 3);
        w.pad_with_ones();
        assert_eq!(w.into_bytes(), vec![0b0101_1111]);
    }

    #[test]
    fn raw_writer_does_not_stuff_and_keeps_the_tail() {
        let mut w = BitWriter::new(false, 0);
        w.put(0xFF, 8);
        w.put(0b101, 3);
        let s = w.into_bit_string();
        assert_eq!(
            s,
            BitString {
                bytes: vec![0xFF],
                tail: 0b101,
                tail_len: 3
            }
        );
    }

    #[test]
    fn appending_split_strings_equals_writing_once() {
        let pieces: [(u32, u32); 9] = [
            (0x7, 3),
            (0xFF, 8),
            (0x1, 1),
            (0x3FFF, 14),
            (0, 5),
            (0xFFFF_FFFF, 32),
            (1, 2),
            (0xAB, 8),
            (0x7F, 7),
        ];
        let mut whole = BitWriter::new(true, 0);
        for &(b, n) in &pieces {
            whole.put(b, n);
        }
        whole.pad_with_ones();
        let whole = whole.into_bytes();
        for split in 0..=pieces.len() {
            let mut a = BitWriter::new(false, 0);
            let mut b = BitWriter::new(false, 0);
            for (i, &(bits, n)) in pieces.iter().enumerate() {
                if i < split {
                    a.put(bits, n)
                } else {
                    b.put(bits, n)
                }
            }
            let mut joined = BitWriter::new(true, 0);
            joined.append(&a.into_bit_string());
            joined.append(&b.into_bit_string());
            joined.pad_with_ones();
            assert_eq!(joined.into_bytes(), whole, "split at {split}");
        }
    }
}
