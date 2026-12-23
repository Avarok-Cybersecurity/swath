//! The enums of `libvips::ops` used by the MVP surface: same variants, same discriminants (the
//! libvips C values), `FromPrimitive` / `ToPrimitive` (docs/spec/01d-api-enums.md).
use num_derive::{FromPrimitive, ToPrimitive};

macro_rules! vips_enum {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $v:ident = $d:expr),* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, FromPrimitive, ToPrimitive)]
        #[allow(missing_docs)]
        pub enum $name { $($(#[$vm])* $v = $d),* }
    };
}

vips_enum!(
    /// Resampling kernel.
    Kernel { Nearest = 0, Linear = 1, Cubic = 2, Mitchell = 3, Lanczos2 = 4, Lanczos3 = 5,
    Mks2013 = 6, Mks2021 = 7 }
);
vips_enum!(
    /// Which way `thumbnail` may scale.
    Size { Both = 0, Up = 1, Down = 2, Force = 3 }
);
vips_enum!(
    /// How a crop window is chosen.
    Interesting { None = 0, Centre = 1, Entropy = 2, Attention = 3, Low = 4, High = 5, All = 6 }
);
vips_enum!(
    /// ICC rendering intent.
    Intent { Perceptual = 0, Relative = 1, Saturation = 2, Absolute = 3, Auto = 32 }
);
vips_enum!(
    /// The error level at which a loader fails.
    FailOn { None = 0, Truncated = 1, Error = 2, Warning = 3 }
);
vips_enum!(
    /// Pixel access pattern.
    Access { Random = 0, Sequential = 1, SequentialUnbuffered = 2 }
);
vips_enum!(
    /// Loader flags (an output of the loaders).
    ForeignFlags { None = 0, Partial = 1, Bigendian = 2, Sequential = 4, All = 7 }
);
vips_enum!(
    /// How pixels outside an image are made.
    Extend { Black = 0, Copy = 1, Repeat = 2, Mirror = 3, White = 4, Background = 5 }
);
vips_enum!(
    /// Flip direction.
    Direction { Horizontal = 0, Vertical = 1 }
);
vips_enum!(
    /// Right-angle rotation, clockwise.
    Angle { D0 = 0, D90 = 1, D180 = 2, D270 = 3 }
);
vips_enum!(
    /// 45-degree rotation, clockwise.
    Angle45 { D0 = 0, D45 = 1, D90 = 2, D135 = 3, D180 = 4, D225 = 5, D270 = 6, D315 = 7 }
);
vips_enum!(
    /// Placement for `gravity`.
    CompassDirection { Centre = 0, North = 1, East = 2, South = 3, West = 4, NorthEast = 5,
    SouthEast = 6, SouthWest = 7, NorthWest = 8 }
);
vips_enum!(
    /// Alignment.
    Align { Low = 0, Centre = 1, High = 2 }
);
vips_enum!(
    /// Arithmetic precision of convolutions.
    Precision { Integer = 0, Float = 1, Approximate = 2 }
);
vips_enum!(
    /// Numeric type of one band.
    BandFormat { Notset = -1, Uchar = 0, Char = 1, Ushort = 2, Short = 3, Uint = 4, Int = 5,
    Float = 6, Complex = 7, Double = 8, Dpcomplex = 9 }
);
vips_enum!(
    /// Pixel coding.
    Coding { Error = -1, None = 0, Labq = 2, Rad = 6 }
);
vips_enum!(
    /// How the bands are to be understood.
    Interpretation { Error = -1, Multiband = 0, BW = 1, Histogram = 10, Xyz = 12, Lab = 13,
    Cmyk = 15, Labq = 16, Rgb = 17, Cmc = 18, Lch = 19, Labs = 21, Srgb = 22, Yxy = 23,
    Fourier = 24, Rgb16 = 25, Grey16 = 26, Matrix = 27, Scrgb = 28, Hsv = 29, Oklab = 30,
    Oklch = 31 }
);
vips_enum!(
    /// Profile connection space.
    PCS { Lab = 0, Xyz = 1 }
);
vips_enum!(
    /// Which metadata a saver keeps (bit flags in libvips; one named value here, as in the
    /// reference).
    ForeignKeep { None = 0, Exif = 1, Xmp = 2, Iptc = 4, Icc = 8, Other = 16, Gainmap = 32,
    All = 63 }
);
vips_enum!(
    /// JPEG chroma subsampling choice.
    ForeignSubsample { Auto = 0, On = 1, Off = 2 }
);
vips_enum!(
    /// PNG row filters (bit flags in libvips).
    ForeignPngFilter { None = 8, Sub = 16, Up = 32, Avg = 64, Paeth = 128, All = 248 }
);
vips_enum!(
    /// WebP encoder preset.
    ForeignWebpPreset { Default = 0, Picture = 1, Photo = 2, Drawing = 3, Icon = 4, Text = 5 }
);
