//! Frame geometry: components, sampling factors and the MCU grid (T.81 A.1, A.2).
use alloc::vec::Vec;

/// One frame component.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Comp {
    /// Horizontal sampling factor.
    pub(crate) h: usize,
    /// Vertical sampling factor.
    pub(crate) v: usize,
    /// Table set: 0 = luminance (quantiser 0, Huffman 0), 1 = chrominance.
    pub(crate) table: usize,
}

/// The frame layout. Blocks are stored MCU by MCU, each MCU holding every component's
/// `h × v` blocks in order — exactly the order the scan codes them.
#[derive(Clone, Debug)]
pub(crate) struct Frame {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) comps: Vec<Comp>,
    pub(crate) hmax: usize,
    pub(crate) vmax: usize,
    /// MCUs per MCU row.
    pub(crate) mcux: usize,
    /// MCU rows.
    pub(crate) mcuy: usize,
    /// Blocks in one MCU.
    pub(crate) per_mcu: usize,
}

impl Frame {
    /// Grey (`bands == 1`, one non-interleaved component) or YCbCr with 4:2:0 or 4:4:4.
    pub(crate) fn new(width: usize, height: usize, colour: bool, chroma_420: bool) -> Self {
        let comps: Vec<Comp> = if !colour {
            alloc::vec![Comp {
                h: 1,
                v: 1,
                table: 0
            }]
        } else {
            let f = if chroma_420 { 2 } else { 1 };
            alloc::vec![
                Comp {
                    h: f,
                    v: f,
                    table: 0
                },
                Comp {
                    h: 1,
                    v: 1,
                    table: 1
                },
                Comp {
                    h: 1,
                    v: 1,
                    table: 1
                },
            ]
        };
        let hmax = comps.iter().map(|c| c.h).max().unwrap_or(1);
        let vmax = comps.iter().map(|c| c.v).max().unwrap_or(1);
        let per_mcu = comps.iter().map(|c| c.h * c.v).sum();
        Self {
            width,
            height,
            mcux: width.div_ceil(8 * hmax),
            mcuy: height.div_ceil(8 * vmax),
            comps,
            hmax,
            vmax,
            per_mcu,
        }
    }

    /// Total MCUs.
    pub(crate) fn mcus(&self) -> usize {
        self.mcux * self.mcuy
    }

    /// For each block position within an MCU, the component it belongs to.
    pub(crate) fn block_comps(&self) -> Vec<usize> {
        self.comps
            .iter()
            .enumerate()
            .flat_map(|(i, c)| core::iter::repeat_n(i, c.h * c.v))
            .collect()
    }

    /// Index within an MCU of each component's last block (its DC predictor source).
    pub(crate) fn last_block_of(&self, comp: usize) -> usize {
        self.comps[..=comp].iter().map(|c| c.h * c.v).sum::<usize>() - 1
    }
}
