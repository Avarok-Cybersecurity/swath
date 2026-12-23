//! Which colour space an image is in, and what a target interpretation needs.
use crate::{Error, Interpretation};

/// The spaces swath converts between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Space {
    /// sRGB codes, 8-bit range (`Srgb`, or `BW` when grey).
    Srgb,
    /// sRGB codes, 16-bit range (`Rgb16`, or `Grey16` when grey).
    Srgb16,
    /// Linear light, 0..1 (`Scrgb`; one band is linear grey).
    Linear,
    /// CIE XYZ, 0..100.
    Xyz,
    /// CIE L*a*b*.
    Lab,
    /// LCh, hue in degrees.
    Lch,
    /// HSV, uchar.
    Hsv,
}

/// A space plus whether it holds one grey band instead of three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Kind {
    pub space: Space,
    pub grey: bool,
}

impl Kind {
    /// Colour bands: 1 or 3.
    pub fn bands(self) -> usize {
        if self.grey {
            1
        } else {
            3
        }
    }

    /// The interpretation an output in this kind carries.
    pub fn interpretation(self) -> Interpretation {
        use Interpretation as I;
        match (self.space, self.grey) {
            (Space::Srgb, true) => I::BW,
            (Space::Srgb, false) => I::Srgb,
            (Space::Srgb16, true) => I::Grey16,
            (Space::Srgb16, false) => I::Rgb16,
            (Space::Linear, _) => I::Scrgb,
            (Space::Xyz, _) => I::Xyz,
            (Space::Lab, _) => I::Lab,
            (Space::Lch, _) => I::Lch,
            (Space::Hsv, _) => I::Hsv,
        }
    }
}

/// The reference's nickname of an interpretation, for error texts.
pub(crate) fn nickname(i: Interpretation) -> &'static str {
    use Interpretation as I;
    match i {
        I::Multiband => "multiband",
        I::BW => "b-w",
        I::Xyz => "xyz",
        I::Lab => "lab",
        I::Labs => "labs",
        I::Lch => "lch",
        I::Cmyk => "cmyk",
        I::Rgb => "rgb",
        I::Srgb => "srgb",
        I::Rgb16 => "rgb16",
        I::Grey16 => "grey16",
        I::Scrgb => "scrgb",
        I::Hsv => "hsv",
        I::Matrix => "matrix",
    }
}

/// `vips_colourspace: no known route from 'a' to 'b'`.
pub(crate) fn no_route(from: Interpretation, to: Interpretation) -> Error {
    Error::new(
        "vips_colourspace",
        alloc::format!(
            "no known route from '{}' to '{}'",
            nickname(from),
            nickname(to)
        ),
    )
}

/// What a source of interpretation `i` with `bands` bands is. `Multiband` and `Rgb` are read as
/// sRGB (grey below three bands), as the reference guesses.
pub(crate) fn source_kind(
    i: Interpretation,
    bands: usize,
    to: Interpretation,
) -> Result<Kind, Error> {
    use Interpretation as I;
    let grey = bands < 3;
    let space = match i {
        I::Srgb | I::Multiband | I::Rgb => Space::Srgb,
        I::BW => {
            return Ok(Kind {
                space: Space::Srgb,
                grey: true,
            })
        }
        I::Rgb16 => Space::Srgb16,
        I::Grey16 => {
            return Ok(Kind {
                space: Space::Srgb16,
                grey: true,
            })
        }
        I::Scrgb => Space::Linear,
        I::Xyz | I::Lab | I::Lch | I::Hsv if grey => {
            return Err(Error::new(
                "colourspace",
                "image has too few bands for its interpretation",
            ));
        }
        I::Xyz => Space::Xyz,
        I::Lab => Space::Lab,
        I::Lch => Space::Lch,
        I::Hsv => Space::Hsv,
        I::Labs | I::Cmyk | I::Matrix => return Err(no_route(i, to)),
    };
    Ok(Kind { space, grey })
}

/// What a target interpretation is.
pub(crate) fn target_kind(from: Interpretation, to: Interpretation) -> Result<Kind, Error> {
    use Interpretation as I;
    let kind = |space, grey| Ok(Kind { space, grey });
    match to {
        I::Srgb => kind(Space::Srgb, false),
        I::BW => kind(Space::Srgb, true),
        I::Rgb16 => kind(Space::Srgb16, false),
        I::Grey16 => kind(Space::Srgb16, true),
        I::Scrgb => kind(Space::Linear, false),
        I::Xyz => kind(Space::Xyz, false),
        I::Lab => kind(Space::Lab, false),
        I::Lch => kind(Space::Lch, false),
        I::Hsv => kind(Space::Hsv, false),
        I::Labs => Err(Error::new(
            "colourspace",
            "labs needs signed short samples, which swath does not store",
        )),
        I::Multiband | I::Cmyk | I::Rgb | I::Matrix => Err(no_route(from, to)),
    }
}
