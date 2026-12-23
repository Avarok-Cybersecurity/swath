//! Tests of [`super`].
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
fn fast_entries_carry_run_and_value_and_pair_coefficients() {
    let t = Huff::new(&AC_LUMA.bits, AC_LUMA.vals).unwrap();
    let at = |bits: u32, n: u32| t.fast[(bits << (FAST - n)) as usize];
    // 0x01 has code 00 (2 bits); extra bit 1 → +1, 0 → −1.
    let (plus, minus) = (at(0b001, 3), at(0b000, 3));
    assert_eq!(
        (plus & 31, (plus >> 9) & 3, (plus >> 16) as i16),
        (3, KIND_COEF, 1)
    );
    assert_eq!((minus >> 16) as u16 as i16, -1);
    // +1 then −1: six bits, both values, no runs.
    let pair = at(0b001_000, 6);
    assert_eq!(
        ((pair >> 11) & 31, (pair >> 32) as i16, (pair >> 48) & 15),
        (6, -1, 0)
    );
    // EOB (0x00) is 1010; nothing pairs with it.
    let eob = at(0b1010, 4);
    assert_eq!(((eob >> 9) & 3, (eob >> 11) & 31), (KIND_EOB, 0));
    // 0x0A (size 10) has the 16-bit code 1111111110000011: no entry at all.
    assert_eq!(t.fast[FAST_SIZE - 1] & 31, 0);
}
