//! The zlib stream (RFC 1950) of the filtered scanlines, compressed as independent blocks on
//! the executor.
//!
//! The data is cut every [`BLOCK`] bytes, a size fixed by the data alone, never by the number of
//! workers, so every executor writes the same bytes. Each block is a raw DEFLATE stream (RFC
//! 1951) primed with the 32 KiB that precede it as a preset dictionary and ended by a sync flush
//! (an empty stored block, byte-aligned), except the last, which is finished. The concatenation
//! is one valid DEFLATE stream; the Adler-32 checksums of the blocks are combined.
use flate2::{Compress, Compression, FlushCompress, Status};
use swath_core::{Error, Executor, Job};

/// Bytes of filtered data per independently compressed block.
pub(crate) const BLOCK: usize = 1 << 20;
const WINDOW: usize = 32 * 1024;
const ADLER_MOD: u64 = 65521;

fn err(e: impl core::fmt::Display) -> Error {
    Error::new("pngsave", format!("deflate failed: {e}"))
}

fn deflate_block(input: &[u8], dict: &[u8], level: u32, last: bool) -> Result<Vec<u8>, Error> {
    let mut c = Compress::new(Compression::new(level), false);
    if !dict.is_empty() {
        c.set_dictionary(dict).map_err(err)?;
    }
    let flush = if last {
        FlushCompress::Finish
    } else {
        FlushCompress::Sync
    };
    let mut out = Vec::with_capacity(input.len() / 2 + 1024);
    loop {
        if out.capacity() - out.len() < 1024 {
            out.reserve(out.capacity().max(4096));
        }
        let consumed = usize::try_from(c.total_in()).map_err(err)?;
        let rest = input.get(consumed..).ok_or_else(|| err("input overrun"))?;
        let status = c.compress_vec(rest, &mut out, flush).map_err(err)?;
        let all_in = usize::try_from(c.total_in()).map_err(err)? == input.len();
        let room_left = out.len() < out.capacity();
        match status {
            Status::StreamEnd => return Ok(out),
            Status::Ok | Status::BufError if !last && all_in && room_left => return Ok(out),
            Status::Ok | Status::BufError => {}
        }
    }
}

/// Adler-32 of the concatenation of two runs, from theirs: with `A = 1 + Σd` and
/// `B = Σ prefix A`, `A = A1 + A2 − 1` and `B = B1 + B2 + len2·(A1 − 1)`, all mod 65521.
pub(crate) fn adler_combine(first: u32, second: u32, second_len: usize) -> u32 {
    let (a1, b1) = (u64::from(first & 0xFFFF), u64::from(first >> 16));
    let (a2, b2) = (u64::from(second & 0xFFFF), u64::from(second >> 16));
    let len = second_len as u64 % ADLER_MOD;
    let a = (a1 + a2 + ADLER_MOD - 1) % ADLER_MOD;
    let b = (b1 + b2 + len * ((a1 + ADLER_MOD - 1) % ADLER_MOD)) % ADLER_MOD;
    (b << 16 | a) as u32
}

fn header(level: u32) -> [u8; 2] {
    let flevel: u8 = match level {
        0 | 1 => 0,
        2..=5 => 1,
        6 => 2,
        _ => 3,
    };
    let cmf = 0x78u8;
    let mut flg = flevel << 6;
    let rem = (u16::from(cmf) * 256 + u16::from(flg)) % 31;
    if rem != 0 {
        flg += (31 - rem) as u8;
    }
    [cmf, flg]
}

type BlockResult = Option<Result<(Vec<u8>, u32), Error>>;

/// Compresses `data` at zlib `level` 0..=9 into a complete zlib stream.
pub(crate) fn zlib(data: &[u8], level: u32, exec: &dyn Executor) -> Result<Vec<u8>, Error> {
    let starts: Vec<usize> = (0..data.len().max(1)).step_by(BLOCK).collect();
    let mut results: Vec<BlockResult> = starts.iter().map(|_| None).collect();
    let jobs: Vec<Job<'_>> = starts
        .iter()
        .zip(results.iter_mut())
        .map(|(&start, slot)| {
            let end = (start + BLOCK).min(data.len());
            let last = end == data.len();
            let block = &data[start..end];
            let dict = &data[start.saturating_sub(WINDOW)..start];
            Box::new(move || {
                let compressed = deflate_block(block, dict, level, last);
                *slot = Some(compressed.map(|c| (c, simd_adler32::adler32(&block))));
            }) as Job<'_>
        })
        .collect();
    exec.run(jobs);
    let mut out = header(level).to_vec();
    let mut adler = 1u32;
    for (i, slot) in results.into_iter().enumerate() {
        let (bytes, block_adler) = slot.ok_or_else(|| err("block not run"))??;
        let start = starts[i];
        let len = (start + BLOCK).min(data.len()) - start;
        adler = adler_combine(adler, block_adler, len);
        out.extend_from_slice(&bytes);
    }
    out.extend_from_slice(&adler.to_be_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::ZlibDecoder;
    use std::io::Read;
    use swath_core::Sequential;

    #[test]
    fn adler_combine_matches_whole() {
        let data: Vec<u8> = (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let (a, b) = data.split_at(123_457);
        let whole = simd_adler32::adler32(&data.as_slice());
        let parts = adler_combine(
            simd_adler32::adler32(&a),
            simd_adler32::adler32(&b),
            b.len(),
        );
        assert_eq!(whole, parts);
        assert_eq!(
            adler_combine(1, simd_adler32::adler32(&data.as_slice()), data.len()),
            whole
        );
    }

    #[test]
    fn multi_block_stream_inflates_with_checksum() {
        let data: Vec<u8> = (0..(BLOCK * 2 + 5000))
            .map(|i| (i % 253) as u8 ^ (i / 4096) as u8)
            .collect();
        for level in [0, 1, 6, 9] {
            let z = zlib(&data, level, &Sequential).unwrap();
            let mut back = Vec::new();
            ZlibDecoder::new(z.as_slice())
                .read_to_end(&mut back)
                .unwrap();
            assert_eq!(back, data, "level {level}");
        }
        assert!(zlib(&[], 6, &Sequential).is_ok());
    }
}
