//! The field's return type: a distance and the tone it is painted in.
//!
//! This is the kit's central deviation from a bare scalar SDF, and it is what
//! makes three-tone shading cheap: the field already knows which ramp to use, so
//! the renderer never looks anything up by position.
//!
//! # Why a tone is a number
//!
//! [`Tone`] is opaque. It names no material, and the engine has no opinion about
//! which tone is fur, or whether fur is a thing that exists. A field tags its
//! samples with whatever small integer its theme assigns, and the theme — not
//! the engine — decides what that number is painted with ([`crate::render::Style`]).
//! Keeping the vocabulary out of the core is what lets one renderer draw a
//! forest, a diagram and an icon without carrying any of their words.
//!
//! The reference spells tones as strings (`'fur'`, `'bone'`, …). A `u8` is
//! exhaustive, `Copy`, one byte wide, and still spellable back to the reference's
//! own name for a conformance diff — by the theme, which is where the names live.

use crate::num::{self, Real};

/// A painting tone: an opaque tag a theme gives a meaning to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tone(pub u8);

impl Tone {
    #[must_use]
    pub const fn new(index: u8) -> Self {
        Self(index)
    }
}

/// A point of the field: signed distance, and the tone that owns it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub d: Real,
    pub c: Tone,
}

impl Sample {
    /// The reference's `M(d, c)`.
    #[inline]
    #[must_use]
    pub const fn new(d: Real, c: Tone) -> Self {
        Self { d, c }
    }

    /// The reference's `U(a, b)`: plain union, the nearer sample wins whole.
    ///
    /// The comparison is written as the reference writes it. With a NaN on the
    /// left the reference takes `b`, and so does this.
    #[inline]
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        if self.d < other.d {
            self
        } else {
            other
        }
    }

    /// The reference's `SU(a, b, k)`: smooth union of distance, *nearest*
    /// tone. The tone does not blend — there is no ramp between two ramps, and
    /// the kit does not want one.
    #[inline]
    #[must_use]
    pub fn smooth_union(self, other: Self, k: Real) -> Self {
        let c = if self.d < other.d { self.c } else { other.c };
        Self::new(num::smin(self.d, other.d, k), c)
    }

    /// The reference's `PAINT(a, d, c)`: where the mask `d` is inside, this
    /// sample takes tone `c`, keeping its own distance.
    #[inline]
    #[must_use]
    pub fn paint(self, mask: Real, c: Tone) -> Self {
        if mask < 0.0 {
            Self::new(self.d, c)
        } else {
            self
        }
    }

    /// The reference's `OVER(back, front)`: the front sample wins if it is
    /// solid, else the back if it is, else whichever is nearer.
    ///
    /// The third and fourth branches return the same sample under different
    /// guards, which Clippy would happily collapse into one condition. It is
    /// left as the reference wrote it: the guards are not the same guard, and
    /// this module's whole job is to be recognisable beside its original.
    #[allow(clippy::if_same_then_else)]
    #[inline]
    #[must_use]
    pub fn over(back: Self, front: Self) -> Self {
        if front.d < 0.0 {
            front
        } else if back.d < 0.0 {
            back
        } else if back.d < front.d {
            back
        } else {
            front
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FUR: Tone = Tone(3);
    const BONE: Tone = Tone(9);
    const LEAF: Tone = Tone(1);
    const BARK: Tone = Tone(0);

    fn s(d: Real, c: Tone) -> Sample {
        Sample::new(d, c)
    }

    #[test]
    fn union_takes_the_nearer_sample_whole() {
        let u = s(1.0, FUR).union(s(-1.0, BONE));
        assert_eq!(u, s(-1.0, BONE));
    }

    #[test]
    fn smooth_union_blends_distance_but_not_tone() {
        let u = s(0.0, LEAF).smooth_union(s(0.0, BARK), 0.2);
        assert_eq!(u.c, BARK, "the reference takes b on a tie");
        assert!((u.d - (-0.05)).abs() < 1e-15);
    }

    #[test]
    fn paint_only_repaints_inside_its_mask() {
        let base = s(-1.0, FUR);
        assert_eq!(base.paint(-0.5, BONE).c, BONE);
        assert_eq!(base.paint(0.5, BONE), base);
    }

    #[test]
    fn over_prefers_a_solid_front() {
        assert_eq!(Sample::over(s(-1.0, FUR), s(-2.0, BONE)).c, BONE);
        assert_eq!(Sample::over(s(-1.0, FUR), s(2.0, BONE)).c, FUR);
    }

    #[test]
    fn a_tone_is_just_a_number() {
        // The point of the type: ordering is the theme's business, and the core
        // can compare tones without knowing what any of them mean.
        assert!(Tone(0) < Tone(11));
        assert_eq!(Tone::new(7).0, 7u8);
    }
}
