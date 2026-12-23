//! Where each block of a scan goes (T.81 A.2): the MCU layout of a scan and the coefficient
//! planes that every scan writes into.
use alloc::vec;
use alloc::vec::Vec;

use super::frame::Frame;
use super::parse::Scan;

/// One block of an MCU.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Slot {
    /// Frame component index.
    pub(crate) comp: usize,
    /// Index of the component within the scan (DC predictor index).
    pub(crate) scomp: usize,
    pub(crate) dx: usize,
    pub(crate) dy: usize,
    /// Huffman table arena indices.
    pub(crate) dc: usize,
    pub(crate) ac: usize,
}

/// The MCU structure of one scan.
#[derive(Clone, Debug)]
pub(crate) struct Geometry {
    pub(crate) slots: Vec<Slot>,
    pub(crate) mcus_w: usize,
    pub(crate) mcus_h: usize,
    interleaved: bool,
    /// Coefficient-plane width in blocks of each slot's component.
    plane_bw: Vec<usize>,
    /// Sampling factors of each slot's component.
    hv: Vec<(usize, usize)>,
}

impl Geometry {
    /// The layout of `scan` within `frame`.
    pub(crate) fn new(frame: &Frame, scan: &Scan) -> Self {
        let interleaved = scan.comps.len() > 1;
        let mut slots = Vec::new();
        for (scomp, sc) in scan.comps.iter().enumerate() {
            let c = frame.comps[sc.idx];
            let (h, v) = if interleaved {
                (c.h as usize, c.v as usize)
            } else {
                (1, 1)
            };
            for dy in 0..v {
                for dx in 0..h {
                    slots.push(Slot {
                        comp: sc.idx,
                        scomp,
                        dx,
                        dy,
                        dc: sc.dc,
                        ac: sc.ac,
                    });
                }
            }
        }
        let (mcus_w, mcus_h) = if interleaved {
            (frame.mcux, frame.mcuy)
        } else {
            frame.comp_blocks(scan.comps[0].idx)
        };
        let plane_bw = slots.iter().map(|s| frame.plane_bw(s.comp)).collect();
        let hv = slots
            .iter()
            .map(|s| {
                (
                    frame.comps[s.comp].h as usize,
                    frame.comps[s.comp].v as usize,
                )
            })
            .collect();
        Self {
            slots,
            mcus_w,
            mcus_h,
            interleaved,
            plane_bw,
            hv,
        }
    }

    /// MCUs in the scan.
    pub(crate) fn total(&self) -> usize {
        self.mcus_w * self.mcus_h
    }

    /// Plane index of block `slot` of MCU `mcu`.
    #[inline]
    pub(crate) fn block(&self, mcu: usize, slot: usize) -> usize {
        let (mx, my) = (mcu % self.mcus_w, mcu / self.mcus_w);
        let s = &self.slots[slot];
        let (bx, by) = if self.interleaved {
            let (h, v) = self.hv[slot];
            (mx * h + s.dx, my * v + s.dy)
        } else {
            (mx, my)
        };
        by * self.plane_bw[slot] + bx
    }

    /// The scan's block sequence number of plane block (`bx`, `by`) of the component of the
    /// slots `first..` (its first slot), or `None` when this scan does not cover that block.
    pub(crate) fn seq_of(&self, first: usize, bx: usize, by: usize) -> Option<usize> {
        let n = self.slots.len();
        if self.interleaved {
            let (h, v) = self.hv[first];
            let mcu = (by / v) * self.mcus_w + bx / h;
            let slot = first + (by % v) * h + bx % h;
            (by / v < self.mcus_h && bx / h < self.mcus_w).then_some(mcu * n + slot)
        } else {
            (bx < self.mcus_w && by < self.mcus_h).then_some(by * self.mcus_w + bx)
        }
    }
}

/// `STORE[k]`: where the `k`-th coefficient in zig-zag order is stored within a block.
/// Blocks are stored column-major (`S[u · 8 + v]` holds horizontal frequency `u`, vertical
/// frequency `v`): the inverse DCT then loads its first pass contiguously.
pub(crate) const STORE: [u8; 64] = {
    let mut t = [0u8; 64];
    let mut k = 0;
    while k < 64 {
        let nat = crate::tables::ZIGZAG[k];
        t[k] = (nat % 8) * 8 + nat / 8;
        k += 1;
    }
    t
};

/// Converts a natural-order (row-major) table to the block storage order.
pub(crate) fn to_store<T: Copy>(natural: &[T; 64]) -> [T; 64] {
    core::array::from_fn(|i| natural[(i % 8) * 8 + i / 8])
}

/// Quantised coefficients of every component, one plane of whole MCUs each, blocks in
/// [`STORE`] order.
#[derive(Clone, Debug)]
pub(crate) struct Coefs {
    pub(crate) planes: Vec<Vec<[i16; 64]>>,
    pub(crate) bw: Vec<usize>,
    pub(crate) bh: Vec<usize>,
}

impl Coefs {
    /// Zeroed planes for `frame`.
    pub(crate) fn new(frame: &Frame) -> Self {
        let n = frame.comps.len();
        let bw: Vec<usize> = (0..n).map(|c| frame.plane_bw(c)).collect();
        let bh: Vec<usize> = (0..n).map(|c| frame.plane_bh(c)).collect();
        let planes = (0..n).map(|c| vec![[0i16; 64]; bw[c] * bh[c]]).collect();
        Self { planes, bw, bh }
    }
}
