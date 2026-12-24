//! Decoding to and encoding from a [`VipsImage`], lazy or in memory: the reference's checks,
//! then the pure codecs, failures pushed to the error buffer.
use std::sync::Arc;

use swath_jpeg::dec::{Planar, PlanarRows};

use super::{Failed, Format, Load, Save};
use crate::backend::{codecs, geometry};
use crate::pool::ThreadPool;
use crate::{errbuf, VipsImage};

/// Decodes with the loader for `format`, after the checks the reference makes first. A JPEG
/// that is not autorotated is decoded to its planes and converted to RGB when read.
pub(crate) fn decode(format: Format, bytes: &[u8], load: &Load) -> Result<VipsImage, Failed> {
    if format == Format::Jpeg && !matches!(load.shrink, 1 | 2 | 4 | 8) {
        errbuf::push(
            "VipsFormatLoadJpeg",
            &format!("bad shrink factor {}", load.shrink),
        );
        return Err(Failed);
    }
    let ex = ThreadPool::current();
    let decoded = if format == Format::Jpeg && !load.autorotate {
        codecs::jpeg_planar(bytes, load.shrink as u8, load, &ex).map(lazy_jpeg)
    } else {
        codecs::decode(format, bytes, load, &ex)
            .and_then(|image| {
                if load.autorotate {
                    geometry::autorot(&image).map(|(upright, _, _)| upright)
                } else {
                    Ok(image)
                }
            })
            .map(VipsImage::from)
    };
    decoded.map_err(|e| {
        errbuf::push_core(&e);
        Failed
    })
}

fn lazy_jpeg(planar: Planar) -> VipsImage {
    let (interp, meta) = (planar.interpretation, planar.meta.clone());
    VipsImage::lazy(Arc::new(PlanarRows::new(Arc::new(planar))), interp, meta)
}

/// Encodes `image`; a lazy image saved as JPEG streams its rows into the encoder.
pub(crate) fn encode(image: &VipsImage, save: &Save) -> Result<Vec<u8>, Failed> {
    let ex = ThreadPool::current();
    let rows = image.pending().filter(|r| matches!(r.bands(), 1 | 3));
    let out = match (save, rows) {
        (Save::Jpeg(o), Some(rows)) => codecs::jpeg_rows(&**rows, image.meta(), o, &ex),
        _ => codecs::encode(image.as_image(), save, &ex),
    };
    out.map_err(|e| {
        errbuf::push_core(&e);
        Failed
    })
}
