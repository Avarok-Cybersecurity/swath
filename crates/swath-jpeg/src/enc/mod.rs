//! Baseline sequential JPEG encoder (ITU-T T.81 SOF0, Huffman coded).
//!
//! Pipeline, in integer arithmetic: JFIF RGB→YCbCr, edge replication to whole MCUs, 4:2:0 by
//! 2×2 box averaging, the accurate-integer forward DCT with its scale folded into the
//! quantiser, quantisation by reciprocal multiply — all in parallel bands of MCU rows — then
//! segment-parallel Huffman coding without restart markers (see `scan`). The bytes never depend on the [`Executor`].
//!
//! Segments: SOI, JFIF APP0 (if asked), APP1 EXIF, APP1 XMP, APP2 ICC chunks (as `keep`
//! says), DQT, SOF0, DHT, DRI (if restarts), SOS, entropy-coded data, EOI.
use alloc::vec::Vec;

use swath_core::{Error, Executor};

use swath_core::image::Metadata;

use crate::dec::Planar;
use crate::tables;

mod bits;
mod blocks;
mod colour;
mod entropy;
mod fdct;
mod feed;
mod frame;
mod huff;
mod markers;
mod options;
mod planes;
mod quant;
mod scan;
mod stream;

pub use options::{EncodeInput, EncodeOptions, EncodeRows, InputColour, Jfif, Keep, Subsample};

use entropy::SLOTS;
use feed::Source;
use frame::Frame;
use huff::{CodeTable, HuffSpec};

/// Encodes `input` as a baseline JPEG.
///
/// Errors: bad dimensions or sample count, CMYK input, out-of-range options, the unsupported
/// options (`interlace`, `trellis_quant`, `overshoot_deringing`, `optimize_scans`,
/// `quant_table ≠ 0`), and metadata that does not fit its segments.
pub fn encode<E: Executor + ?Sized>(
    input: &EncodeInput<'_>,
    opts: &EncodeOptions,
    exec: &E,
) -> Result<Vec<u8>, Error> {
    input.check()?;
    encode_source(&Source::slice(input), opts, exec)
}

/// [`encode`] of rows read from a [`swath_core::strip::RowSource`] one MCU row at a time; the
/// bytes are those of [`encode`] over the materialised rows, with the same errors.
pub fn encode_rows<E: Executor + ?Sized>(
    input: &EncodeRows<'_>,
    opts: &EncodeOptions,
    exec: &E,
) -> Result<Vec<u8>, Error> {
    input.check()?;
    encode_source(&Source::rows(input), opts, exec)
}

/// [`encode`] of a decoded JPEG's own planes, when they are the frame's components: grey, or
/// JFIF YCbCr with Y at full size and chroma at the frame's sampling or finer by 2 on either
/// axis or both (averaged down to 4:2:0 in the plane domain). No colour conversion either way,
/// so the bytes are not those of [`encode`] over the decoded pixels, but closer to the source
/// (docs/design/08-pipeline.md). `Ok(None)` when the planes do not qualify: encode the pixels.
///
/// Errors: those of [`encode`] for the image's size and these options.
pub fn encode_planar<E: Executor + ?Sized>(
    planar: &Planar,
    meta: &Metadata,
    opts: &EncodeOptions,
    exec: &E,
) -> Result<Option<Vec<u8>>, Error> {
    let Some(comps) = planar.ycc() else {
        return Ok(None);
    };
    let (w, h) = (planar.width, planar.height);
    let input = Source::planes(w, h, &comps, meta);
    options::check_shape(input.colour, w.into(), h.into())?;
    if !planes::fits(&comps, w as usize, h as usize, opts.plan()?.chroma_420) {
        return Ok(None);
    }
    encode_source(&input, opts, exec).map(Some)
}

fn encode_source<E: Executor + ?Sized>(
    input: &Source<'_>,
    opts: &EncodeOptions,
    exec: &E,
) -> Result<Vec<u8>, Error> {
    let plan = opts.plan()?;
    let colour = input.colour == InputColour::Rgb;
    let frame = Frame::new(
        input.width as usize,
        input.height as usize,
        colour,
        plan.chroma_420,
    );
    let quant = quant::Quant::new(plan.quality);
    let restart = usize::from(plan.restart);

    let sets = if colour { 2 } else { 1 };
    let coefs =
        (plan.optimize || restart > 0).then(|| blocks::coefficients(exec, input, &frame, &quant));
    let specs: Vec<HuffSpec> = if let (true, Some(coefs)) = (plan.optimize, &coefs) {
        let freq = scan::count(exec, &frame, coefs, restart);
        freq.iter().take(2 * sets).map(HuffSpec::optimal).collect()
    } else {
        [
            tables::DC_LUMA,
            tables::AC_LUMA,
            tables::DC_CHROMA,
            tables::AC_CHROMA,
        ]
        .iter()
        .take(2 * sets)
        .map(HuffSpec::standard)
        .collect()
    };
    let codes = code_tables(&specs)?;
    let data = match &coefs {
        Some(coefs) => scan::encode(exec, &frame, coefs, restart, &codes),
        None => stream::encode(exec, input, &frame, &quant, &codes),
    };

    let mut out = Vec::with_capacity(data.len() + 2048);
    markers::header(&mut out, input.meta, opts.jfif, opts.keep)?;
    markers::dqt(&mut out, &quant.zigzag[..sets])?;
    markers::sof0(&mut out, &frame)?;
    markers::dht(&mut out, &specs)?;
    markers::dri(&mut out, plan.restart)?;
    markers::sos(&mut out, &frame)?;
    out.extend_from_slice(&data);
    out.extend_from_slice(&[0xFF, tables::EOI]);
    Ok(out)
}

/// Code tables for every slot; slots a grey image does not use repeat the luminance ones.
fn code_tables(specs: &[HuffSpec]) -> Result<[CodeTable; SLOTS], Error> {
    let mut t: Vec<CodeTable> = specs
        .iter()
        .map(HuffSpec::code_table)
        .collect::<Result<_, _>>()?;
    while t.len() < SLOTS {
        let again = t[t.len() - 2].clone();
        t.push(again);
    }
    t.try_into()
        .map_err(|_| Error::new("jpegsave", "Huffman table count"))
}
