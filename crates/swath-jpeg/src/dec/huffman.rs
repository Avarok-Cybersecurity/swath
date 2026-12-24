//! Huffman decoding tables (T.81 Annex C and F.2.2.3) with a `LOOK`-bit lookahead table, plus a
//! `FAST`-bit table for the sequential decoder whose one lookup gives a whole coefficient (symbol
//! *and* extra bits, sign-extended) when they fit, and often the following coefficient too.
use alloc::boxed::Box;
use alloc::vec;

use super::bits::{extend, BitReader};
use super::err;
use swath_core::Error;

/// Lookahead width in bits.
pub(crate) const LOOK: u32 = 10;
pub(crate) const SIZE: usize = 1 << LOOK;

/// Width of [`Huff::fast`]'s index in bits.
pub(crate) const FAST: u32 = 12;
pub(crate) const FAST_SIZE: usize = 1 << FAST;

/// A [`Huff::fast`] entry, as AC (`run << 4 | size`) symbols, at bit offsets:
/// - 0..5: bits taken by the first symbol, or 0 when its code is longer than `FAST` bits or
///   is no code;
/// - 5..9: its run; 9..11: its kind (below); 52..56: its size, for [`KIND_LONG`];
/// - 16..32: its coefficient value, for [`KIND_COEF`];
/// - for [`KIND_COEF`], a second coefficient that follows it when both fit in the `FAST` bits,
///   or else a null one (value 0, run 0, no bits): 11..16: bits taken by both; 32..48: the
///   second value; 48..52: its run; 56..61: positions advanced by both (1 with a null second).
///
/// Read as DC symbols (a size), `KIND_COEF` with run 0 gives the difference, `KIND_EOB` means 0.
pub(crate) const KIND_LONG: u64 = 0;
/// A coefficient whose value is in the entry.
pub(crate) const KIND_COEF: u64 = 1;
/// End of block.
pub(crate) const KIND_EOB: u64 = 2;
/// Sixteen zeros.
pub(crate) const KIND_ZRL: u64 = 3;

/// One decoding table.
#[derive(Clone, Debug)]
pub(crate) struct Huff {
    /// `(len << 8) | symbol` for codes of at most `LOOK` bits, else 0.
    look: [u16; SIZE],
    /// Entries for the next `FAST` bits, laid out as [`KIND_LONG`] describes.
    pub(crate) fast: Box<[u64; FAST_SIZE]>,
    /// Largest code of each length 1..=16 (index = length), −1 when there is none.
    maxcode: [i32; 17],
    /// `vals[valoff[l] + code]` is the symbol of an `l`-bit `code`.
    valoff: [i32; 17],
    vals: [u8; 256],
}

impl Huff {
    /// Builds a table from the `BITS` counts and `HUFFVAL` list of a DHT segment.
    pub(crate) fn new(bits: &[u8; 16], vals: &[u8]) -> Result<Self, Error> {
        let total: usize = bits.iter().map(|&b| b as usize).sum();
        if total > 256 || total != vals.len() {
            return Err(err("bogus Huffman table definition"));
        }
        let mut t = Self {
            look: [0u16; SIZE],
            fast: vec![0u64; FAST_SIZE]
                .into_boxed_slice()
                .try_into()
                .map_err(|_| err("bogus Huffman table definition"))?,
            maxcode: [-1; 17],
            valoff: [0; 17],
            vals: [0; 256],
        };
        t.vals[..total].copy_from_slice(vals);
        let mut code: u32 = 0;
        let mut k = 0usize;
        for len in 1..=16u32 {
            let n = bits[len as usize - 1] as usize;
            t.valoff[len as usize] = k as i32 - code as i32;
            for _ in 0..n {
                if code >= (1 << len) {
                    return Err(err("bogus Huffman table definition"));
                }
                if len <= LOOK {
                    let shift = LOOK - len;
                    let first = (code << shift) as usize;
                    for e in &mut t.look[first..first + (1 << shift)] {
                        *e = ((len as u16) << 8) | vals[k] as u16;
                    }
                }
                code += 1;
                k += 1;
            }
            if n > 0 {
                t.maxcode[len as usize] = code as i32 - 1;
            }
            code <<= 1;
        }
        t.build_fast();
        Ok(t)
    }

    fn build_fast(&mut self) {
        for i in 0..FAST_SIZE {
            let Some((sym, len)) = self.slow((i as u32) << (16 - FAST)) else {
                continue;
            };
            let (len, run, size) = (len as u64, (sym >> 4) as u64, (sym & 15) as u32);
            self.fast[i] = match (run, size) {
                _ if len > FAST as u64 => 0,
                (0, 0) => len | KIND_EOB << 9,
                (15, 0) => len | KIND_ZRL << 9,
                (_, 0) => 0,
                _ if len as u32 + size <= FAST => {
                    let raw = (i as u32 >> (FAST - len as u32 - size)) & ((1 << size) - 1);
                    let v = extend(raw, size) as i16 as u16 as u64;
                    (len + size as u64) | run << 5 | KIND_COEF << 9 | v << 16
                }
                _ => len | run << 5 | KIND_LONG << 9 | (size as u64) << 52,
            };
        }
        for i in 0..FAST_SIZE {
            let a = self.fast[i];
            let la = a & 31;
            if (a >> 9) & 3 != KIND_COEF {
                continue;
            }
            let b = self.fast[(i << la) & (FAST_SIZE - 1)];
            let (lb, rb) = (b & 31, b >> 5 & 15);
            self.fast[i] |= if (b >> 9) & 3 == KIND_COEF && la + lb <= FAST as u64 {
                (la + lb) << 11 | (b >> 16 & 0xFFFF) << 32 | rb << 48 | (2 + rb) << 56
            } else {
                la << 11 | 1 << 56
            };
        }
    }

    /// Decodes one symbol, or `None` for a bit pattern that is no code of this table.
    #[inline(always)]
    pub(crate) fn decode(&self, r: &mut BitReader<'_>) -> Option<u8> {
        r.refill();
        let e = self.look[r.peek(LOOK) as usize & (SIZE - 1)];
        if e != 0 {
            r.consume((e >> 8) as u32);
            return Some(e as u8);
        }
        let (sym, len) = self.slow(r.peek(16))?;
        r.consume(len);
        Some(sym)
    }

    /// Decodes the code at the top of the 16-bit `word` (F.2.2.3, DECODE): symbol and length.
    /// By value, so that the caller's reader can stay in registers.
    #[cold]
    #[inline(never)]
    fn slow(&self, word: u32) -> Option<(u8, u32)> {
        let word = word as i32;
        for len in 1..=16u32 {
            let code = word >> (16 - len);
            if code <= self.maxcode[len as usize] {
                let idx = self.valoff[len as usize] + code;
                return self.vals.get(usize::try_from(idx).ok()?).map(|&s| (s, len));
            }
        }
        None
    }
}

#[cfg(test)]
#[path = "huffman_tests.rs"]
mod tests;
