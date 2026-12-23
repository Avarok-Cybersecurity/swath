//! Marker segments around the scan (T.81 B.2, JFIF 1.02 APP0, EXIF APP1, XMP APP1, ICC APP2).
use alloc::vec::Vec;

use swath_core::image::Metadata;
use swath_core::Error;

use crate::tables;

use super::frame::Frame;
use super::huff::HuffSpec;
use super::options::{Jfif, Keep};

const EXIF_ID: &[u8] = b"Exif\0\0";
const XMP_ID: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const ICC_ID: &[u8] = b"ICC_PROFILE\0";
/// Largest payload of one segment: the 16-bit length counts itself.
const MAX_PAYLOAD: usize = 65535 - 2;

fn too_large(what: &str) -> Error {
    Error::new(
        "jpegsave",
        alloc::format!("{what} is too large for one segment"),
    )
}

/// Appends a marker segment `FF code`, length, then `parts` concatenated.
fn segment(out: &mut Vec<u8>, code: u8, parts: &[&[u8]], what: &str) -> Result<(), Error> {
    let len: usize = parts.iter().map(|p| p.len()).sum();
    if len > MAX_PAYLOAD {
        return Err(too_large(what));
    }
    out.extend_from_slice(&[0xFF, code]);
    out.extend_from_slice(&((len + 2) as u16).to_be_bytes());
    for p in parts {
        out.extend_from_slice(p);
    }
    Ok(())
}

/// Dots per inch from pixels per millimetre, rounded, which must fit JFIF's 16 bits.
fn dpi(ppmm: f64) -> Result<u16, Error> {
    let d = ppmm * 25.4;
    if !d.is_finite() || !(0.5..65535.5).contains(&d) {
        return Err(Error::new(
            "jpegsave",
            "resolution cannot be written as JFIF density",
        ));
    }
    Ok((d + 0.5) as u16)
}

/// SOI and the application segments chosen by `jfif` and `keep`.
pub(crate) fn header(
    out: &mut Vec<u8>,
    meta: &Metadata,
    jfif: Jfif,
    keep: Keep,
) -> Result<(), Error> {
    out.extend_from_slice(&[0xFF, tables::SOI]);
    if jfif == Jfif::FromMetadata {
        let (x, y) = (dpi(meta.xres)?.to_be_bytes(), dpi(meta.yres)?.to_be_bytes());
        let body = [
            b'J', b'F', b'I', b'F', 0, 1, 2, 1, x[0], x[1], y[0], y[1], 0, 0,
        ];
        segment(out, tables::APP0, &[&body], "JFIF")?;
    }
    if let (true, Some(exif)) = (keep.exif, &meta.exif) {
        segment(out, tables::APP1, &[EXIF_ID, exif], "EXIF")?;
    }
    if let (true, Some(xmp)) = (keep.xmp, &meta.xmp) {
        segment(out, tables::APP1, &[XMP_ID, xmp], "XMP")?;
    }
    if let (true, Some(icc)) = (keep.icc, &meta.icc) {
        icc_chunks(out, icc)?;
    }
    Ok(())
}

/// ICC profile as numbered APP2 chunks (ICC.1 Annex B.4), at most 255 of them.
fn icc_chunks(out: &mut Vec<u8>, icc: &[u8]) -> Result<(), Error> {
    if icc.is_empty() {
        return Err(Error::new("jpegsave", "ICC profile is empty"));
    }
    let chunk = MAX_PAYLOAD - ICC_ID.len() - 2;
    let count = u8::try_from(icc.len().div_ceil(chunk)).map_err(|_| too_large("ICC profile"))?;
    for (i, part) in icc.chunks(chunk).enumerate() {
        segment(
            out,
            tables::APP2,
            &[ICC_ID, &[i as u8 + 1, count], part],
            "ICC chunk",
        )?;
    }
    Ok(())
}

/// DQT with the zig-zag ordered 8-bit tables, one per table set used.
pub(crate) fn dqt(out: &mut Vec<u8>, tables: &[[u8; 64]]) -> Result<(), Error> {
    let mut body = Vec::with_capacity(65 * tables.len());
    for (i, t) in tables.iter().enumerate() {
        body.push(i as u8);
        body.extend_from_slice(t);
    }
    segment(out, tables::DQT, &[&body], "DQT")
}

/// SOF0: baseline, 8-bit precision; component ids 1, 2, 3.
pub(crate) fn sof0(out: &mut Vec<u8>, frame: &Frame) -> Result<(), Error> {
    let (h, w) = (
        (frame.height as u16).to_be_bytes(),
        (frame.width as u16).to_be_bytes(),
    );
    let mut body = alloc::vec![8, h[0], h[1], w[0], w[1], frame.comps.len() as u8];
    for (i, c) in frame.comps.iter().enumerate() {
        body.extend_from_slice(&[i as u8 + 1, ((c.h as u8) << 4) | c.v as u8, c.table as u8]);
    }
    segment(out, tables::SOF0, &[&body], "SOF0")
}

/// DHT with DC and AC tables for each table set used: `specs[2·set + ac]`.
pub(crate) fn dht(out: &mut Vec<u8>, specs: &[HuffSpec]) -> Result<(), Error> {
    let mut body = Vec::new();
    for (slot, s) in specs.iter().enumerate() {
        body.push(((slot as u8 & 1) << 4) | (slot as u8 >> 1));
        body.extend_from_slice(&s.bits);
        body.extend_from_slice(&s.vals);
    }
    segment(out, tables::DHT, &[&body], "DHT")
}

/// DRI, written only when restart intervals are on.
pub(crate) fn dri(out: &mut Vec<u8>, restart: u16) -> Result<(), Error> {
    if restart == 0 {
        return Ok(());
    }
    segment(out, tables::DRI, &[&restart.to_be_bytes()], "DRI")
}

/// SOS for one interleaved (or single-component) sequential scan.
pub(crate) fn sos(out: &mut Vec<u8>, frame: &Frame) -> Result<(), Error> {
    let mut body = alloc::vec![frame.comps.len() as u8];
    for (i, c) in frame.comps.iter().enumerate() {
        body.extend_from_slice(&[i as u8 + 1, ((c.table as u8) << 4) | c.table as u8]);
    }
    body.extend_from_slice(&[0, 63, 0]);
    segment(out, tables::SOS, &[&body], "SOS")
}
