//! The marker walk (T.81 B.1–B.2): tables, frame, scans and application segments.
//! Junk bytes before a marker and 0xFF fill bytes are skipped, as the vips binary does (black box),
//! and counted as a warning.
use alloc::vec::Vec;

use super::err;
use super::frame::Frame;
use super::huffman::Huff;
use super::segment::{destuff_par, Segment};
use super::tables_in::{read_dht, read_dqt, std_table, Tables};
use crate::meta::Collector;
use crate::tables as t;
use swath_core::{Error, Executor};

/// One component of a scan: frame component index and table arena indices.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ScanComp {
    pub(crate) idx: usize,
    pub(crate) dc: usize,
    pub(crate) ac: usize,
}

/// A scan header with its destuffed data.
#[derive(Clone, Debug)]
pub(crate) struct Scan {
    pub(crate) comps: Vec<ScanComp>,
    pub(crate) ss: u8,
    pub(crate) se: u8,
    pub(crate) ah: u8,
    pub(crate) al: u8,
    pub(crate) restart: u16,
    pub(crate) seg: Segment,
}

/// Everything the marker walk found.
#[derive(Debug)]
pub(crate) struct Parsed {
    pub(crate) frame: Frame,
    pub(crate) huffs: Vec<Huff>,
    /// Quantisation table of each frame component, latched at its first scan.
    pub(crate) quant: Vec<Option<[u16; 64]>>,
    pub(crate) scans: Vec<Scan>,
    pub(crate) meta: Collector,
    /// Bytes that were not markers where a marker was expected.
    pub(crate) junk: bool,
    /// The data ended before EOI.
    pub(crate) truncated: bool,
    /// A restart interval was defined before the first scan.
    pub(crate) restart: u16,
}

fn be16(d: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_be_bytes([*d.get(at)?, *d.get(at + 1)?]) as usize)
}

/// Walks the markers. With `header_only` it stops at the first SOS without reading scan data.
/// Long scans are destuffed on `exec`'s workers.
pub(crate) fn parse<E: Executor + ?Sized>(
    d: &[u8],
    header_only: bool,
    exec: &E,
) -> Result<Parsed, Error> {
    if d.get(..2) != Some(&[0xFF, t::SOI][..]) {
        let (a, b) = (
            d.first().copied().unwrap_or(0),
            d.get(1).copied().unwrap_or(0),
        );
        return Err(err(alloc::format!(
            "Not a JPEG file: starts with 0x{a:02x} 0x{b:02x}"
        )));
    }
    let (mut frame, mut tables, mut meta) =
        (None::<Frame>, Tables::default(), Collector::default());
    let (mut scans, mut quant, mut restart, mut junk) = (Vec::new(), Vec::new(), 0u16, false);
    let mut first_restart = None;
    let mut pos = 2;
    let truncated = loop {
        let start = pos;
        while d.get(pos).is_some_and(|&b| b != 0xFF) {
            pos += 1;
        }
        junk |= pos != start;
        while d.get(pos + 1) == Some(&0xFF) {
            pos += 1;
        }
        let Some(&marker) = d.get(pos + 1) else {
            break true;
        };
        pos += 2;
        match marker {
            t::EOI => break false,
            0x01 | t::SOI | t::RST0..=0xD7 => continue,
            _ => {}
        }
        let Some(len) = be16(d, pos).filter(|&l| l >= 2) else {
            if pos + 2 > d.len() {
                break true;
            }
            return Err(err("Bogus marker length"));
        };
        let Some(p) = d.get(pos + 2..pos + len) else {
            break true;
        };
        pos += len;
        match marker {
            t::SOF0 | t::SOF1 | t::SOF2 => {
                if frame.is_some() {
                    return Err(err("Invalid JPEG file structure: two SOF markers"));
                }
                frame = Some(Frame::parse(p, marker == t::SOF2)?);
            }
            t::SOF3 | 0xC5..=0xC7 => {
                return Err(err(alloc::format!(
                    "Unsupported JPEG process: SOF type 0x{marker:02x} (lossless or hierarchical)"
                )))
            }
            0xC9..=0xCB | 0xCD..=0xCF | t::DAC => {
                return Err(err("Unsupported JPEG process: arithmetic coding"))
            }
            t::DHT => read_dht(p, &mut tables)?,
            t::DQT => read_dqt(p, &mut tables)?,
            t::DRI => restart = be16(p, 0).ok_or_else(|| err("Bogus marker length"))? as u16,
            0xE0..=0xEF => meta.segment(marker, p),
            t::SOS => {
                let f = frame
                    .as_ref()
                    .ok_or_else(|| err("Invalid JPEG file structure: SOS before SOF"))?;
                quant.resize(f.comps.len(), None);
                let scan = read_sos(p, f, &mut tables, &mut quant, restart)?;
                first_restart.get_or_insert(restart);
                if header_only {
                    scans.push(scan);
                    break false;
                }
                let (seg, end) = destuff_par(exec, d, pos);
                scans.push(Scan { seg, ..scan });
                match end {
                    Some(e) => pos = e,
                    None => break true,
                }
            }
            _ => {}
        }
    };
    let frame = frame.ok_or_else(|| err("Premature end of JPEG file: no frame header"))?;
    if scans.is_empty() {
        return Err(err("Premature end of JPEG file: no scan"));
    }
    quant.resize(frame.comps.len(), None);
    for (c, q) in quant.iter_mut().enumerate() {
        if q.is_none() {
            *q = tables.quant[frame.comps[c].tq as usize];
        }
    }
    let restart = first_restart.unwrap_or(restart);
    Ok(Parsed {
        frame,
        huffs: tables.huffs,
        quant,
        scans,
        meta,
        junk,
        truncated,
        restart,
    })
}

fn read_sos(
    p: &[u8],
    f: &Frame,
    tables: &mut Tables,
    quant: &mut [Option<[u16; 64]>],
    restart: u16,
) -> Result<Scan, Error> {
    let bad = || err("Bogus marker length");
    let n = *p.first().ok_or_else(bad)? as usize;
    if !(1..=4).contains(&n) || p.len() < 4 + 2 * n {
        return Err(bad());
    }
    let (ss, se, a) = (p[1 + 2 * n], p[2 + 2 * n], p[3 + 2 * n]);
    let (ah, al) = (a >> 4, a & 15);
    let mut comps = Vec::with_capacity(n);
    for i in 0..n {
        let (id, sel) = (p[1 + 2 * i], p[2 + 2 * i]);
        let idx = f
            .comps
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| err("Invalid component ID in SOS"))?;
        if comps.iter().any(|c: &ScanComp| c.idx == idx) {
            return Err(err("Invalid component ID in SOS"));
        }
        let (td, ta) = ((sel >> 4) as usize & 3, (sel & 15) as usize & 3);
        let dc = match tables.dc[td] {
            Some(i) => i,
            None => std_table(tables, false, td)?,
        };
        let ac = match tables.ac[ta] {
            Some(i) => i,
            None => std_table(tables, true, ta)?,
        };
        if quant[idx].is_none() {
            let q = tables.quant[f.comps[idx].tq as usize];
            quant[idx] = Some(q.ok_or_else(|| err("Quantization table not defined"))?);
        }
        comps.push(ScanComp { idx, dc, ac });
    }
    let blocks: usize = comps
        .iter()
        .map(|c| f.comps[c.idx].h as usize * f.comps[c.idx].v as usize)
        .sum();
    if n > 1 && blocks > 10 {
        return Err(err("Sampling factors too large for interleaved scan"));
    }
    Ok(Scan {
        comps,
        ss,
        se,
        ah,
        al,
        restart,
        seg: Segment::default(),
    })
}
