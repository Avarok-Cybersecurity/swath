//! The frame header (T.81 B.2.2) and the block geometry derived from it (A.2).
use alloc::vec::Vec;

use super::err;
use swath_core::Error;

/// One image component of the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Component {
    /// Component identifier `C_i`.
    pub id: u8,
    /// Horizontal sampling factor 1..=4.
    pub h: u8,
    /// Vertical sampling factor 1..=4.
    pub v: u8,
    /// Quantisation table selector 0..=3.
    pub(crate) tq: u8,
}

/// A parsed SOF segment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) progressive: bool,
    pub(crate) comps: Vec<Component>,
    pub(crate) hmax: u8,
    pub(crate) vmax: u8,
    /// MCUs across and down for an interleaved scan.
    pub(crate) mcux: usize,
    pub(crate) mcuy: usize,
}

impl Frame {
    /// Parses the payload of SOF0/1/2 (after the length field).
    pub(crate) fn parse(p: &[u8], progressive: bool) -> Result<Self, Error> {
        let (&precision, rest) = p.split_first().ok_or_else(|| err("bogus marker length"))?;
        if precision != 8 {
            return Err(err(alloc::format!(
                "unsupported JPEG data precision {precision}"
            )));
        }
        let field = |i: usize| {
            rest.get(i)
                .copied()
                .ok_or_else(|| err("bogus marker length"))
        };
        let height = u16::from_be_bytes([field(0)?, field(1)?]) as u32;
        let width = u16::from_be_bytes([field(2)?, field(3)?]) as u32;
        let n = field(4)? as usize;
        if height == 0 || width == 0 {
            return Err(err("empty JPEG image (DNL not supported)"));
        }
        if !matches!(n, 1 | 3 | 4) {
            return Err(err(alloc::format!("unsupported number of components {n}")));
        }
        let mut comps = Vec::with_capacity(n);
        for i in 0..n {
            let base = 5 + 3 * i;
            let (id, hv, tq) = (field(base)?, field(base + 1)?, field(base + 2)?);
            let (h, v) = (hv >> 4, hv & 15);
            if !(1..=4).contains(&h) || !(1..=4).contains(&v) || tq > 3 {
                return Err(err("bogus sampling factors"));
            }
            comps.push(Component { id, h, v, tq });
        }
        let hmax = comps.iter().map(|c| c.h).max().unwrap_or(1);
        let vmax = comps.iter().map(|c| c.v).max().unwrap_or(1);
        if comps.iter().any(|c| hmax % c.h != 0 || vmax % c.v != 0) {
            return Err(err("unsupported (fractional) sampling factors"));
        }
        let mcux = (width as usize).div_ceil(8 * hmax as usize);
        let mcuy = (height as usize).div_ceil(8 * vmax as usize);
        Ok(Self {
            width,
            height,
            progressive,
            comps,
            hmax,
            vmax,
            mcux,
            mcuy,
        })
    }

    /// Blocks across component `c`'s coefficient plane (padded to whole MCUs).
    pub(crate) fn plane_bw(&self, c: usize) -> usize {
        self.mcux * self.comps[c].h as usize
    }

    /// Blocks down component `c`'s coefficient plane (padded to whole MCUs).
    pub(crate) fn plane_bh(&self, c: usize) -> usize {
        self.mcuy * self.comps[c].v as usize
    }

    /// Component `c`'s size in samples at `1/denom` scale, rounded up (A.1.1).
    pub(crate) fn comp_size(&self, c: usize, denom: u32) -> (usize, usize) {
        let comp = self.comps[c];
        let w = (self.width as u64 * comp.h as u64).div_ceil(self.hmax as u64 * denom as u64);
        let h = (self.height as u64 * comp.v as u64).div_ceil(self.vmax as u64 * denom as u64);
        (w as usize, h as usize)
    }

    /// Blocks covered by a non-interleaved scan of component `c` (A.2.2).
    pub(crate) fn comp_blocks(&self, c: usize) -> (usize, usize) {
        let (w, h) = self.comp_size(c, 1);
        (w.div_ceil(8), h.div_ceil(8))
    }

    /// The `jpeg-chroma-subsample` string as libvips 8.19 reports it (black box, sampling
    /// bytes patched into a SOF): `4:4:4` when every component has the same sampling factors,
    /// `4:2:0` for any subsampling at all (2×1, 1×2, 4×1, 4×4 + 2×2 all read `4:2:0`).
    pub(crate) fn subsample_name(&self) -> &'static str {
        let first = (self.comps[0].h, self.comps[0].v);
        if self.comps.iter().all(|c| (c.h, c.v) == first) {
            "4:4:4"
        } else {
            "4:2:0"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sof(w: u16, h: u16, comps: &[(u8, u8, u8)]) -> Vec<u8> {
        let mut p = alloc::vec![8];
        p.extend_from_slice(&h.to_be_bytes());
        p.extend_from_slice(&w.to_be_bytes());
        p.push(comps.len() as u8);
        for &(id, hv, tq) in comps {
            p.extend_from_slice(&[id, hv, tq]);
        }
        p
    }

    #[test]
    fn geometry_of_a_420_frame() {
        let f = Frame::parse(
            &sof(1001, 667, &[(1, 0x22, 0), (2, 0x11, 1), (3, 0x11, 1)]),
            false,
        )
        .unwrap();
        assert_eq!((f.mcux, f.mcuy, f.hmax, f.vmax), (63, 42, 2, 2));
        assert_eq!((f.plane_bw(0), f.plane_bh(0), f.plane_bw(1)), (126, 84, 63));
        assert_eq!(f.comp_size(1, 1), (501, 334));
        assert_eq!(f.comp_size(0, 8), (126, 84));
        assert_eq!(f.comp_blocks(1), (63, 42));
        assert_eq!(f.subsample_name(), "4:2:0");
        let f422 = Frame::parse(
            &sof(64, 64, &[(1, 0x21, 0), (2, 0x11, 1), (3, 0x11, 1)]),
            false,
        )
        .unwrap();
        assert_eq!(f422.subsample_name(), "4:2:0");
        let f444 = Frame::parse(
            &sof(64, 64, &[(1, 0x22, 0), (2, 0x22, 1), (3, 0x22, 1)]),
            false,
        )
        .unwrap();
        assert_eq!(f444.subsample_name(), "4:4:4");
    }

    #[test]
    fn rejects_what_baseline_and_progressive_do_not_cover() {
        let mut twelve = sof(8, 8, &[(1, 0x11, 0)]);
        twelve[0] = 12;
        assert!(Frame::parse(&twelve, false)
            .unwrap_err()
            .message
            .contains("precision 12"));
        assert!(Frame::parse(&sof(0, 8, &[(1, 0x11, 0)]), false).is_err());
        assert!(Frame::parse(&sof(8, 8, &[(1, 0x11, 0), (2, 0x11, 0)]), false).is_err());
        assert!(Frame::parse(&sof(8, 8, &[(1, 0x51, 0)]), false).is_err());
        assert!(Frame::parse(
            &sof(8, 8, &[(1, 0x31, 0), (2, 0x21, 0), (3, 0x11, 0)]),
            false
        )
        .is_err());
        assert!(Frame::parse(&sof(8, 8, &[(1, 0x11, 0)])[..5], false).is_err());
    }
}
