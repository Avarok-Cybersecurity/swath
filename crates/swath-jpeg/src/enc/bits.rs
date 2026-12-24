//! Bit output for entropy-coded data (T.81 F.1.2.3, F.1.2.4).
//!
//! A [`BitWriter`] either stuffs as it goes (a 0x00 after every 0xFF byte, B.1.1.5) or keeps a
//! raw bit string. Raw strings from independent segments are later appended, at bit
//! granularity, to one stuffing writer — stuffing therefore happens exactly once, on the final
//! byte alignment.
//!
//! The writing itself is done by [`Bits`], which holds the accumulator and the output vector
//! by value and never lends out its address (the vector even leaves by value to grow): kept
//! in a local, all of it lives in registers, since no store into the output can alias it.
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

/// The working state of a [`BitWriter`]: the low `nbits` bits of `acc` are pending (fewer
/// than 32 when stuffing, than 8 when raw),
/// and `out[..pos]` is written. `out` is kept longer than `pos` by [`SLACK`] bytes or more,
/// so that a raw writer can store 8 bytes after every symbol without a branch.
pub(crate) struct Bits {
    out: Vec<u8>,
    pos: usize,
    acc: u64,
    nbits: u32,
    stuff: bool,
}

/// Bytes kept writable past `pos`.
const SLACK: usize = 64;

impl Bits {
    /// Appends the low `size` bits of `bits` (`size ≤ 32`, higher bits ignored).
    #[inline(always)]
    pub(crate) fn put(&mut self, bits: u32, size: u32) {
        debug_assert!(size <= 32);
        let masked = u64::from(bits) & ((1u64 << size) - 1);
        self.acc = (self.acc << size) | masked;
        self.nbits += size;
        if !self.stuff {
            // Raw: store the pending bits left-aligned as 8 bytes, keep the whole ones.
            if self.pos + 8 > self.out.len() {
                self.grow();
            }
            let word = (self.acc << (63 - self.nbits)) << 1;
            self.out[self.pos..self.pos + 8].copy_from_slice(&word.to_be_bytes());
            self.pos += (self.nbits / 8) as usize;
            self.nbits %= 8;
        } else if self.nbits >= 32 {
            self.nbits -= 32;
            self.emit_word((self.acc >> self.nbits) as u32);
        }
    }

    fn grow(&mut self) {
        self.out = grown(core::mem::take(&mut self.out), self.pos + 8 + SLACK);
    }

    #[inline(always)]
    fn emit_word(&mut self, word: u32) {
        // A byte is 0xFF exactly when its low 7 bits carry into bit 7 and bit 7 is set.
        let has_ff = (word & 0x7F7F_7F7F).wrapping_add(0x0101_0101) & word & 0x8080_8080 != 0;
        if has_ff {
            for b in word.to_be_bytes() {
                self.emit_byte(b);
            }
        } else {
            if self.pos + 8 > self.out.len() {
                self.grow();
            }
            self.out[self.pos..self.pos + 4].copy_from_slice(&word.to_be_bytes());
            self.pos += 4;
        }
    }

    fn emit_byte(&mut self, b: u8) {
        if self.pos + 8 > self.out.len() {
            self.grow();
        }
        self.out[self.pos] = b;
        self.pos += 1;
        if self.stuff && b == 0xFF {
            self.out[self.pos] = 0;
            self.pos += 1;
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
        if self.pos + 8 > self.out.len() {
            self.grow();
        }
        self.out[self.pos..self.pos + 2].copy_from_slice(&[0xFF, code]);
        self.pos += 2;
    }
}

/// `out` lengthened to at least `min` bytes, at least doubling.
#[cold]
#[inline(never)]
fn grown(mut out: Vec<u8>, min: usize) -> Vec<u8> {
    let len = (2 * out.len()).max(min);
    out.resize(len, 0);
    out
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

    /// Runs `f` on the working state, then keeps what it left.
    #[inline(always)]
    pub(crate) fn with_bits<R>(&mut self, f: impl FnOnce(&mut Bits) -> R) -> R {
        let pos = self.out.len();
        self.out.resize(pos + SLACK, 0);
        let mut b = Bits {
            out: core::mem::take(&mut self.out),
            pos,
            acc: self.acc,
            nbits: self.nbits,
            stuff: self.stuff,
        };
        let r = f(&mut b);
        let (pos, acc, nbits) = (b.pos, b.acc, b.nbits);
        self.out = b.out;
        self.out.truncate(pos);
        self.acc = acc;
        self.nbits = nbits;
        r
    }

    /// Pads to a byte boundary with 1-bits (F.1.2.3) and emits everything held.
    pub(crate) fn pad_with_ones(&mut self) {
        self.with_bits(|b| b.pad_with_ones());
    }

    /// Appends a raw bit string.
    pub(crate) fn append(&mut self, bits: &BitString) {
        self.with_bits(|b| {
            let mut words = bits.bytes.chunks_exact(4);
            for w in &mut words {
                b.put(u32::from_be_bytes([w[0], w[1], w[2], w[3]]), 32);
            }
            for &byte in words.remainder() {
                b.put(u32::from(byte), 8);
            }
            b.put(u32::from(bits.tail), bits.tail_len);
        });
    }

    /// The bytes written so far. Call after [`Self::pad_with_ones`].
    pub(crate) fn into_bytes(self) -> Vec<u8> {
        debug_assert_eq!(self.nbits, 0);
        self.out
    }

    /// Ends a raw writer, returning its bit string.
    pub(crate) fn into_bit_string(mut self) -> BitString {
        self.with_bits(|b| b.drain_bytes());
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
#[path = "bits_tests.rs"]
mod tests;
