//! The closed node vocabulary: the representation that sits behind [`Field`].
//!
//! [`Field`](crate::Field) is a boundary — one method, `(x, y) → Sample` — and
//! this module is what sits behind it. A **closed enum**, deliberately, and not
//! a trait hierarchy, a builder, or a generic parameter: adding a node is one
//! visible arm in one `match`, walking every kind of node is something the
//! compiler checks for you, and a shader transpiler later has a finite list to
//! emit instead of a registration it cannot see. A `Vec<Box<dyn Field>>` would
//! give up all three in exchange for extensibility nothing has asked for yet.
//!
//! One variant so far. That is the shape working as intended: the vocabulary is
//! small because only what has a caller is in it.
//!
//! # The tessellation, and why the distance is not simply `d1`
//!
//! The node describes a Voronoi tessellation — the field behind Noah's
//! Fenestrator generator — from its sites: `d1` is the distance to the nearest
//! site and `d2` to the second nearest. The *cell* is the nearest site, and its
//! tone is the cell's colour.
//!
//! A field returning `d1` as its distance would be **outside at every pixel**,
//! because a distance to a site is never negative; the renderer shades only
//! `d < 0` and would draw nothing but backdrop over the whole frame. So the
//! sampled distance is the pane's:
//!
//! ```text
//! d = came − (d2 − d1)/2
//! ```
//!
//! Two properties make that the right quantity rather than a trick. `(d2 −
//! d1)/2` is zero exactly on the cell border and grows by one unit per unit of
//! travel away from it, so `d` is the pane's interior distance with the lead as
//! its surface: negative inside a pane, zero at the pane's edge, positive in the
//! lead. And it is *signed*, which is what gives the renderer something to do —
//! the two light probes now fall on either side of a pane's edge near the lead,
//! so each pane is lit from the top left and bevels into the came, and the
//! outline pass has a boundary to draw on. A field that is negative everywhere
//! would make the `Style`'s backdrop, its `ink` and the renderer's probe rule
//! dead code in the one theme that most needs them.
//!
//! The came is therefore the set where `d > 0`, which is `(d2 − d1)/2 < came`,
//! which is `|d1 − d2| < 2·came`: the two distances differ by twice the distance
//! to the bisector, so a *half*-width of `came` gives a lead `2·came` wide. A
//! cell thinner than that has no pane in it at all and reads as lead throughout,
//! which is what real leaded glass does with a sliver.
//!
//! # What the engine still does not know
//!
//! Not one colour, not one material name. A [`Site`] carries a [`Tone`], which
//! is an opaque `u8` the theme gives a meaning to; the lead is not a tone at all
//! but the region the renderer treats as outside, so the theme paints it with
//! its backdrop. The engine learns that a plane can be divided between points,
//! and nothing about glass.

use crate::num::Real;
use crate::sample::{Sample, Tone};
use crate::vec::V2;
use crate::Field;

/// One site of a tessellation: a point, and the tone its cell is painted in.
///
/// Sites are data, not code. There is deliberately no DSL here and no
/// expression tree: a caller hands over a list, and the list can come from a
/// literal, a generator, a scene file or a mouse click without the engine being
/// told which.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    /// Where the site is, in unit space.
    pub at: V2,
    /// The tone the cell around this site is painted in. Opaque to the engine.
    pub tone: Tone,
}

impl Site {
    #[must_use]
    pub const fn new(x: Real, y: Real, tone: Tone) -> Self {
        Self {
            at: V2::new(x, y),
            tone,
        }
    }
}

/// How far outside a tessellation with no sites reports itself to be.
///
/// The unit square is −1…1, so this is as far outside as the renderer can see:
/// every pixel takes the backdrop branch, which is the correct answer for a
/// tessellation that divides the plane into no cells.
const OUTSIDE: Real = 1.0;

/// How far inside a tessellation with one site reports itself to be.
///
/// A single site's cell is the whole plane, so its interior distance is
/// unbounded and any finite answer is a floor rather than a distance. One unit
/// is deep enough that every shading rule in the renderer gives the same answer
/// it would give for the true value: the light probes sit `0.06` away and the
/// outline threshold is one pixel.
const FAR_INSIDE: Real = 1.0;

/// The closed node vocabulary.
///
/// Everything the engine can draw is one of these. `Clone` and `Debug`, not
/// `Copy`: a node owns its data.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// A Voronoi tessellation: every point of the plane belongs to the nearest
    /// site, and the borders between cells are lead came.
    ///
    /// See the [module docs](self) for why the sampled distance is the pane's
    /// interior distance rather than the nearest-site distance.
    Tessellation {
        /// The sites, in any order.
        sites: Vec<Site>,
        /// Half-width of the lead came, in unit-space distance. The lead is
        /// `2·came` wide, so `0.006` is a lead about 1.2% of the window across.
        came: Real,
    },
}

/// The nearest and second-nearest site to a point: `(index, d1, d2)`.
///
/// `d2` is [`Real::INFINITY`] when the list holds exactly one site, because
/// there is no second distance; `None` when it holds none.
///
/// A tie goes to the site earlier in the list, so the answer is a function of
/// the data — which is all determinism needs — rather than of anything the
/// compiler is free to reorder.
#[must_use]
pub fn two_nearest(sites: &[Site], x: Real, y: Real) -> Option<(usize, Real, Real)> {
    let mut best: Option<(usize, Real)> = None;
    let mut second = Real::INFINITY;
    for (i, site) in sites.iter().enumerate() {
        // Squared distances order the sites exactly as their roots do, and this
        // question gets asked a few billion times for one wallpaper frame: one
        // `sqrt` at the end instead of one per site. `hypot` is the wrong tool
        // here for the same reason — its scaling costs two divisions per site
        // per pixel and buys overflow protection that unit space cannot need.
        let q = V2::new(x, y) - site.at;
        let d = q.length_squared();
        match best {
            Some((_, b)) if b <= d => {
                if d < second {
                    second = d;
                }
            }
            _ => {
                second = match best {
                    Some((_, b)) => b,
                    None => Real::INFINITY,
                };
                best = Some((i, d));
            }
        }
    }
    let (i, first) = best?;
    Some((i, first.sqrt(), second.sqrt()))
}

impl Field for Node {
    fn eval(&self, x: Real, y: Real) -> Sample {
        match self {
            Node::Tessellation { sites, came } => {
                // A tessellation with no sites has no cells, so the sample is
                // outside everywhere. The tone is never read: the renderer only
                // asks a theme to paint a tone it found inside the shape.
                let Some((i, d1, d2)) = two_nearest(sites, x, y) else {
                    return Sample::new(OUTSIDE, Tone::new(0));
                };
                let to_border = if d2.is_finite() {
                    (d2 - d1) * 0.5
                } else {
                    FAR_INSIDE
                };
                Sample::new(came - to_border, sites[i].tone)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUBY: Tone = Tone(1);
    const BLUE: Tone = Tone(3);
    const CAME: Real = 0.05;

    fn pair() -> Vec<Site> {
        vec![
            Site::new(0.0, 0.0, RUBY),
            Site::new(0.5, 0.0, BLUE),
        ]
    }

    fn node(sites: Vec<Site>, came: Real) -> Node {
        Node::Tessellation { sites, came }
    }

    /// A small deterministic site cloud, so the finiteness check is not run on
    /// the same four points every other test uses.
    fn cloud(n: usize) -> Vec<Site> {
        (0..n)
            .map(|i| {
                let a = i as Real * 0.7;
                Site::new(a.cos() * 0.9, a.sin() * 0.9, Tone::new((i % 6) as u8))
            })
            .collect()
    }

    #[test]
    fn the_nearest_site_owns_the_cell() {
        let n = node(pair(), CAME);
        assert_eq!(n.eval(0.1, 0.0).c, RUBY);
        assert_eq!(n.eval(0.4, 0.0).c, BLUE);
        // The cells are separated at x = 0.25, and the owner changes with them.
        assert_eq!(n.eval(0.249, 0.0).c, RUBY);
        assert_eq!(n.eval(0.251, 0.0).c, BLUE);
    }

    #[test]
    fn the_border_is_where_the_two_distances_are_equal() {
        let n = node(pair(), CAME);
        let s = n.eval(0.25, 0.0);
        // `d1 == d2` exactly at the bisector, so the distance lands on `came`
        // with no rounding in between.
        assert_eq!(s.d, CAME, "the border was not at the bisector");
        let two = two_nearest(&pair(), 0.25, 0.0).expect("two sites");
        assert_eq!(two.1, two.2, "d1 and d2 differ on the bisector");
    }

    #[test]
    fn a_pane_is_inside_and_the_came_is_outside() {
        let n = node(pair(), 0.1);
        // At a site: d1 = 0, d2 = 0.5, so the pane is 0.25 from its edge.
        assert!(n.eval(0.0, 0.0).d < 0.0, "a site is not inside its own cell");
        // 0.01 from the border: inside the came.
        assert!(n.eval(0.24, 0.0).d > 0.0, "the came is not outside");
        // 0.11 from the border: outside the came, back in the pane.
        assert!(n.eval(0.14, 0.0).d < 0.0, "the pane does not resume past the came");
    }

    #[test]
    fn the_second_distance_is_the_second_one() {
        let sites = vec![
            Site::new(0.0, 0.0, RUBY),
            Site::new(0.0, 0.5, BLUE),
            Site::new(0.0, 2.0, RUBY),
        ];
        let (i, d1, d2) = two_nearest(&sites, 0.0, 0.1).expect("three sites");
        assert_eq!(i, 0);
        assert_eq!(d1, 0.1);
        assert!((d2 - 0.4).abs() < 1e-15, "d2 was {d2}, wanted 0.4");
    }

    #[test]
    fn the_came_is_twice_its_half_width() {
        // Two sites on a line, so the distance to the bisector is exact: at
        // x = 1 − t the two distances are 1 − t and 1 + t, whatever t is.
        let n = node(vec![Site::new(0.0, 0.0, RUBY), Site::new(2.0, 0.0, BLUE)], 0.1);
        assert!(n.eval(1.0 - 0.09, 0.0).d > 0.0, "0.09 inside the half-width is pane");
        assert!(n.eval(1.0 - 0.11, 0.0).d < 0.0, "0.11 outside the half-width is not came");
        // And the mirrored side, so the lead is symmetric about the border.
        assert!(n.eval(1.0 + 0.09, 0.0).d > 0.0);
        assert!(n.eval(1.0 + 0.11, 0.0).d < 0.0);
    }

    #[test]
    fn a_cell_thinner_than_the_came_is_all_lead() {
        // Two sites 0.01 apart with a came half-width of 0.05: the widest the
        // pane could be is 0.005 from its border, so there is no pane at all.
        let n = node(
            vec![Site::new(0.0, 0.0, RUBY), Site::new(0.01, 0.0, BLUE)],
            0.05,
        );
        for i in 0..=20 {
            let x = -0.02 + i as Real * 0.002;
            assert!(n.eval(x, 0.0).d > 0.0, "a sliver had a pane at x = {x}");
        }
    }

    #[test]
    fn one_site_fills_the_plane() {
        let n = node(vec![Site::new(0.3, -0.2, BLUE)], 0.01);
        for j in 0..16 {
            for i in 0..16 {
                let x = i as Real / 8.0 - 1.0;
                let y = j as Real / 8.0 - 1.0;
                let s = n.eval(x, y);
                assert!(s.d.is_finite(), "not finite at ({x}, {y})");
                assert!(s.d < -0.5, "a lone cell was not solid at ({x}, {y})");
                assert_eq!(s.c, BLUE);
            }
        }
    }

    #[test]
    fn no_sites_is_outside_everywhere() {
        let n = node(Vec::new(), 0.01);
        for j in 0..8 {
            for i in 0..8 {
                let s = n.eval(i as Real / 4.0 - 1.0, j as Real / 4.0 - 1.0);
                assert_eq!(s.d, OUTSIDE);
                assert!(s.d > 0.0);
            }
        }
    }

    #[test]
    fn the_field_is_finite_everywhere() {
        // A NaN anywhere would poison the renderer's comparisons in a way that
        // looks like a renderer bug, so the node is checked to be a function
        // before it is used as one.
        let n = node(cloud(64), 0.006);
        for j in 0..96 {
            for i in 0..96 {
                let x = i as Real / 48.0 - 2.0;
                let y = j as Real / 48.0 - 2.0;
                assert!(n.eval(x, y).d.is_finite(), "not finite at ({x}, {y})");
            }
        }
    }

    #[test]
    fn the_node_is_reachable_through_the_trait() {
        // The boundary is the point: the renderer takes `&dyn Field` and never
        // learns that a closed enum exists.
        let n = node(pair(), CAME);
        let dynamic: &dyn Field = &n;
        assert_eq!(dynamic.eval(0.1, 0.2), n.eval(0.1, 0.2));
    }

    #[test]
    fn a_tie_goes_to_the_earlier_site() {
        let sites = vec![Site::new(1.0, 0.0, RUBY), Site::new(-1.0, 0.0, BLUE)];
        let (i, d1, d2) = two_nearest(&sites, 0.0, 0.0).expect("two sites");
        assert_eq!(i, 0);
        assert_eq!(d1, d2);
        assert_eq!(d1, 1.0);
    }
}
