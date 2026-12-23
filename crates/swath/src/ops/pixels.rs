//! colourspace, flatten, invert, linear, cast, premultiply, unpremultiply.
use super::check::{optional, run};
use super::{
    BandFormat, CastOptions, ColourspaceOptions, FlattenOptions, Interpretation, LinearOptions,
    PremultiplyOptions, UnpremultiplyOptions,
};
use crate::backend::pixels as be;
use crate::convert::{format_to_core, interp_from_core, interp_to_core};
use crate::error::Error;
use crate::foreign::Failed;
use crate::{errbuf, Result, VipsImage};

/// The CLI spelling of an interpretation, as libvips' messages print it.
fn nickname(i: Interpretation) -> String {
    match i {
        Interpretation::BW => "b-w".to_string(),
        other => format!("{other:?}").to_ascii_lowercase(),
    }
}

fn convert(inp: &VipsImage, from: Interpretation, to: Interpretation) -> Result<VipsImage> {
    let (Some(src), Some(dst)) = (interp_to_core(from), interp_to_core(to)) else {
        let msg = format!(
            "no known route from '{}' to '{}'",
            nickname(from),
            nickname(to)
        );
        errbuf::push("vips_colourspace", &msg);
        return Err(Error::ColourspaceError);
    };
    run(Error::ColourspaceError, |ex| {
        be::colourspace(inp.as_image(), src, dst, ex)
    })
}

/// Converts to the colour space `space`, from the image's own interpretation.
pub fn colourspace(inp: &VipsImage, space: Interpretation) -> Result<VipsImage> {
    convert(inp, interp_from_core(inp.as_image().interpretation), space)
}

/// Converts to `space` from `colourspace_options.source_space`, which the reference passes
/// literally (its default `Srgb` overrides the image's own interpretation).
pub fn colourspace_with_opts(
    inp: &VipsImage,
    space: Interpretation,
    colourspace_options: &ColourspaceOptions,
) -> Result<VipsImage> {
    convert(inp, colourspace_options.source_space, space)
}

/// Removes the alpha band (always the last band) against black. Opaque alpha is 255, or 65535
/// for rgb16 / grey16 images, as libvips picks when the option is not given.
pub fn flatten(inp: &VipsImage) -> Result<VipsImage> {
    let max_alpha = be::default_max_alpha(inp.as_image());
    let bg = FlattenOptions::default().background;
    run(Error::FlattenError, |_| {
        be::flatten(inp.as_image(), &bg, max_alpha)
    })
}

/// [`flatten`] against a background, with `max_alpha` used as given (the reference passes the
/// default 255 literally, also for 16-bit images).
pub fn flatten_with_opts(inp: &VipsImage, flatten_options: &FlattenOptions) -> Result<VipsImage> {
    let d = FlattenOptions::default();
    let max_alpha = optional(flatten_options.max_alpha, 0.0, 1e8, d.max_alpha);
    let bg = &flatten_options.background;
    run(Error::FlattenError, |_| {
        be::flatten(inp.as_image(), bg, max_alpha)
    })
}

/// Photographic negative: `max − x` for unsigned formats, `−x` for signed and float.
pub fn invert(inp: &VipsImage) -> Result<VipsImage> {
    run(Error::InvertError, |_| be::invert(inp.as_image()))
}

/// `a·x + b` per band; `a` and `b` must have the same length (1 or one per band).
pub fn linear(inp: &VipsImage, a: &mut [f64], b: &mut [f64]) -> Result<VipsImage> {
    linear_with_opts(inp, a, b, &LinearOptions::default())
}

/// [`linear`], optionally with uchar output (truncated and clamped).
pub fn linear_with_opts(
    inp: &VipsImage,
    a: &mut [f64],
    b: &mut [f64],
    linear_options: &LinearOptions,
) -> Result<VipsImage> {
    if a.len() != b.len() {
        return Err(Error::LinearError);
    }
    let uchar = linear_options.uchar;
    run(Error::LinearError, |_| {
        be::linear(inp.as_image(), a, b, uchar)
    })
}

fn stored(op: &str, format: BandFormat) -> std::result::Result<swath_core::BandFormat, Failed> {
    format_to_core(format).ok_or_else(|| {
        errbuf::push(op, &format!("format {format:?} is not supported by swath"));
        Failed
    })
}

/// Converts to `format` (integer targets truncate toward zero and clamp).
pub fn cast(inp: &VipsImage, format: BandFormat) -> Result<VipsImage> {
    cast_with_opts(inp, format, &CastOptions::default())
}

/// [`cast`], optionally shifting integer values to the new bit depth.
pub fn cast_with_opts(
    inp: &VipsImage,
    format: BandFormat,
    cast_options: &CastOptions,
) -> Result<VipsImage> {
    let target = stored("cast", format).map_err(|_| Error::CastError)?;
    let shift = cast_options.shift;
    run(Error::CastError, |_| {
        be::cast(inp.as_image(), target, shift)
    })
}

/// Multiplies colour by alpha / max (255, or 65535 for 16-bit interpretations).
pub fn premultiply(inp: &VipsImage) -> Result<VipsImage> {
    let max_alpha = be::default_max_alpha(inp.as_image());
    run(Error::PremultiplyError, |_| {
        be::premultiply(inp.as_image(), max_alpha)
    })
}

/// [`premultiply`] with the value of opaque alpha.
pub fn premultiply_with_opts(
    inp: &VipsImage,
    premultiply_options: &PremultiplyOptions,
) -> Result<VipsImage> {
    let d = PremultiplyOptions::default();
    let max_alpha = optional(premultiply_options.max_alpha, 0.0, 1e8, d.max_alpha);
    run(Error::PremultiplyError, |_| {
        be::premultiply(inp.as_image(), max_alpha)
    })
}

/// Divides colour by alpha / max (255, or 65535 for 16-bit interpretations).
pub fn unpremultiply(inp: &VipsImage) -> Result<VipsImage> {
    let max_alpha = be::default_max_alpha(inp.as_image());
    run(Error::UnpremultiplyError, |_| {
        be::unpremultiply(inp.as_image(), max_alpha)
    })
}

/// [`unpremultiply`] with the value of opaque alpha. `alpha_band` is range-checked; swath
/// always takes alpha from the last band.
pub fn unpremultiply_with_opts(
    inp: &VipsImage,
    unpremultiply_options: &UnpremultiplyOptions,
) -> Result<VipsImage> {
    let d = UnpremultiplyOptions::default();
    let o = unpremultiply_options;
    let max_alpha = optional(o.max_alpha, 0.0, 1e8, d.max_alpha);
    let _ = optional(o.alpha_band, 0, 100_000_000, d.alpha_band);
    run(Error::UnpremultiplyError, |_| {
        be::unpremultiply(inp.as_image(), max_alpha)
    })
}
