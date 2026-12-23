//! Sequential (baseline and extended) Huffman decoding: one block (T.81 F.2.2), and a whole
//! scan in order, restart intervals included (F.2.2.4 with RST positions from the destuffer).
use super::bits::{extend, BitReader};
use super::geom::STORE;
use super::geom::{Coefs, Geometry};
use super::huffman::{Huff, KIND_COEF, KIND_EOB, KIND_ZRL, LOOK, SIZE};
use super::parse::Scan;

/// The data could not be decoded: no such Huffman code, or a run past coefficient 63.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Corrupt;

/// What happened while decoding a scan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Status {
    /// The data ran out before the last MCU.
    pub(crate) truncated: bool,
    /// The data contained something undecodable (decoding stopped there).
    pub(crate) corrupt: bool,
}

impl Status {
    /// Combines two statuses.
    pub(crate) fn or(self, o: Status) -> Status {
        Status {
            truncated: self.truncated | o.truncated,
            corrupt: self.corrupt | o.corrupt,
        }
    }
}

/// Decodes one block into `blk` (which must be zero), updating the DC predictor.
#[inline]
pub(crate) fn decode_block(
    r: &mut BitReader<'_>,
    dc: &Huff,
    ac: &Huff,
    pred: &mut i16,
    blk: &mut [i16; 64],
) -> Result<(), Corrupt> {
    // Work on a local copy: nothing takes its address, so it lives in registers.
    let mut rd = *r;
    let res = block_inner(&mut rd, dc, ac, pred, blk);
    *r = rd;
    res
}

#[inline(always)]
fn block_inner(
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
    let diff = extend(r.bits(s), s);
    *pred = pred.wrapping_add(diff as i16);
    blk[0] = *pred;
    let mut k = 1usize;
    while k < 64 {
        r.refill();
        let e = ac.ac[r.peek(LOOK) as usize & (SIZE - 1)];
        let kind = (e >> 9) & 3;
        if kind == KIND_COEF {
            r.consume(e & 31);
            k += ((e >> 5) & 15) as usize;
            if k > 63 {
                return Err(Corrupt);
            }
            blk[STORE[k] as usize & 63] = (e >> 16) as i16;
            k += 1;
            continue;
        }
        if kind == KIND_EOB {
            r.consume(e & 31);
            break;
        }
        if kind == KIND_ZRL {
            r.consume(e & 31);
            k += 16;
            continue;
        }
        let rs = ac.decode(r).ok_or(Corrupt)? as u32;
        let (run, size) = ((rs >> 4) as usize, rs & 15);
        if size == 0 {
            if run == 15 {
                k += 16;
                continue;
            }
            break;
        }
        k += run;
        if k > 63 {
            return Err(Corrupt);
        }
        blk[STORE[k] as usize & 63] = extend(r.bits(size), size) as i16;
        k += 1;
    }
    Ok(())
}

/// Decodes a sequential scan in order into `coefs`.
pub(crate) fn decode_scan(
    scan: &Scan,
    geo: &Geometry,
    huffs: &[Huff],
    coefs: &mut Coefs,
) -> Status {
    let mut r = BitReader::new(&scan.seg.data, 0);
    let mut preds = [0i16; 4];
    let mut status = Status::default();
    let restart = scan.restart as usize;
    let mut next_rst = 0;
    for mcu in 0..geo.total() {
        if restart > 0 && mcu > 0 && mcu % restart == 0 {
            match scan.seg.rst.get(next_rst) {
                Some(&at) => r.seek(at),
                None => status.corrupt = true,
            }
            next_rst += 1;
            preds = [0; 4];
        }
        for (s, slot) in geo.slots.iter().enumerate() {
            let at = geo.block(mcu, s);
            let (Some(dc), Some(ac)) = (huffs.get(slot.dc), huffs.get(slot.ac)) else {
                status.corrupt = true;
                return status;
            };
            let Some(blk) = coefs.planes[slot.comp].get_mut(at) else {
                continue;
            };
            if decode_block(&mut r, dc, ac, &mut preds[slot.scomp], blk).is_err() {
                status.corrupt = true;
                return status;
            }
            if r.overrun() {
                status.truncated = true;
                return status;
            }
        }
    }
    status
}
