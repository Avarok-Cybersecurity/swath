//! The workloads, named as on the command line.

/// What to do with the input bytes. Every workload ends in an encoded output buffer so that no
/// contender can skip work that is never read.
#[derive(Clone, Copy, Debug)]
pub enum Job {
    /// Thumbnail into a `size`×`size` box (aspect kept), then JPEG at quality 75.
    Thumbnail { size: u32 },
    /// libvips' own benchmark shape: crop 100 px from every edge, shrink by 10% with a linear
    /// kernel, 3×3 integer sharpen (centre 16, neighbours −1, scale 8), JPEG at quality 75.
    VipsBench,
    /// Decode and re-encode in the input's format: JPEG at quality 75, PNG at the saver's
    /// defaults (libvips pngsave: zlib level 6, filter none, 8-bit).
    Transcode,
}

/// The input's container format, sniffed from its first bytes. Thumbnail and vips-bench write
/// JPEG whatever the input (libvips' benchmark keeps one output format); transcode keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// JFIF / EXIF JPEG (`FF D8 FF`).
    Jpeg,
    /// PNG (the 8-byte PNG signature).
    Png,
}

impl Input {
    /// Recognises JPEG and PNG by their signatures.
    pub fn sniff(bytes: &[u8]) -> Option<Input> {
        if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(Input::Jpeg)
        } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Input::Png)
        } else {
            None
        }
    }

    /// The name written to the results (`jpeg` / `png`).
    pub fn name(self) -> &'static str {
        match self {
            Input::Jpeg => "jpeg",
            Input::Png => "png",
        }
    }
}

/// Parses `thumbnail-400`, `vips-bench`, `transcode`.
pub fn parse(name: &str) -> Option<Job> {
    if let Some(size) = name.strip_prefix("thumbnail-") {
        return size.parse().ok().map(|size| Job::Thumbnail { size });
    }
    match name {
        "vips-bench" => Some(Job::VipsBench),
        "transcode" => Some(Job::Transcode),
        _ => None,
    }
}

/// Quality used by every JPEG save (libvips' default, `docs/spec/01c-api-options.md`).
pub const QUALITY: u8 = 75;
/// Pixels cropped from every edge in the vips-bench shape.
pub const CROP: u32 = 100;
/// Shrink factor in the vips-bench shape (output is 90% of the cropped size).
pub const SHRINK: f64 = 1.0 / 0.9;
/// The 3×3 sharpening mask of the vips-bench shape, and its scale.
pub const MASK: [i32; 9] = [-1, -1, -1, -1, 16, -1, -1, -1, -1];
/// Divisor of [`MASK`].
pub const MASK_SCALE: i32 = 8;
