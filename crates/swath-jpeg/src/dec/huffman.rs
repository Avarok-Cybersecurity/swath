//! Huffman decoding tables (T.81 Annex C and F.2.2.3) with a `LOOK`-bit lookahead table, plus a
//! second table that decodes a whole AC symbol *and its extra bits* in one lookup when both fit.
use super::bits::{extend, BitReader};
use super::err;
use swath_core::Error;

/// Lookahead width in bits.
pub(crate) const LOOK: u32 = 10;
pub(crate) const SIZE: usize = 1 << LOOK;

/// Fast AC entry kinds (bits 9..11 of an entry); 0 means "take the slow path".
pub(crate) const KIND_COEF: u32 = 1;
/// End of block.
pub(crate) const KIND_EOB: u32 = 2;
/// Sixteen zeros.
pub(crate) const KIND_ZRL: u32 = 3;

/// One decoding table.
#[derive(Clone, Debug)]
pub(crate) struct Huff {
    /// `(len << 8) | symbol` for codes of at most `LOOK` bits, else 0.
    look: [u16; SIZE],
    /// AC fast entries: `len | run << 5 | kind << 9 | (value as u16) << 16`.
    pub(crate) ac: [u32; SIZE],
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
            ac: [0u32; SIZE],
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
        t.build_ac();
        Ok(t)
    }

    fn build_ac(&mut self) {
        for i in 0..SIZE {
            let e = self.look[i] as u32;
            let len = e >> 8;
            if len == 0 {
                continue;
            }
            let (run, size) = ((e >> 4) & 15, e & 15);
            self.ac[i] = match (run, size) {
                (0, 0) => len | KIND_EOB << 9,
                (15, 0) => len | KIND_ZRL << 9,
                (_, 0) => 0,
                _ if len + size <= LOOK => {
                    let raw = (i as u32 >> (LOOK - len - size)) & ((1 << size) - 1);
                    let v = extend(raw, size) as i16 as u16 as u32;
                    (len + size) | run << 5 | KIND_COEF << 9 | v << 16
                }
                _ => 0,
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
mod tests {
    use super::*;
    use crate::tables::{AC_LUMA, DC_LUMA};

    /// Encodes symbols with the canonical codes of C.2 (a reference independent of the tables).
    fn codes(bits: &[u8; 16], vals: &[u8]) -> alloc::vec::Vec<(u8, u32, u32)> {
        let mut out = alloc::vec::Vec::new();
        let (mut code, mut k) = (0u32, 0usize);
        for len in 1..=16u32 {
            for _ in 0..bits[len as usize - 1] {
                out.push((vals[k], code, len));
                code += 1;
                k += 1;
            }
            code <<= 1;
        }
        out
    }

    fn pack(seq: &[(u32, u32)]) -> alloc::vec::Vec<u8> {
        let (mut acc, mut n, mut out) = (0u64, 0u32, alloc::vec::Vec::new());
        for &(v, len) in seq {
            acc = (acc << len) | v as u64;
            n += len;
            while n >= 8 {
                out.push((acc >> (n - 8)) as u8);
                n -= 8;
            }
        }
        if n > 0 {
            out.push((acc << (8 - n)) as u8 | ((1u8 << (8 - n)) - 1));
        }
        out
    }

    #[test]
    fn every_symbol_of_the_annex_k_tables_round_trips() {
        for spec in [DC_LUMA, AC_LUMA] {
            let t = Huff::new(&spec.bits, spec.vals).unwrap();
            let all = codes(&spec.bits, spec.vals);
            let data = pack(
                &all.iter()
                    .map(|&(_, c, l)| (c, l))
                    .collect::<alloc::vec::Vec<_>>(),
            );
            let mut r = BitReader::new(&data, 0);
            for &(sym, _, _) in &all {
                assert_eq!(t.decode(&mut r), Some(sym));
            }
        }
    }

    #[test]
    fn rejects_oversubscribed_tables_and_unknown_codes() {
        let mut bits = [0u8; 16];
        bits[0] = 3;
        assert!(Huff::new(&bits, &[1, 2, 3]).is_err());
        assert!(Huff::new(&bits, &[1, 2]).is_err());
        bits[0] = 1;
        let t = Huff::new(&bits, &[7]).unwrap();
        let data = [0xFFu8, 0xFF, 0xFF];
        assert_eq!(t.decode(&mut BitReader::new(&data, 0)), None);
        assert_eq!(t.decode(&mut BitReader::new(&[0x00], 0)), Some(7));
    }

    #[test]
    fn fast_ac_entries_carry_run_and_value() {
        let t = Huff::new(&AC_LUMA.bits, AC_LUMA.vals).unwrap();
        // 0x01 has code 00 (2 bits); extra bit 1 → +1, 0 → −1.
        let plus = t.ac[0b001 << (LOOK - 3)];
        let minus = t.ac[0b000 << (LOOK - 3)];
        assert_eq!(
            (plus & 31, (plus >> 9) & 3, (plus >> 16) as i16),
            (3, KIND_COEF, 1)
        );
        assert_eq!((minus >> 16) as u16 as i16, -1);
        // EOB (0x00) is 1010.
        assert_eq!((t.ac[0b1010 << (LOOK - 4)] >> 9) & 3, KIND_EOB);
    }
}
