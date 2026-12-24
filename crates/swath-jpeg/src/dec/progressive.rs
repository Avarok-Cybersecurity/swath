//! Progressive Huffman decoding (T.81 G.1.2): spectral selection and successive approximation,
//! first and refinement scans for DC and AC, with end-of-band runs.
use super::bits::{extend, BitReader};
use super::block::{Corrupt, Status};
use super::err;
use super::geom::STORE;
use super::geom::{CoefPlane, Coefs, Geometry};
use super::huffman::Huff;
use super::parse::Scan;
use swath_core::Error;

/// Checks the scan parameters G.1.1.1.1 allows.
fn validate(scan: &Scan) -> Result<(), Error> {
    let (ss, se, ah, al) = (scan.ss, scan.se, scan.ah, scan.al);
    let ok = if ss == 0 {
        se == 0
    } else {
        scan.comps.len() == 1 && ss <= se && se <= 63
    };
    if !ok || al > 13 || (ah != 0 && ah != al + 1) {
        return Err(err(alloc::format!(
            "Invalid progressive parameters Ss={ss} Se={se} Ah={ah} Al={al}"
        )));
    }
    Ok(())
}

struct State<'a> {
    r: BitReader<'a>,
    preds: [i16; 4],
    eobrun: u32,
}

fn dc_first(
    st: &mut State<'_>,
    dc: &Huff,
    scomp: usize,
    al: u8,
    blk: &mut [i16; 64],
) -> Result<(), Corrupt> {
    let s = dc.decode(&mut st.r).ok_or(Corrupt)? as u32;
    if s > 15 {
        return Err(Corrupt);
    }
    let diff = extend(st.r.bits(s), s) as i16;
    st.preds[scomp] = st.preds[scomp].wrapping_add(diff);
    blk[0] = st.preds[scomp].wrapping_shl(al as u32);
    Ok(())
}

fn ac_first(
    st: &mut State<'_>,
    ac: &Huff,
    ss: u8,
    se: u8,
    al: u8,
    blk: &mut [i16; 64],
) -> Result<(), Corrupt> {
    if st.eobrun > 0 {
        st.eobrun -= 1;
        return Ok(());
    }
    let mut k = ss as usize;
    while k <= se as usize {
        let rs = ac.decode(&mut st.r).ok_or(Corrupt)? as u32;
        let (run, size) = (rs >> 4, rs & 15);
        if size == 0 {
            if run < 15 {
                st.eobrun = (1 << run) - 1 + st.r.bits(run);
                break;
            }
            k += 16;
            continue;
        }
        k += run as usize;
        let z = *STORE.get(k).ok_or(Corrupt)? as usize;
        blk[z] = (extend(st.r.bits(size), size) as i16).wrapping_shl(al as u32);
        k += 1;
    }
    Ok(())
}

fn refine_nonzero(r: &mut BitReader<'_>, c: &mut i16, p1: i16) {
    if r.bit() && (*c & p1) == 0 {
        *c = if *c >= 0 {
            c.wrapping_add(p1)
        } else {
            c.wrapping_sub(p1)
        };
    }
}

fn ac_refine(
    st: &mut State<'_>,
    ac: &Huff,
    ss: u8,
    se: u8,
    al: u8,
    blk: &mut [i16; 64],
) -> Result<(), Corrupt> {
    let p1: i16 = 1i16.wrapping_shl(al as u32);
    let (mut k, se) = (ss as usize, se as usize);
    if st.eobrun == 0 {
        while k <= se {
            let rs = ac.decode(&mut st.r).ok_or(Corrupt)? as u32;
            let (mut run, size) = ((rs >> 4) as i32, rs & 15);
            let mut val = 0i16;
            if size != 0 {
                val = if st.r.bit() { p1 } else { p1.wrapping_neg() };
            } else if run != 15 {
                st.eobrun = (1 << run) + st.r.bits(run as u32);
                break;
            }
            while k <= se {
                let c = &mut blk[STORE[k] as usize];
                if *c != 0 {
                    refine_nonzero(&mut st.r, c, p1);
                } else {
                    run -= 1;
                    if run < 0 {
                        break;
                    }
                }
                k += 1;
            }
            if val != 0 && k <= se {
                blk[STORE[k] as usize] = val;
            }
            k += 1;
        }
    }
    if st.eobrun > 0 {
        while k <= se {
            let c = &mut blk[STORE[k] as usize];
            if *c != 0 {
                refine_nonzero(&mut st.r, c, p1);
            }
            k += 1;
        }
        st.eobrun -= 1;
    }
    Ok(())
}

/// Decodes one progressive scan into `coefs`.
pub(crate) fn decode_scan(
    scan: &Scan,
    geo: &Geometry,
    huffs: &[Huff],
    coefs: &mut Coefs,
) -> Result<Status, Error> {
    validate(scan)?;
    let mut st = State {
        r: BitReader::new(&scan.seg.data, 0),
        preds: [0; 4],
        eobrun: 0,
    };
    let mut status = Status::default();
    let (restart, mut next_rst) = (scan.restart as usize, 0);
    for mcu in 0..geo.total() {
        if restart > 0 && mcu > 0 && mcu % restart == 0 {
            match scan.seg.rst.get(next_rst) {
                Some(&at) => st.r.seek(at),
                None => status.corrupt = true,
            }
            next_rst += 1;
            st.preds = [0; 4];
            st.eobrun = 0;
        }
        for (s, slot) in geo.slots.iter().enumerate() {
            let at = geo.block(mcu, s);
            let (Some(dc), Some(ac)) = (huffs.get(slot.dc), huffs.get(slot.ac)) else {
                return Ok(Status {
                    corrupt: true,
                    ..status
                });
            };
            // Never DC-only: refinement scans read the coefficients earlier scans stored.
            let CoefPlane::Full(plane) = &mut coefs.planes[slot.comp] else {
                continue;
            };
            let Some(blk) = plane.get_mut(at) else {
                continue;
            };
            let res = match (scan.ss, scan.ah) {
                (0, 0) => dc_first(&mut st, dc, slot.scomp, scan.al, blk),
                (0, _) => {
                    if st.r.bit() {
                        blk[0] |= 1i16.wrapping_shl(scan.al as u32);
                    }
                    Ok(())
                }
                (_, 0) => ac_first(&mut st, ac, scan.ss, scan.se, scan.al, blk),
                _ => ac_refine(&mut st, ac, scan.ss, scan.se, scan.al, blk),
            };
            if res.is_err() {
                return Ok(Status {
                    corrupt: true,
                    ..status
                });
            }
            if st.r.overrun() {
                return Ok(Status {
                    truncated: true,
                    ..status
                });
            }
        }
    }
    Ok(status)
}
