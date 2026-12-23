//! End-to-end checks on hand-built streams (marker handling, policies, errors).
use alloc::vec::Vec;

use super::*;
use swath_core::Sequential;

const SOI: [u8; 2] = [0xFF, 0xD8];
const EOI: [u8; 2] = [0xFF, 0xD9];

fn seg(marker: u8, body: &[u8]) -> Vec<u8> {
    let mut v = alloc::vec![0xFF, marker];
    v.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
    v.extend_from_slice(body);
    v
}

/// An 8×8 grey baseline JPEG with DC difference +5, all-ones quantisation and no DHT (so the
/// Annex K tables are assumed): codes `100` `101` (DC category 3, value 5) then EOB `1010`.
fn tiny(sof: u8, precision: u8) -> Vec<u8> {
    let mut d = SOI.to_vec();
    let mut dqt = alloc::vec![0x00];
    dqt.extend_from_slice(&[1; 64]);
    d.extend(seg(0xDB, &dqt));
    d.extend(seg(sof, &[precision, 0, 8, 0, 8, 1, 1, 0x11, 0]));
    d.extend(seg(0xDA, &[1, 1, 0x00, 0, 63, 0]));
    d.extend_from_slice(&[0b1001_0110, 0b1011_1111]);
    d.extend_from_slice(&EOI);
    d
}

fn opts(scale_denom: u8, fail_on: FailOn) -> DecodeOptions {
    DecodeOptions {
        scale_denom,
        pixel_limit: 1 << 20,
        fail_on,
    }
}

#[test]
fn a_hand_built_baseline_stream_decodes() {
    let d = decode(&tiny(0xC0, 8), &opts(1, FailOn::Warning), &Sequential).unwrap();
    assert_eq!(
        (d.width, d.height, d.bands, d.interpretation),
        (8, 8, 1, Interpretation::BW)
    );
    assert!(d.pixels.iter().all(|&p| p == 129), "{:?}", &d.pixels[..8]);
    assert!(!d.truncated && !d.progressive);
    let d8 = decode(&tiny(0xC1, 8), &opts(8, FailOn::Warning), &Sequential).unwrap();
    assert_eq!(
        (d8.width, d8.height, d8.pixels.as_slice()),
        (1, 1, &[129u8][..])
    );
}

#[test]
fn header_only_reads_the_frame() {
    let h = read_header(&tiny(0xC0, 8)).unwrap();
    assert_eq!(
        (h.width, h.height, h.progressive, h.restart_interval),
        (8, 8, false, 0)
    );
    assert_eq!(
        (h.components.len(), h.components[0].h, h.colour),
        (1, 1, ColourModel::Grey)
    );
    // The scan data is not touched: cutting it off does not matter to the header.
    let mut cut = tiny(0xC0, 8);
    cut.truncate(cut.len() - 4);
    assert_eq!(read_header(&cut).unwrap().width, 8);
}

#[test]
fn truncation_follows_fail_on() {
    let mut cut = tiny(0xC0, 8);
    cut.truncate(cut.len() - 3);
    let d = decode(&cut, &opts(1, FailOn::None), &Sequential).unwrap();
    assert!(d.truncated);
    let e = decode(&cut, &opts(1, FailOn::Truncated), &Sequential).unwrap_err();
    assert_eq!(
        (e.domain, e.message.as_str()),
        ("jpegload", "premature end of JPEG image")
    );
}

#[test]
fn junk_before_a_marker_is_skipped_but_is_a_warning() {
    // Between DQT (ends at byte 71) and SOF0; bytes before EOI would be entropy-coded data.
    let mut j = tiny(0xC0, 8);
    j.splice(71..71, [0x12, 0x34, 0xFF]);
    assert_eq!(
        decode(&j, &opts(1, FailOn::Error), &Sequential)
            .unwrap()
            .pixels[0],
        129
    );
    assert!(decode(&j, &opts(1, FailOn::Warning), &Sequential).is_err());
}

#[test]
fn unsupported_processes_and_bad_options_are_clear_errors() {
    let msg = |d: &[u8], o: DecodeOptions| decode(d, &o, &Sequential).unwrap_err().message;
    let lax = opts(1, FailOn::None);
    assert_eq!(
        msg(&[0x89, b'P'], lax),
        "Not a JPEG file: starts with 0x89 0x50"
    );
    assert!(msg(&tiny(0xC9, 8), lax).contains("arithmetic"));
    assert!(msg(&tiny(0xC3, 8), lax).contains("lossless"));
    assert!(msg(&tiny(0xC0, 12), lax).contains("precision 12"));
    assert!(msg(&tiny(0xC0, 8), opts(3, FailOn::None)).contains("shrink"));
    let limited = DecodeOptions {
        pixel_limit: 63,
        ..lax
    };
    assert!(msg(&tiny(0xC0, 8), limited).contains("limit"));
    assert!(decode(&tiny(0xC0, 8)[..20], &lax, &Sequential).is_err());
}

#[test]
fn metadata_is_collected_from_app_segments() {
    let mut d = tiny(0xC0, 8);
    let mut exif = b"Exif\0\0".to_vec();
    exif.extend_from_slice(&crate::meta::exif::tests::tiff(false, 6, (72, 72), 2));
    let app1 = seg(0xE1, &exif);
    let mut xmp = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
    xmp.extend_from_slice(b"<x:xmpmeta/>");
    let app1x = seg(0xE1, &xmp);
    let com = seg(0xFE, b"a comment");
    d.splice(2..2, app1.into_iter().chain(app1x).chain(com));
    let h = read_header(&d).unwrap();
    assert_eq!(h.meta.orientation, Some(6));
    assert_eq!(h.meta.xmp.as_deref(), Some(&b"<x:xmpmeta/>"[..]));
    assert_eq!(
        decode(&d, &opts(1, FailOn::Warning), &Sequential)
            .unwrap()
            .meta,
        h.meta
    );
}
