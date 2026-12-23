//! Option enums of the operations, with the reference library's discriminants
//! (docs/spec/01d-api-enums.md).

/// Which way `flip` mirrors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Mirror left-right.
    Horizontal = 0,
    /// Mirror top-bottom.
    Vertical = 1,
}

/// A clockwise rotation by a multiple of 90°.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Angle {
    /// No rotation.
    D0 = 0,
    /// 90° clockwise.
    D90 = 1,
    /// 180°.
    D180 = 2,
    /// 270° clockwise (90° anticlockwise).
    D270 = 3,
}

/// Where `gravity` places the image inside the new canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CompassDirection {
    /// Centred on both axes.
    Centre = 0,
    /// Top, centred horizontally.
    North = 1,
    /// Right, centred vertically.
    East = 2,
    /// Bottom, centred horizontally.
    South = 3,
    /// Left, centred vertically.
    West = 4,
    /// Top right.
    NorthEast = 5,
    /// Bottom right.
    SouthEast = 6,
    /// Bottom left.
    SouthWest = 7,
    /// Top left.
    NorthWest = 8,
}

/// How `embed` fills the pixels outside the source image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Extend {
    /// Zero.
    Black = 0,
    /// Repeat the nearest edge pixel.
    Copy = 1,
    /// Tile the image, keeping its phase.
    Repeat = 2,
    /// Reflect, repeating the edge pixel (`… 2 1 | 1 2 3 | 3 2 …`).
    Mirror = 3,
    /// The format's white: 255 / 65535, and 1.0 for float scRGB (255.0 for other floats).
    White = 4,
    /// The `background` vector.
    Background = 5,
}

/// How `smartcrop` chooses the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Interesting {
    /// Top-left window (the reference keeps offset 0,0).
    None = 0,
    /// Centred window.
    Centre = 1,
    /// Highest Shannon entropy.
    Entropy = 2,
    /// A saliency heuristic (edges, saturation, skin tones).
    Attention = 3,
    /// Lowest coordinates (top-left).
    Low = 4,
    /// Highest coordinates (bottom-right).
    High = 5,
    /// The reference returns the whole image uncropped.
    All = 6,
}

/// Arithmetic used by convolutions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Precision {
    /// Integer mask, results rounded to the input format.
    Integer = 0,
    /// Float mask, float output.
    Float = 1,
    /// The reference's box approximation; not implemented by swath.
    Approximate = 2,
}
