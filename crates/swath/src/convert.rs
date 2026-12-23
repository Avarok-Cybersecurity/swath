//! Mapping between the reference's enums (`ops::BandFormat`, `ops::Interpretation`) and the
//! core's stored subset.
use swath_core::{BandFormat as CoreFormat, Interpretation as CoreInterp};

use crate::ops::{BandFormat, Interpretation};

/// The core format for `f`, or `None` when swath does not store that format.
pub(crate) fn format_to_core(f: BandFormat) -> Option<CoreFormat> {
    Some(match f {
        BandFormat::Uchar => CoreFormat::Uchar,
        BandFormat::Ushort => CoreFormat::Ushort,
        BandFormat::Float => CoreFormat::Float,
        BandFormat::Double => CoreFormat::Double,
        _ => return None,
    })
}

/// The reference's format for a stored core format.
pub(crate) fn format_from_core(f: CoreFormat) -> BandFormat {
    match f {
        CoreFormat::Uchar => BandFormat::Uchar,
        CoreFormat::Ushort => BandFormat::Ushort,
        CoreFormat::Float => BandFormat::Float,
        CoreFormat::Double => BandFormat::Double,
    }
}

/// Bytes per sample of a stored format.
pub(crate) fn sample_size(f: CoreFormat) -> usize {
    match f {
        CoreFormat::Uchar => 1,
        CoreFormat::Ushort => 2,
        CoreFormat::Float => 4,
        CoreFormat::Double => 8,
    }
}

/// The core interpretation for `i`, or `None` when the core has no such space.
pub(crate) fn interp_to_core(i: Interpretation) -> Option<CoreInterp> {
    Some(match i {
        Interpretation::Multiband => CoreInterp::Multiband,
        Interpretation::BW => CoreInterp::BW,
        Interpretation::Xyz => CoreInterp::Xyz,
        Interpretation::Lab => CoreInterp::Lab,
        Interpretation::Labs => CoreInterp::Labs,
        Interpretation::Lch => CoreInterp::Lch,
        Interpretation::Cmyk => CoreInterp::Cmyk,
        Interpretation::Rgb => CoreInterp::Rgb,
        Interpretation::Srgb => CoreInterp::Srgb,
        Interpretation::Rgb16 => CoreInterp::Rgb16,
        Interpretation::Grey16 => CoreInterp::Grey16,
        Interpretation::Scrgb => CoreInterp::Scrgb,
        Interpretation::Hsv => CoreInterp::Hsv,
        Interpretation::Matrix => CoreInterp::Matrix,
        _ => return None,
    })
}

/// The reference's interpretation for a core one.
pub(crate) fn interp_from_core(i: CoreInterp) -> Interpretation {
    match i {
        CoreInterp::Multiband => Interpretation::Multiband,
        CoreInterp::BW => Interpretation::BW,
        CoreInterp::Xyz => Interpretation::Xyz,
        CoreInterp::Lab => Interpretation::Lab,
        CoreInterp::Labs => Interpretation::Labs,
        CoreInterp::Lch => Interpretation::Lch,
        CoreInterp::Cmyk => Interpretation::Cmyk,
        CoreInterp::Rgb => Interpretation::Rgb,
        CoreInterp::Srgb => Interpretation::Srgb,
        CoreInterp::Rgb16 => Interpretation::Rgb16,
        CoreInterp::Grey16 => Interpretation::Grey16,
        CoreInterp::Scrgb => Interpretation::Scrgb,
        CoreInterp::Hsv => Interpretation::Hsv,
        CoreInterp::Matrix => Interpretation::Matrix,
    }
}

/// The interpretation the reference gives an image made from raw memory: grey for 1-2 bands,
/// sRGB (or rgb16 / grey16 for 16-bit) for 3-4, multiband otherwise. Measured for 3-band uchar
/// (docs/spec/01); the other cases follow the same rule.
pub(crate) fn guess_interpretation(bands: u32, f: CoreFormat) -> CoreInterp {
    match (bands, f) {
        (1 | 2, CoreFormat::Ushort) => CoreInterp::Grey16,
        (1 | 2, _) => CoreInterp::BW,
        (3 | 4, CoreFormat::Ushort) => CoreInterp::Rgb16,
        (3 | 4, _) => CoreInterp::Srgb,
        _ => CoreInterp::Multiband,
    }
}
