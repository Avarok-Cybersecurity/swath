//! Saver parameters: the reference's saver option structs adjusted by an option string.
use crate::foreign::optstr::{unknown, Item, Value};
use crate::foreign::{Failed, Format};
use crate::ops::{
    ForeignKeep, ForeignPngFilter, ForeignSubsample, ForeignWebpPreset, JpegsaveOptions,
    PngsaveOptions, WebpsaveOptions,
};

/// Saver parameters: the reference's option structs, plus for PNG whether the bit depth was
/// given (plain `pngsave` picks it from the image; `_with_opts` passes 8, measured).
#[derive(Clone, Debug)]
pub(crate) enum Save {
    Jpeg(JpegsaveOptions),
    Png {
        opts: PngsaveOptions,
        bitdepth_given: bool,
    },
    Webp(WebpsaveOptions),
}

impl Save {
    /// What a plain save (no options struct) does: the struct defaults without the embedded
    /// sRGB profile, and PNG depth from the image.
    pub fn plain(format: Format) -> Save {
        match format {
            Format::Jpeg => Save::Jpeg(JpegsaveOptions {
                profile: None,
                ..Default::default()
            }),
            Format::Png => Save::Png {
                opts: PngsaveOptions {
                    profile: None,
                    ..Default::default()
                },
                bitdepth_given: false,
            },
            Format::Webp => Save::Webp(WebpsaveOptions {
                profile: None,
                ..Default::default()
            }),
        }
    }

    /// Applies option-string items; `domain` names the saver in error messages.
    pub fn apply(&mut self, domain: &str, items: &[Item]) -> Result<(), Failed> {
        const KEEP: [&str; 8] = [
            "none", "exif", "xmp", "iptc", "icc", "other", "gainmap", "all",
        ];
        const KEEPS: [ForeignKeep; 8] = [
            ForeignKeep::None,
            ForeignKeep::Exif,
            ForeignKeep::Xmp,
            ForeignKeep::Iptc,
            ForeignKeep::Icc,
            ForeignKeep::Other,
            ForeignKeep::Gainmap,
            ForeignKeep::All,
        ];
        for item in items {
            let v = Value { domain, item };
            let key = item.key.as_str();
            let keep = |v: &Value<'_>| -> Result<ForeignKeep, Failed> {
                Ok(KEEPS[v.flag("VipsForeignKeep", &KEEP)?])
            };
            match self {
                Save::Jpeg(o) => match key {
                    "Q" => o.q = v.int()?,
                    "optimize-coding" => o.optimize_coding = v.bool(),
                    "interlace" => o.interlace = v.bool(),
                    "trellis-quant" => o.trellis_quant = v.bool(),
                    "overshoot-deringing" => o.overshoot_deringing = v.bool(),
                    "optimize-scans" => o.optimize_scans = v.bool(),
                    "quant-table" => o.quant_table = v.int()?,
                    "subsample-mode" => {
                        o.subsample_mode = [
                            ForeignSubsample::Auto,
                            ForeignSubsample::On,
                            ForeignSubsample::Off,
                        ][v.choice("VipsForeignSubsample", &["auto", "on", "off"])?]
                    }
                    "restart-interval" => o.restart_interval = v.int()?,
                    "keep" => o.keep = keep(&v)?,
                    "strip" => {
                        o.keep = if v.bool() {
                            ForeignKeep::None
                        } else {
                            ForeignKeep::All
                        }
                    }
                    "background" => o.background = v.doubles(),
                    "page-height" => o.page_height = v.int()?,
                    "profile" => o.profile = Some(v.string()),
                    _ => return Err(unknown(domain, item)),
                },
                Save::Png {
                    opts: o,
                    bitdepth_given,
                } => match key {
                    "compression" => o.compression = v.int()?,
                    "interlace" => o.interlace = v.bool(),
                    "filter" => {
                        const NAMES: [&str; 6] = ["none", "sub", "up", "avg", "paeth", "all"];
                        o.filter = [
                            ForeignPngFilter::None,
                            ForeignPngFilter::Sub,
                            ForeignPngFilter::Up,
                            ForeignPngFilter::Avg,
                            ForeignPngFilter::Paeth,
                            ForeignPngFilter::All,
                        ][v.flag("VipsForeignPngFilter", &NAMES)?]
                    }
                    "palette" => o.palette = v.bool(),
                    "Q" => o.q = v.int()?,
                    "dither" => o.dither = v.double(),
                    "bitdepth" => (o.bitdepth, *bitdepth_given) = (v.int()?, true),
                    "effort" => o.effort = v.int()?,
                    "keep" => o.keep = keep(&v)?,
                    "strip" => {
                        o.keep = if v.bool() {
                            ForeignKeep::None
                        } else {
                            ForeignKeep::All
                        }
                    }
                    "background" => o.background = v.doubles(),
                    "page-height" => o.page_height = v.int()?,
                    "profile" => o.profile = Some(v.string()),
                    _ => return Err(unknown(domain, item)),
                },
                Save::Webp(o) => match key {
                    "Q" => o.q = v.int()?,
                    "lossless" => o.lossless = v.bool(),
                    "exact" => o.exact = v.bool(),
                    "preset" => {
                        const NAMES: [&str; 6] =
                            ["default", "picture", "photo", "drawing", "icon", "text"];
                        o.preset = [
                            ForeignWebpPreset::Default,
                            ForeignWebpPreset::Picture,
                            ForeignWebpPreset::Photo,
                            ForeignWebpPreset::Drawing,
                            ForeignWebpPreset::Icon,
                            ForeignWebpPreset::Text,
                        ][v.choice("VipsForeignWebpPreset", &NAMES)?]
                    }
                    "smart-subsample" => o.smart_subsample = v.bool(),
                    "near-lossless" => o.near_lossless = v.bool(),
                    "alpha-q" => o.alpha_q = v.int()?,
                    "min-size" => o.min_size = v.bool(),
                    "kmin" => o.kmin = v.int()?,
                    "kmax" => o.kmax = v.int()?,
                    "effort" => o.effort = v.int()?,
                    "target-size" => o.target_size = v.int()?,
                    "mixed" => o.mixed = v.bool(),
                    "smart-deblock" => o.smart_deblock = v.bool(),
                    "passes" => o.passes = v.int()?,
                    "keep" => o.keep = keep(&v)?,
                    "strip" => {
                        o.keep = if v.bool() {
                            ForeignKeep::None
                        } else {
                            ForeignKeep::All
                        }
                    }
                    "background" => o.background = v.doubles(),
                    "page-height" => o.page_height = v.int()?,
                    "profile" => o.profile = Some(v.string()),
                    _ => return Err(unknown(domain, item)),
                },
            }
        }
        Ok(())
    }
}
