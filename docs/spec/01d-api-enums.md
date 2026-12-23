# 01d — Enums in `libvips::ops` (MVP subset)

Every enum is a fieldless `pub enum` with explicit discriminants equal to the libvips C values,
deriving `Clone`, `Copy`, `Debug`, and implementing `num_traits::FromPrimitive` / `ToPrimitive`.
"(default)" marks the variant docs.rs flags as the libvips default where it states one.

| Enum | Variants = discriminant |
|---|---|
| `Kernel` | Nearest=0, Linear=1, Cubic=2, Mitchell=3, Lanczos2=4, Lanczos3=5 (default), Mks2013=6, Mks2021=7 |
| `Size` | Both=0 (default), Up=1, Down=2, Force=3 |
| `Interesting` | None=0, Centre=1, Entropy=2, Attention=3, Low=4, High=5, All=6 (libvips 8.19 adds `specific`; not in the crate) |
| `Intent` | Perceptual=0, Relative=1 (default), Saturation=2, Absolute=3, Auto=32 |
| `FailOn` | None=0 (default), Truncated=1, Error=2, Warning=3 |
| `Access` | Random=0 (default), Sequential=1, SequentialUnbuffered=2 |
| `ForeignFlags` | None=0, Partial=1, Bigendian=2, Sequential=4, All=7 |
| `Extend` | Black=0, Copy=1, Repeat=2, Mirror=3, White=4, Background=5 |
| `Direction` | Horizontal=0 (default), Vertical=1 |
| `Angle` | D0=0, D90=1 (default for `rot`), D180=2, D270=3 |
| `Angle45` | D0=0, D45=1, D90=2, D135=3, D180=4, D225=5, D270=6, D315=7 |
| `CompassDirection` | Centre=0 (default), North=1, East=2, South=3, West=4, NorthEast=5, SouthEast=6, SouthWest=7, NorthWest=8 |
| `Align` | Low=0, Centre=1, High=2 |
| `Precision` | Integer=0, Float=1, Approximate=2 |
| `BandFormat` | Notset=-1, Uchar=0 (default), Char=1, Ushort=2, Short=3, Uint=4, Int=5, Float=6, Complex=7, Double=8, Dpcomplex=9 |
| `Coding` | Error=-1, None=0, Labq=2, Rad=6 |
| `Interpretation` | Error=-1, Multiband=0, BW=1, Histogram=10, Xyz=12, Lab=13, Cmyk=15, Labq=16, Rgb=17, Cmc=18, Lch=19, Labs=21, Srgb=22 (default for `colourspace`), Yxy=23, Fourier=24, Rgb16=25, Grey16=26, Matrix=27, Scrgb=28, Hsv=29, Oklab=30, Oklch=31 |
| `PCS` | Lab=0, Xyz=1 |
| `ForeignKeep` | None=0, Exif=1, Xmp=2, Iptc=4, Icc=8, Other=16, Gainmap=32, All=63 (default) — bit flags, but the Rust enum can hold only one named value |
| `ForeignSubsample` | Auto=0 (default), On=1, Off=2 |
| `ForeignPngFilter` | None=8 (default), Sub=16, Up=32, Avg=64, Paeth=128, All=248 — bit flags |
| `ForeignWebpPreset` | Default=0 (default), Picture=1, Photo=2, Drawing=3, Icon=4, Text=5 |

Other enums present (not MVP): `BlendMode`, `Combine`, `CombineMode`, `ForeignDzDepth`,
`ForeignHeifCompression`, `ForeignHeifEncoder`, `ForeignPpmFormat`, `ForeignTiffCompression`,
`ForeignTiffPredictor`, `ForeignTiffResunit`, `OperationBoolean`, `OperationComplex`,
`OperationComplex2`, `OperationComplexget`, `OperationMath`, `OperationMath2`,
`OperationMorphology`, `OperationRelational`, `OperationRound`, `RegionShrink`, `SdfShape`,
`TextWrap`. Plus `error::Error` (01).

CLI spellings (useful for oracle commands): kernels `nearest linear cubic mitchell lanczos2
lanczos3 mks2013 mks2021`; sizes `both up down force`; crops `none centre entropy attention low
high all specific`; extend `black copy repeat mirror white background`; directions `horizontal
vertical`; angles `d0 d90 d180 d270`; gravity `centre north east south west north-east south-east
south-west north-west`; precision `integer float approximate`; interpretations `b-w srgb scrgb
lab labs lch xyz cmyk hsv rgb16 grey16 oklab oklch multiband`.
