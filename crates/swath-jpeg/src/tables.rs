//! Constants shared by the decoder and the encoder: marker codes, the zig-zag order and the
//! example tables of ITU-T T.81 Annex K.

/// Start of image.
pub const SOI: u8 = 0xD8;
/// End of image.
pub const EOI: u8 = 0xD9;
/// Start of scan.
pub const SOS: u8 = 0xDA;
/// Define quantisation tables.
pub const DQT: u8 = 0xDB;
/// Define number of lines.
pub const DNL: u8 = 0xDC;
/// Define restart interval.
pub const DRI: u8 = 0xDD;
/// Define Huffman tables.
pub const DHT: u8 = 0xC4;
/// Define arithmetic conditioning.
pub const DAC: u8 = 0xCC;
/// Baseline DCT frame.
pub const SOF0: u8 = 0xC0;
/// Extended sequential DCT frame, Huffman coding.
pub const SOF1: u8 = 0xC1;
/// Progressive DCT frame, Huffman coding.
pub const SOF2: u8 = 0xC2;
/// Lossless (sequential) frame, Huffman coding.
pub const SOF3: u8 = 0xC3;
/// First restart marker; RST0..RST7 are `RST0..=RST0 + 7`.
pub const RST0: u8 = 0xD0;
/// First application segment; APP0..APP15 are `APP0..=APP0 + 15`.
pub const APP0: u8 = 0xE0;
/// APP1: EXIF and XMP.
pub const APP1: u8 = 0xE1;
/// APP2: ICC profile.
pub const APP2: u8 = 0xE2;
/// APP14: Adobe.
pub const APP14: u8 = 0xEE;
/// Comment.
pub const COM: u8 = 0xFE;

/// `ZIGZAG[k]` is the natural (row-major) index of the `k`-th coefficient in zig-zag order
/// (T.81 Figure A.6).
pub const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// Luminance quantisation table of T.81 Table K.1, natural order.
pub const LUMA_QUANT: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113,
    92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

/// Chrominance quantisation table of T.81 Table K.2, natural order.
pub const CHROMA_QUANT: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

/// A Huffman table as T.81 specifies it: `bits[i]` codes of length `i + 1`, then the values.
#[derive(Clone, Copy, Debug)]
pub struct HuffSpec {
    /// Number of codes of each length 1..=16.
    pub bits: [u8; 16],
    /// Symbol values in order of increasing code length.
    pub vals: &'static [u8],
}

/// DC luminance table, T.81 Table K.3.
pub const DC_LUMA: HuffSpec = HuffSpec {
    bits: [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0],
    vals: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
};

/// DC chrominance table, T.81 Table K.4.
pub const DC_CHROMA: HuffSpec = HuffSpec {
    bits: [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0],
    vals: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
};

/// AC luminance table, T.81 Table K.5.
pub const AC_LUMA: HuffSpec = HuffSpec {
    bits: [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d],
    vals: &[
        0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61,
        0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52,
        0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25,
        0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45,
        0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64,
        0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83,
        0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99,
        0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6,
        0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3,
        0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8,
        0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
    ],
};

/// AC chrominance table, T.81 Table K.6.
pub const AC_CHROMA: HuffSpec = HuffSpec {
    bits: [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77],
    vals: &[
        0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61,
        0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33,
        0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18,
        0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44,
        0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63,
        0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a,
        0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97,
        0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4,
        0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca,
        0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7,
        0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
    ],
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zigzag_walks_the_anti_diagonals() {
        let mut expect = [0u8; 64];
        let mut k = 0;
        for d in 0..15usize {
            let range: alloc::vec::Vec<usize> = (0..=d).filter(|&i| i < 8 && d - i < 8).collect();
            for &i in range.iter() {
                // Even diagonals run up-right (row decreasing), odd ones down-left.
                let row = if d % 2 == 0 { d - i } else { i };
                let col = d - row;
                expect[k] = (row * 8 + col) as u8;
                k += 1;
            }
        }
        assert_eq!(ZIGZAG, expect);
    }

    fn check(spec: &HuffSpec, dc: bool) {
        let total: usize = spec.bits.iter().map(|&b| b as usize).sum();
        assert_eq!(total, spec.vals.len());
        let mut sorted = spec.vals.to_vec();
        sorted.sort_unstable();
        let expect: alloc::vec::Vec<u8> = if dc {
            (0..12).collect()
        } else {
            let mut v = alloc::vec![0x00, 0xf0];
            v.extend((0..16u8).flat_map(|r| (1..=10u8).map(move |s| (r << 4) | s)));
            v.sort_unstable();
            v
        };
        assert_eq!(sorted, expect);
    }

    #[test]
    fn annex_k_huffman_tables_cover_every_symbol_once() {
        check(&DC_LUMA, true);
        check(&DC_CHROMA, true);
        check(&AC_LUMA, false);
        check(&AC_CHROMA, false);
    }
}
