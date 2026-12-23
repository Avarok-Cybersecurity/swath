//! DHT and DQT segments (T.81 B.2.4.1, B.2.4.2) into the table state current at each scan.
use alloc::vec::Vec;

use super::err;
use super::huffman::Huff;
use crate::tables::{AC_CHROMA, AC_LUMA, DC_CHROMA, DC_LUMA, ZIGZAG};
use swath_core::Error;

/// Table state during the marker walk. Huffman tables live in an arena so that each scan can
/// refer to the tables that were current when it started.
#[derive(Debug, Default)]
pub(crate) struct Tables {
    pub(crate) huffs: Vec<Huff>,
    pub(crate) dc: [Option<usize>; 4],
    pub(crate) ac: [Option<usize>; 4],
    /// Quantisation tables in natural order.
    pub(crate) quant: [Option<[u16; 64]>; 4],
}

/// Reads every table of a DHT payload.
pub(crate) fn read_dht(mut p: &[u8], t: &mut Tables) -> Result<(), Error> {
    let bad = || err("Bogus DHT index or length");
    while let Some((&tc_th, rest)) = p.split_first() {
        let (class, id) = (tc_th >> 4, (tc_th & 15) as usize);
        if class > 1 || id > 3 {
            return Err(bad());
        }
        let counts: [u8; 16] = rest
            .get(..16)
            .ok_or_else(bad)?
            .try_into()
            .map_err(|_| bad())?;
        let n: usize = counts.iter().map(|&c| c as usize).sum();
        let vals = rest.get(16..16 + n).ok_or_else(bad)?;
        t.huffs.push(Huff::new(&counts, vals)?);
        let slot = if class == 0 {
            &mut t.dc[id]
        } else {
            &mut t.ac[id]
        };
        *slot = Some(t.huffs.len() - 1);
        p = &rest[16 + n..];
    }
    Ok(())
}

/// Reads every table of a DQT payload (8- or 16-bit entries, zig-zag order).
pub(crate) fn read_dqt(mut p: &[u8], t: &mut Tables) -> Result<(), Error> {
    let bad = || err("Bogus DQT index or length");
    while let Some((&pq_tq, rest)) = p.split_first() {
        let (wide, id) = (pq_tq >> 4, (pq_tq & 15) as usize);
        if wide > 1 || id > 3 {
            return Err(bad());
        }
        let size = if wide == 1 { 128 } else { 64 };
        let body = rest.get(..size).ok_or_else(bad)?;
        let mut q = [0u16; 64];
        for (k, &nat) in ZIGZAG.iter().enumerate() {
            q[nat as usize] = if wide == 1 {
                u16::from_be_bytes([body[2 * k], body[2 * k + 1]])
            } else {
                body[k] as u16
            };
        }
        t.quant[id] = Some(q);
        p = &rest[size..];
    }
    Ok(())
}

/// The Annex K table assumed when a scan names an undefined Huffman
/// table (motion-JPEG frames omit DHT): luminance for selector 0, chrominance otherwise.
pub(crate) fn std_table(t: &mut Tables, ac: bool, id: usize) -> Result<usize, Error> {
    let spec = match (ac, id) {
        (false, 0) => DC_LUMA,
        (false, _) => DC_CHROMA,
        (true, 0) => AC_LUMA,
        (true, _) => AC_CHROMA,
    };
    t.huffs.push(Huff::new(&spec.bits, spec.vals)?);
    let idx = t.huffs.len() - 1;
    if ac {
        t.ac[id] = Some(idx);
    } else {
        t.dc[id] = Some(idx);
    }
    Ok(idx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dqt_reads_8_and_16_bit_tables_into_natural_order() {
        let mut p = alloc::vec![0x01];
        p.extend((0..64u8).map(|k| k + 1));
        p.push(0x12);
        p.extend((0..64u16).flat_map(|k| (1000 + k).to_be_bytes()));
        let mut t = Tables::default();
        read_dqt(&p, &mut t).unwrap();
        let (q1, q2) = (t.quant[1].unwrap(), t.quant[2].unwrap());
        assert_eq!((q1[0], q1[1], q1[8], q1[63]), (1, 2, 3, 64));
        assert_eq!((q2[0], q2[8], q2[63]), (1000, 1002, 1063));
        assert!(read_dqt(&[0x05], &mut t).is_err());
        assert!(read_dqt(&[0x00, 1, 2], &mut t).is_err());
    }

    #[test]
    fn dht_reads_several_tables_and_rejects_bad_classes() {
        let mut p = alloc::vec![0x00];
        p.extend_from_slice(&DC_LUMA.bits);
        p.extend_from_slice(DC_LUMA.vals);
        p.push(0x11);
        p.extend_from_slice(&AC_CHROMA.bits);
        p.extend_from_slice(AC_CHROMA.vals);
        let mut t = Tables::default();
        read_dht(&p, &mut t).unwrap();
        assert_eq!((t.dc[0], t.ac[1], t.huffs.len()), (Some(0), Some(1), 2));
        assert!(read_dht(&[0x20], &mut t).is_err());
        assert!(read_dht(&[0x00, 1], &mut t).is_err());
        assert_eq!(std_table(&mut t, true, 0), Ok(2));
    }
}
