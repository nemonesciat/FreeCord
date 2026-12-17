//! Daedalus core — a 2D signed-distance field engine.
//!
//! The crate depends on nothing but `std` and knows nothing about a window, a
//! GPU, a clock, or an engine. What lives here is the numeric surface the rest
//! of the engine is built on: the scalar type, the primitive distances, the
//! material-tagged sample they compose into, and the Fieldkit palettes.
//!
//! # Why `f64`
//!
//! The reference implementation this engine is checked against
//! (`Fieldkit.sdf`, the design system's own kit) is JavaScript, and JavaScript
//! numbers are IEEE-754 doubles. A Rust engine on `f32` would disagree with it
//! in the last bits for reasons no amount of care would remove — so the
//! arithmetic type is [`num::Real`], an alias for `f64`, and the conformance
//! harness can then ask a sharper question than "close enough": *which
//! operations are bit-exact, and which are not.*
//!
//! # The two kinds of exactness
//!
//! `+ - * /` and `sqrt` are correctly rounded by IEEE-754, so a transcription
//! that keeps the reference's operation order is bit-exact. `sin`, `cos`,
//! `atan2` and `acos` are **not**: V8 ships its own fdlibm-derived kernels and
//! the platform libm `std` calls ships different ones. On a 200,000-point grid
//! they disagree in the last bit for 3–18% of inputs. Everything downstream of
//! a transcendental is therefore *measured* by the conformance harness rather
//! than assumed.
//!
//! `hypot` is a third case, and the one that decides whether the geometry is
//! exact at all. JavaScript's `Math.hypot(x, y)` is not `sqrt(x*x + y*y)`: it
//! scales by the larger magnitude first, `m * sqrt((x/m)^2 + (y/m)^2)`, which
//! matched V8 on 200,000 of 200,000 points while the naive form matched only
//! 141,397. [`num::hypot`] implements the scaled form for that reason.

pub mod field;
pub mod node;
pub mod num;
pub mod render;
pub mod sample;
pub mod scene;
pub mod sdf;
pub mod vec;

pub use field::Field;
pub use node::{Node, Site};
pub use num::Real;
pub use render::{Backdrop, Config, Image, Mode, Post, Ramp, Rgb, Style};
pub use sample::{Sample, Tone};
pub use scene::{compose_over, on_ground, place, Bounds, Layer, Scene, Transform};
pub use vec::V2;

// Deliberately *not* re-exported: `render::render`. A `pub use render::render`
// would put a function and the module of the same name in one namespace, and the
// module is the more useful of the two to reach through. Call it as
// `render::render(&field, &cfg)`, which is also what it reads like.
