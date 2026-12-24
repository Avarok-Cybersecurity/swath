//! Block headers (RFC 1951 clause 3.2.3): stored blocks, and the code-length code of dynamic
//! blocks (clause 3.2.7) from which the two decode tables are built.
use super::bits::Bits;
use super::table::{build, Alphabet, DIST_BITS, INVALID, LITLEN_BITS};
use super::InflateError;

/// Order in which the code-length code lengths are sent.
const ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];
const CL_BITS: u32 = 7;

/// Reads a dynamic block's header and builds its tables.
pub(super) fn dynamic(
    bits: &mut Bits<'_>,
    litlen: &mut [u32],
    dist: &mut [u32],
) -> Result<(), InflateError> {
    let nlit = bits.take(5)? as usize + 257;
    let ndist = bits.take(5)? as usize + 1;
    let ncl = bits.take(4)? as usize + 4;
    if nlit > 286 || ndist > 30 {
        return Err(InflateError::BadCode);
    }
    let mut cl_lens = [0u8; 19];
    for &i in &ORDER[..ncl] {
        cl_lens[i] = bits.take(3)? as u8;
    }
    let mut cl_table = [0u32; 1 << CL_BITS];
    build(&cl_lens, CL_BITS, Alphabet::CodeLengths, &mut cl_table)?;
    let mut lens = [0u8; 286 + 30];
    let total = nlit + ndist;
    let mut i = 0;
    while i < total {
        if bits.left < 14 {
            bits.refill_slow()?;
        }
        let e = cl_table[(bits.buf & ((1 << CL_BITS) - 1)) as usize];
        if e & INVALID != 0 {
            return Err(InflateError::BadCode);
        }
        bits.consume(e & 0x1F);
        let (value, run) = match e >> 16 {
            sym @ 0..=15 => (sym as u8, 1),
            16 => {
                let prev = *i
                    .checked_sub(1)
                    .and_then(|p| lens.get(p))
                    .ok_or(InflateError::BadCode)?;
                (prev, 3 + bits.take(2)? as usize)
            }
            17 => (0, 3 + bits.take(3)? as usize),
            _ => (0, 11 + bits.take(7)? as usize),
        };
        lens.get_mut(i..i + run)
            .filter(|_| i + run <= total)
            .ok_or(InflateError::BadCode)?
            .fill(value);
        i += run;
    }
    if lens[256] == 0 {
        return Err(InflateError::BadCode);
    }
    build(&lens[..nlit], LITLEN_BITS, Alphabet::LitLen, litlen)?;
    build(&lens[nlit..total], DIST_BITS, Alphabet::Dist, dist)
}

/// Reads a stored block's LEN/NLEN after aligning to a byte, and returns LEN.
pub(super) fn stored_len(bits: &mut Bits<'_>) -> Result<usize, InflateError> {
    bits.align();
    let mut h = [0u8; 4];
    bits.bytes(&mut h)?;
    let (len, nlen) = (
        u16::from_le_bytes([h[0], h[1]]),
        u16::from_le_bytes([h[2], h[3]]),
    );
    if len != !nlen {
        return Err(InflateError::BadStored);
    }
    Ok(usize::from(len))
}
