//! Entropy decoding of one sequential scan on several workers, bit-identical to [`decode_seq`]:
//! split exactly at restart markers when the scan has them, else speculate and synchronise
//! ([`super::speculate`]). Each worker produces a run of blocks in scan order ([`Part`]); the
//! runs are then scattered into the coefficient planes in parallel bands. Whenever anything is
//! irregular (a missing marker, undecodable or truncated data, no synchronisation point) the
//! scan is decoded sequentially instead, so damaged files behave exactly as in sequential mode.
use alloc::boxed::Box;
use alloc::vec::Vec;

use super::bits::BitReader;
use super::block::{decode_block, decode_scan as decode_seq, Status};
use super::geom::{Coefs, Geometry};
use super::huffman::Huff;
use super::parse::Scan;
use super::scatter::{scatter, Part};
use super::sink::CoefSink;
use super::speculate::{slot_tables, speculate, synchronise, Spec, Sync};
use swath_core::{Executor, Job};

/// Below this many bytes per worker a scan is decoded sequentially. Synchronisation usually
/// happens within a few blocks, so even small chunks pay off.
const MIN_CHUNK: usize = 1 << 12;

type Tables<'h> = [(&'h Huff, &'h Huff, usize)];

/// Decodes a sequential scan into `coefs`; the flag says whether it was split across workers.
pub(crate) fn decode_scan<E: Executor + ?Sized>(
    exec: &E,
    scan: &Scan,
    geo: &Geometry,
    huffs: &[Huff],
    coefs: &mut Coefs,
) -> (Status, bool) {
    if exec.workers() > 1 {
        if let Some(tables) = slot_tables(geo, huffs) {
            let parts = if scan.restart > 0 {
                by_restart(exec, scan, geo, &tables)
            } else {
                speculative(exec, scan, geo, &tables)
            };
            if let Some(parts) = parts {
                scatter(exec, geo, &parts, coefs);
                return (Status::default(), true);
            }
        }
    }
    (
        decode_seq(scan, geo, huffs, &mut CoefSink::new(coefs)),
        false,
    )
}

/// Splits at restart markers: each job decodes whole restart intervals from their known start.
fn by_restart<E: Executor + ?Sized>(
    exec: &E,
    scan: &Scan,
    geo: &Geometry,
    tables: &Tables<'_>,
) -> Option<Vec<Part>> {
    let (r, total, nslots) = (scan.restart as usize, geo.total(), tables.len());
    let intervals = total.div_ceil(r);
    let seg = &scan.seg;
    if intervals < 2 || seg.rst.len() + 1 < intervals || seg.data.len() < 2 * MIN_CHUNK {
        return None;
    }
    let groups = (4 * exec.workers()).min(intervals);
    let per = intervals.div_ceil(groups);
    let offset = |i: usize| if i == 0 { 0 } else { seg.rst[i - 1] };
    let mut out: Vec<Option<Part>> = (0..intervals.div_ceil(per)).map(|_| None).collect();
    let jobs: Vec<Job<'_>> = out
        .iter_mut()
        .enumerate()
        .map(|(g, slot)| {
            Box::new(move || {
                let (a, b) = (g * per, ((g + 1) * per).min(intervals));
                let mut rd = BitReader::new(&seg.data, offset(a));
                let mut blocks = Vec::with_capacity((b - a) * r * nslots);
                for i in a..b {
                    rd.seek(offset(i));
                    let mut preds = [0i16; 4];
                    for _ in i * r..((i + 1) * r).min(total) {
                        for &(dc, ac, scomp) in tables {
                            let mut blk = [0i16; 64];
                            if decode_block(&mut rd, dc, ac, &mut preds[scomp], &mut blk).is_err()
                                || rd.overrun()
                            {
                                return;
                            }
                            blocks.push(blk);
                        }
                    }
                }
                let len = blocks.len();
                *slot = Some(Part {
                    a: blocks,
                    a_from: 0,
                    b: Vec::new(),
                    start: a * r * nslots,
                    len,
                    dc_off: [0; 4],
                });
            }) as Job<'_>
        })
        .collect();
    exec.run(jobs);
    out.into_iter().collect()
}

/// Speculative decoding of a scan without restart markers.
fn speculative<E: Executor + ?Sized>(
    exec: &E,
    scan: &Scan,
    geo: &Geometry,
    tables: &Tables<'_>,
) -> Option<Vec<Part>> {
    let data = &scan.seg.data;
    // Three chunks per worker let a work-sharing executor balance uneven cores.
    let n = (3 * exec.workers()).min(data.len() / MIN_CHUNK);
    if n < 2 {
        return None;
    }
    let total = geo.total() * tables.len();
    let bound = |k: usize| k * data.len() / n;
    let end_bit = |k: usize| {
        if k + 1 >= n {
            u64::MAX
        } else {
            bound(k + 1) as u64 * 8
        }
    };
    let mut specs: Vec<Option<Spec<'_>>> = (0..n).map(|_| None).collect();
    let jobs: Vec<Job<'_>> = specs
        .iter_mut()
        .enumerate()
        .map(|(k, s)| {
            Box::new(move || *s = Some(speculate(data, tables, bound(k), end_bit(k), total)))
                as Job<'_>
        })
        .collect();
    exec.run(jobs);
    let specs: Vec<Spec<'_>> = specs.into_iter().collect::<Option<_>>()?;
    let mut syncs: Vec<Option<Sync>> = (0..n - 1).map(|_| None).collect();
    let jobs: Vec<Job<'_>> = syncs
        .iter_mut()
        .enumerate()
        .map(|(k, s)| {
            let (prev, next) = (&specs[k], &specs[k + 1]);
            Box::new(move || *s = Some(synchronise(prev, next, tables, end_bit(k + 1), total)))
                as Job<'_>
        })
        .collect();
    exec.run(jobs);
    let syncs: Vec<Sync> = syncs.into_iter().collect::<Option<_>>()?;
    resolve(specs, syncs, total)
}

/// Phase C: chains the chunks into runs with true block numbers and DC offsets.
fn resolve(specs: Vec<Spec<'_>>, syncs: Vec<Sync>, total: usize) -> Option<Vec<Part>> {
    // The predictors chunk k+1 had recorded where chunk k's decoder met it.
    let met: Vec<Option<[i16; 4]>> = syncs
        .iter()
        .enumerate()
        .map(|(k, s)| {
            s.at.and_then(|at| specs.get(k + 1)?.recs.get(at))
                .map(|r| r.preds)
        })
        .collect();
    let mut syncs = syncs.into_iter();
    let (mut parts, mut cum, mut from, mut off) = (Vec::new(), 0usize, 0usize, [0i16; 4]);
    for (k, spec) in specs.into_iter().enumerate() {
        let in_a = spec.blocks.len().checked_sub(from)?;
        let sync = syncs.next();
        let tail = sync.as_ref().map_or(0, |s| s.blocks.len());
        let take = (in_a + tail).min(total - cum);
        // A block that could not be decoded (skip at s) inside the run the true decoder takes
        // means the scan is damaged there; synchronising exactly at the restart point is fine.
        let damaged = |s: usize| (s > from || k == 0) && s < from + take;
        if spec.skips.iter().any(|&s| damaged(s)) || (spec.overran && take >= in_a) {
            return None;
        }
        let (at, preds) = sync.as_ref().map_or((None, [0; 4]), |s| (s.at, s.preds));
        let b = sync.map_or(Vec::new(), |s| s.blocks);
        parts.push(Part {
            a: spec.blocks,
            a_from: from,
            b,
            start: cum,
            len: take,
            dc_off: off,
        });
        cum += take;
        if cum == total {
            return Some(parts);
        }
        let at = at?;
        let local = met.get(k).copied().flatten()?;
        for c in 0..4 {
            off[c] = off[c].wrapping_add(preds[c].wrapping_sub(local[c]));
        }
        from = at;
    }
    None
}
