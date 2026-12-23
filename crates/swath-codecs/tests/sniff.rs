//! Format sniffing from magic numbers (the formats' own specifications).
use swath_codecs::{sniff, sniff_supported, Format};

#[test]
fn recognises_every_format() {
    let cases: [(&[u8], Format); 13] = [
        (b"\xFF\xD8\xFF\xE0\0\x10JFIF", Format::Jpeg),
        (b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR", Format::Png),
        (b"RIFF\x10\0\0\0WEBPVP8L", Format::Webp),
        (b"GIF89a\x01\0", Format::Gif),
        (b"GIF87a\x01\0", Format::Gif),
        (b"II*\0\x08\0\0\0", Format::Tiff),
        (b"MM\0*\0\0\0\x08", Format::Tiff),
        (b"II+\0\x08\0\0\0", Format::Tiff),
        (b"\0\0\0\x18ftypheic\0\0\0\0mif1heic", Format::Heif),
        (b"\0\0\0\x1cftypavif\0\0\0\0avifmif1miaf", Format::Avif),
        (b"\0\0\0\x18ftypmif1\0\0\0\0mif1avif", Format::Avif),
        (b"\xFF\x0A\xFA", Format::Jxl),
        (b"BM\x46\0\0\0\0\0\0\0\x36\0\0\0", Format::Bmp),
    ];
    for (data, want) in cases {
        assert_eq!(sniff(data), Some(want), "{want:?}");
    }
    assert_eq!(sniff(b"\0\0\0\x0cJXL \r\n\x87\n"), Some(Format::Jxl));
}

#[test]
fn unknown_and_short_inputs() {
    for data in [
        &b""[..],
        b"\xFF",
        b"\xFF\xD8",
        b"RIFF\0\0\0\0WAVE",
        b"BM",
        b"\0\0\0\x10ftypisom",
        b"hello world",
    ] {
        assert_eq!(sniff(data), None, "{data:?}");
    }
}

#[test]
fn unsupported_formats_are_clear_errors() {
    assert_eq!(sniff_supported(b"\x89PNG\r\n\x1a\n"), Ok(Format::Png));
    let gif = sniff_supported(b"GIF89a").unwrap_err();
    assert_eq!(
        gif.to_string(),
        "VipsForeignLoad: gif images are recognised but not supported by swath"
    );
    let unknown = sniff_supported(b"nope").unwrap_err();
    assert_eq!(
        unknown.to_string(),
        "VipsForeignLoad: buffer is not in a known format"
    );
}
