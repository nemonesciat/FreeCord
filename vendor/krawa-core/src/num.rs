//! Scalar helpers, transcribed to match JavaScript's semantics where they differ.
//!
//! Every function here exists because JavaScript and Rust disagree somewhere
//! that a bit-exact conformance check would notice. Where they agree, the
//! function is still written out so the transcription reads the same as the
//! reference rather than as "whatever Rust's method does".

/// The arithmetic type. See the crate docs for why this is `f64`.
pub type Real = f64;

/// The reference's `cl(v, a, b) = v < a ? a : v > b ? b : v`.
///
/// Written out rather than `f64::clamp` on purpose: `clamp` *panics* on a NaN
/// bound and has a different NaN story, and this is a transcription.
#[inline]
#[must_use]
pub fn clamp(v: Real, a: Real, b: Real) -> Real {
    if v < a {
        a
    } else if v > b {
        b
    } else {
        v
    }
}

/// The reference's `fr(v) = v - floor(v)`. Exact: `floor` and subtraction are
/// both correctly rounded.
#[inline]
#[must_use]
pub fn frac(v: Real) -> Real {
    v - v.floor()
}

/// `Math.min(a, b)`, including its NaN and signed-zero behaviour.
///
/// JavaScript returns NaN if either argument is NaN, and `-0` when the two
/// arguments are zeros of opposite sign. Rust's `f64::min` returns the non-NaN
/// operand and leaves the zero sign unspecified, so it is not a substitute.
#[inline]
#[must_use]
pub fn min(a: Real, b: Real) -> Real {
    if a.is_nan() {
        a
    } else if b.is_nan() {
        b
    } else if a < b {
        a
    } else if b < a {
        b
    } else if a.is_sign_negative() == b.is_sign_negative() {
        a
    } else {
        -0.0
    }
}

/// `Math.max(a, b)`. See [`min`] for why this is not `f64::max`.
#[inline]
#[must_use]
pub fn max(a: Real, b: Real) -> Real {
    if a.is_nan() {
        a
    } else if b.is_nan() {
        b
    } else if a > b {
        a
    } else if b > a {
        b
    } else if a.is_sign_negative() == b.is_sign_negative() {
        a
    } else {
        0.0
    }
}

/// `Math.sign(v)` — which is *not* `f64::signum`.
///
/// `Math.sign(0) === 0` and `Math.sign(-0) === -0`, whereas `signum` returns
/// `1.0` and `-1.0`. This matters: the reference's `tri` multiplies by this,
/// so a zero argument must stay zero instead of acquiring a sign.
#[inline]
#[must_use]
pub fn sign(v: Real) -> Real {
    if v.is_nan() || v == 0.0 {
        v
    } else if v > 0.0 {
        1.0
    } else {
        -1.0
    }
}

/// `Math.hypot(x, y)`, reproduced rather than approximated.
///
/// V8 scales by the larger magnitude and takes one `sqrt`:
/// `m = max(|x|, |y|); m * sqrt((x/m)^2 + (y/m)^2)`. Measured against V8 on
/// 200,000 pseudo-random points in `[-4, 4]^2`, this form agreed on
/// 200,000/200,000, while `sqrt(x*x + y*y)` agreed on 141,397/200,000. Since
/// nine of the kit's primitives route through `hypot`, that difference is the
/// difference between an exact geometry layer and an inexact one.
#[inline]
#[must_use]
pub fn hypot(x: Real, y: Real) -> Real {
    // The spec makes any infinity win, even over a NaN.
    if x.is_infinite() || y.is_infinite() {
        return Real::INFINITY;
    }
    let m = max(x.abs(), y.abs());
    if m.is_nan() {
        return Real::NAN;
    }
    if m == 0.0 {
        // hypot(-0.0, -0.0) is +0.0.
        return 0.0;
    }
    m * ((x / m) * (x / m) + (y / m) * (y / m)).sqrt()
}

/// The reference's smooth minimum, `smin(a, b, k)` — quadratic polynomial,
/// exactly as written, including the division that makes `k == 0` produce NaN.
#[inline]
#[must_use]
pub fn smin(a: Real, b: Real, k: Real) -> Real {
    let h = max(k - (a - b).abs(), 0.0) / k;
    min(a, b) - h * h * k * 0.25
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_matches_the_reference_form() {
        assert_eq!(clamp(0.5, 0.0, 1.0), 0.5);
        assert_eq!(clamp(-1.0, 0.0, 1.0), 0.0);
        assert_eq!(clamp(2.0, 0.0, 1.0), 1.0);
        assert!(clamp(Real::NAN, 0.0, 1.0).is_nan());
    }

    #[test]
    fn sign_zero_stays_zero() {
        assert_eq!(sign(0.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(sign(-0.0).to_bits(), (-0.0f64).to_bits());
        assert_eq!(sign(-3.0), -1.0);
        assert_eq!(sign(3.0), 1.0);
        assert!(sign(Real::NAN).is_nan());
    }

    #[test]
    fn min_max_take_the_javascript_branch() {
        assert_eq!(min(0.0, -0.0).to_bits(), (-0.0f64).to_bits());
        assert_eq!(max(-0.0, 0.0).to_bits(), 0.0f64.to_bits());
        assert!(min(Real::NAN, 1.0).is_nan());
        assert!(max(1.0, Real::NAN).is_nan());
    }

    #[test]
    fn hypot_edge_cases_follow_the_spec() {
        assert_eq!(hypot(3.0, 4.0), 5.0);
        assert_eq!(hypot(0.0, 0.0), 0.0);
        assert_eq!(hypot(-0.0, -0.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(hypot(Real::INFINITY, Real::NAN), Real::INFINITY);
        assert!(hypot(Real::NAN, 1.0).is_nan());
    }

    #[test]
    fn hypot_is_not_the_naive_form() {
        // A point where the two disagree; taken from the 200,000-point sweep.
        let (x, y): (Real, Real) = (0.609_117_362_754_655_6, -1.999_999_999_981_016_5);
        let naive = (x * x + y * y).sqrt();
        assert_ne!(hypot(x, y).to_bits(), naive.to_bits());
    }

    #[test]
    fn smin_is_the_plain_min_far_from_the_junction() {
        assert_eq!(smin(-1.0, 3.0, 0.1), -1.0);
    }

    #[test]
    fn smin_bulges_at_the_junction() {
        // At a == b the smooth minimum sits k/4 below the plain minimum.
        let k = 0.2;
        assert!((smin(0.0, 0.0, k) - (-k * 0.25)).abs() < 1e-15);
    }
}
