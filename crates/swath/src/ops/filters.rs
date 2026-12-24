//! gaussblur, sharpen, conv.
use super::check::{fused, optional, or, required, run};
use super::{ConvOptions, GaussblurOptions, SharpenOptions};
use crate::backend::filters as be;
use crate::error::Error;
use crate::{Result, VipsImage};

/// Gaussian blur with standard deviation `sigma` (0 returns the input).
pub fn gaussblur(inp: &VipsImage, sigma: f64) -> Result<VipsImage> {
    gaussblur_with_opts(inp, sigma, &GaussblurOptions::default())
}

/// [`gaussblur`] with a minimum amplitude and precision.
pub fn gaussblur_with_opts(
    inp: &VipsImage,
    sigma: f64,
    gaussblur_options: &GaussblurOptions,
) -> Result<VipsImage> {
    let e = Error::GaussblurError;
    required("gaussblur", "sigma", sigma, 0.0, 1000.0).map_err(or(e))?;
    let d = GaussblurOptions::default();
    let min_ampl = optional(gaussblur_options.min_ampl, 0.001, 1.0, d.min_ampl);
    let p = gaussblur_options.precision;
    run(e, |ex| {
        be::gaussblur(inp.as_image(), sigma, min_ampl, p, ex)
    })
}

/// Unsharp masking for print, on the L channel.
pub fn sharpen(inp: &VipsImage) -> Result<VipsImage> {
    sharpen_with_opts(inp, &SharpenOptions::default())
}

/// [`sharpen`] with its curve parameters.
pub fn sharpen_with_opts(inp: &VipsImage, sharpen_options: &SharpenOptions) -> Result<VipsImage> {
    let d = SharpenOptions::default();
    let o = sharpen_options;
    let curve = |v: f64, dv: f64| optional(v, 0.0, 1e6, dv);
    let checked = SharpenOptions {
        sigma: optional(o.sigma, 0.000001, 10.0, d.sigma),
        x1: curve(o.x1, d.x1),
        y2: curve(o.y2, d.y2),
        y3: curve(o.y3, d.y3),
        m1: curve(o.m1, d.m1),
        m2: curve(o.m2, d.m2),
    };
    run(Error::SharpenError, |ex| {
        be::sharpen(inp.as_image(), &checked, ex)
    })
}

/// Convolves with a matrix image (`VipsImage::image_new_matrix_from_array`).
pub fn conv(inp: &VipsImage, mask: &VipsImage) -> Result<VipsImage> {
    conv_with_opts(inp, mask, &ConvOptions::default())
}

/// [`conv`] with a precision (`Float` by default: uchar in gives float out, unclamped).
pub fn conv_with_opts(
    inp: &VipsImage,
    mask: &VipsImage,
    conv_options: &ConvOptions,
) -> Result<VipsImage> {
    let d = ConvOptions::default();
    let o = conv_options;
    let _ = (
        optional(o.layers, 1, 1000, d.layers),
        optional(o.cluster, 1, 100, d.cluster),
    );
    let header = (mask.get_scale(), mask.get_offset());
    fused(
        Error::ConvError,
        inp,
        |src| be::conv_rows(src, mask.as_image(), header, o.precision),
        |ex| be::conv(inp.as_image(), mask.as_image(), header, o.precision, ex),
    )
}
