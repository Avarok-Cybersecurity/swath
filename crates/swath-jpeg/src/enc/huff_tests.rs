use super::*;
use alloc::vec;

fn kraft_sum(spec: &HuffSpec) -> f64 {
    spec.bits
        .iter()
        .enumerate()
        .map(|(i, &n)| n as f64 / (1u64 << (i + 1)) as f64)
        .sum()
}

#[test]
fn codes_are_canonical_and_prefix_free() {
    let spec = HuffSpec {
        bits: [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0],
        vals: (0..12).collect(),
    };
    let t = spec.code_table().unwrap();
    assert_eq!((t.code[0], t.size[0]), (0b00, 2));
    assert_eq!((t.code[1], t.size[1]), (0b010, 3));
    assert_eq!((t.code[5], t.size[5]), (0b110, 3));
    assert_eq!((t.code[6], t.size[6]), (0b1110, 4));
    assert_eq!((t.code[11], t.size[11]), (0b1_1111_1110, 9));
    for a in 0..12 {
        for b in 0..12 {
            if a != b && t.size[a] <= t.size[b] {
                let prefix = t.code[b] >> (t.size[b] - t.size[a]);
                assert_ne!(prefix, t.code[a], "{a} is a prefix of {b}");
            }
        }
    }
}

#[test]
fn rejects_inconsistent_tables() {
    let short = HuffSpec {
        bits: [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        vals: vec![1],
    };
    assert!(short.code_table().is_err());
    let over = HuffSpec {
        bits: [3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        vals: vec![1, 2, 3],
    };
    assert!(over.code_table().is_err());
    let dup = HuffSpec {
        bits: [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        vals: vec![4, 4],
    };
    assert!(dup.code_table().is_err());
}

#[test]
fn optimal_gives_codes_only_to_used_symbols_and_never_all_ones() {
    let mut freq = [0u64; 256];
    freq[0] = 50;
    freq[3] = 20;
    freq[0x11] = 20;
    freq[0xF0] = 1;
    let spec = HuffSpec::optimal(&freq);
    let mut sorted = spec.vals.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, vec![0, 3, 0x11, 0xF0]);
    assert!(kraft_sum(&spec) < 1.0, "the all-ones code must stay unused");
    let t = spec.code_table().unwrap();
    assert!(t.size[0] <= t.size[3] && t.size[3] <= t.size[0xF0]);
}

#[test]
fn optimal_single_symbol_gets_a_one_bit_code() {
    let mut freq = [0u64; 256];
    freq[7] = 1000;
    let spec = HuffSpec::optimal(&freq);
    assert_eq!(spec.vals, vec![7]);
    assert_eq!(spec.bits[0], 1);
}

#[test]
fn optimal_lengths_are_limited_to_16_bits() {
    let mut freq = [0u64; 256];
    let (mut a, mut b) = (1u64, 1u64);
    for f in freq.iter_mut().take(40) {
        *f = a;
        (a, b) = (b, a + b);
    }
    let spec = HuffSpec::optimal(&freq);
    assert_eq!(spec.vals.len(), 40);
    assert!(kraft_sum(&spec) < 1.0);
    let t = spec.code_table().unwrap();
    assert!((0..40).all(|v| (1..=16).contains(&t.size[v])));
    assert_eq!(
        t.size[..40].iter().max(),
        Some(&16),
        "the limit was reached, not avoided"
    );
    let shortest = t.size[..40].iter().min().copied();
    assert_eq!(
        Some(t.size[39]),
        shortest,
        "the commonest symbol keeps the shortest code"
    );
}

#[test]
fn optimal_is_no_worse_than_an_unlimited_huffman_bound() {
    let mut freq = [0u64; 256];
    let mut seed = 99u32;
    for f in freq.iter_mut() {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        *f = u64::from(seed >> 20);
    }
    let spec = HuffSpec::optimal(&freq);
    let t = spec.code_table().unwrap();
    let total: u64 = freq.iter().sum();
    let cost: u64 = (0..256).map(|v| freq[v] * u64::from(t.size[v])).sum();
    let entropy: f64 = freq
        .iter()
        .filter(|&&f| f > 0)
        .map(|&f| -(f as f64) * libm::log2(f as f64 / total as f64))
        .sum();
    assert!(
        (cost as f64) < entropy + total as f64,
        "cost {cost} entropy {entropy}"
    );
}
