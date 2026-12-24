//! Encoding adapters: the saver policy of docs/spec/05 (what each format accepts, metadata,
//! the built-in sRGB profile) on top of swath-jpeg and swath-codecs.
use std::borrow::Cow;

use swath_codecs as codecs;
use swath_core::image::Metadata;
use swath_core::strip::RowSource;
use swath_core::{BandFormat, Error, Executor, Image, Interpretation, Pixels};
use swath_jpeg::dec::Planar;
use swath_jpeg::enc;

use super::pixels;
use crate::foreign::Save;
use crate::ops::check::optional;
use crate::ops::{
    ForeignKeep, ForeignPngFilter, ForeignSubsample, ForeignWebpPreset, JpegsaveOptions,
    PngsaveOptions, WebpsaveOptions,
};

/// (exif, xmp, icc) for a `keep` value.
fn keep(k: ForeignKeep) -> (bool, bool, bool) {
    match k {
        ForeignKeep::All => (true, true, true),
        ForeignKeep::Exif => (true, false, false),
        ForeignKeep::Xmp => (false, true, false),
        ForeignKeep::Icc => (false, false, true),
        ForeignKeep::None | ForeignKeep::Iptc | ForeignKeep::Other | ForeignKeep::Gainmap => {
            (false, false, false)
        }
    }
}

/// The ICC bytes for a saver's `profile`: `"sRGB"` is built in, `"none"` is none, anything else
/// is read as a file (facade I/O). Only embedded when `keep` includes ICC.
fn profile(
    saver: &'static str,
    p: &Option<String>,
    keep_icc: bool,
) -> Result<Option<Vec<u8>>, Error> {
    match p.as_deref() {
        _ if !keep_icc => Ok(None),
        None | Some("none") => Ok(None),
        Some(name) if name.eq_ignore_ascii_case("srgb") => Ok(Some(crate::icc::srgb())),
        Some(path) => std::fs::read(path)
            .map(Some)
            .map_err(|_| Error::new(saver, format!("unable to load profile \"{path}\""))),
    }
}

/// An image the JPEG encoder takes: 8-bit, 1 or 3 colour bands (alpha flattened against
/// `background`, 16-bit shifted down, float clamped).
fn jpeg_ready<'a>(img: &'a Image, background: &[f64]) -> Result<Cow<'a, Image>, Error> {
    let sixteen = matches!(
        img.interpretation,
        Interpretation::Rgb16 | Interpretation::Grey16
    );
    let mut out = Cow::Borrowed(img);
    if out.has_alpha() {
        let max_alpha = pixels::default_max_alpha(img);
        out = Cow::Owned(pixels::flatten(&out, background, max_alpha)?);
    }
    if out.format() != BandFormat::Uchar {
        let mut cast = pixels::cast(&out, BandFormat::Uchar, sixteen)?;
        if sixteen {
            cast.interpretation = if cast.bands() == 1 {
                Interpretation::BW
            } else {
                Interpretation::Srgb
            };
        }
        out = Cow::Owned(cast);
    }
    Ok(out)
}

fn jpeg(img: &Image, o: &JpegsaveOptions, ex: &dyn Executor) -> Result<Vec<u8>, Error> {
    let ready = jpeg_ready(img, &o.background)?;
    let colour = jpeg_colour(ready.bands(), ready.interpretation)?;
    let Pixels::U8(px) = ready.pixels() else {
        return Err(Error::new("jpegsave", "image is not 8-bit"));
    };
    let (meta, opts) = jpeg_plan(&ready.meta, o)?;
    let input = enc::EncodeInput {
        width: ready.width(),
        height: ready.height(),
        colour,
        pixels: px,
        meta: &meta,
    };
    enc::encode(&input, &opts, ex)
}

/// [`jpeg`] of uchar rows of 1 or 3 bands (nothing to flatten or cast), read as the encoder
/// needs them: the same bytes and errors as saving the materialised image.
pub(crate) fn jpeg_rows(
    rows: &dyn RowSource,
    meta: &Metadata,
    o: &JpegsaveOptions,
    ex: &dyn Executor,
) -> Result<Vec<u8>, Error> {
    let colour = jpeg_colour(rows.bands() as u32, Interpretation::Multiband)?;
    let (meta, opts) = jpeg_plan(meta, o)?;
    let input = enc::EncodeRows {
        colour,
        source: rows,
        meta: &meta,
    };
    enc::encode_rows(&input, &opts, ex)
}

/// [`jpeg`] of a decoded JPEG's own planes, without colour conversion either way
/// (`enc::encode_planar`): the same errors, not the same bytes. `None` when the planes do not
/// qualify.
pub(crate) fn jpeg_planes(
    planar: &Planar,
    meta: &Metadata,
    o: &JpegsaveOptions,
    ex: &dyn Executor,
) -> Result<Option<Vec<u8>>, Error> {
    let (meta, opts) = jpeg_plan(meta, o)?;
    enc::encode_planar(planar, &meta, &opts, ex)
}

fn jpeg_colour(bands: u32, interp: Interpretation) -> Result<enc::InputColour, Error> {
    match (bands, interp) {
        (1, _) => Ok(enc::InputColour::Grey),
        (3, _) => Ok(enc::InputColour::Rgb),
        (4, Interpretation::Cmyk | Interpretation::Multiband) => Ok(enc::InputColour::Cmyk),
        (n, _) => Err(Error::new(
            "jpegsave",
            format!("{n}-band images cannot be saved as JPEG"),
        )),
    }
}

/// The metadata to write (with the saver's profile) and the encoder options.
fn jpeg_plan(
    meta: &Metadata,
    o: &JpegsaveOptions,
) -> Result<(Metadata, enc::EncodeOptions), Error> {
    let d = JpegsaveOptions::default();
    let (exif, xmp, icc) = keep(o.keep);
    let mut meta = meta.clone();
    if let Some(p) = profile("jpegsave", &o.profile, icc)? {
        meta.icc = Some(p);
    }
    let opts = enc::EncodeOptions {
        quality: optional(o.q, 1, 100, d.q) as u32,
        optimize_coding: o.optimize_coding,
        interlace: o.interlace,
        trellis_quant: o.trellis_quant,
        overshoot_deringing: o.overshoot_deringing,
        optimize_scans: o.optimize_scans,
        quant_table: optional(o.quant_table, 0, 8, d.quant_table) as u32,
        subsample: match o.subsample_mode {
            ForeignSubsample::Auto => enc::Subsample::Auto,
            ForeignSubsample::On => enc::Subsample::On,
            ForeignSubsample::Off => enc::Subsample::Off,
        },
        restart_interval: optional(o.restart_interval, 0, i32::MAX, d.restart_interval) as u32,
        keep: enc::Keep { exif, xmp, icc },
        jfif: enc::Jfif::Omit,
    };
    Ok((meta, opts))
}

fn png(
    img: &Image,
    o: &PngsaveOptions,
    bitdepth_given: bool,
    ex: &dyn Executor,
) -> Result<Vec<u8>, Error> {
    let d = PngsaveOptions::default();
    let (exif, xmp, icc) = keep(o.keep);
    let opts = codecs::PngsaveOptions {
        compression: optional(o.compression, 0, 9, d.compression) as u8,
        interlace: o.interlace,
        filter: match o.filter {
            ForeignPngFilter::None => codecs::PngFilter::None,
            ForeignPngFilter::Sub => codecs::PngFilter::Sub,
            ForeignPngFilter::Up => codecs::PngFilter::Up,
            ForeignPngFilter::Avg => codecs::PngFilter::Avg,
            ForeignPngFilter::Paeth => codecs::PngFilter::Paeth,
            ForeignPngFilter::All => codecs::PngFilter::All,
        },
        palette: o.palette,
        q: optional(o.q, 0, 100, d.q) as u8,
        dither: optional(o.dither, 0.0, 1.0, d.dither),
        bitdepth: if bitdepth_given {
            codecs::PngBitDepth::Bits(optional(o.bitdepth, 1, 16, d.bitdepth) as u8)
        } else {
            codecs::PngBitDepth::FromImage
        },
        effort: optional(o.effort, 1, 10, d.effort) as u8,
        keep: codecs::Keep { exif, xmp, icc },
        profile: profile("pngsave", &o.profile, icc)?,
    };
    codecs::png_save(img, &opts, ex)
}

fn webp(img: &Image, o: &WebpsaveOptions, ex: &dyn Executor) -> Result<Vec<u8>, Error> {
    let d = WebpsaveOptions::default();
    let (exif, xmp, icc) = keep(o.keep);
    let opts = codecs::WebpsaveOptions {
        q: optional(o.q, 0, 100, d.q) as u8,
        lossless: o.lossless,
        near_lossless: o.near_lossless,
        exact: o.exact,
        preset: match o.preset {
            ForeignWebpPreset::Default => codecs::WebpPreset::Default,
            ForeignWebpPreset::Picture => codecs::WebpPreset::Picture,
            ForeignWebpPreset::Photo => codecs::WebpPreset::Photo,
            ForeignWebpPreset::Drawing => codecs::WebpPreset::Drawing,
            ForeignWebpPreset::Icon => codecs::WebpPreset::Icon,
            ForeignWebpPreset::Text => codecs::WebpPreset::Text,
        },
        smart_subsample: o.smart_subsample,
        smart_deblock: o.smart_deblock,
        alpha_q: optional(o.alpha_q, 0, 100, d.alpha_q) as u8,
        min_size: o.min_size,
        mixed: o.mixed,
        effort: optional(o.effort, 0, 6, d.effort) as u8,
        target_size: optional(o.target_size, 0, i32::MAX, d.target_size) as u32,
        passes: optional(o.passes, 1, 10, d.passes) as u8,
        keep: codecs::Keep { exif, xmp, icc },
        profile: profile("webpsave", &o.profile, icc)?,
    };
    codecs::webp_save(img, &opts, ex)
}

/// Encodes `img` as `save` says.
pub(crate) fn encode(img: &Image, save: &Save, ex: &dyn Executor) -> Result<Vec<u8>, Error> {
    match save {
        Save::Jpeg(o) => jpeg(img, o, ex),
        Save::Png {
            opts,
            bitdepth_given,
        } => png(img, opts, *bitdepth_given, ex),
        Save::Webp(o) => webp(img, o, ex),
    }
}
