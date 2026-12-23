//! The few EXIF fields loaders turn into image metadata: orientation and resolution (EXIF 2.3,
//! TIFF 6.0 IFD0 tags 0x0112, 0x011A, 0x011B, 0x0128).
//!
//! Measured on the reference library: a resolution in EXIF overrides the container's (a PNG
//! with `pHYs` 3 px/mm and EXIF 25.4 dpi loads as 1 px/mm).

/// What IFD0 says. `None` where a tag is absent or malformed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExifFields {
    /// Orientation 1..=8.
    pub orientation: Option<u8>,
    /// Horizontal and vertical resolution in pixels per millimetre.
    pub resolution: Option<(f64, f64)>,
}

/// Strips an `Exif\0\0` prefix, so that the block starts at the TIFF header.
pub fn strip_exif_prefix(block: &[u8]) -> &[u8] {
    block.strip_prefix(b"Exif\0\0").unwrap_or(block)
}

struct Tiff<'a> {
    data: &'a [u8],
    little: bool,
}

impl Tiff<'_> {
    fn u16_at(&self, at: usize) -> Option<u16> {
        let b: [u8; 2] = self.data.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    }

    fn u32_at(&self, at: usize) -> Option<u32> {
        let b: [u8; 4] = self.data.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if self.little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    }

    fn rational_at(&self, at: usize) -> Option<f64> {
        let num = self.u32_at(at)?;
        let den = self.u32_at(at.checked_add(4)?)?;
        (den != 0 && num != 0).then(|| f64::from(num) / f64::from(den))
    }
}

const SHORT: u16 = 3;
const RATIONAL: u16 = 5;

/// Reads orientation and resolution from a TIFF-structured EXIF block. Never panics.
pub fn parse(block: &[u8]) -> ExifFields {
    let mut out = ExifFields {
        orientation: None,
        resolution: None,
    };
    let data = strip_exif_prefix(block);
    let little = match data.get(0..4) {
        Some(b"II*\0") => true,
        Some(b"MM\0*") => false,
        _ => return out,
    };
    let tiff = Tiff { data, little };
    let Some(ifd) = tiff.u32_at(4).map(|v| v as usize) else {
        return out;
    };
    let Some(count) = tiff.u16_at(ifd) else {
        return out;
    };
    let (mut xres, mut yres, mut unit) = (None, None, 2u16);
    for i in 0..usize::from(count) {
        let Some(entry) = ifd.checked_add(2 + 12 * i) else {
            break;
        };
        let (Some(tag), Some(kind)) = (tiff.u16_at(entry), tiff.u16_at(entry + 2)) else {
            break;
        };
        let value_at = entry + 8;
        match (tag, kind) {
            (0x0112, SHORT) => {
                out.orientation = tiff
                    .u16_at(value_at)
                    .filter(|v| (1..=8).contains(v))
                    .map(|v| v as u8);
            }
            (0x011A | 0x011B, RATIONAL) => {
                let r = tiff
                    .u32_at(value_at)
                    .and_then(|off| tiff.rational_at(off as usize));
                if tag == 0x011A {
                    xres = r
                } else {
                    yres = r
                }
            }
            (0x0128, SHORT) => unit = tiff.u16_at(value_at).unwrap_or(2),
            _ => {}
        }
    }
    let per_mm = match unit {
        2 => Some(25.4),
        3 => Some(10.0),
        _ => None,
    };
    if let (Some(x), Some(y), Some(div)) = (xres, yres, per_mm) {
        out.resolution = Some((x / div, y / div));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(little: bool, entries: &[(u16, u16, u32)], tail: &[u8]) -> Vec<u8> {
        let w16 = |v: u16| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let w32 = |v: u32| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let mut out = if little {
            b"II*\0".to_vec()
        } else {
            b"MM\0*".to_vec()
        };
        out.extend(w32(8));
        out.extend(w16(entries.len() as u16));
        for &(tag, kind, value) in entries {
            out.extend(w16(tag));
            out.extend(w16(kind));
            out.extend(w32(1));
            if kind == SHORT {
                out.extend(w16(value as u16));
                out.extend([0, 0]);
            } else {
                out.extend(w32(value));
            }
        }
        out.extend(w32(0));
        out.extend(tail);
        out
    }

    #[test]
    fn reads_orientation_and_dpi_both_byte_orders() {
        for little in [true, false] {
            let at = 8 + 2 + 4 * 12 + 4;
            let w32 = |v: u32| {
                if little {
                    v.to_le_bytes()
                } else {
                    v.to_be_bytes()
                }
            };
            let tail: Vec<u8> = [w32(300), w32(1), w32(150), w32(1)].concat();
            let b = block(
                little,
                &[
                    (0x0112, SHORT, 6),
                    (0x011A, RATIONAL, at),
                    (0x011B, RATIONAL, at + 8),
                    (0x0128, SHORT, 2),
                ],
                &tail,
            );
            let f = parse(&b);
            assert_eq!(f.orientation, Some(6));
            let (x, y) = f.resolution.unwrap();
            assert!((x - 300.0 / 25.4).abs() < 1e-9 && (y - 150.0 / 25.4).abs() < 1e-9);
        }
    }

    #[test]
    fn rejects_bad_orientation_and_garbage() {
        assert_eq!(
            parse(&block(true, &[(0x0112, SHORT, 9)], &[])).orientation,
            None
        );
        assert_eq!(
            parse(b"nonsense"),
            ExifFields {
                orientation: None,
                resolution: None
            }
        );
        let mut prefixed = b"Exif\0\0".to_vec();
        prefixed.extend(block(false, &[(0x0112, SHORT, 3)], &[]));
        assert_eq!(parse(&prefixed).orientation, Some(3));
    }
}
