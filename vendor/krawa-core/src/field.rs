//! The seam between "what a field is" and "how it is drawn".
//!
//! One method, deliberately. The authoring DSL is still being designed, and this
//! trait is the thing that keeps that design from being this crate's problem: a
//! subject, compiled or interpreted or hard-coded, is *something that answers
//! `(x, y) → Sample`*, and the renderer and the physics step are written against
//! that answer rather than against a representation.
//!
//! # Why a trait object
//!
//! The renderer takes `&dyn Field`. That is one indirect call per sample — two
//! million or so for a 512² frame with the two light probes, which is nothing
//! beside the arithmetic inside them — and it buys two things the core cares
//! about: the renderer is compiled once rather than once per field type, and a
//! field can be swapped at runtime (which is what running a scene containing
//! several subjects will need).
//!
//! The advice against trait hierarchies still stands for the *field
//! representation* itself: a closed enum of nodes is cheaper to compile and
//! easier to walk with a shader transpiler than a tree of boxed trait objects.
//! This trait is not that. It is the boundary the representation sits behind.

use crate::num::Real;
use crate::sample::Sample;

/// Anything that can answer a signed distance and a material at a point.
pub trait Field {
    fn eval(&self, x: Real, y: Real) -> Sample;
}

impl<F> Field for F
where
    F: Fn(Real, Real) -> Sample,
{
    fn eval(&self, x: Real, y: Real) -> Sample {
        self(x, y)
    }
}
