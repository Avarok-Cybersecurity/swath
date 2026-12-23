//! The libvips matrix text format (`.con`, `.mat`; docs/spec/04 "conv"), parsed from bytes.
//! Measured with the 8.19 CLI (`vips matrixprint`, `vipsheader -f scale`):
//! - line 1 is `W H [scale [offset]]`, whitespace separated; more tokens are ignored; scale
//!   defaults to 1 and offset to 0; W and H must be whole and positive and scale non-zero,
//!   otherwise the file is not a matrix (`... is not a known file format`);
//! - then H rows; a row with fewer than W numbers is `matrixload: line <row> too short` (row
//!   counted from 0), a token that is not a number `matrixload: bad number "<token>"`; extra
//!   numbers and extra rows are ignored; CR LF line ends are accepted.

/// Largest number of coefficients accepted (a guard against absurd headers).
const MAX_COEFFS: u64 = 1 << 24;

/// A parsed matrix.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Matrix {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub offset: f64,
    /// Row-major.
    pub coeffs: Vec<f64>,
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l))
}

fn whole(token: &str) -> Option<u32> {
    let v: f64 = token.parse().ok()?;
    (v.fract() == 0.0 && v >= 1.0 && v <= f64::from(u32::MAX)).then_some(v as u32)
}

/// `(width, height, scale, offset)` when `bytes` start with a matrix header.
fn header(text: &str) -> Option<(u32, u32, f64, f64)> {
    let mut t = lines(text).next()?.split_whitespace();
    let (w, h) = (whole(t.next()?)?, whole(t.next()?)?);
    let number =
        |tok: Option<&str>, absent: f64| tok.map_or(Some(absent), |s| s.parse::<f64>().ok());
    let scale = number(t.next(), 1.0)?;
    let offset = number(t.next(), 0.0)?;
    let ok = scale != 0.0 && scale.is_finite() && offset.is_finite();
    (ok && u64::from(w) * u64::from(h) <= MAX_COEFFS).then_some((w, h, scale, offset))
}

/// True when `bytes` look like a matrix file.
pub(crate) fn sniff(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).ok().and_then(header).is_some()
}

/// Parses a matrix file. `Ok(None)`: not a matrix. `Err(text)`: a matrix with a bad body, the
/// text after `matrixload: `.
pub(crate) fn parse(bytes: &[u8]) -> Result<Option<Matrix>, String> {
    let Some(text) = std::str::from_utf8(bytes).ok() else {
        return Ok(None);
    };
    let Some((width, height, scale, offset)) = header(text) else {
        return Ok(None);
    };
    let mut rows = lines(text).skip(1);
    let mut coeffs = Vec::with_capacity(width as usize * height as usize);
    for row in 0..height {
        let line = rows.next().unwrap_or("");
        let mut n = 0;
        for token in line.split_whitespace().take(width as usize) {
            coeffs.push(
                token
                    .parse::<f64>()
                    .map_err(|_| format!("bad number \"{token}\""))?,
            );
            n += 1;
        }
        if n < width {
            return Err(format!("line {row} too short"));
        }
    }
    Ok(Some(Matrix {
        width,
        height,
        scale,
        offset,
        coeffs,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_fields_default_and_extras_are_ignored() {
        let m = parse(b"2 1\n1 2\n").unwrap().unwrap();
        assert_eq!(
            (m.width, m.height, m.scale, m.offset, m.coeffs),
            (2, 1, 1.0, 0.0, vec![1.0, 2.0])
        );
        let m = parse(b"  2\t1 -2 0.5 9\r\n1.5e1 -2.25 7\n3 4\n")
            .unwrap()
            .unwrap();
        assert_eq!(
            (m.scale, m.offset, m.coeffs),
            (-2.0, 0.5, vec![15.0, -2.25])
        );
        assert_eq!(parse(b"2.0 1 8.5\n1 2").unwrap().unwrap().scale, 8.5);
    }

    #[test]
    fn non_matrices_and_bad_bodies() {
        for not in [
            &b"# c\n2 1\n1 2\n"[..],
            b"2,1\n1,2\n",
            b"0 1\n\n",
            b"2 1 0 0\n1 2\n",
            b"\xFF\xD8",
        ] {
            assert_eq!(parse(not), Ok(None), "{not:?}");
            assert!(!sniff(not));
        }
        assert_eq!(parse(b"2 2 1 0\n1 2\n3\n"), Err("line 1 too short".into()));
        assert_eq!(parse(b"2 2\n1 2\n"), Err("line 1 too short".into()));
        assert_eq!(parse(b"2 1 1 0\n1 x\n"), Err("bad number \"x\"".into()));
    }
}
