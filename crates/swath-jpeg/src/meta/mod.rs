//! Application segments: JFIF APP0 (density), APP1 EXIF and XMP, APP2 ICC_PROFILE chunks,
//! APP14 Adobe (colour transform). Collected while the markers are walked, resolved once.
//!
//! Resolution, measured on libvips 8.19 (black box, docs/spec/05-codecs.md for the units):
//! EXIF X/YResolution wins; else JFIF density in dpi (unit 1) or dots per cm (unit 2); JFIF unit 0
//! keeps 72 dpi horizontally and scales the vertical by the aspect ratio; otherwise 72 dpi.
use alloc::vec::Vec;

use swath_core::image::Metadata;

pub(crate) mod exif;

const EXIF_ID: &[u8] = b"Exif\0\0";
const XMP_ID: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const ICC_ID: &[u8] = b"ICC_PROFILE\0";
const MM_PER_INCH: f64 = 25.4;
const DEFAULT_DPI: f64 = 72.0;

/// What the application segments said.
#[derive(Clone, Debug, Default)]
pub(crate) struct Collector {
    jfif: Option<(u8, u16, u16)>,
    /// Adobe APP14 transform flag (0 none, 1 YCbCr, 2 YCCK).
    pub(crate) adobe: Option<u8>,
    exif: Option<Vec<u8>>,
    xmp: Option<Vec<u8>>,
    icc: Vec<(u8, u8, Vec<u8>)>,
}

impl Collector {
    /// Records the payload (after the length field) of an APPn segment.
    pub(crate) fn segment(&mut self, marker: u8, p: &[u8]) {
        match marker {
            0xE0 if p.starts_with(b"JFIF\0") && p.len() >= 12 && self.jfif.is_none() => {
                let be = |i: usize| u16::from_be_bytes([p[i], p[i + 1]]);
                self.jfif = Some((p[7], be(8), be(10)));
            }
            0xE1 if p.starts_with(EXIF_ID) && self.exif.is_none() => {
                self.exif = Some(p[EXIF_ID.len()..].to_vec());
            }
            0xE1 if p.starts_with(XMP_ID) && self.xmp.is_none() => {
                self.xmp = Some(p[XMP_ID.len()..].to_vec());
            }
            0xE2 if p.starts_with(ICC_ID) && p.len() >= ICC_ID.len() + 2 => {
                let at = ICC_ID.len();
                self.icc.push((p[at], p[at + 1], p[at + 2..].to_vec()));
            }
            0xEE if p.starts_with(b"Adobe") && p.len() >= 12 && self.adobe.is_none() => {
                self.adobe = Some(p[11]);
            }
            _ => {}
        }
    }

    /// True when a JFIF APP0 was seen.
    pub(crate) fn has_jfif(&self) -> bool {
        self.jfif.is_some()
    }

    /// The ICC profile from its chunks, when chunks 1..=n are all present exactly once.
    fn icc_profile(&self) -> Option<Vec<u8>> {
        let total = self.icc.first()?.1;
        if total == 0 || self.icc.len() != total as usize {
            return None;
        }
        let mut out = Vec::new();
        for seq in 1..=total {
            let mut hits = self.icc.iter().filter(|c| c.0 == seq && c.1 == total);
            let chunk = hits.next()?;
            if hits.next().is_some() {
                return None;
            }
            out.extend_from_slice(&chunk.2);
        }
        Some(out)
    }

    /// Resolves everything into the image metadata.
    pub(crate) fn finish(&self) -> Metadata {
        let ifd = self.exif.as_deref().map(exif::ifd0);
        let per_mm = |unit: u16| if unit == 3 { 10.0 } else { MM_PER_INCH };
        let default = DEFAULT_DPI / MM_PER_INCH;
        let (xres, yres) = match (ifd.and_then(|f| f.res.map(|r| (r, f.unit))), self.jfif) {
            (Some(((x, y), unit)), _) => (x / per_mm(unit), y / per_mm(unit)),
            (None, Some((1, x, y))) if x > 0 && y > 0 => {
                (x as f64 / MM_PER_INCH, y as f64 / MM_PER_INCH)
            }
            (None, Some((2, x, y))) if x > 0 && y > 0 => (x as f64 / 10.0, y as f64 / 10.0),
            (None, Some((0, x, y))) if x > 0 && y > 0 => (default, default * x as f64 / y as f64),
            _ => (default, default),
        };
        Metadata {
            orientation: ifd.and_then(|f| f.orientation),
            icc: self.icc_profile(),
            exif: self.exif.clone(),
            xmp: self.xmp.clone(),
            xres,
            yres,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icc(seq: u8, total: u8, body: &[u8]) -> Vec<u8> {
        let mut p = ICC_ID.to_vec();
        p.extend_from_slice(&[seq, total]);
        p.extend_from_slice(body);
        p
    }

    #[test]
    fn icc_chunks_reassemble_in_sequence_order() {
        let mut c = Collector::default();
        c.segment(0xE2, &icc(2, 2, b"world"));
        c.segment(0xE2, &icc(1, 2, b"hello "));
        assert_eq!(c.finish().icc.as_deref(), Some(&b"hello world"[..]));
        c.segment(0xE2, &icc(2, 2, b"again"));
        assert_eq!(c.finish().icc, None);
    }

    #[test]
    fn resolution_follows_the_measured_priorities() {
        let jfif = |u: u8, x: u16, y: u16| {
            let mut p = b"JFIF\0\x01\x02".to_vec();
            p.push(u);
            p.extend_from_slice(&x.to_be_bytes());
            p.extend_from_slice(&y.to_be_bytes());
            p.extend_from_slice(&[0, 0]);
            p
        };
        let res = |segs: &[(u8, Vec<u8>)]| {
            let mut c = Collector::default();
            segs.iter().for_each(|(m, p)| c.segment(*m, p));
            let m = c.finish();
            (m.xres, m.yres)
        };
        assert_eq!(res(&[]), (72.0 / 25.4, 72.0 / 25.4));
        assert_eq!(
            res(&[(0xE0, jfif(1, 300, 150))]),
            (300.0 / 25.4, 150.0 / 25.4)
        );
        assert_eq!(res(&[(0xE0, jfif(2, 100, 50))]), (10.0, 5.0));
        assert_eq!(
            res(&[(0xE0, jfif(0, 3, 2))]),
            (72.0 / 25.4, 72.0 / 25.4 * 1.5)
        );
        let mut ex = EXIF_ID.to_vec();
        ex.extend_from_slice(&exif::tests::tiff(true, 8, (254, 254), 2));
        let m = res(&[(0xE0, jfif(1, 300, 300)), (0xE1, ex.clone())]);
        assert!((m.0 - 10.0).abs() < 1e-12 && (m.1 - 10.0).abs() < 1e-12);
        let mut c = Collector::default();
        c.segment(0xE1, &ex);
        assert_eq!(c.finish().orientation, Some(8));
        assert_eq!(
            c.finish().exif.map(|e| e[..2].to_vec()),
            Some(b"MM".to_vec())
        );
    }
}
