//! Entropy-coded segments: one pass that removes byte stuffing (T.81 B.1.1.5), drops fill bytes
//! (B.1.1.2), records where restart markers were, and finds the marker that ends the scan.
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use swath_core::{Executor, Job};

/// The destuffed data of one scan.
#[derive(Clone, Debug, Default)]
pub(crate) struct Segment {
    /// Entropy-coded bytes with stuffing, fill bytes and RSTn markers removed.
    pub(crate) data: Vec<u8>,
    /// Offsets into `data` at which a restart marker stood, in order.
    pub(crate) rst: Vec<usize>,
}

const ONES: u64 = 0x0101_0101_0101_0101;
const HIGHS: u64 = 0x8080_8080_8080_8080;

/// Index of the first 0xFF at or after `from`, or `raw.len()`.
fn find_ff(raw: &[u8], from: usize) -> usize {
    let mut i = from;
    while let Some(chunk) = raw.get(i..i + 8) {
        let mut w = [0u8; 8];
        w.copy_from_slice(chunk);
        let inv = !u64::from_le_bytes(w);
        if (inv.wrapping_sub(ONES) & !inv & HIGHS) != 0 {
            break;
        }
        i += 8;
    }
    raw.get(i..)
        .and_then(|rest| rest.iter().position(|&b| b == 0xFF))
        .map_or(raw.len(), |p| i + p)
}

/// Destuffs `raw[start..]` up to the first marker that is not RSTn. Returns the segment and the
/// position of that marker's 0xFF, or `None` when the data ends first (truncated file).
pub(crate) fn destuff(raw: &[u8], start: usize) -> (Segment, Option<usize>) {
    destuff_range(raw, start, raw.len())
}

/// [`destuff`] of `raw[from..to]`, where `to` is not inside a marker or a run of 0xFF.
fn destuff_range(raw: &[u8], from: usize, to: usize) -> (Segment, Option<usize>) {
    let mut seg = Segment {
        data: Vec::with_capacity(to.saturating_sub(from)),
        rst: Vec::new(),
    };
    let raw = &raw[..to];
    let mut i = from.min(to);
    loop {
        let j = find_ff(raw, i);
        seg.data.extend_from_slice(&raw[i..j]);
        match raw.get(j + 1) {
            None => return (seg, None),
            Some(0x00) => {
                seg.data.push(0xFF);
                i = j + 2;
            }
            Some(0xFF) => i = j + 1,
            Some(0xD0..=0xD7) => {
                seg.rst.push(seg.data.len());
                i = j + 2;
            }
            Some(_) => return (seg, Some(j)),
        }
    }
}

/// Segments shorter than this are destuffed on one worker.
const PAR_MIN: usize = 1 << 20;

/// [`destuff`] with the work split across `exec`'s workers: pieces cut outside runs of 0xFF are
/// destuffed independently, then copied side by side into one buffer. Same result.
pub(crate) fn destuff_par<E: Executor + ?Sized>(
    exec: &E,
    raw: &[u8],
    start: usize,
) -> (Segment, Option<usize>) {
    let (n, len) = (exec.workers(), raw.len().saturating_sub(start));
    if n < 2 || len < PAR_MIN {
        return destuff(raw, start);
    }
    let mut cuts: Vec<usize> = (0..=n).map(|i| start + i * len / n).collect();
    for i in 1..n {
        while cuts[i] > cuts[i - 1] && raw[cuts[i] - 1] == 0xFF {
            cuts[i] -= 1;
        }
    }
    let mut pieces: Vec<Option<(Segment, Option<usize>)>> = (0..n).map(|_| None).collect();
    let cuts = &cuts;
    let jobs: Vec<Job<'_>> = pieces
        .iter_mut()
        .enumerate()
        .map(|(i, out)| {
            Box::new(move || *out = Some(destuff_range(raw, cuts[i], cuts[i + 1]))) as Job<'_>
        })
        .collect();
    exec.run(jobs);
    let mut used = Vec::new();
    let mut end = None;
    for (seg, stop) in pieces.into_iter().flatten() {
        used.push(seg);
        if stop.is_some() {
            end = stop;
            break;
        }
    }
    let total: usize = used.iter().map(|s| s.data.len()).sum();
    let mut out = Segment {
        data: vec![0u8; total],
        rst: Vec::new(),
    };
    let mut rest = out.data.as_mut_slice();
    let mut jobs: Vec<Job<'_>> = Vec::new();
    let mut base = 0;
    for seg in &used {
        let (dst, tail) = rest.split_at_mut(seg.data.len());
        rest = tail;
        out.rst.extend(seg.rst.iter().map(|&r| r + base));
        base += seg.data.len();
        jobs.push(Box::new(move || dst.copy_from_slice(&seg.data)));
    }
    exec.run(jobs);
    (out, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_stuffing_fill_and_restarts_and_stops_at_a_marker() {
        let raw = [
            1, 2, 0xFF, 0x00, 3, 0xFF, 0xD3, 4, 0xFF, 0xFF, 0xFF, 0x00, 5, 0xFF, 0xD9, 9,
        ];
        let (seg, end) = destuff(&raw, 0);
        assert_eq!(seg.data, [1, 2, 0xFF, 3, 4, 0xFF, 5]);
        assert_eq!(seg.rst, [4]);
        assert_eq!(end, Some(13));
    }

    #[test]
    fn long_runs_without_ff_take_the_word_path() {
        let mut raw: Vec<u8> = (0..100u8).map(|b| b % 0xF0).collect();
        raw.extend_from_slice(&[0xFF, 0x00, 7, 0xFF, 0xDA]);
        let (seg, end) = destuff(&raw, 3);
        assert_eq!(seg.data.len(), 97 + 2);
        assert_eq!(end, Some(raw.len() - 2));
    }

    /// Claims workers, runs in order.
    struct Pretend(usize);
    impl Executor for Pretend {
        fn workers(&self) -> usize {
            self.0
        }
        fn run<'a>(&self, jobs: Vec<Job<'a>>) {
            jobs.into_iter().for_each(|j| j());
        }
    }

    #[test]
    fn split_destuffing_equals_one_pass() {
        // Stuffing, fill runs and restarts everywhere, so that cuts land next to all of them.
        let mut raw = Vec::new();
        for i in 0..(3 << 20) / 5u32 {
            match i % 7 {
                0 => raw.extend_from_slice(&[0xFF, 0x00]),
                1 => raw.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0x00]),
                2 => raw.extend_from_slice(&[0xFF, 0xD0 + (i % 8) as u8]),
                _ => raw.push((i % 251) as u8),
            }
        }
        let marker = raw.len();
        // The marker is followed by more than a piece of data, which must not be appended.
        raw.extend_from_slice(&[0xFF, 0xFF, 0xD9]);
        raw.extend((0..1u32 << 20).map(|i| (i % 255) as u8));
        for start in [0usize, 5] {
            let (a, ea) = destuff(&raw, start);
            for n in [2usize, 3, 7, 16] {
                let (b, eb) = destuff_par(&Pretend(n), &raw, start);
                assert_eq!((&a.data, &a.rst, ea), (&b.data, &b.rst, eb), "{n} pieces");
            }
            assert_eq!(ea, Some(marker + 1));
        }
        raw.truncate(marker);
        assert_eq!(destuff_par(&Pretend(4), &raw, 0).1, None);
        assert_eq!(
            destuff_par(&Pretend(4), &raw, 0).0.data,
            destuff(&raw, 0).0.data
        );
    }

    #[test]
    fn data_that_ends_without_a_marker_is_reported() {
        let (seg, end) = destuff(&[1, 2, 0xFF], 0);
        assert_eq!((seg.data.as_slice(), end), (&[1u8, 2][..], None));
        assert_eq!(destuff(&[], 0).1, None);
    }
}
