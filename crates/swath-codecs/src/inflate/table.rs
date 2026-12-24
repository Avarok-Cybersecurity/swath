//! Canonical Huffman decode tables (RFC 1951 clause 3.2.2) in the layout the decode loops read:
//! one `u32` entry per index of the next `MAIN` input bits (LSB first), with second-level
//! tables after the main one for codes longer than `MAIN` bits.
//!
//! Entry layout: bits 0..=4 the bits to consume (codeword plus extra bits), bits 8..=11 the
//! codeword length (or, for a subtable pointer, the subtable's index bits), bits 12..=15 flags,
//! bits 16..=31 the value (literal byte, length or distance base, or subtable start).
use super::InflateError;

/// The entry is a literal byte.
pub(super) const LITERAL: u32 = 1 << 15;
/// The entry points to a second-level table.
pub(super) const SUBTABLE: u32 = 1 << 14;
/// The entry is the end-of-block symbol.
pub(super) const END: u32 = 1 << 13;
/// No code maps here, or the symbol is not allowed (litlen 286/287, distance 30/31).
pub(super) const INVALID: u32 = 1 << 12;
/// Anything but a literal or a plain length/distance.
pub(super) const EXCEPTIONAL: u32 = SUBTABLE | END | INVALID;

/// Main-table index bits of the literal/length and distance tables.
pub(super) const LITLEN_BITS: u32 = 11;
pub(super) const DIST_BITS: u32 = 8;
/// Largest possible table sizes for 288 / 32 symbols of at most 15 bits with those main sizes
/// (the counts zlib's `enough` program gives).
pub(super) const LITLEN_ENOUGH: usize = 2342;
pub(super) const DIST_ENOUGH: usize = 402;

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

/// Which alphabet a table decodes: it fixes each symbol's value, extra bits and flags.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Alphabet {
    /// Code lengths 0..=18 (clause 3.2.7): the value is the symbol.
    CodeLengths,
    /// Literals 0..=255, end of block 256, lengths 257..=285.
    LitLen,
    /// Distances 0..=29.
    Dist,
}

fn entry(value: u32, cwlen: u32, extra: u32, flags: u32) -> u32 {
    value << 16 | flags | cwlen << 8 | (cwlen + extra)
}

fn symbol_entry(alphabet: Alphabet, sym: usize, cwlen: u32) -> u32 {
    match alphabet {
        Alphabet::CodeLengths => entry(sym as u32, cwlen, 0, 0),
        Alphabet::LitLen => match sym {
            0..=255 => entry(sym as u32, cwlen, 0, LITERAL),
            256 => entry(0, cwlen, 0, END),
            257..=285 => entry(
                u32::from(LEN_BASE[sym - 257]),
                cwlen,
                u32::from(LEN_EXTRA[sym - 257]),
                0,
            ),
            _ => INVALID,
        },
        Alphabet::Dist => match sym {
            0..=29 => entry(
                u32::from(DIST_BASE[sym]),
                cwlen,
                u32::from(DIST_EXTRA[sym]),
                0,
            ),
            _ => INVALID,
        },
    }
}

fn reverse(code: u32, len: u32) -> usize {
    ((code as u16).reverse_bits() >> (16 - len)) as usize
}

/// Fills `table` (main part `1 << main` entries, then subtables) from the code lengths.
/// Over-subscribed codes are refused; an incomplete code is accepted only when it is empty or
/// its longest code is one bit (zlib's rule), and its missing entries are [`INVALID`].
pub(super) fn build(
    lens: &[u8],
    main: u32,
    alphabet: Alphabet,
    table: &mut [u32],
) -> Result<(), InflateError> {
    let mut count = [0u16; 16];
    for &l in lens {
        *count.get_mut(usize::from(l)).ok_or(InflateError::BadCode)? += 1;
    }
    count[0] = 0;
    let mut left: i32 = 1;
    for &c in &count[1..] {
        left = (left << 1) - i32::from(c);
        if left < 0 {
            return Err(InflateError::BadCode);
        }
    }
    let longest = (1..16).rev().find(|&l| count[l] > 0).unwrap_or(0);
    let used: u16 = count.iter().sum();
    if left > 0 && used > 0 && (alphabet == Alphabet::CodeLengths || longest != 1) {
        return Err(InflateError::BadCode);
    }
    let size = 1usize << main;
    table
        .get_mut(..size)
        .ok_or(InflateError::BadCode)?
        .fill(INVALID);
    // Symbols sorted by (length, symbol): canonical order.
    let mut offset = [0usize; 17];
    for l in 1..16 {
        offset[l + 1] = offset[l] + usize::from(count[l]);
    }
    let mut sorted = [0u16; 288];
    for (sym, &l) in lens.iter().enumerate().filter(|(_, &l)| l > 0) {
        let slot = &mut offset[usize::from(l)];
        *sorted.get_mut(*slot).ok_or(InflateError::BadCode)? = sym as u16;
        *slot += 1;
    }
    let mut remaining = count;
    let (mut code, mut len, mut placed_of_len) = (0u32, 1u32, 0u16);
    let (mut next_free, mut prefix, mut sub_start, mut sub_bits) = (size, u32::MAX, 0usize, 0u32);
    for &sym in &sorted[..usize::from(used)] {
        while placed_of_len == count[len as usize] {
            (code, len, placed_of_len) = ((code + u32::from(placed_of_len)) << 1, len + 1, 0);
        }
        let this = code + u32::from(placed_of_len);
        placed_of_len += 1;
        if len <= main {
            let e = symbol_entry(alphabet, usize::from(sym), len);
            let mut i = reverse(this, len);
            while i < size {
                table[i] = e;
                i += 1 << len;
            }
            continue;
        }
        let high = this >> (len - main);
        if high != prefix {
            prefix = high;
            sub_bits = len - main;
            let mut room: i32 = 1 << sub_bits;
            while sub_bits + main < 15 {
                room -= i32::from(remaining[(sub_bits + main) as usize]);
                if room <= 0 {
                    break;
                }
                sub_bits += 1;
                room <<= 1;
            }
            sub_start = next_free;
            next_free += 1 << sub_bits;
            table
                .get_mut(sub_start..next_free)
                .ok_or(InflateError::BadCode)?
                .fill(INVALID);
            table[reverse(high, main)] = (sub_start as u32) << 16 | SUBTABLE | sub_bits << 8 | main;
        }
        remaining[len as usize] -= 1;
        let rest = len - main;
        let e = symbol_entry(alphabet, usize::from(sym), rest);
        let mut i = reverse(this & ((1 << rest) - 1), rest);
        while i < 1 << sub_bits {
            table[sub_start + i] = e;
            i += 1 << rest;
        }
    }
    Ok(())
}

/// The fixed codes of clause 3.2.6.
pub(super) fn fixed(litlen: &mut [u32], dist: &mut [u32]) -> Result<(), InflateError> {
    let mut lens = [8u8; 288];
    lens[144..256].fill(9);
    lens[256..280].fill(7);
    build(&lens, LITLEN_BITS, Alphabet::LitLen, litlen)?;
    build(&[5u8; 32], DIST_BITS, Alphabet::Dist, dist)
}
