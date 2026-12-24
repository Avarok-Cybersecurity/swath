//! Hand-written streams: every length and distance edge in fixed and stored blocks, and
//! malformed streams that must be refused (not panic).
mod deflate_writer;

use deflate_writer::{expand, fixed_block, stored_block, zlib_wrap, BitWriter, Op};
use std::io::Read;
use swath_codecs::inflate::{zlib_decompress, InflateError};

fn reference(z: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(z)
        .read_to_end(&mut out)
        .ok()
        .map(|_| out)
}

fn check(ops: &[Op]) {
    let mut want = Vec::new();
    expand(ops, &mut want);
    let mut w = BitWriter::default();
    fixed_block(&mut w, ops, true);
    let z = zlib_wrap(w, &want);
    assert_eq!(reference(&z).as_ref(), Some(&want), "writer self-check");
    assert_eq!(zlib_decompress(&z, want.len()).unwrap(), want);
}

fn noise(n: usize) -> Vec<Op> {
    (0..n).map(|i| Op::Lit((i * 131 % 251) as u8)).collect()
}

#[test]
fn every_length_at_short_and_long_distances() {
    for dist in [1u16, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 32, 300] {
        let mut ops = noise(400);
        for len in 3..=258 {
            ops.push(Op::Match(len, dist));
            ops.push(Op::Lit(len as u8));
        }
        check(&ops);
    }
}

#[test]
fn every_distance_edge() {
    let mut ops = noise(33_000);
    let mut d = 1u32;
    while d <= 32768 {
        for dist in [d.saturating_sub(1).max(1), d, (d + 1).min(32768)] {
            for len in [3u16, 4, 10, 258] {
                ops.push(Op::Match(len, dist as u16));
            }
        }
        d *= 2;
    }
    for base in [
        1u32, 5, 9, 17, 33, 65, 129, 257, 513, 1025, 2049, 4097, 8193, 16385, 24577,
    ] {
        ops.push(Op::Match(3, base as u16));
    }
    check(&ops);
}

#[test]
fn mixed_stored_fixed_and_empty_blocks() {
    let mut w = BitWriter::default();
    let mut want = Vec::new();
    stored_block(&mut w, &[], false);
    stored_block(&mut w, b"stored bytes", false);
    want.extend_from_slice(b"stored bytes");
    let ops = [Op::Lit(7), Op::Match(258, 1), Op::Match(20, 13)];
    fixed_block(&mut w, &ops, false);
    expand(&ops, &mut want);
    let big: Vec<u8> = (0..65535u32).map(|i| (i % 253) as u8).collect();
    stored_block(&mut w, &big, false);
    want.extend_from_slice(&big);
    fixed_block(&mut w, &[], false);
    let tail = [Op::Match(258, 32768), Op::Lit(1)];
    fixed_block(&mut w, &tail, true);
    expand(&tail, &mut want);
    let z = zlib_wrap(w, &want);
    assert_eq!(reference(&z).as_ref(), Some(&want));
    assert_eq!(zlib_decompress(&z, want.len()).unwrap(), want);
}

fn fails(z: &[u8], size: usize) -> InflateError {
    let r = zlib_decompress(z, size);
    assert!(
        reference(z).is_none_or(|o| o.len() > size),
        "reference accepts it"
    );
    r.unwrap_err()
}

#[test]
fn malformed_streams_are_refused() {
    let bad_sym = |ops: &[Op]| {
        let mut w = BitWriter::default();
        fixed_block(&mut w, ops, true);
        zlib_wrap(w, &[])
    };
    let sym = InflateError::BadSymbol;
    assert_eq!(fails(&bad_sym(&[Op::Raw(286, Some(0))]), 100), sym);
    assert_eq!(fails(&bad_sym(&[Op::Raw(287, Some(0))]), 100), sym);
    assert_eq!(
        fails(&bad_sym(&[Op::Lit(1), Op::Raw(257, Some(30))]), 100),
        sym
    );
    assert_eq!(
        fails(&bad_sym(&[Op::Lit(1), Op::Raw(257, Some(31))]), 100),
        sym
    );
    let far = bad_sym(&[Op::Lit(1), Op::Match(3, 2)]);
    assert_eq!(fails(&far, 100), InflateError::BadDistance);
    // Block type 3.
    let mut w = BitWriter::default();
    w.put(7, 3);
    assert_eq!(fails(&zlib_wrap(w, &[]), 10), InflateError::BadBlockType);
    // LEN and NLEN disagree.
    let mut w = BitWriter::default();
    w.put(1, 3);
    w.align();
    w.put(5, 16);
    w.put(5, 16);
    assert_eq!(fails(&zlib_wrap(w, &[]), 10), InflateError::BadStored);
    // Over-subscribed code-length code: all 19 lengths 1.
    let mut w = BitWriter::default();
    w.put(5, 3);
    w.put(0, 5);
    w.put(0, 5);
    w.put(15, 4);
    (0..19).for_each(|_| w.put(1, 3));
    assert_eq!(fails(&zlib_wrap(w, &[]), 10), InflateError::BadCode);
    // Header: wrong method, bad check bits, preset dictionary.
    for h in [[0x79, 0x00], [0x78, 0x00], [0x78, 0x20]] {
        assert_eq!(fails(&h, 10), InflateError::BadHeader);
    }
    // Output too small.
    let mut want = Vec::new();
    expand(&[Op::Lit(1), Op::Match(258, 1)], &mut want);
    let mut w = BitWriter::default();
    fixed_block(&mut w, &[Op::Lit(1), Op::Match(258, 1)], true);
    let z = zlib_wrap(w, &want);
    assert_eq!(
        zlib_decompress(&z, 100).unwrap_err(),
        InflateError::OutputFull
    );
    // Bad Adler-32.
    let mut z2 = z.clone();
    *z2.last_mut().unwrap() ^= 1;
    assert_eq!(fails(&z2, 1000), InflateError::BadChecksum);
}

#[test]
fn every_truncation_is_refused() {
    let data: Vec<u8> = (0..20_000u32).map(|i| (i * i % 251) as u8).collect();
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
    std::io::Write::write_all(&mut e, &data).unwrap();
    let z = e.finish().unwrap();
    for cut in 0..z.len() {
        assert!(zlib_decompress(&z[..cut], data.len()).is_err(), "cut {cut}");
    }
}
