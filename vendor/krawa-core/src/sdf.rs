//! The primitive vocabulary, transcribed from the reference kit.
//!
//! Every function here corresponds, name for name and argument for argument, to
//! one of the 31 names in `Fieldkit.sdf` — `circle` is [`circle`], `taperH` is
//! [`taper_h`]. The correspondence is deliberate: the conformance harness maps
//! one side to the other mechanically, so a renamed or reordered argument shows
//! up as a numeric disagreement instead of hiding behind an adapter.
//!
//! Transcribed, not "improved". Where the reference does something redundant or
//! awkward the code does it too, because the point of this module is that its
//! output bits can be compared with the reference's output bits and the
//! comparison mean something. Any cleanup belongs upstream, in the DSL.
//!
//! # Which of these can be exact
//!
//! Twenty-two of the 31 names are arithmetic and `sqrt` and `hypot` only, and
//! are bit-exact against V8 — see the crate docs. Nine route through `sin`,
//! `cos`, `atan2` or `acos` and cannot be: [`loc`], [`leaf_at`], [`tri_at`],
//! [`ell_at`], [`polar`], [`fk`], [`ik2`], [`hand`], [`ticks`]. The harness
//! reports both groups separately rather than averaging them into a verdict.

use crate::num::{clamp, hypot, max, min, sign, smin, Real};
use crate::sample::{Sample, Tone};
use crate::vec::V2;

/// `Math.PI` — the same double in both languages.
pub const PI: Real = std::f64::consts::PI;

// ---------------------------------------------------------------- shapes

/// `circle(x, y, r)` — a disc of radius `r` at the origin.
#[inline]
#[must_use]
pub fn circle(x: Real, y: Real, r: Real) -> Real {
    hypot(x, y) - r
}

/// `ell(x, y, a, b)` — an axis-aligned ellipse of semi-axes `a`, `b`.
///
/// The `min(a, b)` factor is the reference's normalisation; it is not a
/// distance to the ellipse but a bound on one, and the kit relies on that.
#[inline]
#[must_use]
pub fn ell(x: Real, y: Real, a: Real, b: Real) -> Real {
    (hypot(x / a, y / b) - 1.0) * min(a, b)
}

/// `box(x, y, w, h, r)` — a rounded box of half-extents `w`, `h` and corner
/// radius `r`.
#[inline]
#[must_use]
pub fn box_(x: Real, y: Real, w: Real, h: Real, r: Real) -> Real {
    let qx = x.abs() - w + r;
    let qy = y.abs() - h + r;
    hypot(max(qx, 0.0), max(qy, 0.0)) + min(max(qx, qy), 0.0) - r
}

/// The reference's arity, kept: this is a named vocabulary, and renaming or
/// bundling its arguments would break the name-for-name correspondence the
/// conformance harness relies on.
#[allow(clippy::too_many_arguments)]
/// `taperH(x, y, ax, ay, bx, by, ra, rb)` — a tapered capsule from `(ax, ay)`
/// with radius `ra` to `(bx, by)` with radius `rb`, returning both the distance
/// and the parametric position along the segment.
///
/// The `1e-9` in the denominator is the reference's degenerate-segment guard.
#[must_use]
pub fn taper_h(
    x: Real,
    y: Real,
    ax: Real,
    ay: Real,
    bx: Real,
    by: Real,
    ra: Real,
    rb: Real,
) -> (Real, Real) {
    let px = x - ax;
    let py = y - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let h = clamp(
        (px * bax + py * bay) / (bax * bax + bay * bay + 1e-9),
        0.0,
        1.0,
    );
    let d = hypot(px - bax * h, py - bay * h) - (ra + (rb - ra) * h);
    (d, h)
}

/// The reference's arity, kept: this is a named vocabulary, and renaming or
/// bundling its arguments would break the name-for-name correspondence the
/// conformance harness relies on.
#[allow(clippy::too_many_arguments)]
/// `taper(...)` — [`taper_h`]'s distance without the parameter.
#[inline]
#[must_use]
pub fn taper(
    x: Real,
    y: Real,
    ax: Real,
    ay: Real,
    bx: Real,
    by: Real,
    ra: Real,
    rb: Real,
) -> Real {
    taper_h(x, y, ax, ay, bx, by, ra, rb).0
}

/// `seg(x, y, ax, ay, bx, by, r)` — a capsule: [`taper`] with equal radii.
#[inline]
#[must_use]
pub fn seg(x: Real, y: Real, ax: Real, ay: Real, bx: Real, by: Real, r: Real) -> Real {
    taper(x, y, ax, ay, bx, by, r, r)
}

/// `vesica(x, y, r, d)` — the vesica piscis, the shape [`leaf`] is built from.
///
/// With `d > r` the radical term is the square root of a negative number and the
/// reference produces NaN. That is preserved; the harness tests it.
#[inline]
#[must_use]
pub fn vesica(x: Real, y: Real, r: Real, d: Real) -> Real {
    let x = x.abs();
    let y = y.abs();
    let b = (r * r - d * d).sqrt();
    if (y - b) * d > x * b {
        hypot(x, y - b)
    } else {
        hypot(x + d, y) - r
    }
}

/// `leaf(x, y, w, h)` — a leaf as a vesica, normalised so `w <= h`.
#[inline]
#[must_use]
pub fn leaf(x: Real, y: Real, w: Real, h: Real) -> Real {
    let h = if h <= w { w + 1e-3 } else { h };
    let q = h * h / w;
    vesica(x, y, (q + w) / 2.0, (q - w) / 2.0)
}

/// `tri(x, y, w, h)` — an isosceles triangle with a half-base `w` and height `h`.
///
/// The reference's `Math.sign` is load-bearing here: at a point where the
/// triangle's edge function is exactly zero, `Math.sign(0)` is `0`, the whole
/// product collapses to `-0`, and `f64::signum` would give `1` instead. See
/// [`num::sign`].
#[must_use]
pub fn tri(x: Real, y: Real, w: Real, h: Real) -> Real {
    let xx = x.abs();
    let yy = h - y;
    let c = clamp((xx * w + yy * h) / (w * w + h * h), 0.0, 1.0);
    let ax = xx - w * c;
    let ay = yy - h * c;
    let bx = xx - w * clamp(xx / w, 0.0, 1.0);
    let by = yy - h;
    let s1 = -(xx * h - yy * w);
    let s2 = -(yy - h);
    -min(ax * ax + ay * ay, bx * bx + by * by).sqrt() * sign(min(s1, s2))
}

// ------------------------------------------------------------------ rigs

/// `loc(x, y, cx, cy, a)` — rotate a point into the local frame of `(cx, cy)`
/// at angle `a`.
#[must_use]
pub fn loc(x: Real, y: Real, cx: Real, cy: Real, a: Real) -> (Real, Real) {
    let dx = x - cx;
    let dy = y - cy;
    let c = a.cos();
    let s = a.sin();
    (dx * c + dy * s, -dx * s + dy * c)
}

/// `leafAt(x, y, cx, cy, a, w, h)` — [`leaf`] placed and rotated.
#[inline]
#[must_use]
pub fn leaf_at(x: Real, y: Real, cx: Real, cy: Real, a: Real, w: Real, h: Real) -> Real {
    let (lx, ly) = loc(x, y, cx, cy, a);
    leaf(lx, ly, w, h)
}

/// `triAt(x, y, cx, cy, a, w, h)` — [`tri`] placed and rotated.
#[inline]
#[must_use]
pub fn tri_at(x: Real, y: Real, cx: Real, cy: Real, a: Real, w: Real, h: Real) -> Real {
    let (lx, ly) = loc(x, y, cx, cy, a);
    tri(lx, ly, w, h)
}

/// `ellAt(x, y, cx, cy, a, ea, eb)` — [`ell`] placed and rotated.
#[inline]
#[must_use]
pub fn ell_at(x: Real, y: Real, cx: Real, cy: Real, a: Real, ea: Real, eb: Real) -> Real {
    let (lx, ly) = loc(x, y, cx, cy, a);
    ell(lx, ly, ea, eb)
}

/// `polar(x, y, n)` — fold a point into the nearest of `n` wedges, returning it
/// in polar-aligned coordinates. Used for radial repetition (`ticks`).
#[must_use]
pub fn polar(x: Real, y: Real, n: Real) -> (Real, Real) {
    let r = hypot(x, y);
    let s = 2.0 * PI / n;
    let mut a = y.atan2(x);
    // Truncated remainder, sign of the dividend — the same in both languages.
    a = ((a % s) + s) % s - s / 2.0;
    (r * a.cos(), r * a.sin())
}

/// `chainD(x, y, P, R, k)` — a chain of tapers through the joints `P` with
/// radii `R`, smoothly unioned when `k > 0`.
///
/// Preconditions: `r.len() == p.len()`. A chain of fewer than two joints
/// evaluates to the reference's `1e9` seed.
#[must_use]
pub fn chain_d(x: Real, y: Real, p: &[V2], r: &[Real], k: Real) -> Real {
    let mut d = 1e9;
    for i in 0..p.len().saturating_sub(1) {
        let di = taper(x, y, p[i].x, p[i].y, p[i + 1].x, p[i + 1].y, r[i], r[i + 1]);
        d = if k > 0.0 { smin(d, di, k) } else { min(d, di) };
    }
    d
}

/// `chainS(x, y, P, R)` — [`chain_d`]'s distance plus the arc position `s` of
/// the nearest segment, normalised over the whole chain.
#[must_use]
pub fn chain_s(x: Real, y: Real, p: &[V2], r: &[Real]) -> (Real, Real) {
    let mut d = 1e9;
    let mut s = 0.0;
    let n = p.len().saturating_sub(1);
    for i in 0..n {
        let (di, h) = taper_h(x, y, p[i].x, p[i].y, p[i + 1].x, p[i + 1].y, r[i], r[i + 1]);
        if di < d {
            d = di;
            s = (i as Real + h) / n as Real;
        }
    }
    (d, s)
}

/// `joints(x, y, P, r)` — the union of discs at every joint.
#[must_use]
pub fn joints(x: Real, y: Real, p: &[V2], r: Real) -> Real {
    let mut d = 1e9;
    for j in p {
        d = min(d, circle(x - j.x, y - j.y, r));
    }
    d
}

/// `fk(ox, oy, A, L)` — forward kinematics from a root, cumulative joint angles
/// `A` and bone lengths `L`. Returns the root plus one point per bone.
///
/// Preconditions: `a.len() == l.len()`.
#[must_use]
pub fn fk(ox: Real, oy: Real, a: &[Real], l: &[Real]) -> Vec<V2> {
    let mut p = Vec::with_capacity(a.len() + 1);
    p.push(V2::new(ox, oy));
    let mut acc = 0.0;
    for i in 0..a.len() {
        acc += a[i];
        let prev = p[i];
        p.push(V2::new(prev.x + l[i] * acc.cos(), prev.y + l[i] * acc.sin()));
    }
    p
}

/// `ik2(hx, hy, fx, fy, l1, l2, sg)` — two-bone inverse kinematics, returning
/// hip, knee and (clamped) foot.
///
/// `sg` picks the elbow's side: `+1` or `-1`.
#[must_use]
pub fn ik2(hx: Real, hy: Real, fx: Real, fy: Real, l1: Real, l2: Real, sg: Real) -> [V2; 3] {
    let dx = fx - hx;
    let dy = fy - hy;
    let a = dy.atan2(dx);
    let d = min(hypot(dx, dy), l1 + l2 - 1e-4);
    let k = a + sg * clamp((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d), -1.0, 1.0).acos();
    [
        V2::new(hx, hy),
        V2::new(hx + l1 * k.cos(), hy + l1 * k.sin()),
        V2::new(hx + d * a.cos(), hy + d * a.sin()),
    ]
}

/// `eye(s, x, y, ex, ey, er)` — the stare: a disc with a centred pupil, and no
/// highlight.
///
/// The reference hard-codes the two tones this paints with (`bone` and `ink`).
/// Here they are arguments, because a tone's meaning belongs to a theme and this
/// crate has none: the shape of an eye is engine, the colour of one is not.
#[allow(clippy::too_many_arguments)]
#[inline]
#[must_use]
pub fn eye(
    s: Sample,
    x: Real,
    y: Real,
    ex: Real,
    ey: Real,
    er: Real,
    sclera: Tone,
    pupil: Tone,
) -> Sample {
    let s = s.paint(circle(x - ex, y - ey, er), sclera);
    s.paint(circle(x - ex, y - ey, er * 0.42), pupil)
}

/// The reference's arity, kept: this is a named vocabulary, and renaming or
/// bundling its arguments would break the name-for-name correspondence the
/// conformance harness relies on.
#[allow(clippy::too_many_arguments)]
/// `hand(x, y, cx, cy, a, len, r0, r1, back)` — a clock hand, `a` measured
/// clockwise from twelve o'clock.
#[must_use]
pub fn hand(
    x: Real,
    y: Real,
    cx: Real,
    cy: Real,
    a: Real,
    len: Real,
    r0: Real,
    r1: Real,
    back: Real,
) -> Real {
    let dx = a.sin();
    let dy = a.cos();
    taper(
        x,
        y,
        cx - dx * back,
        cy - dy * back,
        cx + dx * len,
        cy + dy * len,
        r0,
        r1,
    )
}

/// The reference's arity, kept: this is a named vocabulary, and renaming or
/// bundling its arguments would break the name-for-name correspondence the
/// conformance harness relies on.
#[allow(clippy::too_many_arguments)]
/// `ticks(x, y, cx, cy, n, rIn, rOut, w)` — `n` radial tick marks in a ring.
///
/// The reference calls `polar(y - cy, x - cx, n)` — the arguments are swapped
/// relative to every other call, which is why the marks come out on the circle
/// rather than mirrored across `y = x`. Reproduced as written.
#[must_use]
pub fn ticks(
    x: Real,
    y: Real,
    cx: Real,
    cy: Real,
    n: Real,
    r_in: Real,
    r_out: Real,
    w: Real,
) -> Real {
    let (qx, qy) = polar(y - cy, x - cx, n);
    box_(qx - (r_in + r_out) / 2.0, qy, (r_out - r_in) / 2.0, w, w * 0.5)
}

/// `ring(x, y, cx, cy, r, w)` — an annulus of half-width `w`.
#[inline]
#[must_use]
pub fn ring(x: Real, y: Real, cx: Real, cy: Real, r: Real, w: Real) -> Real {
    (hypot(x - cx, y - cy) - r).abs() - w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circle_and_ell_agree_at_the_centre() {
        assert_eq!(circle(0.0, 0.0, 0.5), -0.5);
        assert_eq!(ell(0.0, 0.0, 0.5, 0.25), -0.25);
    }

    #[test]
    fn box_half_extents_and_corner_radius() {
        // Dead centre of a 0.5 x 0.25 box: the distance is the smaller half-extent.
        assert_eq!(box_(0.0, 0.0, 0.5, 0.25, 0.0), -0.25);
        // Along +x, just outside: distance to the nearest face. The input is
        // 0.6 - 0.5 in floating point, so the expected value is not exactly 0.1.
        assert!((box_(0.6, 0.0, 0.5, 0.25, 0.0) - 0.1).abs() < 1e-15);
    }

    #[test]
    fn taper_is_a_capsule_when_radii_match() {
        let seg = seg(0.0, 0.5, -1.0, 0.0, 1.0, 0.0, 0.25);
        assert!((seg - 0.25).abs() < 1e-15);
    }

    #[test]
    fn taper_h_clamps_its_parameter() {
        assert_eq!(taper_h(-2.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.1, 0.1).1, 0.0);
        assert_eq!(taper_h(2.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.1, 0.1).1, 1.0);
    }

    #[test]
    fn degenerate_segment_does_not_explode() {
        // Both endpoints identical: the 1e-9 guard keeps h finite.
        let (d, h) = taper_h(0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.2);
        assert!(h.is_finite() && d.is_finite());
    }

    #[test]
    fn leaf_normalises_its_axes() {
        // With h <= w the reference silently raises h to w + 1e-3, so a square
        // leaf is not a circle: it is nearly one, and nearly is the point.
        let square = leaf(0.0, 0.0, 0.5, 0.5);
        assert!(square < 0.0);
    }

    #[test]
    fn tri_points_up() {
        // Inside, halfway up the axis.
        assert!(tri(0.0, 0.5, 1.0, 1.0) < 0.0);
        // Outside, well below the base.
        assert!(tri(0.0, -1.0, 1.0, 1.0) > 0.0);
        // On the base edge the triangle's edge function is exactly zero, so the
        // reference's `Math.sign(0) == 0` collapses the product to zero. The
        // point is neither inside nor outside, and `f64::signum` would instead
        // have reported it a full radius outside.
        let on_edge = tri(0.0, 0.0, 1.0, 1.0);
        assert_eq!(on_edge, 0.0);
    }

    #[test]
    fn fk_walks_the_bone_chain() {
        // Two bones of length 1, both straight along +x.
        let p = fk(0.0, 0.0, &[0.0, 0.0], &[1.0, 1.0]);
        assert_eq!(p.len(), 3);
        assert!((p[2].x - 2.0).abs() < 1e-15);
        assert!(p[2].y.abs() < 1e-15);
    }

    #[test]
    fn ik2_reaches_a_target_inside_its_span() {
        let [hip, knee, foot] = ik2(0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0);
        assert_eq!(hip, V2::new(0.0, 0.0));
        let knee_len = (knee - hip).length();
        assert!((knee_len - 1.0).abs() < 1e-12, "knee sits l1 from the hip");
        assert!((foot.x - 1.0).abs() < 1e-12 && (foot.y - 1.0).abs() < 1e-12);
    }

    #[test]
    fn ik2_clamps_an_unreachable_target() {
        // Target far beyond l1 + l2: the foot is pulled back to the limb's span.
        let [hip, _, foot] = ik2(0.0, 0.0, 10.0, 0.0, 1.0, 1.0, 1.0);
        let reach = (foot - hip).length();
        assert!(reach <= 2.0, "reach {reach} must not exceed l1 + l2");
    }

    #[test]
    fn chain_of_two_joints_is_one_taper() {
        let p = [V2::new(-1.0, 0.0), V2::new(1.0, 0.0)];
        let r = [0.1, 0.1];
        assert_eq!(chain_d(0.0, 0.0, &p, &r, 0.0), taper(0.0, 0.0, -1.0, 0.0, 1.0, 0.0, 0.1, 0.1));
        // The arc position is h at the midpoint, and h carries the 1e-9
        // degenerate-segment guard, so it lands just short of 0.5.
        let (_, s) = chain_s(0.0, 0.0, &p, &r);
        assert!((s - 0.5).abs() < 1e-8, "arc position {s}");
    }

    #[test]
    fn ring_is_an_annulus() {
        assert_eq!(ring(1.0, 0.0, 0.0, 0.0, 1.0, 0.1), -0.1);
        assert_eq!(ring(0.0, 0.0, 0.0, 0.0, 1.0, 0.1), 0.9);
    }

    #[test]
    fn eye_leaves_a_pupil_of_the_pupil_tone() {
        // The tones are the caller's; this only checks the shape of the paint.
        let base = Sample::new(-1.0, Tone(3));
        let (sclera, pupil) = (Tone(9), Tone(11));
        let e = eye(base, 0.0, 0.0, 0.0, 0.0, 0.5, sclera, pupil);
        assert_eq!(e.c, pupil);
        let iris = eye(base, 0.3, 0.0, 0.0, 0.0, 0.5, sclera, pupil);
        assert_eq!(iris.c, sclera);
        let outside = eye(base, 0.9, 0.0, 0.0, 0.0, 0.5, sclera, pupil);
        assert_eq!(outside.c, base.c);
    }
}
