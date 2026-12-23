//! A built-in sRGB ICC profile (ICC.1 version 2.1 display profile), computed from published
//! data: the IEC 61966-2-1 primaries, white point and transfer curve, adapted to the D50
//! profile connection space with the Bradford transform (Lam 1985, ICC.1 Annex E). Savers embed
//! it for `profile = "sRGB"` (decision D3).

/// Bradford cone-response matrix.
const BRADFORD: [[f64; 3]; 3] = [
    [0.8951, 0.2664, -0.1614],
    [-0.7502, 1.7135, 0.0367],
    [0.0389, -0.0685, 1.0296],
];
/// D50 PCS illuminant of ICC.1 (X, Y, Z).
const D50: [f64; 3] = [0.9642, 1.0, 0.8249];
/// sRGB primaries and D65 white, CIE xy (IEC 61966-2-1).
const PRIMARIES: [[f64; 2]; 3] = [[0.64, 0.33], [0.30, 0.60], [0.15, 0.06]];
const D65: [f64; 2] = [0.3127, 0.3290];
/// Entries of each tone curve.
const CURVE_POINTS: usize = 1024;

type M3 = [[f64; 3]; 3];

fn mul(a: &M3, b: &M3) -> M3 {
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}

fn apply(m: &M3, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

fn inverse(m: &M3) -> M3 {
    let c = |r: usize, s: usize| {
        m[(r + 1) % 3][(s + 1) % 3] * m[(r + 2) % 3][(s + 2) % 3]
            - m[(r + 1) % 3][(s + 2) % 3] * m[(r + 2) % 3][(s + 1) % 3]
    };
    let det = m[0][0] * c(0, 0) + m[0][1] * c(0, 1) + m[0][2] * c(0, 2);
    let mut inv = [[0.0; 3]; 3];
    for (i, row) in inv.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = c(j, i) / det;
        }
    }
    inv
}

fn xyz(xy: [f64; 2]) -> [f64; 3] {
    [xy[0] / xy[1], 1.0, (1.0 - xy[0] - xy[1]) / xy[1]]
}

/// The D50-adapted XYZ of the red, green and blue primaries (columns of the RGB→XYZ matrix).
pub(crate) fn primaries_d50() -> [[f64; 3]; 3] {
    let p: M3 = [0, 1, 2].map(|r| [0, 1, 2].map(|c| xyz(PRIMARIES[c])[r]));
    let s = apply(&inverse(&p), xyz(D65));
    let rgb_to_xyz: M3 = [0, 1, 2].map(|r| [0, 1, 2].map(|c| p[r][c] * s[c]));
    let (src, dst) = (apply(&BRADFORD, xyz(D65)), apply(&BRADFORD, D50));
    let scale: M3 = [
        [dst[0] / src[0], 0.0, 0.0],
        [0.0, dst[1] / src[1], 0.0],
        [0.0, 0.0, dst[2] / src[2]],
    ];
    let adapt = mul(&inverse(&BRADFORD), &mul(&scale, &BRADFORD));
    let m = mul(&adapt, &rgb_to_xyz);
    [0, 1, 2].map(|c| [m[0][c], m[1][c], m[2][c]])
}

fn s15f16(v: f64) -> [u8; 4] {
    ((v * 65536.0).round() as i32).to_be_bytes()
}

fn xyz_tag(v: [f64; 3]) -> Vec<u8> {
    let mut t = b"XYZ \0\0\0\0".to_vec();
    v.iter().for_each(|c| t.extend(s15f16(*c)));
    t
}

fn curve_tag() -> Vec<u8> {
    let mut t = b"curv\0\0\0\0".to_vec();
    t.extend((CURVE_POINTS as u32).to_be_bytes());
    for i in 0..CURVE_POINTS {
        let v = i as f64 / (CURVE_POINTS - 1) as f64;
        let linear = if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        };
        t.extend(((linear * 65535.0).round() as u16).to_be_bytes());
    }
    t
}

fn desc_tag(text: &str) -> Vec<u8> {
    let mut t = b"desc\0\0\0\0".to_vec();
    t.extend((text.len() as u32 + 1).to_be_bytes());
    t.extend(text.as_bytes());
    t.push(0);
    t.extend([0u8; 8]); // Unicode language code and count
    t.extend([0u8; 3 + 67]); // ScriptCode code, count, data
    t
}

fn text_tag(text: &str) -> Vec<u8> {
    let mut t = b"text\0\0\0\0".to_vec();
    t.extend(text.as_bytes());
    t.push(0);
    t
}

/// The profile bytes.
pub(crate) fn srgb() -> Vec<u8> {
    let [r, g, b] = primaries_d50();
    let curve = curve_tag();
    let tags: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"desc", desc_tag("sRGB (swath, IEC 61966-2-1)")),
        (b"cprt", text_tag("No copyright, use freely")),
        (b"wtpt", xyz_tag(D50)),
        (b"rXYZ", xyz_tag(r)),
        (b"gXYZ", xyz_tag(g)),
        (b"bXYZ", xyz_tag(b)),
        (b"rTRC", curve.clone()),
        (b"gTRC", curve.clone()),
        (b"bTRC", curve),
    ];
    let mut data = Vec::new();
    let mut table = (tags.len() as u32).to_be_bytes().to_vec();
    let first = 128 + 4 + 12 * tags.len();
    for (sig, body) in &tags {
        table.extend(*sig);
        table.extend(((first + data.len()) as u32).to_be_bytes());
        table.extend((body.len() as u32).to_be_bytes());
        data.extend(body);
        data.resize(data.len().div_ceil(4) * 4, 0);
    }
    let size = (first + data.len()) as u32;
    let mut out = Vec::with_capacity(size as usize);
    out.extend(size.to_be_bytes());
    out.extend([0u8; 4]); // preferred CMM
    out.extend([2, 0x10, 0, 0]); // version 2.1
    out.extend(b"mntrRGB XYZ ");
    out.extend([0u8; 12]); // date and time
    out.extend(b"acsp");
    out.extend([0u8; 24]); // platform, flags, manufacturer, model, attributes
    out.extend([0u8; 4]); // rendering intent: perceptual
    D50.iter().for_each(|c| out.extend(s15f16(*c)));
    out.resize(128, 0); // creator, ID, reserved
    out.extend(table);
    out.extend(data);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primaries_sum_to_the_d50_white() {
        let [r, g, b] = primaries_d50();
        for k in 0..3 {
            assert!((r[k] + g[k] + b[k] - D50[k]).abs() < 1e-4, "component {k}");
        }
        // Published D50-adapted sRGB red (ICC sRGB profiles): 0.4361 0.2225 0.0139.
        assert!((r[0] - 0.4361).abs() < 5e-4 && (r[1] - 0.2225).abs() < 5e-4);
    }

    #[test]
    fn profile_header_and_tag_table_are_consistent() {
        let p = srgb();
        assert_eq!(
            u32::from_be_bytes(p[0..4].try_into().unwrap()) as usize,
            p.len()
        );
        assert_eq!(&p[36..40], b"acsp");
        let count = u32::from_be_bytes(p[128..132].try_into().unwrap()) as usize;
        assert_eq!(count, 9);
        for i in 0..count {
            let e = &p[132 + 12 * i..144 + 12 * i];
            let (off, len) = (
                u32::from_be_bytes(e[4..8].try_into().unwrap()) as usize,
                u32::from_be_bytes(e[8..12].try_into().unwrap()) as usize,
            );
            assert!(off % 4 == 0 && off + len <= p.len());
        }
    }
}
