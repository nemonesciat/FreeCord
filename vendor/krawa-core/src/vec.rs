//! A 2D point, twenty lines rather than a dependency.
//!
//! [`num`](crate::num) has the reasoning for keeping `glam` out of the core;
//! this is the whole of what is needed in its place. It is deliberately bare:
//! the primitives take scalars and return scalars, and this type exists so that
//! a joint list reads as a list of points rather than an opaque pair of arrays.

use crate::num::Real;
use std::ops::Sub;

/// A point or vector in 2D.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct V2 {
    pub x: Real,
    pub y: Real,
}

impl V2 {
    #[inline]
    #[must_use]
    pub const fn new(x: Real, y: Real) -> Self {
        Self { x, y }
    }

    #[inline]
    #[must_use]
    pub const fn splat(v: Real) -> Self {
        Self { x: v, y: v }
    }

    #[inline]
    #[must_use]
    pub fn dot(self, other: Self) -> Real {
        self.x * other.x + self.y * other.y
    }

    #[inline]
    #[must_use]
    pub fn length_squared(self) -> Real {
        self.x * self.x + self.y * self.y
    }

    #[inline]
    #[must_use]
    pub fn length(self) -> Real {
        self.length_squared().sqrt()
    }

    /// Polar-to-cartesian at unit radius.
    #[inline]
    #[must_use]
    pub fn from_angle(a: Real) -> Self {
        Self::new(a.cos(), a.sin())
    }
}

impl Sub for V2 {
    type Output = Self;

    #[inline]
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

impl From<(Real, Real)> for V2 {
    fn from((x, y): (Real, Real)) -> Self {
        Self::new(x, y)
    }
}

impl From<[Real; 2]> for V2 {
    fn from([x, y]: [Real; 2]) -> Self {
        Self::new(x, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_is_the_euclidean_norm() {
        assert_eq!(V2::new(3.0, 4.0).length(), 5.0);
    }

    #[test]
    fn sub_and_dot() {
        let d = V2::new(3.0, 4.0) - V2::new(1.0, 1.0);
        assert_eq!(d, V2::new(2.0, 3.0));
        assert_eq!(d.dot(V2::new(1.0, 0.0)), 2.0);
    }
}
