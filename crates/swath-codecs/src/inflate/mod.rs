//! A whole-buffer zlib/DEFLATE decoder (RFC 1950, RFC 1951) for streams whose decompressed
//! size is known up front, as a PNG's is from its header.
//!
//! It decodes straight into the caller's final buffer, which also serves as the 32 KiB history:
//! nothing is copied out of a ring. The input is a list of byte ranges of one buffer (a PNG's
//! IDAT payloads), read in place. Techniques (from libdeflate's design): a 64-bit bit buffer
//! refilled a word at a time without a branch on the bit count, two-level tables whose entries
//! carry the codeword length, extra-bit count and value together, up to three literals per
//! refill, and match copies in 16- or 8-byte words that may run past the match end (the space
//! after it is written later anyway). Near the end of the input or output a careful loop takes
//! over. Decoding can stop between symbols at a requested output position and resume, so that
//! a caller can consume what is final while it is still in cache.
use core::ops::Range;

mod bits;
mod block;
mod decode;
mod fast;
mod table;

use bits::Bits;
use table::{DIST_ENOUGH, LITLEN_ENOUGH};

/// Why a stream could not be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InflateError {
    /// A range of the input lies outside the buffer.
    BadRange,
    /// The zlib header is malformed, names another method, or asks for a preset dictionary.
    BadHeader,
    /// Block type 3.
    BadBlockType,
    /// A stored block's length and its complement disagree.
    BadStored,
    /// An over-subscribed or wrongly incomplete code, or a bad code-length sequence.
    BadCode,
    /// A symbol no code maps, or one the format does not allow.
    BadSymbol,
    /// A distance reaching before the start of the output.
    BadDistance,
    /// The decompressed data does not match the stream's Adler-32.
    BadChecksum,
    /// The stream produces more bytes than the output holds.
    OutputFull,
    /// The input ends before the stream does.
    Truncated,
}

impl core::fmt::Display for InflateError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "inflate: {self:?}")
    }
}

impl std::error::Error for InflateError {}

#[derive(Clone, Copy, PartialEq)]
enum State {
    /// Before a block header.
    Header,
    /// Inside a Huffman-coded block whose tables are loaded.
    Huffman,
    /// The final block has ended.
    Done,
    /// The trailer has been read.
    Finished(Progress),
}

/// Where decoding stands after [`Inflater::run`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// The stream continues; [`Inflater::position`] bytes are decoded.
    More,
    /// The stream ended. `adler` is the Adler-32 it carries (not checked against the output);
    /// `trailing` says whether input follows it.
    Done {
        /// The stream's Adler-32 of the decompressed data.
        adler: u32,
        /// Bytes follow the stream in the input.
        trailing: bool,
    },
}

/// A zlib stream being decoded into one output buffer.
pub struct Inflater<'a> {
    bits: Bits<'a>,
    state: State,
    last: bool,
    pos: usize,
    litlen: Box<[u32; LITLEN_ENOUGH]>,
    dist: Box<[u32; DIST_ENOUGH]>,
}

impl<'a> Inflater<'a> {
    /// Starts decoding the zlib stream made of `ranges` of `data`, in order. Reads the header.
    pub fn new(data: &'a [u8], ranges: &'a [Range<usize>]) -> Result<Self, InflateError> {
        let mut bits = Bits::new(data, ranges)?;
        let (cmf, flg) = (bits.take(8)?, bits.take(8)?);
        if cmf & 0x0F != 8 || cmf >> 4 > 7 || (cmf << 8 | flg) % 31 != 0 || flg & 0x20 != 0 {
            return Err(InflateError::BadHeader);
        }
        Ok(Self {
            bits,
            state: State::Header,
            last: false,
            pos: 0,
            litlen: Box::new([0; LITLEN_ENOUGH]),
            dist: Box::new([0; DIST_ENOUGH]),
        })
    }

    /// Bytes decoded so far: `out[..position()]` is final.
    pub fn position(&self) -> usize {
        self.pos
    }

    /// Decodes into `out` (the same buffer on every call) until at least `stop` bytes are
    /// decoded or the stream ends. Bytes past [`Inflater::position`] may be overwritten with
    /// scratch.
    pub fn run(&mut self, out: &mut [u8], stop: usize) -> Result<Progress, InflateError> {
        while self.pos < stop || matches!(self.state, State::Done | State::Finished(_)) {
            match self.state {
                State::Finished(p) => return Ok(p),
                State::Done => {
                    let p = self.finish()?;
                    self.state = State::Finished(p);
                }
                State::Header if self.last => self.state = State::Done,
                State::Header => self.header(out)?,
                State::Huffman => {
                    if self.decode(out, stop)? {
                        self.state = State::Header;
                    }
                }
            }
        }
        Ok(Progress::More)
    }

    fn header(&mut self, out: &mut [u8]) -> Result<(), InflateError> {
        let h = self.bits.take(3)?;
        self.last = h & 1 == 1;
        match h >> 1 {
            0 => {
                let len = block::stored_len(&mut self.bits)?;
                let dst = out
                    .get_mut(self.pos..self.pos + len)
                    .ok_or(InflateError::OutputFull)?;
                self.bits.bytes(dst)?;
                self.pos += len;
            }
            1 => {
                table::fixed(&mut self.litlen[..], &mut self.dist[..])?;
                self.state = State::Huffman;
            }
            2 => {
                block::dynamic(&mut self.bits, &mut self.litlen[..], &mut self.dist[..])?;
                self.state = State::Huffman;
            }
            _ => return Err(InflateError::BadBlockType),
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<Progress, InflateError> {
        self.bits.align();
        let mut a = [0u8; 4];
        self.bits.bytes(&mut a)?;
        Ok(Progress::Done {
            adler: u32::from_be_bytes(a),
            trailing: self.bits.trailing(),
        })
    }
}

/// Decodes a whole zlib stream of at most `max` bytes and checks its Adler-32.
pub fn zlib_decompress(input: &[u8], max: usize) -> Result<Vec<u8>, InflateError> {
    let whole = 0..input.len();
    let mut inflater = Inflater::new(input, core::slice::from_ref(&whole))?;
    let mut out = vec![0u8; max];
    match inflater.run(&mut out, usize::MAX)? {
        Progress::Done { adler, .. } => {
            out.truncate(inflater.position());
            if simd_adler32::adler32(&out.as_slice()) != adler {
                return Err(InflateError::BadChecksum);
            }
            Ok(out)
        }
        Progress::More => Err(InflateError::Truncated),
    }
}
