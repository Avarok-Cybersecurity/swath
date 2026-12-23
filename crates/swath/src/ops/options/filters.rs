//! Options of the geometry, filter and pixel families.
use crate::ops::{Angle, Angle45, Extend, Interesting, Interpretation, Precision};

options!(
    /// `smartcrop_with_opts`. `attention_x/y` are outputs in libvips.
    SmartcropOptions {
        /// Horizontal centre of attention found (output).
        attention_x: i32 = 0,
        /// Vertical centre of attention found (output).
        attention_y: i32 = 0,
        /// How the window is chosen.
        interesting: Interesting = Interesting::Attention,
        /// The input is premultiplied.
        premultiplied: bool = false,
    }
);
options!(
    /// `embed_with_opts`.
    EmbedOptions {
        /// How the new pixels are made.
        extend: Extend = Extend::Black,
        /// Colour for [`Extend::Background`].
        background: Vec<f64> = Vec::new(),
    }
);
options!(
    /// `gravity_with_opts`.
    GravityOptions {
        /// How the new pixels are made.
        extend: Extend = Extend::Black,
        /// Colour for [`Extend::Background`].
        background: Vec<f64> = Vec::new(),
    }
);
options!(
    /// `rot45_with_opts`.
    Rot45Options {
        /** Angle to rotate by. */
        angle: Angle45 = Angle45::D45
    }
);
options!(
    /// `autorot_with_opts`. Both fields are outputs in libvips: what autorot did.
    AutorotOptions {
        /// Rotation applied (output).
        angle: Angle = Angle::D0,
        /// Whether the image was flipped (output).
        flip: bool = false,
    }
);
options!(
    /// `sharpen_with_opts`.
    SharpenOptions {
        /// Sigma of the Gaussian.
        sigma: f64 = 0.5,
        /// Flat/jaggy threshold.
        x1: f64 = 2.0,
        /// Maximum brightening.
        y2: f64 = 10.0,
        /// Maximum darkening.
        y3: f64 = 20.0,
        /// Slope for flat areas.
        m1: f64 = 0.0,
        /// Slope for jaggy areas.
        m2: f64 = 3.0,
    }
);
options!(
    /// `gaussblur_with_opts`.
    GaussblurOptions {
        /// Minimum mask amplitude.
        min_ampl: f64 = 0.2,
        /// Arithmetic precision.
        precision: Precision = Precision::Integer,
    }
);
options!(
    /// `conv_with_opts`. Note the default precision is `Float` (unlike gaussblur).
    ConvOptions {
        /// Arithmetic precision.
        precision: Precision = Precision::Float,
        /// Layers for `Approximate`.
        layers: i32 = 5,
        /// Cluster lines closer than this for `Approximate`.
        cluster: i32 = 1,
    }
);
options!(
    /// `colourspace_with_opts`.
    ColourspaceOptions {
        /** Interpretation of the input. */
        source_space: Interpretation = Interpretation::Srgb
    }
);
options!(
    /// `flatten_with_opts`.
    FlattenOptions {
        /// Background colour; empty means black.
        background: Vec<f64> = Vec::new(),
        /// Value of opaque alpha.
        max_alpha: f64 = 255.0,
    }
);
options!(
    /// `linear_with_opts`.
    LinearOptions {
        /** Output uchar instead of float. */
        uchar: bool = false
    }
);
options!(
    /// `cast_with_opts`.
    CastOptions {
        /** Shift integer values when changing bit depth. */
        shift: bool = false
    }
);
options!(
    /// `premultiply_with_opts`.
    PremultiplyOptions {
        /** Value of opaque alpha. */
        max_alpha: f64 = 255.0
    }
);
options!(
    /// `unpremultiply_with_opts`.
    UnpremultiplyOptions {
        /// Value of opaque alpha.
        max_alpha: f64 = 255.0,
        /// Band that holds alpha.
        alpha_band: i32 = 3,
    }
);
