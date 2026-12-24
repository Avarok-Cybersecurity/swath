//! The inflater against flate2's (zlib-rs) on random and structured data at every level, split
//! into arbitrary input ranges and stopped at arbitrary output positions.
use std::io::{Read, Write};

use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use proptest::prelude::*;
use swath_codecs::inflate::{zlib_decompress, Inflater, Progress};

fn compress(data: &[u8], level: u32) -> Vec<u8> {
    let mut e = ZlibEncoder::new(Vec::new(), Compression::new(level));
    e.write_all(data).unwrap();
    e.finish().unwrap()
}

fn reference(z: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    ZlibDecoder::new(z).read_to_end(&mut out).ok().map(|_| out)
}

/// Decodes `z` cut into the given range lengths, stopping at every `stops` position.
fn chunked(z: &[u8], cuts: &[usize], stops: &[usize], size: usize) -> Vec<u8> {
    let mut ranges = Vec::new();
    let mut at = 0;
    for &c in cuts {
        let end = (at + c).min(z.len());
        ranges.push(at..end);
        at = end;
    }
    ranges.push(at..z.len());
    let mut inf = Inflater::new(z, &ranges).unwrap();
    let mut out = vec![0u8; size];
    let mut stops = stops.to_vec();
    stops.sort_unstable();
    for s in stops.into_iter().chain([usize::MAX]) {
        if let Progress::Done { adler, trailing } = inf.run(&mut out, s).unwrap() {
            assert!(!trailing);
            out.truncate(inf.position());
            assert_eq!(simd_adler32::adler32(&out.as_slice()), adler);
            return out;
        }
        assert!(inf.position() >= s);
    }
    unreachable!()
}

/// Data with matches at every scale: runs, short periods, far repeats and noise.
fn structured(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed | 1;
    let mut rnd = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let r = rnd();
        match r % 5 {
            0 => out.extend((0..r % 40).map(|_| rnd() as u8)),
            1 => out.extend(std::iter::repeat_n(r as u8, (r >> 8) as usize % 300)),
            _ if out.len() > 3 => {
                let dist = 1 + (r >> 8) as usize % out.len().min(32768);
                for _ in 0..(r >> 24) as usize % 300 {
                    out.push(out[out.len() - dist]);
                }
            }
            _ => out.push(r as u8),
        }
    }
    out.truncate(len);
    out
}

#[test]
fn every_level_on_structured_data() {
    for (seed, len) in [(1, 0), (2, 1), (3, 100), (4, 70_000), (5, 300_000)] {
        let data = structured(seed, len);
        for level in 0..=9 {
            let z = compress(&data, level);
            assert_eq!(
                zlib_decompress(&z, data.len()).unwrap(),
                data,
                "{seed} {level}"
            );
            assert_eq!(reference(&z).unwrap(), data);
        }
    }
}

#[test]
fn output_too_small_is_an_error() {
    let data = structured(9, 10_000);
    for level in [0, 1, 6] {
        let z = compress(&data, level);
        assert!(zlib_decompress(&z, data.len() - 1).is_err());
        assert_eq!(zlib_decompress(&z, data.len() + 1000).unwrap(), data);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn matches_reference(data in proptest::collection::vec(any::<u8>(), 0..5000),
                         seed in any::<u64>(), level in 0u32..=9) {
        let mixed: Vec<u8> = data.iter().copied().chain(structured(seed, 20_000)).collect();
        let z = compress(&mixed, level);
        prop_assert_eq!(zlib_decompress(&z, mixed.len()).unwrap(), mixed);
    }

    #[test]
    fn ranges_and_stops_do_not_change_the_output(
        seed in any::<u64>(), level in 0u32..=9,
        cuts in proptest::collection::vec(0usize..40, 0..200),
        stops in proptest::collection::vec(0usize..60_000, 0..20)) {
        let data = structured(seed, 50_000);
        let z = compress(&data, level);
        let mut big_cuts = cuts.clone();
        big_cuts.iter_mut().for_each(|c| *c *= 97);
        prop_assert_eq!(&chunked(&z, &cuts, &stops, data.len()), &data);
        prop_assert_eq!(&chunked(&z, &big_cuts, &[], data.len()), &data);
    }

    #[test]
    fn corrupt_streams_error_or_agree_with_reference(
        seed in any::<u64>(), level in 1u32..=9,
        flips in proptest::collection::vec((any::<usize>(), any::<u8>()), 1..6),
        cut in any::<usize>()) {
        let data = structured(seed, 3000);
        let mut z = compress(&data, level);
        for (at, x) in flips {
            let i = at % z.len();
            z[i] ^= x.max(1);
        }
        z.truncate(z.len() - cut % 3);
        let ours = zlib_decompress(&z, data.len() * 2);
        if let Ok(out) = &ours {
            prop_assert_eq!(Some(out.clone()), reference(&z));
        }
    }
}
