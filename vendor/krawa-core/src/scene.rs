//! The spatial model: fields placed in a world, and the bounds that let a frame
//! skip them.
//!
//! A [`Field`] answers `(x, y) → Sample` in whatever space it was written in. A
//! [`Layer`] puts one into a world — translated, uniformly scaled, maybe rotated,
//! optionally repainted whole — and declares the box it can possibly draw inside.
//! A [`Scene`] is layers, ordered back to front, and [`Scene::compose`] folds
//! them back into one field again, which is why `Scene` implements [`Field`] and
//! the renderer takes it without knowing it is looking at twenty things.
//!
//! # Why this is a module and not five lines
//!
//! Not for the fold. Twenty layers at every pixel is a `for` loop, and the fold
//! alone would belong in the type that holds them. The reason is the *bounds*: a
//! wallpaper is twenty layers deep and a 1080p frame is two million pixels, so
//! walking all twenty everywhere is forty million field evaluations to decide two
//! million colours. Almost every pixel lies inside the bounds of one or two
//! layers, and the rest can be dropped without ever being evaluated.
//!
//! That trade has one condition, and it is the design. A bound that is too *big*
//! costs time and nothing else. A bound that is too *small* draws the wrong
//! picture — silently, at some pixels and not others, and in a way that looks
//! like a bug in the field you were drawing. So wherever this module cannot know
//! the exact extent it takes the conservative answer ([`Bounds::transformed`]
//! under rotation is the case that arises in practice), a layer's declared box is
//! treated as a promise about the field rather than a hint, and the conformance
//! test that matters most is the one comparing the culled picture against the
//! picture with no culling at all.
//!
//! # The order of the list
//!
//! Layers are stored **back to front**, which is the order the kit's `compose`
//! takes them in and the order HTML and SVG take their own: index 0 is the
//! furthest away, and every later layer draws over the ones before it. Composition
//! walks them the other way — front to back — because that way the first sample
//! *inside* a shape ends the walk. A scene whose front-most layer is opaque at a
//! pixel never pays for the nineteen behind it, and [`Scene::cull`] hands its
//! layers back in exactly that order so its result can go straight into
//! [`compose_over`].
//!
//! # What is not modelled
//!
//! No alpha, no blend modes, no nested scenes: the kit has none of them either,
//! and a sample is either inside a shape (opaque) or outside it. No non-uniform
//! scale — [`Transform::scale`] is one number, so a distance in the layer's own
//! space converts to a world distance by multiplying, which is the only reason
//! the conversion stays exact. No timing: a layer's field is a fixed function of
//! position, and a scene that animates rebuilds its fields and its bounds for the
//! frame, outside this module.

use crate::num::{max, min, Real};
use crate::render::is_absent;
use crate::sample::{Sample, Tone};
use crate::vec::V2;
use crate::Field;

/// The distance a scene reports where no layer reaches at all.
///
/// The kit calls it `FAR` and seeds its composition with it. Here it is the
/// [`Scene::compose`] answer for a pixel no layer's bounds contain. The kit writes
/// `null` in the tone field; the difference is that a `Tone` here has to be *some*
/// number, so it is zero — and the tone is never asked for, because a ramp is
/// reached for only where the distance is negative.
///
/// Its distance is [`crate::render::ABSENT`] rather than an arbitrary large
/// number, so the two halves agree by construction. That matters because three
/// rules read a distance's *magnitude* and not its sign — the iso band, the
/// outline, and [`crate::render::Mode::Field`]'s stripe — and a sentinel carries
/// no magnitude. Defined the other way round, a cull paints a contour across
/// every gap it created; `ABSENT` carries the arithmetic that made that bite.
pub const MISS: Sample = Sample::new(crate::render::ABSENT, Tone(0));

/// An axis-aligned box in some space — a layer's own, or the world's.
///
/// `x0 <= x1` and `y0 <= y1` are invariants, established by [`Bounds::new`]; the
/// fields are public because a bound is data a caller reads and writes as a
/// rectangle, and hiding them behind accessors would buy nothing but a
/// constructor nobody calls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x0: Real,
    pub x1: Real,
    pub y0: Real,
    pub y1: Real,
}

impl Bounds {
    /// The whole authoring box: −1…1 in both axes.
    ///
    /// The safe declaration for a field that cannot bound itself, and the kit's
    /// own default for a registered asset. It is not a tight bound on anything in
    /// particular, which is the point: it is the largest box this vocabulary
    /// draws in, so it can never be too small.
    pub const UNIT: Bounds = Bounds {
        x0: -1.0,
        x1: 1.0,
        y0: -1.0,
        y1: 1.0,
    };

    /// A box from two corners, in either order.
    #[must_use]
    pub fn new(x0: Real, x1: Real, y0: Real, y1: Real) -> Self {
        Self {
            x0: min(x0, x1),
            x1: max(x0, x1),
            y0: min(y0, y1),
            y1: max(y0, y1),
        }
    }

    #[inline]
    #[must_use]
    pub fn width(self) -> Real {
        self.x1 - self.x0
    }

    #[inline]
    #[must_use]
    pub fn height(self) -> Real {
        self.y1 - self.y0
    }

    #[inline]
    #[must_use]
    pub fn area(self) -> Real {
        self.width() * self.height()
    }

    /// Whether a point is in the box, edges **included**.
    ///
    /// Inclusive because the kit's cull test is: it skips a layer only when the
    /// point is strictly outside `[x0, x1] × [y0, y1]`. A point exactly on a
    /// layer's edge is therefore still drawn, which costs one extra evaluation at
    /// the rim and cannot lose a pixel. Tidying this into `x0 < x < x1` would be
    /// a half-pixel hole at every layer's boundary.
    #[inline]
    #[must_use]
    pub fn contains(self, x: Real, y: Real) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }

    /// Whether two boxes share any point, edges included (see [`Bounds::contains`]).
    #[inline]
    #[must_use]
    pub fn intersects(self, other: Self) -> bool {
        self.x0 <= other.x1 && other.x0 <= self.x1 && self.y0 <= other.y1 && other.y0 <= self.y1
    }

    /// The smallest box containing both.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self {
            x0: min(self.x0, other.x0),
            x1: max(self.x1, other.x1),
            y0: min(self.y0, other.y0),
            y1: max(self.y1, other.y1),
        }
    }

    /// This box grown by `margin` on every side.
    ///
    /// The caller that needs it is the culler. A shape's outline inks a band one
    /// pixel wide *outside* the shape, so a layer culled by a rect that reaches
    /// only its exact bounds starves that last pixel of ink — visible as a missing
    /// sliver along a layer's edge. Inflate the view rect by the frame's pixel
    /// size before asking and the band survives.
    #[must_use]
    pub fn inflated(self, margin: Real) -> Self {
        Self {
            x0: self.x0 - margin,
            x1: self.x1 + margin,
            y0: self.y0 - margin,
            y1: self.y1 + margin,
        }
    }

    /// This box in world space under `t`, as an axis-aligned box.
    ///
    /// Translation and scale are exact. Rotation is **not**: the smallest
    /// axis-aligned box containing a rotated box is the box around its four
    /// rotated corners, which is necessarily larger than the rotated box itself.
    /// That is the conservative direction, so it is the one taken — the alternative
    /// (rotate the box and call it a box) would cull a corner of a leaning
    /// headstone, which is the failure mode this module exists to avoid. In a
    /// scene with no rotation this is exact, and no culling is wasted.
    #[must_use]
    pub fn transformed(self, t: Transform) -> Self {
        let corners = [
            t.to_world(self.x0, self.y0),
            t.to_world(self.x1, self.y0),
            t.to_world(self.x0, self.y1),
            t.to_world(self.x1, self.y1),
        ];
        let mut b = Self {
            x0: corners[0].x,
            x1: corners[0].x,
            y0: corners[0].y,
            y1: corners[0].y,
        };
        for c in &corners[1..] {
            b.x0 = min(b.x0, c.x);
            b.x1 = max(b.x1, c.x);
            b.y0 = min(b.y0, c.y);
            b.y1 = max(b.y1, c.y);
        }
        b
    }
}

/// Where a layer's field sits in the world: a translation, a uniform scale, and a
/// rotation.
///
/// The kit's `place` has the first two, because its subjects are standing
/// upright. Rotation is here because a wallpaper wants leaning headstones and
/// swaying trees, and the alternative — rotating the arguments inside every
/// field — is the same arithmetic written once per subject, in a place where the
/// bounds can no longer see it.
///
/// `scale` **must be positive**. A non-positive scale is not a placement: it is a
/// mirror or a collapse, and neither has a meaning this module keeps. It is
/// asserted when a [`Layer`] is built; mutating the field afterwards is the one
/// way to get past the check.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub translate: V2,
    pub scale: Real,
    /// Radians, counter-clockwise, about the layer's own origin.
    pub rotate: Real,
}

impl Transform {
    pub const IDENTITY: Transform = Transform {
        translate: V2::new(0.0, 0.0),
        scale: 1.0,
        rotate: 0.0,
    };

    /// A translation and nothing else.
    #[must_use]
    pub const fn at(x: Real, y: Real) -> Self {
        Self {
            translate: V2::new(x, y),
            scale: 1.0,
            rotate: 0.0,
        }
    }

    #[must_use]
    pub fn scaled(self, scale: Real) -> Self {
        Self { scale, ..self }
    }

    #[must_use]
    pub fn rotated(self, rotate: Real) -> Self {
        Self { rotate, ..self }
    }

    /// World → the layer's own space: undo the translation, the rotation and the
    /// scale, in that order.
    ///
    /// The unrotated case is separated out rather than left to the general
    /// expression because it is the common one and it is *exact*: with `rotate`
    /// zero the result is one subtraction and one division, with no `sin` or
    /// `cos` to disagree with anything. The same split appears in the reference's
    /// `loc`, for the same reason.
    #[inline]
    #[must_use]
    pub fn to_local(self, x: Real, y: Real) -> V2 {
        let dx = x - self.translate.x;
        let dy = y - self.translate.y;
        if self.rotate == 0.0 {
            V2::new(dx / self.scale, dy / self.scale)
        } else {
            let (sin, cos) = (self.rotate.sin(), self.rotate.cos());
            V2::new(
                (dx * cos + dy * sin) / self.scale,
                (dy * cos - dx * sin) / self.scale,
            )
        }
    }

    /// The layer's own space → world. The inverse of [`Transform::to_local`], and
    /// what [`Bounds::transformed`] walks a box's corners through.
    #[inline]
    #[must_use]
    pub fn to_world(self, x: Real, y: Real) -> V2 {
        let (lx, ly) = (x * self.scale, y * self.scale);
        if self.rotate == 0.0 {
            V2::new(self.translate.x + lx, self.translate.y + ly)
        } else {
            let (sin, cos) = (self.rotate.sin(), self.rotate.cos());
            V2::new(
                self.translate.x + lx * cos - ly * sin,
                self.translate.y + lx * sin + ly * cos,
            )
        }
    }
}

/// One field, placed in a world.
///
/// The field is a boxed [`Field`] rather than a generic parameter, and that is a
/// decision about the compile time of a wallpaper rather than about elegance: a
/// scene is assembled at runtime from data — twenty subjects whose shapes are
/// computed, not twenty types the compiler can enumerate — so the alternative is
/// either twenty monomorphised scene types or an enum of every subject anyone
/// will ever draw. There is one allocation per layer and none per pixel.
pub struct Layer {
    field: Box<dyn Field>,
    /// Where the field sits. `scale` must be positive; see [`Transform`].
    pub transform: Transform,
    /// Repaint the whole layer in one tone, if set.
    ///
    /// The kit's `place(..., { material })`, with one deliberate difference. The
    /// kit exempts its `ink` material from the repaint so that a placed subject
    /// keeps its signature mark whatever colour it is drawn in. `ink` is not a
    /// word this engine has — a flat tone here is simply a ramp whose three steps
    /// are equal (see `README.md`), and which tone that is belongs to the theme —
    /// so there is no exemption to port. A recolour here reaches every sample in
    /// the layer. A theme that needs a mark to survive recolouring draws it as its
    /// own layer in front, which is what "the front-most opaque layer wins" is
    /// for.
    pub tone: Option<Tone>,
    local: Bounds,
}

impl Layer {
    /// A field at a placement, claiming `local` as the box it can draw inside
    /// *its own* space.
    ///
    /// The claim is a promise, not a hint: see the module docs. A field that
    /// cannot bound itself is given [`Bounds::UNIT`], which is always true and
    /// culls nothing.
    #[must_use]
    pub fn new(field: Box<dyn Field>, local: Bounds, transform: Transform) -> Self {
        debug_assert!(
            transform.scale > 0.0,
            "a layer's scale must be positive; {} is a mirror or a collapse",
            transform.scale
        );
        Self {
            field,
            transform,
            tone: None,
            local,
        }
    }

    /// The field this layer draws, without the placement.
    #[must_use]
    pub fn field(&self) -> &dyn Field {
        self.field.as_ref()
    }

    /// The box the field was authored in, in its own space.
    #[must_use]
    pub fn local_bounds(&self) -> Bounds {
        self.local
    }

    /// Where this layer can draw, in world space.
    ///
    /// Computed rather than cached, because [`Layer::transform`] is a public field
    /// a caller may change between frames and a cache would then be a lie. It
    /// costs one transform per layer per call: twenty small sums, against the
    /// field evaluations it saves.
    #[must_use]
    pub fn bounds(&self) -> Bounds {
        self.local.transformed(self.transform)
    }

    /// The layer's sample at a world point.
    ///
    /// The distance is scaled into world units, because a distance measured in a
    /// layer drawn at half size *is* half as far in the world. Rotation needs no
    /// correction: it is an isometry, and the reason `scale` is one number.
    #[inline]
    #[must_use]
    pub fn eval(&self, x: Real, y: Real) -> Sample {
        let p = self.transform.to_local(x, y);
        let mut s = self.field.eval(p.x, p.y);
        // A distance in the layer's own space converts to a world distance by multiplying,
        // because the scale is one number — but a *sentinel* is not a distance, and it is
        // not scaled. "Nothing here" measured in a layer drawn at a third size is still
        // nothing here; scaling it would turn [`crate::render::ABSENT`] into a number that
        // looks like a distance, and the three rules that read a magnitude would then act on
        // it. The iso rule is the sharp one: `frac` of a large integer is exactly zero, so a
        // scaled sentinel paints a contour across empty space — the failure `ABSENT`'s own
        // documentation exists to prevent.
        if !is_absent(s.d) {
            s.d *= self.transform.scale;
        }
        if let Some(tone) = self.tone {
            s.c = tone;
        }
        s
    }
}

impl std::fmt::Debug for Layer {
    /// Everything but the field, which is a boxed trait object and has nothing to
    /// print: what a failing assertion wants is where the layer sits and what it
    /// claims, and that is all of it.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Layer")
            .field("transform", &self.transform)
            .field("tone", &self.tone)
            .field("local", &self.local)
            .finish_non_exhaustive()
    }
}

/// The kit's `place`: a field at `(cx, cy)`, scaled by `scale`, upright.
///
/// The declared box is the field's own, in its own space; the layer's world
/// bounds are that box transformed, which is what makes `place` the only place a
/// caller has to think about the difference between the two.
#[must_use]
pub fn place(field: Box<dyn Field>, local: Bounds, centre: V2, scale: Real) -> Layer {
    Layer::new(field, local, Transform::at(centre.x, centre.y).scaled(scale))
}

/// The kit's `onGround(groundY, s)`: the centre `y` that stands a subject on a
/// ground line, given its scale.
///
/// One difference from the reference, and it is deliberate. The kit hard-codes its
/// own `UNIT.ground` — every subject in its vocabulary is drawn in unit space with
/// the line it stands on at `y = −0.75`, the same line its backdrop's horizon sits
/// at — so `onGround` takes only the world's ground and the scale. That number is a
/// fact about the authoring vocabulary, and this crate is not allowed to know it
/// (`README.md`: if a Fieldkit word appears in the core, the build order is wrong).
/// So the standing line is an argument, and a caller drawing kit-shaped subjects
/// passes `−0.75`. The first two arguments keep the reference's order, so the
/// port reads the way the original does.
///
/// The invariant, which its test states as an equation: the subject's standing
/// line, placed at the answer, lands on the ground —
/// `on_ground(g, s, l) + l * s == g`.
#[inline]
#[must_use]
pub fn on_ground(ground_y: Real, scale: Real, standing_line: Real) -> Real {
    ground_y - standing_line * scale
}

/// Layers, ordered back to front.
#[derive(Debug, Default)]
pub struct Scene {
    layers: Vec<Layer>,
}

impl Scene {
    #[must_use]
    pub fn new() -> Self {
        Self { layers: Vec::new() }
    }

    /// Add a layer in front of everything already in the scene.
    pub fn push(&mut self, layer: Layer) {
        self.layers.push(layer);
    }

    /// Every layer, back to front. The order they were pushed in.
    #[must_use]
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.layers.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// Where the whole scene can draw: the union of its layers' bounds.
    ///
    /// `None` for a scene with no layers in it, which is a different answer from
    /// an empty box: one is "nothing is drawn", the other is "a point is drawn".
    /// This is the bound to hand a caller that has to frame the scene, and the
    /// conservative one — it is the union of boxes that are themselves never too
    /// small.
    #[must_use]
    pub fn bounds(&self) -> Option<Bounds> {
        let mut it = self.layers.iter().map(Layer::bounds);
        let first = it.next()?;
        Some(it.fold(first, |acc, b| acc.union(b)))
    }

    /// The layers that can draw anywhere inside `rect`, front to back.
    ///
    /// This is the point of a layer carrying bounds, and the one function a
    /// renderer calls per tile rather than per pixel. The result is in
    /// composition order — the front-most layer first, so [`compose_over`] can
    /// stop early — which is the reverse of [`Scene::layers`], because the two
    /// answers serve opposite ends: one is the scene as it was assembled, the
    /// other is the work left to do at this tile.
    ///
    /// The allocation is one `Vec` per call. That is why the call is per tile and
    /// not per pixel; a renderer that wants no allocation at all can pass in its
    /// own buffer, which is a change worth making when something needs it and not
    /// before.
    ///
    /// `rect` is the view, and it wants to be the view inflated by the frame's
    /// pixel size ([`Bounds::inflated`]): an outline inks one pixel beyond the
    /// shape it belongs to, and a rect that stops at the exact bounds starves it.
    #[must_use]
    pub fn cull(&self, rect: Bounds) -> Vec<&Layer> {
        self.layers
            .iter()
            .rev()
            .filter(|l| l.bounds().intersects(rect))
            .collect()
    }

    /// The scene's sample at a world point: front to back, the first opaque layer
    /// wins.
    ///
    /// No bounds are consulted here. This is the *unculled* composition, the one
    /// [`compose_over`] has to agree with, and keeping it that way is what makes
    /// the agreement a test rather than an assumption.
    #[must_use]
    pub fn compose(&self, x: Real, y: Real) -> Sample {
        compose_from(self.layers.iter().rev(), x, y)
    }
}

impl Field for Scene {
    /// A scene is a field. That is the whole seam: the renderer, the physics step
    /// and anything else that wants `(x, y) → Sample` cannot tell twenty placed
    /// subjects from one hand-written closure.
    #[inline]
    fn eval(&self, x: Real, y: Real) -> Sample {
        self.compose(x, y)
    }
}

/// Compose a culled set — [`Scene::cull`]'s output — front to back, the first
/// opaque layer winning.
///
/// Separated from [`Scene::compose`] because the two answer different questions
/// at different costs, and a renderer holding a tile's worth of layers should not
/// have to build a scene to draw them.
#[must_use]
pub fn compose_over(layers: &[&Layer], x: Real, y: Real) -> Sample {
    compose_from(layers.iter().copied(), x, y)
}

/// The fold, over layers already in composition order (front first).
///
/// Seeded with the front-most sample rather than with [`MISS`]. The kit seeds with
/// `FAR`, which is the identity of its `OVER` for every distance short of 1e9 —
/// and where it is not the identity, the kit's own `OVER` returns the *front*
/// sample anyway (its comparison is `back.d < front.d`, false against a NaN), so
/// seeding with the front-most layer is the same reduction with one fewer step to
/// get wrong.
fn compose_from<'a>(mut it: impl Iterator<Item = &'a Layer>, x: Real, y: Real) -> Sample {
    let Some(first) = it.next() else {
        return MISS;
    };
    let mut best = first.eval(x, y);
    for layer in it {
        // Opaque: inside a shape, so nothing behind it can show through and the
        // rest of the list is not even evaluated. This is where the culling
        // turns into arithmetic rather than just bookkeeping.
        if best.d < 0.0 {
            break;
        }
        best = Sample::over(layer.eval(x, y), best);
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{self, Backdrop, Config, Mode, Post, Ramp, Rgb, Style};
    use crate::sdf;
    use std::cell::RefCell;

    // ------------------------------------------------------------------ a style

    /// A theme with nothing in it: one grey ramp, one paper, no backdrop detail,
    /// no post. Enough to render through, and a reminder of how little the rules
    /// need.
    struct Grey;

    const RAMP: Ramp = [[20, 20, 20], [90, 90, 90], [170, 170, 170]];

    impl Style for Grey {
        fn ramp(&self, _tone: Tone) -> Ramp {
            RAMP
        }
        fn field_ramp(&self) -> Ramp {
            RAMP
        }
        fn ink(&self) -> Rgb {
            [0, 0, 0]
        }
        fn paper(&self) -> Rgb {
            [240, 240, 240]
        }
        fn iso(&self) -> Rgb {
            [150, 150, 150]
        }
        fn backdrop(&self, _x: Real, _y: Real, _time: Real) -> Backdrop {
            Backdrop {
                rgb: [240, 240, 240],
                iso: false,
            }
        }
        fn post(&self) -> Option<Post> {
            None
        }
    }

    // --------------------------------------------------------------- the scene

    const SKY: Tone = Tone(0);
    const EARTH: Tone = Tone(1);
    const STONE: Tone = Tone(4);
    const TIMBER: Tone = Tone(5);
    const IRON: Tone = Tone(6);

    /// The frame the wallpaper is drawn for: a 16:9 window, one world unit wide
    /// either side of the origin, with square pixels — so `y` runs over 1.125
    /// world units at the same scale as `x` over 2.
    ///
    /// The renderer's canvas is square today (it renders `res × res` over the
    /// unit box), so this is the window a 1920×1080 wallpaper would *show*, not
    /// something the renderer can currently be handed. Every measurement below
    /// states the frame it was taken over.
    const FRAME: Bounds = Bounds {
        x0: -1.0,
        x1: 1.0,
        y0: -0.5625,
        y1: 0.5625,
    };

    /// A disc, in the coordinates the closure is given.
    fn disc(cx: Real, cy: Real, r: Real, tone: Tone) -> Box<dyn Field> {
        Box::new(move |x: Real, y: Real| Sample::new(sdf::circle(x - cx, y - cy, r), tone))
    }

    /// A rounded box, half-extents `w` and `h`.
    fn slab(cx: Real, cy: Real, w: Real, h: Real, r: Real, tone: Tone) -> Box<dyn Field> {
        Box::new(move |x: Real, y: Real| {
            Sample::new(sdf::box_(x - cx, y - cy, w, h, r), tone)
        })
    }

    /// Twenty layers over a cemetery: a plate, far hills, two mausoleums, four
    /// dead trees, a fence, eight headstones — one of them leaning, and so placed
    /// through a rotation — gallows, a crucifix and a raven.
    ///
    /// Every shape is authored *inside* the box its layer declares, which is the
    /// promise the cull relies on; the equality test below is what checks the
    /// promise was kept, and it would fail loudly if one of these boxes were a
    /// hair too small.
    ///
    /// `with_plate` drops or keeps the full-bleed base layer. With it the frame is
    /// covered before anything is drawn, which is what a wallpaper needs and what
    /// makes the culled and unculled composites agree at *every* pixel; without it
    /// the sky is a hole, and the two composites agree only where something is
    /// solid — see `culling_costs_the_distance_only_where_nothing_is_solid`.
    fn wallpaper(with_plate: bool) -> Scene {
        let mut s = Scene::new();

        if with_plate {
            s.push(place(
                Box::new(|_: Real, _: Real| Sample::new(-1.0, SKY)),
                Bounds::UNIT,
                V2::new(0.0, 0.0),
                1.0,
            ));
        }

        // The far hills: one wide ellipse, behind everything drawn on them.
        s.push(place(
            Box::new(|x: Real, y: Real| Sample::new(sdf::ell(x, y + 0.42, 1.5, 0.28), EARTH)),
            Bounds::new(-1.5, 1.5, -0.71, -0.14),
            V2::new(0.0, 0.0),
            1.0,
        ));

        // Two mausoleums, both repainted through the layer's own tone.
        for (cx, w, h) in [(-0.55, 0.16, 0.20), (0.62, 0.14, 0.17)] {
            let mut l = place(
                slab(cx, -0.28, w, h, 0.03, STONE),
                Bounds::new(cx - w - 0.01, cx + w + 0.01, -0.49, -0.07),
                V2::new(0.0, 0.0),
                1.0,
            );
            l.tone = Some(IRON);
            s.push(l);
        }

        // Four dead trees: a trunk and two branches, in the field's own space.
        for (i, cx) in [-0.82, -0.30, 0.20, 0.88].iter().enumerate() {
            let cx = *cx;
            let sway = 0.02 * (i as Real + 1.0);
            let tree = Box::new(move |x: Real, y: Real| {
                let trunk = sdf::seg(x, y, cx, -0.46, cx + sway, 0.04, 0.03);
                let left = sdf::seg(x, y, cx + sway, 0.02, cx - 0.09, 0.10, 0.012);
                let right = sdf::seg(x, y, cx + sway, 0.02, cx + 0.11, 0.12, 0.012);
                Sample::new(min(trunk, min(left, right)), TIMBER)
            });
            s.push(place(
                tree,
                // The trunk is a capsule of radius 0.03 starting at y = -0.46, so
                // its own cap reaches 0.03 lower; the branches reach cx ± 0.102.
                Bounds::new(cx - 0.11, cx + 0.13, -0.49, 0.14),
                V2::new(0.0, 0.0),
                1.0,
            ));
        }

        // A rail with five posts.
        s.push(place(
            Box::new(|x: Real, y: Real| {
                let mut d = sdf::seg(x, y, -1.0, -0.47, 1.0, -0.47, 0.012);
                let mut px = -0.9;
                while px <= 0.91 {
                    d = min(d, sdf::seg(x, y, px, -0.50, px, -0.44, 0.010));
                    px += 0.45;
                }
                Sample::new(d, IRON)
            }),
            Bounds::new(-1.0, 1.0, -0.52, -0.43),
            V2::new(0.0, 0.0),
            1.0,
        ));

        // Eight headstones. The fourth leans: it is authored at the origin in its
        // own space and placed through a rotation, so its declared box goes
        // through the conservative path in `Bounds::transformed`.
        for (i, cx) in [-0.90, -0.72, -0.44, -0.12, 0.05, 0.36, 0.48, 0.78]
            .iter()
            .enumerate()
        {
            let cx = *cx;
            let lean = i == 3;
            let field: Box<dyn Field> = if lean {
                slab(0.0, 0.0, 0.05, 0.10, 0.02, STONE)
            } else {
                slab(cx, -0.36, 0.05, 0.10, 0.02, STONE)
            };
            let local = if lean {
                Bounds::new(-0.06, 0.06, -0.11, 0.11)
            } else {
                Bounds::new(cx - 0.06, cx + 0.06, -0.47, -0.25)
            };
            let transform = if lean {
                Transform::at(cx, -0.36).scaled(1.1).rotated(0.21)
            } else {
                Transform::IDENTITY
            };
            s.push(Layer::new(field, local, transform));
        }

        // The gallows: two posts and a beam.
        s.push(place(
            Box::new(|x: Real, y: Real| {
                let left = sdf::seg(x, y, -0.04, -0.46, -0.04, 0.03, 0.008);
                let right = sdf::seg(x, y, 0.04, -0.46, 0.04, 0.03, 0.008);
                let beam = sdf::seg(x, y, -0.09, 0.03, 0.09, 0.03, 0.007);
                Sample::new(min(left, min(right, beam)), TIMBER)
            }),
            Bounds::new(-0.10, 0.10, -0.47, 0.04),
            V2::new(0.30, 0.0),
            1.0,
        ));

        // The crucifix.
        s.push(place(
            Box::new(|x: Real, y: Real| {
                let up = sdf::box_(x, y, 0.012, 0.16, 0.0);
                let across = sdf::box_(x, y - 0.06, 0.07, 0.012, 0.0);
                Sample::new(min(up, across), STONE)
            }),
            Bounds::new(-0.08, 0.08, -0.17, 0.17),
            V2::new(-0.15, -0.10),
            1.0,
        ));

        // The raven, perched on the far right.
        s.push(place(
            disc(0.0, 0.0, 0.035, IRON),
            Bounds::new(-0.04, 0.04, -0.04, 0.04),
            V2::new(0.74, -0.06),
            1.0,
        ));

        s
    }

    /// A layer's distance is scaled into world units — and a sentinel is not a distance,
    /// so it is not scaled. Measured on the theme that found this: the fence at scale 0.3
    /// returned `3e5`, which is not `is_absent`, and `frac(3e5 / 0.08)` is exactly zero, so
    /// the iso rule would have painted contours across the empty space the sentinel exists
    /// to describe.
    #[test]
    fn a_layer_scales_its_distance_and_leaves_a_sentinel_alone() {
        struct Anything;
        impl Field for Anything {
            fn eval(&self, _x: Real, _y: Real) -> Sample {
                MISS
            }
        }
        struct At(Real);
        impl Field for At {
            fn eval(&self, _x: Real, _y: Real) -> Sample {
                Sample::new(self.0, Tone(1))
            }
        }
        for scale in [0.12, 0.3, 1.0, 1.6] {
            let layer = Layer::new(
                Box::new(Anything),
                Bounds::UNIT,
                Transform::at(0.0, 0.0).scaled(scale),
            );
            let s = layer.eval(0.5, 0.5);
            assert!(is_absent(s.d), "a sentinel survived a scale of {scale}: {}", s.d);
            assert_eq!(s.d, crate::render::ABSENT, "and it is unchanged, not scaled");

            // An ordinary distance still scales: a distance measured in a layer drawn at
            // half size is half as far in the world.
            let layer = Layer::new(
                Box::new(At(-0.25)),
                Bounds::UNIT,
                Transform::at(0.0, 0.0).scaled(scale),
            );
            assert_eq!(layer.eval(0.5, 0.5).d, -0.25 * scale);
        }
    }

    /// A `Field` over a scene that composes each point through the cull of the
    /// tile it falls in, keeping the last tile's cull because that is what a
    /// tiled renderer does and because allocating a `Vec` per sample would be the
    /// thing this module exists to avoid.
    struct Tiled<'a> {
        scene: &'a Scene,
        tile: Real,
        cache: RefCell<Option<(Bounds, Vec<&'a Layer>)>>,
    }

    impl<'a> Tiled<'a> {
        fn new(scene: &'a Scene, tile: Real) -> Self {
            Self {
                scene,
                tile,
                cache: RefCell::new(None),
            }
        }
    }

    impl Field for Tiled<'_> {
        fn eval(&self, x: Real, y: Real) -> Sample {
            let size = self.tile;
            let x0 = (x / size).floor() * size;
            let y0 = (y / size).floor() * size;
            let key = Bounds::new(x0, x0 + size, y0, y0 + size);

            let mut cache = self.cache.borrow_mut();
            let stale = match &*cache {
                Some((b, _)) => *b != key,
                None => true,
            };
            if stale {
                *cache = Some((key, self.scene.cull(key)));
            }
            match &*cache {
                Some((_, layers)) => compose_over(layers, x, y),
                None => MISS,
            }
        }
    }

    /// The kit's own rule, written the way the kit writes it: fold `OVER` over
    /// every layer in array order, seeded with `FAR`, culling by each layer's
    /// bounds exactly as `compose` does.
    ///
    /// This exists to be *the other implementation* — the port's fidelity check.
    /// It is not allowed to share a line of code with [`Scene::compose`].
    fn by_the_kits_rule(scene: &Scene, x: Real, y: Real) -> Sample {
        let mut r = MISS;
        for o in scene.layers() {
            let b = o.bounds();
            if x < b.x0 || x > b.x1 || y < b.y0 || y > b.y1 {
                continue;
            }
            r = Sample::over(r, o.eval(x, y));
        }
        r
    }

    fn bits(s: Sample) -> (u64, u8) {
        (s.d.to_bits(), s.c.0)
    }

    /// How many pixel centres of a `w × h` frame over `frame` fall inside `b`.
    ///
    /// Exact integer arithmetic on the frame's own pixel grid, not an area
    /// estimate: pixel `i`'s centre in x is `frame.x0 + (i + ½)·px`, and in y it
    /// is `frame.y1 - (j + ½)·py`. Cheap enough to do for every layer of a
    /// 1920×1080 frame, which is the point — the alternative is two million
    /// per-pixel tests per layer.
    fn centres_in(frame: Bounds, w: u32, h: u32, b: Bounds) -> u64 {
        let px = frame.width() / w as Real;
        let py = frame.height() / h as Real;
        let i0 = ((b.x0 - frame.x0) / px - 0.5).ceil().max(0.0);
        let i1 = ((b.x1 - frame.x0) / px - 0.5)
            .floor()
            .min((w - 1) as Real);
        let j0 = ((frame.y1 - b.y1) / py - 0.5).ceil().max(0.0);
        let j1 = ((frame.y1 - b.y0) / py - 0.5)
            .floor()
            .min((h - 1) as Real);
        if i1 < i0 || j1 < j0 {
            0
        } else {
            ((i1 - i0 + 1.0) as u64) * ((j1 - j0 + 1.0) as u64)
        }
    }

    /// The same count, the slow obvious way, to prove the cheap one.
    fn centres_in_by_brute_force(frame: Bounds, w: u32, h: u32, b: Bounds) -> u64 {
        let px = frame.width() / w as Real;
        let py = frame.height() / h as Real;
        let mut n = 0;
        for j in 0..h {
            let y = frame.y1 - (j as Real + 0.5) * py;
            for i in 0..w {
                let x = frame.x0 + (i as Real + 0.5) * px;
                if b.contains(x, y) {
                    n += 1;
                }
            }
        }
        n
    }

    // ------------------------------------------------------------------- bounds

    #[test]
    fn bounds_normalise_and_report_their_own_extent() {
        let b = Bounds::new(1.0, -1.0, 0.5, -0.5);
        assert_eq!(b, Bounds::new(-1.0, 1.0, -0.5, 0.5));
        assert_eq!(b.width(), 2.0);
        assert_eq!(b.height(), 1.0);
        assert_eq!(b.area(), 2.0);
        assert!(b.contains(-1.0, -0.5), "the edge is inside, as the kit has it");
        assert!(!b.contains(-1.0001, 0.0));
    }

    fn assert_close(a: Bounds, b: Bounds) {
        for (l, r) in [
            (a.x0, b.x0),
            (a.x1, b.x1),
            (a.y0, b.y0),
            (a.y1, b.y1),
        ] {
            assert!((l - r).abs() < 1e-15, "{a:?} is not {b:?}");
        }
    }

    #[test]
    fn a_transformed_bound_is_the_box_a_layer_will_draw_in() {
        let local = Bounds::new(-0.1, 0.1, -0.2, 0.2);
        let p = Transform::at(0.5, -0.25).scaled(2.0);
        // Not an exact comparison: `-0.25 + 0.2 * 2.0` is 0.15000000000000002.
        assert_close(local.transformed(p), Bounds::new(0.3, 0.7, -0.65, 0.15));
    }

    #[test]
    fn a_rotated_bound_is_conservative_and_still_contains_the_shape() {
        // A disc off the origin, authored in its own space, placed through a
        // rotation. Every point of the disc must land inside the world box the
        // layer claims — a box that missed one would cull a lit pixel.
        let layer = Layer::new(
            disc(0.15, 0.0, 0.10, STONE),
            Bounds::new(0.05, 0.25, -0.10, 0.10),
            Transform::at(0.0, 0.0).rotated(0.5),
        );
        let b = layer.bounds();
        let mut checked = 0;
        for k in 0..720 {
            let a = k as Real * std::f64::consts::PI / 360.0;
            // Just inside the rim: on it, the distance is zero and "inside" is a
            // coin toss.
            let p = layer
                .transform
                .to_world(0.15 + 0.0999 * a.cos(), 0.0999 * a.sin());
            assert!(
                b.contains(p.x, p.y),
                "a point of the disc at {a} fell outside the bound: {p:?} not in {b:?}"
            );
            assert!(layer.eval(p.x, p.y).d < 0.0, "and it is inside the layer");
            checked += 1;
        }
        assert_eq!(checked, 720);
        // Conservative rather than tight: the rotated box's corners, not the
        // disc's, so it is larger than the tight axis-aligned box would be.
        assert!(b.area() > 0.04, "{:?} should be looser than the disc", b);
    }

    #[test]
    fn to_world_and_to_local_are_inverses() {
        for &(tx, ty, s, r) in &[
            (0.3, -0.2, 1.0, 0.0),
            (-0.5, 0.4, 0.5, 1.1),
            (0.0, 0.0, 2.5, -2.0),
        ] {
            let t = Transform::at(tx, ty).scaled(s).rotated(r);
            let p = t.to_world(0.17, -0.09);
            let q = t.to_local(p.x, p.y);
            assert!((q.x - 0.17).abs() < 1e-15, "{q:?}");
            assert!((q.y + 0.09).abs() < 1e-15, "{q:?}");
        }
    }

    // --------------------------------------------------------------- placement

    #[test]
    fn placing_carries_the_bounds_and_scales_the_distance() {
        let layer = place(disc(0.0, 0.0, 0.2, STONE), Bounds::new(-0.2, 0.2, -0.2, 0.2), V2::new(0.4, -0.1), 0.5);
        assert_close(layer.bounds(), Bounds::new(0.3, 0.5, -0.2, 0.0));
        // At the centre the local distance is -r; at half size, so is the world one.
        assert_eq!(layer.eval(0.4, -0.1).d, -0.1);
        // And just outside the world bound it is outside the shape, which is the
        // premise the cull depends on.
        assert!(layer.eval(0.5 + 1e-9, -0.1).d > 0.0);
    }

    #[test]
    fn a_layers_tone_repaints_the_field_and_a_missing_tone_leaves_it_alone() {
        let mut layer = place(disc(0.0, 0.0, 0.1, STONE), Bounds::UNIT, V2::new(0.0, 0.0), 1.0);
        assert_eq!(layer.eval(0.0, 0.0).c, STONE);
        layer.tone = Some(IRON);
        assert_eq!(layer.eval(0.0, 0.0).c, IRON);
        // Including outside the shape: the repaint is the layer's, not the shape's.
        assert_eq!(layer.eval(0.5, 0.5).c, IRON);
    }

    #[test]
    fn on_ground_puts_the_standing_line_on_the_ground() {
        for &(ground, scale, line) in &[(-0.75, 1.0, -0.75), (-0.40, 2.0, -0.75), (0.1, 0.5, -0.6)] {
            let centre = on_ground(ground, scale, line);
            assert!(
                (centre + line * scale - ground).abs() < 1e-15,
                "ground {ground}, scale {scale}, line {line} -> {centre}"
            );
        }
        // The kit's own numbers: ground at -0.75, scale 1, its UNIT.ground of -0.75.
        assert_eq!(on_ground(-0.75, 1.0, -0.75), 0.0);
    }

    // -------------------------------------------------------------- composition

    #[test]
    fn an_empty_scene_is_miss_everywhere_and_has_no_bounds() {
        let s = Scene::new();
        assert!(s.is_empty());
        assert_eq!(s.bounds(), None);
        assert_eq!(bits(s.compose(0.3, 0.2)), bits(MISS));
        assert_eq!(bits(compose_over(&[], 0.3, 0.2)), bits(MISS));
    }

    #[test]
    fn the_first_opaque_layer_wins_and_a_hole_lets_the_back_through() {
        // Back to front: a solid plate, then a small disc in front of it.
        let mut s = Scene::new();
        s.push(place(
            Box::new(|_: Real, _: Real| Sample::new(-1.0, SKY)),
            Bounds::UNIT,
            V2::new(0.0, 0.0),
            1.0,
        ));
        s.push(place(disc(0.5, 0.5, 0.1, IRON), Bounds::new(0.4, 0.6, 0.4, 0.6), V2::new(0.0, 0.0), 1.0));
        assert_eq!(s.compose(0.5, 0.5).c, IRON, "the disc is in front");
        assert_eq!(s.compose(0.0, -0.5).c, SKY, "and behind it there is only the plate");
        // With nothing solid at the point, the nearest layer wins by distance.
        let mut two = Scene::new();
        two.push(place(disc(0.0, 0.0, 0.1, EARTH), Bounds::new(-0.2, 0.2, -0.2, 0.2), V2::new(0.0, 0.0), 1.0));
        two.push(place(disc(0.0, 0.0, 0.05, IRON), Bounds::new(-0.1, 0.1, -0.1, 0.1), V2::new(0.0, 0.0), 1.0));
        assert_eq!(two.compose(0.0, 0.0).c, IRON);
    }

    #[test]
    fn a_scene_composes_by_the_kits_rule() {
        // The port's fidelity check: the folded, early-exiting, front-to-back walk
        // against the kit's own `OVER` chain over every layer, back to front, on a
        // grid through the frame.
        let scene = wallpaper(true);
        assert_eq!(scene.len(), 20, "the scene is the twenty layers it claims");
        let res = 120u32;
        let px = FRAME.width() / res as Real;
        let py = FRAME.height() / (res * 9 / 16) as Real;
        let mut compared = 0u32;
        let mut solid = 0u32;
        for j in 0..(res * 9 / 16) {
            let y = FRAME.y1 - (j as Real + 0.5) * py;
            for i in 0..res {
                let x = FRAME.x0 + (i as Real + 0.5) * px;
                let a = scene.compose(x, y);
                let b = by_the_kits_rule(&scene, x, y);
                assert_eq!(bits(a), bits(b), "at ({x}, {y})");
                if a.d < 0.0 {
                    solid += 1;
                }
                compared += 1;
            }
        }
        assert_eq!(compared, 120 * 67, "the grid is the frame at 120 x 67.5");
        assert_eq!(solid, compared, "the plate covers every pixel of the frame");
    }

    #[test]
    fn the_culled_path_is_byte_identical_to_composing_every_layer() {
        // The acceptance test. Twenty layers, the whole frame, composed twice: once
        // with no culling at all, once through the cull of the 64th-of-a-frame tile
        // each pixel falls in. Byte-identical, or the bound of some layer is
        // smaller than the shape it claims to hold.
        let scene = wallpaper(true);
        assert_eq!(scene.len(), 20);
        let res = 160u32;
        let rows = res * 9 / 16;
        let px = FRAME.width() / res as Real;
        let py = FRAME.height() / rows as Real;
        let tiled = Tiled::new(&scene, 0.25);

        let mut compared = 0u32;
        for j in 0..rows {
            let y = FRAME.y1 - (j as Real + 0.5) * py;
            for i in 0..res {
                let x = FRAME.x0 + (i as Real + 0.5) * px;
                let culled = tiled.eval(x, y);
                let every = scene.compose(x, y);
                assert_eq!(bits(culled), bits(every), "distance or tone at ({x}, {y})");
                compared += 1;
            }
        }
        assert_eq!(compared, 160 * 90);

        // And the cull really did cull: some tile of the frame sees fewer than
        // twenty layers, and no tile sees more. A test that composed the same
        // number of layers on both paths would prove nothing.
        let mut most = 0usize;
        let mut fewest = usize::MAX;
        for t in 0..8 {
            for u in 0..8 {
                let rect = Bounds::new(-1.0 + t as Real * 0.25, -1.0 + (t + 1) as Real * 0.25, 
                                       FRAME.y0 + u as Real * 0.140_625, FRAME.y0 + (u + 1) as Real * 0.140_625);
                let n = scene.cull(rect).len();
                most = most.max(n);
                fewest = fewest.min(n);
            }
        }
        assert!(fewest < scene.len(), "no tile culled anything: {fewest}");
        assert!(fewest >= 1, "the plate is in every tile, so no tile is empty");
        assert!(most < scene.len(), "the tiles are doing no culling: {most}");
    }

    #[test]
    fn a_bound_that_is_too_small_is_caught() {
        // The negative guard for the test above: the same comparison, with one
        // bound declared a slice too small. It *must* disagree, or the identity
        // test above is measuring nothing.
        let x = 0.45;
        let y = 0.0;
        let build = |local: Bounds| {
            let mut s = Scene::new();
            s.push(Layer::new(
                disc(0.3, 0.0, 0.2, STONE),
                local,
                Transform::IDENTITY,
            ));
            s
        };
        let honest = build(Bounds::new(0.1, 0.5, -0.2, 0.2));
        let too_small = build(Bounds::new(0.1, 0.4, -0.2, 0.2));
        let tile = Bounds::new(x - 0.01, x + 0.01, y - 0.01, y + 0.01);

        // The shape is at the point either way; only the declared box differs.
        assert!(too_small.compose(x, y).d < 0.0, "the shape is here");
        assert!(honest.compose(x, y).d < 0.0);
        assert!(!too_small.layers()[0].bounds().contains(x, y), "but the box is not");
        assert!(honest.layers()[0].bounds().contains(x, y));

        assert!(compose_over(&honest.cull(tile), x, y).d < 0.0);
        assert_eq!(
            bits(compose_over(&too_small.cull(tile), x, y)),
            bits(MISS),
            "a cull with a too-small bound loses the pixel — which is why the\n\
             equality test above has teeth"
        );
    }

    #[test]
    fn culling_costs_the_distance_only_where_nothing_is_solid() {
        // The one thing culling changes, stated so nobody has to discover it.
        // Without a covering base layer the sky is a hole: the culled composite
        // reads MISS there while the unculled one reads the nearest positive
        // distance. Both are outside every shape, and the renderer asks about
        // magnitude only inside one — which the next test proves at the pixel
        // level.
        let scene = wallpaper(false);
        let (x, y) = (0.0, 0.45);
        let every = scene.compose(x, y);
        let tile = Bounds::new(x - 0.02, x + 0.02, y - 0.02, y + 0.02);
        let culled = compose_over(&scene.cull(tile), x, y);
        assert!(every.d > 0.0, "the sky is outside everything: {}", every.d);
        assert_eq!(bits(culled), bits(MISS), "and culled, nothing reaches it");
        assert_ne!(bits(every), bits(culled));
        assert_eq!(every.d.signum(), culled.d.signum(), "but the sign agrees");
    }

    #[test]
    fn no_pixel_moves_under_culling() {
        // The same scene, without the plate, drawn twice through the renderer: once
        // as an unculled field, once as a field that composes each point through
        // its tile's cull. Byte-identical, hole in the sky and all — because in
        // `Mode::Full` a distance's magnitude is read only inside a shape.
        //
        // The renderer's canvas is square, so this frames the unit box; the scene
        // is laid out inside the 16:9 window, and everything outside it is sky.
        let scene = wallpaper(false);
        let cfg = Config {
            res: 96,
            mode: Mode::Full,
            grain: false,
            ..Config::default()
        };
        let a = render::render(&scene, &cfg, &Grey);
        let b = render::render(&Tiled::new(&scene, 0.25), &cfg, &Grey);
        assert_eq!(a.rgb, b.rgb, "a pixel moved");
        // And the frame is not blank, so the equality is not the equality of two
        // empty images.
        let painted = a
            .rgb
            .chunks(3)
            .filter(|p| p != &Grey.paper() && p != &[0, 0, 0])
            .count();
        assert!(painted > 0, "nothing was drawn at all");
    }


    #[test]
    fn a_nan_distance_composes_the_way_the_kit_composes_it() {
        // `vesica` and `leaf` return NaN where their radical goes negative, so a
        // scene can hold a field whose distance is NaN in a band. Both rules agree
        // there — and they agree for a reason worth writing down: `OVER`'s last
        // branch is `back.d < front.d ? back : front`, and a comparison *against* a
        // NaN is false, so the front sample survives. The front-to-back fold reaches
        // the same answer by a different route, which is the point of comparing them.
        let mut s = Scene::new();
        s.push(place(
            Box::new(|x: Real, _: Real| {
                Sample::new(if x > 0.0 { Real::NAN } else { 0.2 }, EARTH)
            }),
            Bounds::UNIT,
            V2::new(0.0, 0.0),
            1.0,
        ));
        s.push(place(
            Box::new(|x: Real, _: Real| {
                Sample::new(if x > 0.2 { Real::NAN } else { 0.3 }, STONE)
            }),
            Bounds::UNIT,
            V2::new(0.0, 0.0),
            1.0,
        ));

        // A finite nearest, where the back layer is finite and in front of a NaN.
        assert_eq!(bits(s.compose(-0.5, 0.0)), bits(Sample::new(0.2, EARTH)));
        // NaN behind a finite sample: the finite one wins.
        assert_eq!(bits(s.compose(0.1, 0.0)), bits(Sample::new(0.3, STONE)));
        // Both NaN: the front layer's tone, as the kit's rule gives it.
        let both = s.compose(0.5, 0.0);
        assert!(both.d.is_nan());
        assert_eq!(both.c, STONE);

        for &x in &[-0.5, 0.0, 0.1, 0.3, 0.5] {
            assert_eq!(bits(s.compose(x, 0.0)), bits(by_the_kits_rule(&s, x, 0.0)), "at {x}");
        }
    }

    // ------------------------------------------------------------- the measure

    #[test]
    fn the_pixel_count_matches_a_brute_force_count() {
        // `centres_in` is the integer shortcut the 1080p measurement uses. It is
        // proved against the obvious loop, at a small frame, on boxes that reach
        // outside the frame and land on half-pixel edges.
        let w = 64;
        let h = 36;
        for b in [
            Bounds::new(-1.0, 1.0, -0.5625, 0.5625),
            Bounds::new(-0.5, 0.5, -0.2, 0.2),
            Bounds::new(0.13, 0.61, -0.31, 0.07),
            Bounds::new(-2.0, -1.5, -1.0, 1.0),
            Bounds::new(-1.03, 1.07, -0.7, 0.9),
            Bounds::new(-0.001, 0.001, -0.001, 0.001),
        ] {
            assert_eq!(
                centres_in(FRAME, w, h, b),
                centres_in_by_brute_force(FRAME, w, h, b),
                "{b:?}"
            );
        }
    }

    #[test]
    fn effective_layers_per_pixel_at_1920_by_1080() {
        // The number the acceptance criteria ask for: over a 1920×1080 window of
        // the scene's world, how many layers' bounds contain the average pixel —
        // which is how many layers a per-pixel cull would leave to compose. The
        // count is the sum over layers of the pixel centres inside their bounds,
        // divided by the pixels; that is the same number a per-pixel loop would
        // count, and `the_pixel_count_matches_a_brute_force_count` proves the
        // shortcut agrees with the loop.
        let scene = wallpaper(true);
        let (w, h) = (1920u32, 1080u32);
        let mut layer_pixels = 0u64;
        for layer in scene.layers() {
            layer_pixels += centres_in(FRAME, w, h, layer.bounds());
        }
        let per_pixel = layer_pixels as Real / (w as Real * h as Real);
        println!(
            "effective layers per pixel at 1920x1080, {} layers, frame {FRAME:?}: {per_pixel:.4} \
             ({layer_pixels} layer-pixels over {} pixels)",
            scene.len(),
            w * h
        );
        assert!(per_pixel >= 1.0, "the plate alone is one layer per pixel");
        assert!(per_pixel < scene.len() as Real, "culling must buy something");
    }
}
