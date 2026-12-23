//! Chroma upsampling of one output row. 2:1 ratios use the triangle ("fancy") filter, which
//! treats each chroma sample as centred between the two luma samples it covers (JFIF 1.02
//! siting): an output sample is ¾ of its nearest input and ¼ of the next nearest, per axis,
//! with an alternating rounding bias (measured against vips output). Other integral ratios replicate.

/// A decoded component plane: `stride` samples per row, of which the first `w` are image data,
/// and `h` valid rows.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Plane<'a> {
    pub(crate) data: &'a [u8],
    pub(crate) stride: usize,
    pub(crate) w: usize,
    pub(crate) h: usize,
}

impl Plane<'_> {
    #[inline]
    fn row(&self, y: usize) -> &[u8] {
        let y = y.min(self.h - 1);
        &self.data[y * self.stride..y * self.stride + self.w]
    }
}

/// Writes output row `y` of a component upsampled by (`rx`, `ry`) into `out` (`out.len()` is
/// the output width), with the triangle filter for 2:1 ratios when `fancy`. `tmp` is scratch of
/// at least `plane.w` entries.
pub(crate) fn row(
    p: &Plane<'_>,
    rx: usize,
    ry: usize,
    fancy: bool,
    y: usize,
    out: &mut [u8],
    tmp: &mut [u16],
) {
    match (rx, ry) {
        (1, 1) => out.copy_from_slice(&p.row(y)[..out.len()]),
        _ if !fancy => replicate(p, rx, ry, y, out),
        (2, 2) => {
            col_sums(p, y, tmp);
            h2v2(&tmp[..p.w], out);
        }
        (2, 1) => h2v1(p.row(y), out),
        (1, 2) => {
            col_sums(p, y, tmp);
            let bias = 1 + (y & 1) as u16;
            for (o, &s) in out.iter_mut().zip(tmp.iter()) {
                *o = ((s + bias) >> 2) as u8;
            }
        }
        _ => replicate(p, rx, ry, y, out),
    }
}

fn replicate(p: &Plane<'_>, rx: usize, ry: usize, y: usize, out: &mut [u8]) {
    let src = p.row(y / ry);
    for (i, o) in out.iter_mut().enumerate() {
        *o = src[(i / rx).min(src.len() - 1)];
    }
}

/// `3 · nearest + next nearest` input rows for output row `y` of a 2:1 vertical ratio.
#[inline]
fn col_sums(p: &Plane<'_>, y: usize, tmp: &mut [u16]) {
    let near = y / 2;
    let far = if y % 2 == 0 {
        near.saturating_sub(1)
    } else {
        (near + 1).min(p.h - 1)
    };
    let (a, b) = (p.row(near), p.row(far));
    for ((t, &n), &f) in tmp.iter_mut().zip(a).zip(b) {
        *t = 3 * n as u16 + f as u16;
    }
}

/// Horizontal 2:1 triangle filter over column sums (each 4× a sample), output ÷ 16.
fn h2v2(cs: &[u16], out: &mut [u8]) {
    tri(cs, out, 8, 7, 4);
}

/// Horizontal 2:1 triangle filter over samples.
fn h2v1(src: &[u8], out: &mut [u8]) {
    tri(src, out, 1, 2, 2);
}

/// `out[2i] = (3·s[i] + s[i−1] + be) >> sh`, `out[2i+1] = (3·s[i] + s[i+1] + bo) >> sh`, with
/// the edges clamped. The interior is a straight loop over three shifted slices so that it
/// vectorises; the edges take the clamped formula.
#[inline(always)]
fn tri<T: Copy + Into<u16>>(s: &[T], out: &mut [u8], be: u16, bo: u16, sh: u32) {
    let n = s.len();
    let inner = n.saturating_sub(2).min(out.len().saturating_sub(2) / 2);
    if inner > 0 {
        let (l, m, r) = (&s[..inner], &s[1..inner + 1], &s[2..inner + 2]);
        for (((o, &a), &c), &b) in out[2..2 + 2 * inner]
            .chunks_exact_mut(2)
            .zip(l)
            .zip(m)
            .zip(r)
        {
            let c3 = 3 * c.into();
            o[0] = ((c3 + a.into() + be) >> sh) as u8;
            o[1] = ((c3 + b.into() + bo) >> sh) as u8;
        }
    }
    let pairs = out.len().div_ceil(2);
    let rest = if inner > 0 { inner + 1 } else { 1 };
    for i in core::iter::once(0)
        .chain(rest..pairs)
        .filter(|&i| i < pairs)
    {
        let c = 3 * s[i.min(n - 1)].into();
        out[2 * i] = ((c + s[i.saturating_sub(1)].into() + be) >> sh) as u8;
        if let Some(o) = out.get_mut(2 * i + 1) {
            *o = ((c + s[(i + 1).min(n - 1)].into() + bo) >> sh) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn up(
        data: &[u8],
        w: usize,
        h: usize,
        rx: usize,
        ry: usize,
        ow: usize,
        y: usize,
    ) -> alloc::vec::Vec<u8> {
        let p = Plane {
            data,
            stride: w,
            w,
            h,
        };
        let mut out = alloc::vec![0u8; ow];
        let mut tmp = alloc::vec![0u16; w];
        row(&p, rx, ry, true, y, &mut out, &mut tmp);
        out
    }

    #[test]
    fn flat_input_stays_flat_for_every_ratio() {
        let data = [77u8; 12];
        for (rx, ry) in [(1, 1), (2, 1), (1, 2), (2, 2), (3, 1), (4, 4)] {
            for y in 0..6 {
                assert!(up(&data, 4, 3, rx, ry, 4 * rx.min(2), y)
                    .iter()
                    .all(|&v| v == 77));
            }
        }
    }

    #[test]
    fn triangle_weights_are_three_quarters_and_one_quarter() {
        // A horizontal step 0 → 160: the outputs around it are ¼ and ¾ of the way.
        let out = up(&[0, 160], 2, 1, 2, 1, 4, 0);
        assert_eq!(out, [0, 40, 120, 160]);
        // Vertically, row 1 of the output is ¾ row 0 + ¼ row 1 of the input.
        let out = up(&[0, 0, 160, 160], 2, 2, 2, 2, 4, 1);
        assert_eq!(out, [40, 40, 40, 40]);
        let out = up(&[0, 0, 160, 160], 2, 2, 1, 2, 2, 2);
        assert_eq!(out, [120, 120]);
    }

    #[test]
    fn rounding_bias_alternates_by_output_phase() {
        // 3·near + far is 38 at row 2 and 42 at row 3: bias 1 then 2 decides the rounding.
        let col = [8u8, 10, 12];
        assert_eq!(up(&col, 1, 3, 1, 2, 1, 2), [9]);
        assert_eq!(up(&col, 1, 3, 1, 2, 1, 3), [11]);
        // Horizontally, bias 2 on odd outputs and 1 on even: (42 + 2) >> 2 and (46 + 1) >> 2.
        assert_eq!(up(&[10, 12], 2, 1, 2, 1, 4, 0)[1..3], [11, 11]);
    }

    #[test]
    fn odd_output_widths_and_replication() {
        assert_eq!(up(&[10, 20], 2, 1, 2, 1, 3, 0), [10, 13, 17]);
        assert_eq!(up(&[1, 2], 2, 1, 3, 1, 6, 0), [1, 1, 1, 2, 2, 2]);
        let p = Plane {
            data: &[10, 20],
            stride: 2,
            w: 2,
            h: 1,
        };
        let mut out = [0u8; 4];
        row(&p, 2, 1, false, 0, &mut out, &mut [0; 2]);
        assert_eq!(out, [10, 10, 20, 20]);
    }
}
