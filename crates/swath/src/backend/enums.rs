//! The facade's enums (the reference's, with discriminants) mapped onto the core's.
use swath_core::ops as core;

use crate::ops::{Angle, CompassDirection, Direction, Extend, Interesting, Precision};

pub(crate) fn direction(d: Direction) -> core::Direction {
    match d {
        Direction::Horizontal => core::Direction::Horizontal,
        Direction::Vertical => core::Direction::Vertical,
    }
}

pub(crate) fn angle(a: Angle) -> core::Angle {
    match a {
        Angle::D0 => core::Angle::D0,
        Angle::D90 => core::Angle::D90,
        Angle::D180 => core::Angle::D180,
        Angle::D270 => core::Angle::D270,
    }
}

pub(crate) fn angle_back(a: core::Angle) -> Angle {
    match a {
        core::Angle::D0 => Angle::D0,
        core::Angle::D90 => Angle::D90,
        core::Angle::D180 => Angle::D180,
        core::Angle::D270 => Angle::D270,
    }
}

pub(crate) fn compass(c: CompassDirection) -> core::CompassDirection {
    use core::CompassDirection as C;
    match c {
        CompassDirection::Centre => C::Centre,
        CompassDirection::North => C::North,
        CompassDirection::East => C::East,
        CompassDirection::South => C::South,
        CompassDirection::West => C::West,
        CompassDirection::NorthEast => C::NorthEast,
        CompassDirection::SouthEast => C::SouthEast,
        CompassDirection::SouthWest => C::SouthWest,
        CompassDirection::NorthWest => C::NorthWest,
    }
}

pub(crate) fn extend(e: Extend) -> core::Extend {
    match e {
        Extend::Black => core::Extend::Black,
        Extend::Copy => core::Extend::Copy,
        Extend::Repeat => core::Extend::Repeat,
        Extend::Mirror => core::Extend::Mirror,
        Extend::White => core::Extend::White,
        Extend::Background => core::Extend::Background,
    }
}

pub(crate) fn interesting(i: Interesting) -> core::Interesting {
    use core::Interesting as I;
    match i {
        Interesting::None => I::None,
        Interesting::Centre => I::Centre,
        Interesting::Entropy => I::Entropy,
        Interesting::Attention => I::Attention,
        Interesting::Low => I::Low,
        Interesting::High => I::High,
        Interesting::All => I::All,
    }
}

pub(crate) fn precision(p: Precision) -> core::Precision {
    match p {
        Precision::Integer => core::Precision::Integer,
        Precision::Float => core::Precision::Float,
        Precision::Approximate => core::Precision::Approximate,
    }
}
