//! What a load or save is asked to do, built from the reference's option structs (the single
//! source of defaults) and then adjusted by an option string.
use super::optstr::{unknown, Item, Value};
use super::{Failed, Format};
use crate::ops::{FailOn, JpegloadOptions, PngloadOptions, WebploadOptions};

/// Loader parameters (the union of the three loaders' options that change the result).
#[derive(Clone, Debug)]
pub(crate) struct Load {
    pub shrink: i32,
    pub autorotate: bool,
    pub fail_on: FailOn,
    pub unlimited: bool,
    pub page: i32,
    pub n: i32,
    pub scale: f64,
}

impl Load {
    /// The reference's defaults for `format`'s loader.
    pub fn defaults(format: Format) -> Load {
        match format {
            Format::Jpeg => Load::from(&JpegloadOptions::default()),
            Format::Png => Load::from(&PngloadOptions::default()),
            Format::Webp => Load::from(&WebploadOptions::default()),
        }
    }

    /// Applies option-string items; `domain` names the loader in error messages.
    pub fn apply(&mut self, format: Format, domain: &str, items: &[Item]) -> Result<(), Failed> {
        const FAIL_ON: [&str; 4] = ["none", "truncated", "error", "warning"];
        const ACCESS: [&str; 3] = ["random", "sequential", "sequential-unbuffered"];
        for item in items {
            let v = Value { domain, item };
            match (format, item.key.as_str()) {
                (_, "fail-on") => {
                    self.fail_on = [
                        FailOn::None,
                        FailOn::Truncated,
                        FailOn::Error,
                        FailOn::Warning,
                    ][v.choice("VipsFailOn", &FAIL_ON)?]
                }
                (_, "access") => drop(v.choice("VipsAccess", &ACCESS)?),
                (_, "memory" | "revalidate") => drop(v.bool()),
                (Format::Jpeg | Format::Png, "unlimited") => self.unlimited = v.bool(),
                (Format::Jpeg, "shrink") => self.shrink = v.int()?,
                (Format::Jpeg, "autorotate") => self.autorotate = v.bool(),
                (Format::Webp, "page") => self.page = v.int()?,
                (Format::Webp, "n") => self.n = v.int()?,
                (Format::Webp, "scale") => self.scale = v.double(),
                _ => return Err(unknown(domain, item)),
            }
        }
        Ok(())
    }
}

impl Load {
    /// Every field at its reference default, each from the loader that owns it.
    fn base() -> Load {
        let j = JpegloadOptions::default();
        let w = WebploadOptions::default();
        Load {
            shrink: j.shrink,
            autorotate: j.autorotate,
            fail_on: j.fail_on,
            unlimited: j.unlimited,
            page: w.page,
            n: w.n,
            scale: w.scale,
        }
    }
}

impl From<&JpegloadOptions> for Load {
    fn from(o: &JpegloadOptions) -> Load {
        let JpegloadOptions {
            shrink,
            autorotate,
            unlimited,
            fail_on,
            ..
        } = *o;
        Load {
            shrink,
            autorotate,
            fail_on,
            unlimited,
            ..Load::base()
        }
    }
}

impl From<&PngloadOptions> for Load {
    fn from(o: &PngloadOptions) -> Load {
        Load {
            unlimited: o.unlimited,
            fail_on: o.fail_on,
            ..Load::base()
        }
    }
}

impl From<&WebploadOptions> for Load {
    fn from(o: &WebploadOptions) -> Load {
        let WebploadOptions {
            page,
            n,
            scale,
            fail_on,
            ..
        } = *o;
        Load {
            page,
            n,
            scale,
            fail_on,
            ..Load::base()
        }
    }
}

mod save;

pub(crate) use save::Save;
