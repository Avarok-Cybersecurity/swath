//! The block decoder against T.81 F.2.2 written out symbol by symbol, on random Huffman tables
//! (codes up to 16 bits) and on random, mostly well-formed streams with damage mixed in.
use super::*;
use alloc::vec::Vec;
use proptest::prelude::*;

/// F.2.2.1 and F.2.2.2 one symbol at a time, through [`Huff::decode`] alone.
fn reference(
    r: &mut BitReader<'_>,
    dc: &Huff,
    ac: &Huff,
    pred: &mut i16,
    blk: &mut [i16; 64],
) -> Result<(), Corrupt> {
    let s = dc.decode(r).ok_or(Corrupt)? as u32;
    if s > 15 {
        return Err(Corrupt);
    }
    *pred = pred.wrapping_add(extend(r.bits(s), s) as i16);
    blk[0] = *pred;
    let mut k = 1;
    while k < 64 {
        let rs = ac.decode(r).ok_or(Corrupt)? as u32;
        let (run, size) = ((rs >> 4) as usize, rs & 15);
        if size == 0 {
            if run != 15 {
                break;
            }
            k += 16;
            continue;
        }
        k += run;
        if k > 63 {
            return Err(Corrupt);
        }
        blk[STORE[k] as usize] = extend(r.bits(size), size) as i16;
        k += 1;
    }
    Ok(())
}

/// A canonical table: code-length counts that fit (Kraft), and distinct symbols drawn from
/// `pool`. `shift` pushes codes towards long lengths.
fn table(seed: &[u8], pool: &[u8], shift: u32) -> ([u8; 16], Vec<u8>) {
    let (mut bits, mut cap, mut n) = ([0u8; 16], 1u32, 0usize);
    for (l, b) in bits.iter_mut().enumerate() {
        cap *= 2;
        let want = (seed[l] as u32 >> shift.min(7)).min(cap.saturating_sub(1));
        let c = want.min((pool.len() - n) as u32);
        *b = c as u8;
        cap -= c;
        n += c as usize;
    }
    (bits, pool[..n].to_vec())
}

/// Bits of the canonical code of each symbol (C.2): `(symbol, code, length)`.
fn codes(bits: &[u8; 16], vals: &[u8]) -> Vec<(u8, u32, u32)> {
    let (mut out, mut code, mut k) = (Vec::new(), 0u32, 0usize);
    for len in 1..=16u32 {
        for _ in 0..bits[len as usize - 1] {
            out.push((vals[k], code, len));
            (code, k) = (code + 1, k + 1);
        }
        code <<= 1;
    }
    out
}

fn stream(dc: &[(u8, u32, u32)], ac: &[(u8, u32, u32)], picks: &[u16], tail: &[u8]) -> Vec<u8> {
    let (mut out, mut acc, mut n) = (Vec::new(), 0u64, 0u32);
    let mut put = |v: u32, len: u32| {
        acc = (acc << len) | (v as u64 & ((1u64 << len) - 1));
        n += len;
        while n >= 8 {
            out.push((acc >> (n - 8)) as u8);
            n -= 8;
        }
    };
    for (i, &p) in picks.iter().enumerate() {
        let t = if i % 12 == 0 || ac.is_empty() { dc } else { ac };
        let (sym, code, len) = t[p as usize % t.len()];
        put(code, len);
        put(
            (p as u32).wrapping_mul(2_654_435_761) >> 7,
            (sym & 15) as u32,
        );
    }
    put(0x7F, 7); // flushes the last bits, padded with ones (F.1.2.3)
    drop(put);
    out.extend_from_slice(tail);
    out
}

fn case() -> impl Strategy<Value = (Vec<u8>, Vec<u8>, u32, Vec<u16>, Vec<u8>, bool)> {
    (
        proptest::collection::vec(any::<u8>(), 16),
        proptest::collection::vec(any::<u8>(), 16),
        0u32..6,
        proptest::collection::vec(any::<u16>(), 0..400),
        proptest::collection::vec(any::<u8>(), 0..24),
        any::<bool>(),
    )
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, failure_persistence: None, ..ProptestConfig::default() })]
    #[test]
    fn blocks_decode_as_the_symbol_by_symbol_definition(
        (dseed, aseed, shift, picks, tail, raw) in case()
    ) {
        let dc_pool: Vec<u8> = [0x21, 0xF0, 0x10].into_iter().chain((0..16).rev()).collect();
        let ac_pool: Vec<u8> = (0..=255u8).map(|i| i.wrapping_mul(167).wrapping_add(1)).collect();
        let (db, dv) = table(&dseed, &dc_pool, shift / 2);
        let (ab, av) = table(&aseed, &ac_pool, shift);
        prop_assume!(!dv.is_empty() && !av.is_empty());
        let (dc, ac) = (Huff::new(&db, &dv).unwrap(), Huff::new(&ab, &av).unwrap());
        let data = if raw {
            picks.iter().flat_map(|p| p.to_be_bytes()).collect()
        } else {
            stream(&codes(&db, &dv), &codes(&ab, &av), &picks, &tail)
        };
        let (mut r1, mut r2) = (BitReader::new(&data, 0), BitReader::new(&data, 0));
        let (mut p1, mut p2) = (0i16, 0i16);
        for _ in 0..40 {
            let (mut b1, mut b2) = ([0i16; 64], [0i16; 64]);
            let got = decode_block(&mut r1, &dc, &ac, &mut p1, &mut b1);
            let want = reference(&mut r2, &dc, &ac, &mut p2, &mut b2);
            prop_assert_eq!(got, want);
            prop_assert_eq!(b1, b2);
            prop_assert_eq!(p1, p2);
            if got.is_err() || r2.overrun() {
                break;
            }
            prop_assert_eq!(r1.bit_pos(), r2.bit_pos());
        }
    }
}
