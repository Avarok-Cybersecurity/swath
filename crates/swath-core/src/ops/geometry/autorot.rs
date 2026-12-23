//! `autorot`: applies the EXIF orientation (EXIF 2.3, tag 0x0112) and resets it to 1.
use crate::ops::{flip, rot, Angle, Direction};
use crate::{Error, Image};

/// The result of [`autorot`]: the upright image and what was done to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Autorot {
    /// The upright image; its `meta.orientation` is `Some(1)` when the source had a tag.
    pub image: Image,
    /// The clockwise rotation applied.
    pub angle: Angle,
    /// True when a left-right mirror was applied after the rotation.
    pub flip: bool,
}

/// Applies `meta.orientation`: 2 mirror, 3 rotate 180°, 4 mirror top-bottom, 5 transpose,
/// 6 rotate 90° clockwise, 7 transverse, 8 rotate 270° clockwise. A missing tag, 1, or a value
/// outside 1..=8 (which the reference ignores) leaves the pixels alone.
pub fn autorot(img: &Image) -> Result<Autorot, Error> {
    let (angle, mirror) = match img.meta.orientation {
        Some(2) => (Angle::D0, true),
        Some(3) => (Angle::D180, false),
        Some(4) => (Angle::D180, true),
        Some(5) => (Angle::D90, true),
        Some(6) => (Angle::D90, false),
        Some(7) => (Angle::D270, true),
        Some(8) => (Angle::D270, false),
        _ => (Angle::D0, false),
    };
    let rotated = rot(img, angle)?;
    let mut image = if mirror {
        flip(&rotated, Direction::Horizontal)?
    } else {
        rotated
    };
    if image.meta.orientation.is_some() {
        image.meta.orientation = Some(1);
    }
    Ok(Autorot {
        image,
        angle,
        flip: mirror,
    })
}
