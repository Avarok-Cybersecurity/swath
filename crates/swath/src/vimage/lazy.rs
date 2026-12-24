//! Images not computed yet: a chain of row sources (a decoded JPEG's planes, crops, reduces,
//! convolutions) evaluated a band of rows at a time by whatever reads them
//! (docs/design/08-pipeline.md). A JPEG save pulls the rows through the chain into the encoder;
//! anything else materialises the image once, on first use, and keeps it.
use std::sync::{Arc, OnceLock};

use swath_core::image::Metadata;
use swath_core::strip::{materialise, ImageRows, RowSource};
use swath_core::{Image, Interpretation, Pixels};
use swath_jpeg::dec::Planar;

use crate::pool::ThreadPool;

/// The pixels of a [`crate::VipsImage`].
#[derive(Clone, Debug)]
pub(crate) enum Pix {
    /// In memory.
    Ready(Arc<Image>),
    /// Computed on demand.
    Lazy(Arc<Lazy>),
}

/// A uchar image computed on demand.
#[derive(Debug)]
pub(crate) struct Lazy {
    rows: Arc<dyn RowSource>,
    pub(crate) interpretation: Interpretation,
    pub(crate) meta: Metadata,
    /// The decoded JPEG these are the pixels of, when nothing has been applied to it.
    pub(crate) jpeg: Option<Arc<Planar>>,
    done: OnceLock<Arc<Image>>,
}

impl Lazy {
    pub(crate) fn new(
        rows: Arc<dyn RowSource>,
        interpretation: Interpretation,
        meta: Metadata,
        jpeg: Option<Arc<Planar>>,
    ) -> Self {
        Self {
            rows,
            interpretation,
            meta,
            jpeg,
            done: OnceLock::new(),
        }
    }

    /// Width, height and bands.
    pub(crate) fn dims(&self) -> (u32, u32, u32) {
        let r = &self.rows;
        (r.width() as u32, r.height() as u32, r.bands() as u32)
    }

    /// The image, computed on the current thread pool the first time.
    pub(crate) fn image(&self) -> &Arc<Image> {
        self.done.get_or_init(|| {
            let (w, h, b) = self.dims();
            let px = materialise(&*self.rows, &ThreadPool::current());
            // A source is at least 1 × 1 × 1 and `materialise` fills every sample of it.
            let mut image = Image::new(w, h, b, self.interpretation, Pixels::U8(px))
                .expect("materialised rows fill the image");
            image.meta = self.meta.clone();
            Arc::new(image)
        })
    }

    /// The samples, without keeping them when they were not computed yet.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        match self.done.get().map(|i| i.pixels()) {
            Some(Pixels::U8(v)) => v.clone(),
            _ => materialise(&*self.rows, &ThreadPool::current()),
        }
    }

    /// The rows still to compute; `None` once the image is in memory.
    pub(crate) fn pending(&self) -> Option<&Arc<dyn RowSource>> {
        self.done.get().is_none().then_some(&self.rows)
    }
}

impl Pix {
    /// The image, computing it if needed.
    pub(crate) fn image(&self) -> &Arc<Image> {
        match self {
            Pix::Ready(image) => image,
            Pix::Lazy(lazy) => lazy.image(),
        }
    }

    /// The pixels as rows a fused operation reads: the chain itself while it is not computed,
    /// else the uchar image in memory. `None` for other formats.
    pub(crate) fn rows(&self) -> Option<Arc<dyn RowSource>> {
        match self {
            Pix::Lazy(lazy) if lazy.pending().is_some() => lazy.pending().cloned(),
            _ => {
                let image = Arc::clone(self.image());
                let rows: Arc<dyn RowSource> = Arc::new(ImageRows::new(image).ok()?);
                Some(rows)
            }
        }
    }

    /// The chain behind a lazy image not computed yet.
    pub(crate) fn pending(&self) -> Option<&Arc<dyn RowSource>> {
        match self {
            Pix::Lazy(lazy) => lazy.pending(),
            Pix::Ready(_) => None,
        }
    }
}
