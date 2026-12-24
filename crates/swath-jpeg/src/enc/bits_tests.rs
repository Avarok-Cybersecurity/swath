use super::*;
use alloc::vec;

#[test]
fn stuffs_a_zero_after_every_ff_byte() {
    let mut w = BitWriter::new(true, 0);
    w.with_bits(|s| s.put(0xFF, 8));
    w.with_bits(|s| s.put(0x12, 8));
    w.with_bits(|s| s.put(0xFFFF, 16));
    w.with_bits(|s| s.put(0b1111_1111, 8));
    w.pad_with_ones();
    assert_eq!(
        w.into_bytes(),
        vec![0xFF, 0, 0x12, 0xFF, 0, 0xFF, 0, 0xFF, 0]
    );
}

#[test]
fn pads_with_ones_and_the_pad_may_need_stuffing() {
    let mut w = BitWriter::new(true, 0);
    w.with_bits(|s| s.put(0b1_1111, 5));
    w.pad_with_ones();
    assert_eq!(w.into_bytes(), vec![0xFF, 0]);
    let mut w = BitWriter::new(true, 0);
    w.with_bits(|s| s.put(0b010, 3));
    w.pad_with_ones();
    assert_eq!(w.into_bytes(), vec![0b0101_1111]);
}

#[test]
fn raw_writer_does_not_stuff_and_keeps_the_tail() {
    let mut w = BitWriter::new(false, 0);
    w.with_bits(|s| s.put(0xFF, 8));
    w.with_bits(|s| s.put(0b101, 3));
    let s = w.into_bit_string();
    assert_eq!(
        s,
        BitString {
            bytes: vec![0xFF],
            tail: 0b101,
            tail_len: 3
        }
    );
}

#[test]
fn appending_split_strings_equals_writing_once() {
    let pieces: [(u32, u32); 9] = [
        (0x7, 3),
        (0xFF, 8),
        (0x1, 1),
        (0x3FFF, 14),
        (0, 5),
        (0xFFFF_FFFF, 32),
        (1, 2),
        (0xAB, 8),
        (0x7F, 7),
    ];
    let mut whole = BitWriter::new(true, 0);
    for &(b, n) in &pieces {
        whole.with_bits(|s| s.put(b, n));
    }
    whole.pad_with_ones();
    let whole = whole.into_bytes();
    for split in 0..=pieces.len() {
        let mut a = BitWriter::new(false, 0);
        let mut b = BitWriter::new(false, 0);
        for (i, &(bits, n)) in pieces.iter().enumerate() {
            if i < split {
                a.with_bits(|s| s.put(bits, n))
            } else {
                b.with_bits(|s| s.put(bits, n))
            }
        }
        let mut joined = BitWriter::new(true, 0);
        joined.append(&a.into_bit_string());
        joined.append(&b.into_bit_string());
        joined.pad_with_ones();
        assert_eq!(joined.into_bytes(), whole, "split at {split}");
    }
}

#[test]
fn stuffs_an_ff_in_every_byte_position_of_a_word() {
    for pos in 0..4 {
        let mut w = BitWriter::new(true, 0);
        for i in 0..4 {
            w.with_bits(|s| s.put(if i == pos { 0xFF } else { 0x7F }, 8));
        }
        w.pad_with_ones();
        let mut expect = vec![0x7F; 4];
        expect[pos] = 0xFF;
        expect.insert(pos + 1, 0);
        assert_eq!(w.into_bytes(), expect, "0xFF at byte {pos}");
    }
}
