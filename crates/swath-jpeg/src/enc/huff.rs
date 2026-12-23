//! Huffman tables for encoding: code assignment (T.81 Annex C) and optimal tables from symbol
//! statistics (Annex K.2, with the 16-bit code length limit of K.3).
use alloc::vec::Vec;

use swath_core::Error;

use crate::tables;

/// An owned table as DHT carries it: `bits[i]` codes of length `i + 1`, then the symbols by length.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HuffSpec {
    pub(crate) bits: [u8; 16],
    pub(crate) vals: Vec<u8>,
}

/// Per symbol: code (right-aligned) and length; length 0 = no code.
#[derive(Clone, Debug)]
pub(crate) struct CodeTable {
    pub(crate) code: [u16; 256],
    pub(crate) size: [u8; 256],
}

impl HuffSpec {
    /// An owned copy of one of the shared Annex K tables.
    pub(crate) fn standard(t: &tables::HuffSpec) -> Self {
        Self {
            bits: t.bits,
            vals: t.vals.to_vec(),
        }
    }

    /// Builds the per-symbol code table by C.1 (sizes) and C.2 (codes).
    pub(crate) fn code_table(&self) -> Result<CodeTable, Error> {
        let bad = || Error::new("jpegsave", "bad Huffman table");
        let count: usize = self.bits.iter().map(|&b| b as usize).sum();
        if count != self.vals.len() || count > 256 {
            return Err(bad());
        }
        let mut t = CodeTable {
            code: [0; 256],
            size: [0; 256],
        };
        let mut code: u32 = 0;
        let mut k = 0;
        for (i, &n) in self.bits.iter().enumerate() {
            let len = i as u32 + 1;
            for _ in 0..n {
                let v = self.vals[k] as usize;
                if code >= (1 << len) || t.size[v] != 0 {
                    return Err(bad());
                }
                t.code[v] = code as u16;
                t.size[v] = len as u8;
                code += 1;
                k += 1;
            }
            code <<= 1;
        }
        Ok(t)
    }

    /// The optimal table for `freq` (counts per symbol) by K.2: Huffman code sizes with one
    /// reserved symbol so that no code is all 1-bits, limited to 16 bits by K.3, symbols
    /// ordered by K.4. Symbols with zero count get no code.
    pub(crate) fn optimal(freq: &[u64; 256]) -> HuffSpec {
        let mut f = [0u64; 257];
        f[..256].copy_from_slice(freq);
        f[256] = 1;
        let mut codesize = [0u32; 257];
        let mut others = [usize::MAX; 257];
        while let Some((v1, v2)) = least(&f, None).and_then(|v1| Some((v1, least(&f, Some(v1))?))) {
            f[v1] += f[v2];
            f[v2] = 0;
            let mut v = v1;
            codesize[v] += 1;
            while others[v] != usize::MAX {
                v = others[v];
                codesize[v] += 1;
            }
            others[v] = v2;
            let mut v = v2;
            codesize[v] += 1;
            while others[v] != usize::MAX {
                v = others[v];
                codesize[v] += 1;
            }
        }
        let mut bits = [0u32; 33];
        for &s in &codesize {
            if s > 0 {
                bits[s as usize] += 1;
            }
        }
        limit_lengths(&mut bits);
        let mut vals = Vec::new();
        for size in 1..=32 {
            for (v, &s) in codesize[..256].iter().enumerate() {
                if s == size {
                    vals.push(v as u8);
                }
            }
        }
        let mut out = [0u8; 16];
        for (o, &b) in out.iter_mut().zip(&bits[1..17]) {
            *o = b as u8;
        }
        HuffSpec { bits: out, vals }
    }
}

/// The symbol with the least non-zero count, other than `skip`; ties go to the largest
/// symbol, so the reserved symbol 256 is merged first.
fn least(f: &[u64; 257], skip: Option<usize>) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (v, &c) in f.iter().enumerate() {
        if c == 0 || Some(v) == skip {
            continue;
        }
        if best.is_none_or(|b| c <= f[b]) {
            best = Some(v);
        }
    }
    best
}

/// K.3 `Adjust_BITS`: moves codes longer than 16 bits up the tree, then drops the reserved
/// code point (the longest code).
fn limit_lengths(bits: &mut [u32; 33]) {
    for i in (17..=32).rev() {
        while bits[i] > 0 {
            let mut j = i - 2;
            while bits[j] == 0 {
                j -= 1;
            }
            bits[i] -= 2;
            bits[i - 1] += 1;
            bits[j + 1] += 2;
            bits[j] -= 1;
        }
    }
    let mut i = 16;
    while bits[i] == 0 {
        i -= 1;
    }
    bits[i] -= 1;
}

#[cfg(test)]
#[path = "huff_tests.rs"]
mod tests;
