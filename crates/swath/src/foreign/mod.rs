//! File and buffer I/O (the only place swath touches the file system, SBIO): read bytes, pick
//! the format, hand the bytes to a pure decoder; encode to bytes, write them. Failures push the
//! reference's text to the error buffer and return [`Failed`]; callers pick the error variant.
use std::io::ErrorKind;

use swath_core::Image;

use crate::backend::codecs::{self, Sniffed};
use crate::backend::geometry;
use crate::backend::matrix::{self, Matrix};
use crate::errbuf;
use crate::pool::ThreadPool;

pub(crate) mod optstr;
pub(crate) mod params;

pub(crate) use params::{Load, Save};

/// A failure whose reason is already in the error buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Failed;

/// The formats swath reads and writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Jpeg,
    Png,
    Webp,
}

impl Format {
    /// The file loader's operation name.
    pub fn loader(self) -> &'static str {
        match self {
            Format::Jpeg => "jpegload",
            Format::Png => "pngload",
            Format::Webp => "webpload",
        }
    }

    /// The buffer loader's operation name.
    pub fn buffer_loader(self) -> &'static str {
        match self {
            Format::Jpeg => "jpegload_buffer",
            Format::Png => "pngload_buffer",
            Format::Webp => "webpload_buffer",
        }
    }

    /// The saver's operation name (`jpegsave`, ...).
    pub fn saver(self) -> &'static str {
        match self {
            Format::Jpeg => "jpegsave",
            Format::Png => "pngsave",
            Format::Webp => "webpsave",
        }
    }

    /// The format a file name or suffix asks for (`.jpg .jpeg .jpe .jfif .png .webp`, any case).
    pub fn from_suffix(name: &str) -> Option<Format> {
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        match ext.as_str() {
            "jpg" | "jpeg" | "jpe" | "jfif" => Some(Format::Jpeg),
            "png" => Some(Format::Png),
            "webp" => Some(Format::Webp),
            _ => None,
        }
    }
}

/// Pushes `"<path>: <what>"` and the system error line.
fn io_failure(path: &str, what: &str, e: &std::io::Error) -> Failed {
    errbuf::push(path, what);
    let system = e.to_string();
    errbuf::push(
        "system error",
        system.split(" (os error").next().unwrap_or(&system),
    );
    Failed
}

/// Reads a whole file for a format-specific loader (`jpegload` etc.).
pub(crate) fn read_for_loader(path: &str) -> Result<Vec<u8>, Failed> {
    std::fs::read(path).map_err(|e| io_failure(path, "unable to open for read", &e))
}

/// A file opened by the generic loader: its bytes, sniffed format and option items.
pub(crate) struct Opened {
    pub bytes: Vec<u8>,
    pub format: Format,
    pub load: Load,
}

/// What the generic file loader found.
pub(crate) enum Content {
    /// A JPEG, PNG or WebP file.
    Image(Opened),
    /// A matrix text file (`.con`, `.mat`).
    Matrix(Matrix),
}

/// Reads `name` (which may end in `[options]`), sniffs the format and applies the options.
/// Image formats only (the thumbnail loaders).
pub(crate) fn open_file(name: &str) -> Result<Opened, Failed> {
    let (path, options) = optstr::split_name(name);
    let bytes = read_generic(path)?;
    sniffed(path, options, bytes)
}

/// [`open_file`], plus the matrix text format (`VipsImage::new_from_file`).
pub(crate) fn open_any(name: &str) -> Result<Content, Failed> {
    let (path, options) = optstr::split_name(name);
    let bytes = read_generic(path)?;
    if matches!(codecs::sniff(&bytes), Sniffed::Unknown) {
        if let Some(item) = optstr::parse(options)
            .first()
            .filter(|_| matrix::sniff(&bytes))
        {
            return Err(optstr::unknown("matrixload", item));
        }
        match matrix::parse(&bytes) {
            Ok(Some(m)) => return Ok(Content::Matrix(m)),
            Ok(None) => {}
            Err(text) => {
                errbuf::push("matrixload", &text);
                return Err(Failed);
            }
        }
    }
    sniffed(path, options, bytes).map(Content::Image)
}

fn read_generic(path: &str) -> Result<Vec<u8>, Failed> {
    match std::fs::read(path) {
        Ok(b) => Ok(b),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            errbuf::push(
                "VipsForeignLoad",
                &format!("file \"{path}\" does not exist"),
            );
            Err(Failed)
        }
        Err(e) => Err(io_failure(path, "unable to open for read", &e)),
    }
}

fn sniffed(path: &str, options: &str, bytes: Vec<u8>) -> Result<Opened, Failed> {
    let format = match codecs::sniff(&bytes) {
        Sniffed::Known(f) => f,
        Sniffed::Unsupported(e) => {
            errbuf::push_core(&e);
            return Err(Failed);
        }
        Sniffed::Unknown => {
            errbuf::push(
                "VipsForeignLoad",
                &format!("\"{path}\" is not a known file format"),
            );
            return Err(Failed);
        }
    };
    let mut load = Load::defaults(format);
    load.apply(format, format.loader(), &optstr::parse(options))?;
    Ok(Opened {
        bytes,
        format,
        load,
    })
}

/// Sniffs in-memory bytes and applies a loader option string (`"shrink=2"` or `"[shrink=2]"`).
pub(crate) fn open_buffer(bytes: &[u8], option_str: &str) -> Result<(Format, Load), Failed> {
    let format = match codecs::sniff(bytes) {
        Sniffed::Known(f) => f,
        Sniffed::Unsupported(e) => {
            errbuf::push_core(&e);
            return Err(Failed);
        }
        Sniffed::Unknown => {
            errbuf::push("VipsForeignLoad", "buffer is not in a known format");
            return Err(Failed);
        }
    };
    let mut load = Load::defaults(format);
    load.apply(format, format.buffer_loader(), &optstr::parse(option_str))?;
    Ok((format, load))
}

/// Decodes with the loader for `format`, after the checks the reference makes first.
pub(crate) fn decode(format: Format, bytes: &[u8], load: &Load) -> Result<Image, Failed> {
    if format == Format::Jpeg && !matches!(load.shrink, 1 | 2 | 4 | 8) {
        errbuf::push(
            "VipsFormatLoadJpeg",
            &format!("bad shrink factor {}", load.shrink),
        );
        return Err(Failed);
    }
    let decoded = codecs::decode(format, bytes, load, &ThreadPool::current()).and_then(|image| {
        if load.autorotate {
            geometry::autorot(&image).map(|(upright, _, _)| upright)
        } else {
            Ok(image)
        }
    });
    decoded.map_err(|e| {
        errbuf::push_core(&e);
        Failed
    })
}

/// Encodes `image`.
pub(crate) fn encode(image: &Image, save: &Save) -> Result<Vec<u8>, Failed> {
    codecs::encode(image, save, &ThreadPool::current()).map_err(|e| {
        errbuf::push_core(&e);
        Failed
    })
}

/// Writes bytes to `path`.
pub(crate) fn write(path: &str, bytes: &[u8]) -> Result<(), Failed> {
    std::fs::write(path, bytes).map_err(|e| io_failure(path, "unable to open for write", &e))
}

/// The saver for a file name or buffer suffix (with optional `[options]`), or the reference's
/// "not a known file format" text. `domain_suffix` is `_target` for files, `_buffer` for buffers.
pub(crate) fn saver_for(name: &str, domain_suffix: &str) -> Result<(String, Save), Failed> {
    let (path, options) = optstr::split_name(name);
    let Some(format) = Format::from_suffix(path) else {
        errbuf::push(
            "VipsForeignSave",
            &format!("\"{path}\" is not a known file format"),
        );
        return Err(Failed);
    };
    let mut save = Save::plain(format);
    save.apply(
        &format!("{}{domain_suffix}", format.saver()),
        &optstr::parse(options),
    )?;
    Ok((path.to_string(), save))
}
