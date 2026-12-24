//! JPEG for swath: a decoder (baseline, extended 8-bit and progressive Huffman JPEG, DCT-domain
//! downscaling, parallel entropy decoding) and an encoder.
//!
//! `no_std` + `alloc`, no I/O: bytes in, pixels out. Parallel work goes through
//! [`swath_core::Executor`], and every executor gives the same bytes.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod dec;
pub mod enc;
pub(crate) mod meta;
pub mod tables;

pub use dec::{
    decode, decode_planar, read_header, ColourModel, Component, DecodeOptions, Decoded, FailOn,
    Header, Planar, PlanarRows,
};
