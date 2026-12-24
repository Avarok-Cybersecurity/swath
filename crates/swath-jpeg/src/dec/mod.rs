//! The JPEG decoder: ITU-T T.81 baseline, extended (8-bit) and progressive Huffman processes,
//! with libvips' loading policy (docs/spec/05-codecs.md).
//!
//! Pipeline: marker walk (`parse`) → entropy decoding of each scan into coefficient planes
//! (sequential, restart-split or speculative parallel for sequential scans, see `parallel`) →
//! band-parallel inverse DCT, upsampling and colour conversion (`render`).
use alloc::string::String;
use alloc::vec::Vec;

use swath_core::image::Interpretation;
use swath_core::{Error, Executor};

mod assemble;
mod bits;
mod block;
mod colour;
mod frame;
mod geom;
mod huffman;
mod idct;
mod idct_reduced;
mod parallel;
mod parse;
mod planar;
mod progressive;
mod render;
mod scatter;
mod segment;
mod sink;
mod speculate;
mod stream;
mod tables_in;
mod types;
mod upsample;

pub use colour::ColourModel;
pub use frame::Component;
pub(crate) use planar::CompView;
pub use planar::{Planar, PlanarRows};
pub use types::{DecodeOptions, Decoded, FailOn, Header};

use block::Status;
use geom::{Coefs, Geometry};
use parse::Parsed;

/// An error in the `jpegload` domain.
pub(crate) fn err(msg: impl Into<String>) -> Error {
    Error::new("jpegload", msg)
}

fn interpretation(model: ColourModel) -> Interpretation {
    match model {
        ColourModel::Grey => Interpretation::BW,
        ColourModel::YCbCr | ColourModel::Rgb => Interpretation::Srgb,
        ColourModel::Cmyk | ColourModel::Ycck => Interpretation::Cmyk,
    }
}

fn model_of(p: &Parsed) -> ColourModel {
    ColourModel::of(&p.frame, p.meta.has_jfif(), p.meta.adobe)
}

/// Reads the headers up to the first scan, without decoding it.
pub fn read_header(data: &[u8]) -> Result<Header, Error> {
    let p = parse::parse(data, true, &swath_core::Sequential)?;
    let colour = model_of(&p);
    Ok(Header {
        width: p.frame.width,
        height: p.frame.height,
        components: p.frame.comps.clone(),
        progressive: p.frame.progressive,
        restart_interval: p.restart,
        colour,
        interpretation: interpretation(colour),
        chroma_subsample: p.frame.subsample_name(),
        meta: p.meta.finish(),
    })
}

/// Decodes `data`. Work is split into jobs for `exec`; the result does not depend on it.
pub fn decode<E: Executor + ?Sized>(
    data: &[u8],
    opts: &DecodeOptions,
    exec: &E,
) -> Result<Decoded, Error> {
    decode_planar(data, opts, exec).map(|p| p.assemble(exec))
}

/// Decodes `data` up to the sample planes: every error [`decode`] can return is returned here,
/// and what is left (upsampling, colour conversion) cannot fail. Its rows come from
/// [`PlanarRows`] or, all at once, [`Planar::assemble`].
pub fn decode_planar<E: Executor + ?Sized>(
    data: &[u8],
    opts: &DecodeOptions,
    exec: &E,
) -> Result<Planar, Error> {
    let denom = opts.scale_denom as u32;
    if !matches!(denom, 1 | 2 | 4 | 8) {
        return Err(err(alloc::format!(
            "shrink must be 1, 2, 4 or 8, not {denom}"
        )));
    }
    let p = parse::parse(data, false, exec)?;
    let f = &p.frame;
    if f.width as u64 * f.height as u64 > opts.pixel_limit {
        return Err(err(alloc::format!(
            "image is {}x{}, more pixels than the limit {}",
            f.width,
            f.height,
            opts.pixel_limit
        )));
    }
    let (out_w, out_h) = ((f.width / denom) as usize, (f.height / denom) as usize);
    if out_w == 0 || out_h == 0 {
        return Err(err("bad dimensions"));
    }
    let quant = p
        .quant
        .iter()
        .map(|q| {
            q.map(|q| q.map(i32::from))
                .ok_or_else(|| err("Quantization table not defined"))
        })
        .collect::<Result<Vec<[i32; 64]>, Error>>();
    let model = model_of(&p);
    // libvips inverts every 4-component JPEG on load, Adobe APP14 marker or not (measured:
    // byte-identical output with and without the marker; 2.6 dB against the stored values).
    let layout = assemble::Layout {
        model,
        invert: true,
        out_w,
        out_h,
    };
    let mut planes = render::Planes::new(f, denom);
    let mut status = Status {
        truncated: p.truncated,
        corrupt: false,
    };
    let mut parallel_scans = 0;
    match (&p.scans[..], &quant) {
        // One sequential scan of every component, on one worker: a single pass.
        ([scan], Ok(quant))
            if !f.progressive && scan.comps.len() == f.comps.len() && exec.workers() <= 1 =>
        {
            let geo = Geometry::new(f, scan);
            let mut sink = stream::PixelSink::new(&mut planes, quant);
            status = status.or(block::decode_scan(scan, &geo, &p.huffs, &mut sink));
            check_fail_on(opts.fail_on, status, p.junk)?;
        }
        _ => {
            // Sequential scans of a component sampled 1×1 store DC coefficients only;
            // progressive refinement scans read the AC coefficients earlier scans stored.
            let dc_only: Vec<bool> = planes
                .plans
                .iter()
                .map(|c| c.dc_only() && !f.progressive)
                .collect();
            let mut coefs = Coefs::new(f, &dc_only);
            for scan in &p.scans {
                let geo = Geometry::new(f, scan);
                let st = if f.progressive {
                    progressive::decode_scan(scan, &geo, &p.huffs, &mut coefs)?
                } else {
                    let (st, split) = parallel::decode_scan(exec, scan, &geo, &p.huffs, &mut coefs);
                    parallel_scans += split as u32;
                    st
                };
                status = status.or(st);
                if st.truncated || st.corrupt {
                    break;
                }
            }
            check_fail_on(opts.fail_on, status, p.junk)?;
            render::idct_planes(
                exec,
                &coefs,
                quant.as_ref().map_err(Clone::clone)?,
                &mut planes,
            );
        }
    };
    Ok(Planar {
        width: out_w as u32,
        height: out_h as u32,
        bands: model.bands() as u32,
        interpretation: interpretation(model),
        meta: p.meta.finish(),
        truncated: status.truncated || status.corrupt,
        progressive: f.progressive,
        parallel_scans,
        planes,
        layout,
        full_w: (f.width as usize).div_ceil(denom as usize),
    })
}

fn check_fail_on(fail_on: FailOn, s: Status, junk: bool) -> Result<(), Error> {
    let strict = |level: FailOn| fail_on != FailOn::None && level_of(fail_on) >= level_of(level);
    if s.truncated && strict(FailOn::Truncated) {
        return Err(err("premature end of JPEG image"));
    }
    if s.corrupt && strict(FailOn::Error) {
        return Err(err("Corrupt JPEG data"));
    }
    if junk && strict(FailOn::Warning) {
        return Err(err("Corrupt JPEG data: extraneous bytes before marker"));
    }
    Ok(())
}

fn level_of(f: FailOn) -> u8 {
    match f {
        FailOn::None => 0,
        FailOn::Truncated => 1,
        FailOn::Error => 2,
        FailOn::Warning => 3,
    }
}

#[cfg(test)]
mod tests;
