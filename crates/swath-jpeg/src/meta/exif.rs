//! The few EXIF IFD0 fields the loader needs (EXIF 2.3 §4.6.4 over a TIFF 6.0 structure):
//! Orientation (0x0112), XResolution (0x011A), YResolution (0x011B), ResolutionUnit (0x0128).
//! Both byte orders. Anything malformed is skipped, never an error.

/// Fields read from IFD0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Ifd0 {
    /// Orientation 1..=8.
    pub(crate) orientation: Option<u8>,
    /// XResolution and YResolution, in units of `unit`.
    pub(crate) res: Option<(f64, f64)>,
    /// ResolutionUnit: 2 = inch (the TIFF default), 3 = centimetre.
    pub(crate) unit: u16,
}

struct Tiff<'a> {
    d: &'a [u8],
    big: bool,
}

impl Tiff<'_> {
    fn u16(&self, at: usize) -> Option<u16> {
        let b: [u8; 2] = self.d.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.big {
            u16::from_be_bytes(b)
        } else {
            u16::from_le_bytes(b)
        })
    }

    fn u32(&self, at: usize) -> Option<u32> {
        let b: [u8; 4] = self.d.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if self.big {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        })
    }

    fn rational(&self, at: usize) -> Option<f64> {
        let (n, d) = (self.u32(at)?, self.u32(at.checked_add(4)?)?);
        (d != 0).then_some(n as f64 / d as f64)
    }
}

/// Reads IFD0 of a TIFF structure (the EXIF block after `Exif\0\0`).
pub(crate) fn ifd0(d: &[u8]) -> Ifd0 {
    let mut out = Ifd0 {
        unit: 2,
        ..Ifd0::default()
    };
    let big = match d.get(..2) {
        Some(b"MM") => true,
        Some(b"II") => false,
        _ => return out,
    };
    let t = Tiff { d, big };
    if t.u16(2) != Some(42) {
        return out;
    }
    let Some(ifd) = t.u32(4).map(|o| o as usize) else {
        return out;
    };
    let Some(n) = t.u16(ifd) else { return out };
    let (mut xres, mut yres) = (None, None);
    for i in 0..n as usize {
        let e = ifd + 2 + 12 * i;
        let (Some(tag), Some(kind)) = (t.u16(e), t.u16(e + 2)) else {
            break;
        };
        let value = e + 8;
        match (tag, kind) {
            (0x0112, 3) => {
                out.orientation = t
                    .u16(value)
                    .filter(|o| (1..=8).contains(o))
                    .map(|o| o as u8);
            }
            (0x011A, 5) => xres = t.u32(value).and_then(|o| t.rational(o as usize)),
            (0x011B, 5) => yres = t.u32(value).and_then(|o| t.rational(o as usize)),
            (0x0128, 3) => out.unit = t.u16(value).unwrap_or(2),
            _ => {}
        }
    }
    if let (Some(x), Some(y)) = (xres, yres) {
        out.res = Some((x, y)).filter(|&(x, y)| x > 0.0 && y > 0.0);
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use alloc::vec::Vec;

    /// A minimal TIFF with Orientation and resolution entries, in either byte order.
    pub(crate) fn tiff(big: bool, orientation: u16, res: (u32, u32), unit: u16) -> Vec<u8> {
        let w16 = |v: u16| {
            if big {
                v.to_be_bytes()
            } else {
                v.to_le_bytes()
            }
        };
        let w32 = |v: u32| {
            if big {
                v.to_be_bytes()
            } else {
                v.to_le_bytes()
            }
        };
        let mut d = Vec::new();
        d.extend_from_slice(if big { b"MM" } else { b"II" });
        d.extend_from_slice(&w16(42));
        d.extend_from_slice(&w32(8));
        d.extend_from_slice(&w16(4));
        let data_at = 8 + 2 + 4 * 12 + 4;
        let entry = |d: &mut Vec<u8>, tag: u16, kind: u16, val: [u8; 4]| {
            d.extend_from_slice(&w16(tag));
            d.extend_from_slice(&w16(kind));
            d.extend_from_slice(&w32(1));
            d.extend_from_slice(&val);
        };
        let short = |v: u16| {
            let b = w16(v);
            [b[0], b[1], 0, 0]
        };
        entry(&mut d, 0x0112, 3, short(orientation));
        entry(&mut d, 0x011A, 5, w32(data_at as u32));
        entry(&mut d, 0x011B, 5, w32(data_at as u32 + 8));
        entry(&mut d, 0x0128, 3, short(unit));
        d.extend_from_slice(&w32(0));
        for v in [res.0, res.1] {
            d.extend_from_slice(&w32(v));
            d.extend_from_slice(&w32(1));
        }
        d
    }

    #[test]
    fn reads_both_byte_orders() {
        for big in [false, true] {
            let f = ifd0(&tiff(big, 6, (300, 150), 2));
            assert_eq!(f.orientation, Some(6));
            assert_eq!(f.res, Some((300.0, 150.0)));
            assert_eq!(f.unit, 2);
        }
    }

    #[test]
    fn ignores_invalid_values_and_garbage() {
        assert_eq!(ifd0(&tiff(false, 9, (0, 0), 3)).orientation, None);
        assert_eq!(ifd0(&tiff(false, 9, (0, 0), 3)).res, None);
        assert_eq!(
            ifd0(b"XX*\0"),
            Ifd0 {
                unit: 2,
                ..Ifd0::default()
            }
        );
        let mut cut = tiff(true, 3, (1, 1), 2);
        cut.truncate(20);
        assert_eq!(ifd0(&cut).res, None);
    }
}
