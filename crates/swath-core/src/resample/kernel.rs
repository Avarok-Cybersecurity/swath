//! Resampling kernels (docs/spec/03-behaviour-resize.md §2). Every kernel is a published formula:
//! the Mitchell–Netravali (1988) cubic family, Lanczos windowed sinc, and Costella's Magic Kernel
//! Sharp 2013 / 2021.
use core::f64::consts::PI;

/// Resampling kernel, in the reference enum's order (docs/spec/01d-api-enums.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kernel {
    /// Point sampling.
    Nearest,
    /// Triangle (bilinear).
    Linear,
    /// Catmull-Rom cubic (Mitchell–Netravali B = 0, C = 0.5).
    Cubic,
    /// Mitchell–Netravali B = C = 1/3.
    Mitchell,
    /// Two-lobe Lanczos.
    Lanczos2,
    /// Three-lobe Lanczos.
    Lanczos3,
    /// Magic Kernel Sharp 2013.
    Mks2013,
    /// Magic Kernel Sharp 2021.
    Mks2021,
}

impl Kernel {
    /// Half-width beyond which the kernel is zero (unstretched). Nearest has 0.5.
    pub fn support(self) -> f64 {
        match self {
            Kernel::Nearest => 0.5,
            Kernel::Linear => 1.0,
            Kernel::Cubic | Kernel::Mitchell | Kernel::Lanczos2 => 2.0,
            Kernel::Lanczos3 => 3.0,
            Kernel::Mks2013 => 2.5,
            Kernel::Mks2021 => 4.5,
        }
    }

    /// The kernel used when enlarging: nearest and linear stay, every other kernel becomes
    /// Catmull-Rom (03 §6).
    pub fn for_upscale(self) -> Kernel {
        match self {
            Kernel::Nearest | Kernel::Linear => self,
            _ => Kernel::Cubic,
        }
    }

    /// K(x). Even; zero at and beyond [`Kernel::support`].
    pub fn eval(self, x: f64) -> f64 {
        let x = x.abs();
        if x >= self.support() {
            return 0.0;
        }
        match self {
            Kernel::Nearest => 1.0,
            Kernel::Linear => 1.0 - x,
            Kernel::Cubic => mitchell_netravali(x, 0.0, 0.5),
            Kernel::Mitchell => mitchell_netravali(x, 1.0 / 3.0, 1.0 / 3.0),
            Kernel::Lanczos2 => sinc(x) * sinc(x / 2.0),
            Kernel::Lanczos3 => sinc(x) * sinc(x / 3.0),
            Kernel::Mks2013 => mks2013(x),
            Kernel::Mks2021 => mks2021(x),
        }
    }
}

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        let px = PI * x;
        libm::sin(px) / px
    }
}

fn mitchell_netravali(x: f64, b: f64, c: f64) -> f64 {
    let (x2, x3) = (x * x, x * x * x);
    if x < 1.0 {
        ((12.0 - 9.0 * b - 6.0 * c) * x3 + (-18.0 + 12.0 * b + 6.0 * c) * x2 + (6.0 - 2.0 * b))
            / 6.0
    } else {
        ((-b - 6.0 * c) * x3
            + (6.0 * b + 30.0 * c) * x2
            + (-12.0 * b - 48.0 * c) * x
            + (8.0 * b + 24.0 * c))
            / 6.0
    }
}

fn mks2013(x: f64) -> f64 {
    if x <= 0.5 {
        17.0 / 16.0 - 7.0 / 4.0 * x * x
    } else if x <= 1.5 {
        (1.0 - x) * (7.0 / 4.0 - x)
    } else {
        let d = x - 2.5;
        -0.125 * d * d
    }
}

fn mks2021(x: f64) -> f64 {
    if x <= 0.5 {
        577.0 / 576.0 - 239.0 / 144.0 * x * x
    } else if x <= 1.5 {
        (140.0 * x * x - 379.0 * x + 239.0) / 144.0
    } else if x <= 2.5 {
        -(24.0 * x * x - 113.0 * x + 130.0) / 144.0
    } else if x <= 3.5 {
        (4.0 * x * x - 27.0 * x + 45.0) / 144.0
    } else {
        let d = 2.0 * x - 9.0;
        -(d * d) / 1152.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Kernel; 7] = [
        Kernel::Linear,
        Kernel::Cubic,
        Kernel::Mitchell,
        Kernel::Lanczos2,
        Kernel::Lanczos3,
        Kernel::Mks2013,
        Kernel::Mks2021,
    ];

    #[test]
    fn kernels_are_continuous_at_their_knots_and_vanish_at_support() {
        for k in ALL {
            for knot in [0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5] {
                let (a, b) = (k.eval(knot - 1e-9), k.eval(knot + 1e-9));
                assert!((a - b).abs() < 1e-6, "{k:?} jumps at {knot}: {a} vs {b}");
            }
            assert_eq!(k.eval(k.support()), 0.0);
        }
    }

    #[test]
    fn catmull_rom_matches_the_worked_check() {
        // 03b §3: weight of the tap at distance 1 - 0.75 = 0.25 ... the p=1 tap at t=0.75 is
        // at distance 1.25 and has weight -0.0703125.
        assert!((Kernel::Cubic.eval(1.25) + 0.0703125).abs() < 1e-12);
        assert_eq!(Kernel::Cubic.eval(0.0), 1.0);
        assert_eq!(Kernel::Cubic.eval(1.0), 0.0);
    }

    #[test]
    fn upscale_mapping() {
        assert_eq!(Kernel::Lanczos3.for_upscale(), Kernel::Cubic);
        assert_eq!(Kernel::Mks2021.for_upscale(), Kernel::Cubic);
        assert_eq!(Kernel::Linear.for_upscale(), Kernel::Linear);
        assert_eq!(Kernel::Nearest.for_upscale(), Kernel::Nearest);
    }
}
