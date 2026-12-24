//! A tiny test-only DEFLATE writer: stored blocks and fixed-code blocks with any literal and
//! match sequence, so that every length and distance (and invalid symbols) can be written on
//! purpose. Streams are wrapped as zlib (RFC 1950) with a correct Adler-32 unless asked not to.
#![allow(dead_code)]

/// One symbol of a fixed-code block.
#[derive(Clone, Copy, Debug)]
pub enum Op {
    Lit(u8),
    /// (length 3..=258, distance 1..=32768)
    Match(u16, u16),
    /// A raw literal/length symbol (for 286/287), then a raw distance symbol if `Some`.
    Raw(u16, Option<u8>),
}

#[derive(Default)]
pub struct BitWriter {
    pub out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl BitWriter {
    pub fn put(&mut self, v: u32, bits: u32) {
        self.acc |= u64::from(v) << self.n;
        self.n += bits;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }
    /// A Huffman code, sent MSB first.
    pub fn code(&mut self, code: u32, len: u32) {
        let rev = (code as u16).reverse_bits() >> (16 - len);
        self.put(u32::from(rev), len);
    }
    pub fn align(&mut self) {
        if self.n > 0 {
            self.put(0, 8 - self.n);
        }
    }
}

fn fixed_litlen(w: &mut BitWriter, sym: u16) {
    let s = u32::from(sym);
    match sym {
        0..=143 => w.code(0x30 + s, 8),
        144..=255 => w.code(0x190 + s - 144, 9),
        256..=279 => w.code(s - 256, 7),
        _ => w.code(0xC0 + s - 280, 8),
    }
}

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

/// Writes one fixed-code block (header bits included).
pub fn fixed_block(w: &mut BitWriter, ops: &[Op], last: bool) {
    w.put(u32::from(last) | 2, 3);
    for &op in ops {
        match op {
            Op::Lit(b) => fixed_litlen(w, u16::from(b)),
            Op::Match(len, dist) => {
                let li = LEN_BASE.iter().rposition(|&b| b <= len).unwrap();
                fixed_litlen(w, 257 + li as u16);
                w.put(u32::from(len - LEN_BASE[li]), LEN_EXTRA[li]);
                let di = DIST_BASE.iter().rposition(|&b| b <= dist).unwrap();
                w.code(di as u32, 5);
                w.put(u32::from(dist - DIST_BASE[di]), DIST_EXTRA[di]);
            }
            Op::Raw(sym, dist) => {
                fixed_litlen(w, sym);
                if let Some(d) = dist {
                    w.code(u32::from(d), 5);
                }
            }
        }
    }
    fixed_litlen(w, 256);
}

/// Writes one stored block.
pub fn stored_block(w: &mut BitWriter, data: &[u8], last: bool) {
    w.put(u32::from(last), 3);
    w.align();
    let len = data.len() as u16;
    w.put(u32::from(len), 16);
    w.put(u32::from(!len), 16);
    w.out.extend_from_slice(data);
}

/// What `ops` decode to (matches must not reach before the start).
pub fn expand(ops: &[Op], out: &mut Vec<u8>) {
    for &op in ops {
        match op {
            Op::Lit(b) => out.push(b),
            Op::Match(len, dist) => {
                for _ in 0..len {
                    out.push(out[out.len() - usize::from(dist)]);
                }
            }
            Op::Raw(..) => {}
        }
    }
}

/// Wraps raw DEFLATE bytes as a zlib stream with the Adler-32 of `data`.
pub fn zlib_wrap(mut w: BitWriter, data: &[u8]) -> Vec<u8> {
    w.align();
    let mut z = vec![0x78, 0x01];
    z.extend_from_slice(&w.out);
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&(b << 16 | a).to_be_bytes());
    z
}
