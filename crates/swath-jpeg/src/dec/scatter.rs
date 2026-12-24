//! Phase D of the parallel entropy decoder ([`super::parallel`]): the runs of blocks each worker
//! decoded, and their copy into the coefficient planes.
use alloc::boxed::Box;
use alloc::vec::Vec;

use super::geom::{CoefPlane, Coefs, Geometry};
use swath_core::{Executor, Job};

/// A run of `len` consecutive blocks of the scan starting at block `start`: `a[a_from..]` then
/// `b`, with `dc_off[scan component]` to add to each DC coefficient.
pub(crate) struct Part {
    pub(crate) a: Vec<[i16; 64]>,
    pub(crate) a_from: usize,
    pub(crate) b: Vec<[i16; 64]>,
    pub(crate) start: usize,
    pub(crate) len: usize,
    pub(crate) dc_off: [i16; 4],
}

impl Part {
    fn get(&self, i: usize) -> Option<&[i16; 64]> {
        let in_a = self.a.len().saturating_sub(self.a_from);
        if i < in_a {
            self.a.get(self.a_from + i)
        } else {
            self.b.get(i - in_a)
        }
    }
}

/// The decoded block that goes to plane block `at` of the component whose first slot is
/// `first`, if any run holds it, with its DC coefficient corrected by the run's offset.
fn source(geo: &Geometry, parts: &[Part], first: usize, bw: usize, at: usize) -> Option<[i16; 64]> {
    let seq = geo.seq_of(first, at % bw, at / bw)?;
    let p = parts.partition_point(|p| p.start <= seq);
    let part = parts.get(p.checked_sub(1)?)?;
    if seq - part.start >= part.len {
        return None;
    }
    let mut blk = *part.get(seq - part.start)?;
    blk[0] = blk[0].wrapping_add(part.dc_off[geo.slots[first].scomp]);
    Some(blk)
}

/// Phase D: copies every block of the runs to its place (only the DC coefficient into a
/// DC-only plane), in parallel bands of block rows.
pub(crate) fn scatter<E: Executor + ?Sized>(
    exec: &E,
    geo: &Geometry,
    parts: &[Part],
    coefs: &mut Coefs,
) {
    let parts_n = 2 * exec.workers().max(1);
    let mut jobs: Vec<Job<'_>> = Vec::new();
    for (c, plane) in coefs.planes.iter_mut().enumerate() {
        let Some(first) = geo.slots.iter().position(|s| s.comp == c) else {
            continue;
        };
        let bw = coefs.bw[c];
        let per = coefs.bh[c].div_ceil(parts_n).max(1) * bw;
        let src = move |at: usize| source(geo, parts, first, bw, at);
        match plane {
            CoefPlane::Full(plane) => {
                for (j, chunk) in plane.chunks_mut(per).enumerate() {
                    jobs.push(Box::new(move || {
                        for (i, dst) in chunk.iter_mut().enumerate() {
                            if let Some(b) = src(j * per + i) {
                                *dst = b;
                            }
                        }
                    }));
                }
            }
            CoefPlane::Dc(plane) => {
                for (j, chunk) in plane.chunks_mut(per).enumerate() {
                    jobs.push(Box::new(move || {
                        for (i, dst) in chunk.iter_mut().enumerate() {
                            if let Some(b) = src(j * per + i) {
                                *dst = b[0];
                            }
                        }
                    }));
                }
            }
        }
    }
    exec.run(jobs);
}
