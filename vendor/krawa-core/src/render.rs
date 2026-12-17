//! The rendering rules: how a field becomes pixels.
//!
//! Everything here is a pure function of a [`Field`], a [`Config`] and a
//! [`Style`] — no window, no I/O, no clock. That is deliberate: the rules are
//! checkable behaviour, and the whole reason this crate has no dependencies is
//! that the pixel loop can be tested against a reference renderer on a laptop.
//!
//! # Rules and cast
//!
//! The renderer is split in two, and the split is the point of this module.
//!
//! **Rules** live here, and are what every caller gets for free:
//!
//! - **Unit space.** Every subject lives in −1…1 with y up, and the pixel loop
//!   maps pixel centres into that box: `x = (i + ½)·px − 1`, `y = 1 − (j + ½)·px`.
//! - **Flat tone.** A three-step ramp per tone, lit from the top left. The
//!   renderer decides which step by probing the field at `(x − L, y + L)` and
//!   `(x + L, y − L)` with `L = 0.06`: a positive probe means that side is
//!   outside, so the surface faces it. A ramp whose three steps are equal needs
//!   no probe at all.
//! - **Distance bands.** [`Mode::Field`] bands the distance at 0.08 intervals.
//! - **Iso-contours.** Optional, outside the shape, at the same 0.08 period.
//! - **Outline.** Optional, applied only within one pixel of the boundary.
//! - **Post.** A vignette and a deterministic grain, added to every channel and
//!   then clamped.
//! - **Quantisation.** The reference's is `Uint8ClampedArray`, which rounds
//!   halves to even; see [`to_u8_clamped`].
//! - **Tiles and bands.** A frame can be drawn a rectangle at a time, into a
//!   buffer whose row stride is the *frame's* width ([`render_region_into`]),
//!   and a whole frame can be drawn as row bands on several threads
//!   ([`render_bands_with_diagnostics`]). Both are byte-identical to one serial
//!   pass, and neither is automatic: the grain is indexed off absolute frame
//!   coordinates, so a tile that renumbered its own pixels would draw a
//!   different picture.
//!
//! **Cast** is the [`Style`] argument, and it is the only source of colour in a
//! frame: which ramp a tone is painted with, what the line, paper and contour
//! colours are, what lies behind the subject, and how hard the vignette and
//! grain bite. Nothing in this file knows what a tree is. That separation is what
//! makes the engine checkable against a reference renderer without the
//! reference's art direction ending up inside the engine.
//!
//! Where the reference does something surprising, this does it too, and says so.

use crate::num::{clamp, frac, Real};
use crate::sample::Tone;
use crate::vec::V2;
use crate::Field;

/// An 8-bit sRGB triple, exactly as the reference stores it.
pub type Rgb = [u8; 3];

/// A three-step ramp: shadow, body, highlight.
pub type Ramp = [Rgb; 3];

/// Which renderer mode to draw in.
///
/// The reference also accepts `skel`, which it has no branch for and which
/// therefore draws as [`Mode::Full`]. It is not modelled as a separate variant
/// here, because a mode with no behaviour is a name, not a mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Shaded, with grain and vignette if asked for.
    Full,
    /// One ramp step everywhere: the silhouette in a single tone.
    Flat,
    /// Banded distance, for reading the field rather than the subject.
    Field,
    /// Ink silhouette on paper.
    Mask,
    /// [`Mode::Full`] plus iso-contours at 0.08 intervals outside the shape.
    Iso,
}

/// One render.
///
/// Everything here is a rule: a knob the renderer itself turns. Anything that
/// decides *what colour* goes through [`Style`] instead.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// Rows: the frame's height in pixels. The width follows from [`Config::aspect`].
    pub res: u32,
    /// The frame's shape, width ÷ height. `1.0` is square; `16.0 / 9.0` is the
    /// wallpaper's window.
    ///
    /// The pixels stay square. There is one scale for both axes — `px = 2 / res`
    /// — so a wider frame shows *more world* rather than stretching the world it
    /// shows: world space is `x ∈ −aspect … +aspect` by `y ∈ −1 … +1`.
    pub aspect: Real,
    pub mode: Mode,
    /// The instance clock. A style may read it directly, or scale it by a scroll
    /// rate of its own; the reference does the latter for its ground.
    pub time: Real,
    pub grain: bool,
    pub outline: bool,
    /// Contours at 0.08 intervals, independent of [`Mode::Iso`].
    pub iso_lines: bool,
}

impl Config {
    /// The frame's width in pixels: `res · aspect`, rounded.
    ///
    /// Rounding is away from zero, which is what the reference's `Math.round`
    /// does for a positive aspect — and the aspect is required to be positive.
    ///
    /// # Panics
    ///
    /// If `aspect` is not a positive, finite number. A frame with no width is
    /// not a frame, and a silently empty image would be a worse answer than a
    /// refusal.
    #[must_use]
    pub fn width(&self) -> u32 {
        assert!(
            self.aspect > 0.0 && self.aspect.is_finite(),
            "aspect must be a positive, finite number, got {}",
            self.aspect
        );
        (self.res as Real * self.aspect).round() as u32
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            res: 512,
            aspect: 1.0,
            mode: Mode::Full,
            time: 0.0,
            grain: true,
            outline: false,
            iso_lines: false,
        }
    }
}

/// The cast: everything the rules need that is a matter of art direction.
///
/// Eight methods, and each one exists because the renderer cannot answer it
/// without knowing what it is drawing. A theme is data plus these, with no way
/// into the pixel loop and no need of one.
pub trait Style {
    /// The ramp a tone is shaded with.
    ///
    /// The renderer never falls back on its own: what an unknown tone means is
    /// the theme's decision. (The reference's answer is its `fur` ramp, which is
    /// a fact about that palette and not about shading.) Returned by value — it
    /// is nine bytes — so a style may compute a ramp instead of owning one.
    fn ramp(&self, tone: Tone) -> Ramp;

    /// The ramp [`Mode::Field`] bands the distance with.
    fn field_ramp(&self) -> Ramp;

    /// Lines: outlines, the zero band, the ink mask.
    fn ink(&self) -> Rgb;

    /// Empty space.
    fn paper(&self) -> Rgb;

    /// Iso-contours.
    fn iso(&self) -> Rgb;

    /// What lies behind the subject at a point, at a given time.
    ///
    /// This is the one method that is a *layer* rather than a colour, because a
    /// backdrop is not a constant: it has a horizon, it scrolls, it may have
    /// detail that occludes its own detail. The reference expresses that as a
    /// chain of conditionals over a background name; here it is a method, so the
    /// engine never learns that "ground" exists.
    fn backdrop(&self, x: Real, y: Real, time: Real) -> Backdrop;

    /// The post stack's strength, or `None` to skip it.
    fn post(&self) -> Option<Post>;

    /// Where a pixel's two tone probes go: the offset from the pixel **toward
    /// the light**, in world units. The opposite offset is the shade probe.
    ///
    /// This is art direction and nothing else, which is why it is here rather
    /// than a constant in the rules. How far the probe reaches decides how soft
    /// a surface's terminator is; which way it points decides where the light
    /// comes from. Neither is the renderer's to know.
    ///
    /// The default is the reference theme's fixed diagonal — [`LIGHT_PROBE`] on
    /// each axis, so its length is that times √2. A theme that wants to honour a
    /// scene's own `toneOffset` scales this vector's length; one with light of
    /// its own changes the direction.
    fn probe(&self) -> V2 {
        V2 {
            x: -LIGHT_PROBE,
            y: LIGHT_PROBE,
        }
    }
}

/// One point of backdrop: its colour, and whether contours are drawn over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Backdrop {
    pub rgb: Rgb,
    /// Whether iso-contours are drawn here. The reference declines to draw them
    /// over water or ground, which are its two "solid" backgrounds, and that is
    /// a property of the backdrop rather than of the contour rule.
    pub iso: bool,
}

/// The strength of the post stack.
///
/// Both terms are applied to the shaded colour and then clamped, which is the
/// order the reference uses. `grain_amplitude` is the peak-to-peak swing of the
/// grain, centred on zero: the reference's `16` shakes a channel by ±8.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Post {
    /// The coefficient of `1 − k(x² + y²)`.
    pub vignette_k: Real,
    pub grain_amplitude: Real,
}

/// A rendered frame: 8-bit RGB, row-major, top row first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// `width * height * 3` bytes.
    pub rgb: Vec<u8>,
}

impl Image {
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Rgb {
        let o = ((y * self.width + x) * 3) as usize;
        [self.rgb[o], self.rgb[o + 1], self.rgb[o + 2]]
    }
}

/// The reference's two probe offsets and its band period, as named constants so
/// the numbers in this file are the design system's and not this file's.
const LIGHT_PROBE: Real = 0.06;

/// The distance at or beyond which nothing is here at all.
///
/// A composed scene answers [`crate::scene::MISS`] where no layer's bounds
/// contained the pixel. The renderer must never read a *magnitude* off that: a
/// magnitude is what decides a contour band and an outline, and a sentinel has
/// no magnitude to report.
///
/// Read as a number it does real damage. `frac(1e9 / 0.08)` is **exactly zero**
/// in f64 — the true quotient sits 2.6e-7 below an integer and the half-ulp there
/// is 9.5e-7, so the division rounds onto it — which makes the contour test pass
/// unconditionally and paints a band across every gap the cull created. That is a
/// coincidence of two constants and not a property of large distances:
/// `999999999.0` keeps a fractional part of 0.5 and bands differently.
///
/// So the invariant is stated here, once: anything at or beyond this is empty
/// space, and the rules treat it as nothing — no contour, no band, no ink —
/// rather than arguing from the arithmetic of whichever sentinel arrived.
pub const ABSENT: Real = 1e6;

/// Whether a distance is the composition's "nothing here" answer.
#[inline]
#[must_use]
pub fn is_absent(d: Real) -> bool {
    d >= ABSENT
}
const ISO_PERIOD: Real = 0.08;

/// Convert to a byte the way `Uint8ClampedArray` does.
///
/// This is not `f64::round` plus a clamp. The clamped-array conversion rounds
/// halves **to even**, so `2.5 → 2` and `3.5 → 4`, where Rust's `round` takes
/// halves away from zero and would give `3` and `4`. NaN becomes `0`. On a
/// byte-exact comparison against the reference, this is the difference between
/// matching and not.
#[must_use]
pub fn to_u8_clamped(v: Real) -> u8 {
    if v.is_nan() {
        return 0;
    }
    let c = clamp(v, 0.0, 255.0);
    let floor = c.floor();
    let rest = c - floor;
    let round_up = if rest > 0.5 {
        true
    } else if rest < 0.5 {
        false
    } else {
        // An exact tie: go to the even neighbour.
        (floor as i64) % 2 != 0
    };
    let rounded = if round_up { floor + 1.0 } else { floor };
    rounded as u8
}

/// The reference's grain value at one pixel of a frame `width` pixels across: a
/// hash in `[0, 1)`, mapped to `(h − ½)·amplitude`.
///
/// `width` is the **frame's** width in pixels — not its height, and not the
/// region's width. The name matters: `index % width` is how the hash finds the
/// column, and it is correct for a non-square frame only because this is the
/// frame's width rather than its row count.
///
/// `index` is likewise the frame's flat index, `row * width + col`. That is the
/// whole reason this is a function of an index and a width rather than of a
/// position: a tile must draw the grain of the pixel it is drawing, not the
/// grain of the pixel at the same place in its own little buffer.
///
/// Deterministic, and *not* a function of position alone: the hash mixes the
/// flat pixel index with the column, so it cannot be precomputed for a smaller
/// tile and repeated. That quirk is reproduced because it changes the image.
/// The amplitude is a parameter rather than a constant because how much a frame
/// is shaken is a matter of taste, while the hash is not.
#[must_use]
pub fn grain_at(width: usize, index: usize, amplitude: Real) -> Real {
    let column = (index % width) as Real;
    (frac((index as Real * 12.9898 + column * 78.233).sin() * 43758.5453) - 0.5) * amplitude
}

/// The whole grain field of a `width × height` frame, in row-major order.
///
/// The same values [`grain_at`] gives one at a time; the renderer asks for them
/// one at a time, and this is the shape the probes want. `width * height` values
/// — exactly the frame's pixels, no more. (The reference allocates `width²`
/// and indexes it `row * width + col`, which for a wide frame uses a prefix of
/// its buffer and for a tall one would index past the end; taking the height
/// makes that a length instead of a hope.)
#[must_use]
pub fn grain(width: usize, height: usize, amplitude: Real) -> Vec<Real> {
    (0..width * height)
        .map(|index| grain_at(width, index, amplitude))
        .collect()
}

/// What a frame can say about its own robustness.
///
/// "The disagreement is far smaller than an output level" is *not* by itself an
/// argument that a pixel cannot change: for any nonzero disagreement there are
/// values sitting near enough to a rounding threshold to straddle it. What is
/// needed is the actual gap. This is that gap, measured on the frame that was
/// actually drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Diagnostics {
    /// The smallest distance, over every channel of every pixel, between the
    /// value being rounded and the nearest value at which the output byte would
    /// change.
    ///
    /// If a perturbation is smaller than this, the frame is **byte-identical by
    /// construction** — not merely observed to be. It is a certificate about one
    /// frame at one configuration, and it says nothing about other inputs; that
    /// distinction is the whole value of it.
    ///
    /// `None` when the frame's value path has no rounding to cross (grain and
    /// vignette off, so bytes are palette entries and exact).
    pub min_threshold_distance: Option<Real>,
}

/// How far a value would have to move before [`to_u8_clamped`] returned a
/// different byte.
#[must_use]
pub fn threshold_distance(v: Real) -> Real {
    if v.is_nan() {
        return 0.0;
    }
    if v < 0.0 {
        // Clamped to zero; it has to climb back to zero before anything changes.
        return -v;
    }
    if v > 255.0 {
        return v - 255.0;
    }
    let half = v.floor() + 0.5;
    (v - half).abs()
}

/// Draw one frame.
///
/// One thread and one pass. [`render_threaded`] is the same frame across the
/// cores; this is the reference semantics, and what the conformance gate draws.
pub fn render(field: &dyn Field, cfg: &Config, style: &dyn Style) -> Image {
    render_with_diagnostics(field, cfg, style).0
}

/// Draw one frame, and report what it can prove about itself.
pub fn render_with_diagnostics(
    field: &dyn Field,
    cfg: &Config,
    style: &dyn Style,
) -> (Image, Diagnostics) {
    let width = cfg.width();
    let rows = cfg.res;
    let mut rgb = vec![0u8; width as usize * rows as usize * 3];
    let diagnostics = render_region_into(
        field,
        cfg,
        style,
        Region::whole(width, rows),
        width as usize,
        &mut rgb,
    );
    (
        Image {
            width,
            height: rows,
            rgb,
        },
        diagnostics,
    )
}

/// Draw one frame as `bands` horizontal strips of rows, one thread each, and
/// report what the frame can prove about itself.
///
/// `std::thread` and nothing else: no pool, no channel, no shared mutable state.
/// Each thread is handed its own run of rows — split out of the frame's buffer
/// before any thread exists, so the slices cannot overlap — and draws it with
/// [`render_region_into`], the same function the serial path runs. A pixel's
/// value is a pure function of its position, the configuration, the field and
/// the style, and the grain is indexed off the *frame*; so which band a pixel
/// falls in cannot change it, and the output is bit-identical to one serial pass
/// by construction. `row_bands_reproduce_the_serial_frame` compares the bytes
/// anyway, because "by construction" is a claim about code and a test is a claim
/// about output.
///
/// `bands` is clamped to `1..=res`: a strip has to have a row. The serial
/// fallback at one band allocates nothing extra and spawns nothing.
///
/// # Cost
///
/// One thread spawn per band, and that is the whole overhead. The grain is
/// recomputed per pixel rather than shared as a table — it is the same single
/// `sin` per pixel either way, and nothing large needs to cross a thread
/// boundary.
pub fn render_bands_with_diagnostics(
    field: &(dyn Field + Sync),
    cfg: &Config,
    style: &(dyn Style + Sync),
    bands: usize,
) -> (Image, Diagnostics) {
    let width = cfg.width();
    let rows = cfg.res;
    let stride = width as usize;
    let mut rgb = vec![0u8; width as usize * rows as usize * 3];
    // Bands are cut over rows, so the row count is what limits them.
    let bands = if rows == 0 {
        1
    } else {
        bands.clamp(1, rows as usize)
    };
    let mut min_threshold_distance: Option<Real> = None;

    if bands == 1 {
        let diagnostics = render_region_into(
            field,
            cfg,
            style,
            Region::whole(width, rows),
            stride,
            &mut rgb,
        );
        return (
            Image {
                width,
                height: rows,
                rgb,
            },
            diagnostics,
        );
    }

    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(bands);
        let mut rest: &mut [u8] = &mut rgb;
        for index in 0..bands {
            let region = Region::band(width, rows, index as u32, bands as u32);
            // Each band gets the run of rows it owns and nothing else. `rest`
            // advances by exactly the rows handed out, so a band's slice always
            // begins at the band's own first row of the frame.
            let (head, tail) = rest.split_at_mut(region.h as usize * stride * 3);
            rest = tail;
            handles.push(
                scope.spawn(move || render_region_into(field, cfg, style, region, stride, head)),
            );
        }
        for handle in handles {
            let diagnostics = handle.join().expect("a render band panicked");
            min_threshold_distance =
                tighter(min_threshold_distance, diagnostics.min_threshold_distance);
        }
    });

    (
        Image {
            width,
            height: rows,
            rgb,
        },
        Diagnostics {
            min_threshold_distance,
        },
    )
}

/// Draw one frame across every core this process may use, as row bands.
///
/// The same frame as [`render`], on one thread per core this process may use
/// (`std::thread::available_parallelism()`, clamped to the frame's height). The
/// count is the host's answer rather than a constant, so a cgroup CPU quota is
/// respected instead of overridden — a lane given two cores gets two bands.
pub fn render_threaded(
    field: &(dyn Field + Sync),
    cfg: &Config,
    style: &(dyn Style + Sync),
) -> Image {
    render_bands_with_diagnostics(field, cfg, style, band_count(cfg.res as usize)).0
}

/// One band per core this process may use, never more than the frame has rows.
fn band_count(rows: usize) -> usize {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    cores.min(rows.max(1))
}

/// The tighter of two certificates, from two regions of one frame.
///
/// `None` means "this region had no rounding to cross", which is not a gap of
/// zero — a value that is never rounded is exact, not infinitely safe. In
/// practice a grainy frame's regions all report `Some` and a grainless one's all
/// report `None`, so the mixed arms are a guard rather than a case; when one
/// does occur, the region that had something to prove holds the answer.
fn tighter(a: Option<Real>, b: Option<Real>) -> Option<Real> {
    match (a, b) {
        (Some(x), Some(y)) => Some(if x <= y { x } else { y }),
        (Some(x), None) | (None, Some(x)) => Some(x),
        (None, None) => None,
    }
}

/// A rectangle of a frame, in pixels, counted from the frame's top-left corner.
///
/// The coordinates are the **frame's**, even when the region is drawn into a
/// buffer of its own, and that is what keeps a tile the same tile wherever it is
/// drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Region {
    /// The whole of a `width × height` frame.
    #[must_use]
    pub const fn whole(width: u32, height: u32) -> Self {
        Self {
            x: 0,
            y: 0,
            w: width,
            h: height,
        }
    }

    /// One of `count` horizontal strips of a `width × height` frame, in order.
    ///
    /// Bands are cut over **rows**, because rows are what a band can hand a
    /// thread as one contiguous slice; the width is the frame's whole width in
    /// every strip. Rows are shared as evenly as they divide and the remainder
    /// goes to the earlier strips, so the strips tile the frame exactly: no row
    /// is drawn twice and none is missed, for any height and any count.
    #[must_use]
    pub fn band(width: u32, height: u32, index: u32, count: u32) -> Self {
        assert!(count > 0, "a frame needs at least one band");
        assert!(index < count, "band {index} of {count}");
        let base = height / count;
        let extra = height % count;
        Self {
            x: 0,
            y: index * base + index.min(extra),
            w: width,
            h: base + u32::from(index < extra),
        }
    }
}

/// Draw one rectangle of a frame into a caller-supplied buffer.
///
/// `stride` is the number of pixels from one row of `dst` to the next, and it is
/// **the whole frame's width, not the region's**. That is what this signature
/// exists to make unmissable: a tiled renderer that uses the tile's width as its
/// stride writes every row into the wrong place, and a tiled renderer that
/// indexes the grain off the tile's own origin draws a visibly different frame.
/// Neither mistake is a type error, so both are stated here and both are tested.
///
/// Row 0 of `dst` is row `region.y` of the frame, and the region's left column
/// sits at byte `region.x · 3` of every row:
///
/// ```text
/// dst row 0   · · · | region row region.y
/// dst row 1   · · · | region row region.y + 1        · = bytes this call
///                     (stride − region.w − region.x) ·  leaves alone
/// ```
///
/// so `dst` needs `(region.h − 1)·stride·3 + (region.x + region.w)·3` bytes and
/// may hold other tiles' columns beside this one. A caller assembling a whole
/// frame this way passes `dst` starting at the region's first row and keeps the
/// frame's stride throughout.
///
/// Returns the region's own [`Diagnostics`] — the smallest gap to a rounding
/// boundary among the pixels it drew. A banded render takes the tightest of its
/// bands and gets the whole frame's answer.
///
/// # Panics
///
/// If the region does not fit the configured frame, if `stride` is narrower than
/// the region's right edge, or if `dst` is too short for what was asked.
pub fn render_region_into(
    field: &dyn Field,
    cfg: &Config,
    style: &dyn Style,
    region: Region,
    stride: usize,
    dst: &mut [u8],
) -> Diagnostics {
    // Rows, width and one scale. `px` is set by the rows alone, which is what
    // keeps the pixels square: a wide frame gets more columns at the same scale,
    // not the same columns stretched.
    let rows = cfg.res as usize;
    let width = cfg.width() as usize;
    let aspect = cfg.aspect;
    let px = 2.0 / rows as Real;

    // Where this theme puts the light. Art direction, so it comes from the cast;
    // hoisted here because it is one offset for the whole frame rather than one
    // per pixel.
    let probe = style.probe();

    let iso = cfg.mode == Mode::Iso || cfg.iso_lines;

    // The reference gates the whole post stack — vignette included — on the same
    // flag as grain, and only in the two shaded modes. Reproduced, quirk and all:
    // turning grain off in the reference also turns the vignette off.
    let post = if cfg.grain && matches!(cfg.mode, Mode::Full | Mode::Iso) {
        style.post()
    } else {
        None
    };

    let band = style.field_ramp();
    let mut min_threshold_distance: Option<Real> = None;

    if region.w == 0 || region.h == 0 {
        return Diagnostics {
            min_threshold_distance,
        };
    }

    // Frame coordinates in `u64`, so a silly region cannot wrap its way through
    // the assertion on the way in.
    let x_end = u64::from(region.x) + u64::from(region.w);
    let y_end = u64::from(region.y) + u64::from(region.h);
    assert!(
        x_end <= width as u64 && y_end <= rows as u64,
        "region {region:?} does not fit a {width}×{rows} frame"
    );
    assert!(
        stride as u64 >= x_end,
        "stride {stride} is narrower than the region's right edge {x_end}: \
         the stride is the whole frame's width, not the region's"
    );
    let needed = (u64::from(region.h) - 1) * stride as u64 * 3 + x_end * 3;
    assert!(
        dst.len() as u64 >= needed,
        "a {region:?} region at stride {stride} needs {needed} bytes, got {}",
        dst.len()
    );

    for j in 0..region.h as usize {
        // The frame's row, not the region's: `y`, the light probes and the grain
        // are all functions of where this pixel is in the picture.
        let row = region.y as usize + j;
        let y = 1.0 - (row as Real + 0.5) * px;
        for i in 0..region.w as usize {
            let col = region.x as usize + i;
            // World x spans −aspect … +aspect: the frame is wider than the unit
            // box, not a stretched unit box. At aspect 1.0 this is exactly
            // `(col + ½)·px − 1`, which is what it was before the field existed.
            let x = (col as Real + 0.5) * px - aspect;
            let s = field.eval(x, y);
            let d = s.d;

            let c: Rgb = match cfg.mode {
                Mode::Field => {
                    // Empty space is not a distance and has no band to be in, so
                    // it takes the paper rather than whichever stripe the
                    // sentinel's arithmetic happens to land on.
                    if is_absent(d) {
                        style.paper()
                    } else if d.abs() < px {
                        style.ink()
                    } else if d < 0.0 {
                        // `(floor(d / 0.08) & 1) === 0` in the reference, where
                        // `&` coerces to a 32-bit integer.
                        if (d / ISO_PERIOD).floor() as i64 & 1 == 0 {
                            band[1]
                        } else {
                            band[0]
                        }
                    } else if (d / ISO_PERIOD).floor() as i64 & 1 == 0 {
                        style.paper()
                    } else {
                        style.iso()
                    }
                }
                Mode::Mask => {
                    if d < 0.0 {
                        style.ink()
                    } else {
                        style.paper()
                    }
                }
                Mode::Full | Mode::Flat | Mode::Iso => {
                    if d < 0.0 {
                        let ramp = style.ramp(s.c);
                        // A ramp with no steps has nothing to choose between, so
                        // the two probes would be evaluated and then ignored.
                        // Every tone a theme wants painted flat — the reference's
                        // `ink` is one — arrives here as three equal steps.
                        let tone = if cfg.mode == Mode::Flat
                            || (ramp[0] == ramp[1] && ramp[1] == ramp[2])
                        {
                            ramp[1]
                        } else if field.eval(x + probe.x, y + probe.y).d > 0.0 {
                            ramp[2]
                        } else if field.eval(x - probe.x, y - probe.y).d > 0.0 {
                            ramp[0]
                        } else {
                            ramp[1]
                        };
                        if cfg.outline && d > -px {
                            style.ink()
                        } else {
                            tone
                        }
                    } else {
                        let back = style.backdrop(x, y, cfg.time);
                        let mut c = back.rgb;
                        if iso && back.iso && !is_absent(d) && frac(d / ISO_PERIOD) < px / ISO_PERIOD {
                            c = style.iso();
                        }
                        if cfg.outline && d < px {
                            c = style.ink();
                        }
                        c
                    }
                }
            };

            // Row `j` of `dst` — which is the caller's row `row` of the frame —
            // and the frame's column. Using `i` here, or `region.w` as the
            // stride above, is the bug this function exists to get right once.
            let o = (j * stride + col) * 3;
            match post {
                Some(p) => {
                    // The reference normalises x by the aspect inside the
                    // vignette (`x²/aspect² + y²`), so the falloff is an ellipse
                    // matching the frame instead of a circle that eats a wide
                    // frame's ends. At aspect 1.0 the division is by 1.0, which
                    // is exact, so the expression reduces to the old one.
                    let v = 1.0 - p.vignette_k * (x * x / (aspect * aspect) + y * y);
                    // The grain's index is the frame's flat index — its width,
                    // not its rows: a pixel does not know which tile it was
                    // drawn in, and must not.
                    let gg = grain_at(width, row * width + col, p.grain_amplitude);
                    for (k, channel) in c.iter().enumerate() {
                        let value = *channel as Real * v + gg;
                        let gap = threshold_distance(value);
                        min_threshold_distance = Some(match min_threshold_distance {
                            Some(m) if m <= gap => m,
                            _ => gap,
                        });
                        dst[o + k] = to_u8_clamped(value);
                    }
                }
                None => {
                    dst[o] = c[0];
                    dst[o + 1] = c[1];
                    dst[o + 2] = c[2];
                }
            }
        }
    }

    Diagnostics {
        min_threshold_distance,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::Sample;
    use std::cell::Cell;

    const BODY: Tone = Tone(3);

    /// A theme with nothing in it: one ramp, one grey paper, no backdrop detail
    /// and no post of its own to speak of. Enough to exercise the rules, and a
    /// reminder of how little the renderer needs in order to draw.
    struct Grey;

    const RAMP: Ramp = [[20, 20, 20], [40, 40, 40], [60, 60, 60]];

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
            [200, 200, 200]
        }
        fn iso(&self) -> Rgb {
            [150, 150, 150]
        }
        fn backdrop(&self, _x: Real, _y: Real, _time: Real) -> Backdrop {
            Backdrop {
                rgb: [200, 200, 200],
                iso: true,
            }
        }
        fn post(&self) -> Option<Post> {
            Some(Post {
                vignette_k: 0.17,
                grain_amplitude: 16.0,
            })
        }
    }

    /// A field with no shape in it at all: everything is background.
    struct Empty;
    impl Field for Empty {
        fn eval(&self, _x: Real, _y: Real) -> Sample {
            Sample::new(1.0, BODY)
        }
    }

    /// Everything inside, one tone: the flat-tone base case.
    struct Solid;
    impl Field for Solid {
        fn eval(&self, _x: Real, _y: Real) -> Sample {
            Sample::new(-1.0, BODY)
        }
    }

    /// Inside where `y < 0`, so the boundary is a horizontal edge and the light
    /// probe can be aimed at either side of it on purpose.
    struct FacingDown;
    impl Field for FacingDown {
        fn eval(&self, _x: Real, y: Real) -> Sample {
            Sample::new(y, BODY)
        }
    }

    /// Inside where `y > 0`: the same edge with the surface facing the other way.
    struct FacingUp;
    impl Field for FacingUp {
        fn eval(&self, _x: Real, y: Real) -> Sample {
            Sample::new(-y, BODY)
        }
    }

    /// Wraps a field and counts how many times it is evaluated.
    struct Counted<'a, F: Field>(&'a F, &'a Cell<u32>);
    impl<F: Field> Field for Counted<'_, F> {
        fn eval(&self, x: Real, y: Real) -> Sample {
            self.1.set(self.1.get() + 1);
            self.0.eval(x, y)
        }
    }

    fn cfg() -> Config {
        Config {
            res: 8,
            grain: false,
            ..Config::default()
        }
    }

    #[test]
    fn clamped_bytes_round_halves_to_even() {
        // The three cases where `round` and the clamped-array conversion differ.
        assert_eq!(to_u8_clamped(2.5), 2);
        assert_eq!(to_u8_clamped(3.5), 4);
        assert_eq!(to_u8_clamped(0.5), 0);
        // And the ordinary ones.
        assert_eq!(to_u8_clamped(-1.0), 0);
        assert_eq!(to_u8_clamped(300.0), 255);
        assert_eq!(to_u8_clamped(Real::NAN), 0);
        assert_eq!(to_u8_clamped(2.4), 2);
        assert_eq!(to_u8_clamped(2.6), 3);
    }

    #[test]
    fn an_empty_field_is_paper_everywhere() {
        let img = render(&Empty, &cfg(), &Grey);
        assert_eq!(img.pixel(4, 0), Grey.paper());
    }

    #[test]
    fn a_uniform_interior_takes_the_body_tone() {
        // With no boundary anywhere, neither light probe ever lands outside, so
        // every interior pixel is the middle step of the ramp.
        let img = render(&Solid, &cfg(), &Grey);
        assert!(img.rgb.chunks(3).all(|c| c == RAMP[1]));
    }

    #[test]
    fn the_ramp_step_follows_which_way_the_surface_faces() {
        // res 64 → px = 0.03125, and LIGHT_PROBE is 0.06, so a pixel just inside
        // a horizontal edge has its light probe land across that edge.
        let cfg = Config {
            res: 64,
            grain: false,
            ..Config::default()
        };

        // Row 32 is y = −0.0156: inside FacingDown, and y + 0.06 is above the
        // edge, so the surface is lit from above → highlight.
        let lit = render(&FacingDown, &cfg, &Grey);
        assert_eq!(lit.pixel(0, 32), RAMP[2]);

        // FacingUp is inside where y > 0, so its boundary pixel is row 31
        // (y = +0.0156). There the probe toward the light stays inside and the
        // probe away from it crosses out → shadow.
        let shadowed = render(&FacingUp, &cfg, &Grey);
        assert_eq!(shadowed.pixel(0, 31), RAMP[0]);

        // Deep inside, neither probe crosses anything → body tone.
        assert_eq!(lit.pixel(0, 40), RAMP[1]);
    }

    /// The same theme with the light moved to the lower right: the reference's
    /// probe, negated. Every other method is `Grey`'s.
    struct GreyFromBelow;

    impl Style for GreyFromBelow {
        fn ramp(&self, tone: Tone) -> Ramp {
            Grey.ramp(tone)
        }
        fn field_ramp(&self) -> Ramp {
            Grey.field_ramp()
        }
        fn ink(&self) -> Rgb {
            Grey.ink()
        }
        fn paper(&self) -> Rgb {
            Grey.paper()
        }
        fn iso(&self) -> Rgb {
            Grey.iso()
        }
        fn backdrop(&self, x: Real, y: Real, time: Real) -> Backdrop {
            Grey.backdrop(x, y, time)
        }
        fn post(&self) -> Option<Post> {
            Grey.post()
        }
        fn probe(&self) -> V2 {
            let p = Grey.probe();
            V2 { x: -p.x, y: -p.y }
        }
    }

    #[test]
    fn a_theme_can_move_the_light() {
        // The probe is art direction, so it lives in the cast. The same field, at
        // the same pixel, must come out lit under the reference's light and
        // shadowed under one arriving from the other side — and the only
        // difference between the two themes is `probe`. Were the offset still a
        // constant in the rules, both would agree and this would fail.
        let cfg = Config {
            res: 64,
            grain: false,
            ..Config::default()
        };
        let reference = render(&FacingDown, &cfg, &Grey);
        let moved = render(&FacingDown, &cfg, &GreyFromBelow);

        assert_eq!(reference.pixel(0, 32), RAMP[2], "reference: lit");
        assert_eq!(moved.pixel(0, 32), RAMP[0], "light moved: shadowed");
        assert_ne!(reference.pixel(0, 32), moved.pixel(0, 32));

        // Deep inside, where neither probe reaches the edge under either light,
        // the tone is the body tone. The probe decides *which way* a surface
        // faces, and there is no direction to report away from an edge.
        assert_eq!(reference.pixel(0, 40), RAMP[1]);
        assert_eq!(moved.pixel(0, 40), RAMP[1]);
    }

    /// A field that answers the composition's "no layer reached here" everywhere.
    struct Absent;

    impl Field for Absent {
        fn eval(&self, _x: Real, _y: Real) -> Sample {
            crate::scene::MISS
        }
    }

    #[test]
    fn a_sentinel_distance_draws_no_contour() {
        // The bug this guards: a culled gap reports `MISS`, and three rules read a
        // distance's *magnitude* rather than its sign. Read as a number,
        // `frac(1e9 / 0.08)` is exactly 0.0 in f64, so the contour test passed
        // unconditionally and every gap the cull created got a band. `Grey`'s
        // backdrop answers `iso: true` here, which is what fieldkit's sky does —
        // the fixture already carried the case.
        let cfg = Config {
            res: 32,
            grain: false,
            iso_lines: true,
            ..Config::default()
        };
        let image = render(&Absent, &cfg, &Grey);
        assert_ne!(image.pixel(0, 0), Grey.iso(), "a sentinel must not contour");
        assert_eq!(image.pixel(0, 0), Grey.paper());
        assert_eq!(image.pixel(31, 31), Grey.paper());
    }

    /// A field answering one fixed distance everywhere.
    struct Fixed(Real);

    impl Field for Fixed {
        fn eval(&self, _x: Real, _y: Real) -> Sample {
            Sample::new(self.0, BODY)
        }
    }

    #[test]
    fn a_sentinel_distance_bands_as_paper_whatever_its_arithmetic_says() {
        // Empty space is empty space, and the answer must not depend on which
        // sentinel reached us. It does if the rules read a magnitude:
        // `floor(1e9 / 0.08) & 1` is 0, an even stripe that lands on paper **by
        // luck**, while `floor(999999999.0 / 0.08) & 1` is 1 and takes the iso
        // colour instead. Both are nothing-here. Only the guard makes them agree,
        // so a test that used 1e9 alone would pass with the guard removed.
        let cfg = Config {
            res: 16,
            mode: Mode::Field,
            grain: false,
            ..Config::default()
        };
        for d in [1e9, 999_999_999.0, ABSENT] {
            let image = render(&Fixed(d), &cfg, &Grey);
            assert_eq!(image.pixel(0, 0), Grey.paper(), "d = {d}");
            assert_eq!(image.pixel(15, 15), Grey.paper(), "d = {d}");
        }
    }

    #[test]
    fn a_flat_ramp_costs_no_probe() {
        // The optimisation is worth asserting rather than assuming: a tone with
        // three equal steps must not pay for two field evaluations it will throw
        // away. `Solid` is inside everywhere, so every pixel takes the branch.
        struct Flat;
        const FLAT_RAMP: Ramp = [[9, 9, 9], [9, 9, 9], [9, 9, 9]];
        impl Style for Flat {
            fn ramp(&self, _t: Tone) -> Ramp {
                FLAT_RAMP
            }
            fn field_ramp(&self) -> Ramp {
                FLAT_RAMP
            }
            fn ink(&self) -> Rgb {
                [0, 0, 0]
            }
            fn paper(&self) -> Rgb {
                [200, 200, 200]
            }
            fn iso(&self) -> Rgb {
                [150, 150, 150]
            }
            fn backdrop(&self, _x: Real, _y: Real, _t: Real) -> Backdrop {
                Backdrop {
                    rgb: [200, 200, 200],
                    iso: true,
                }
            }
            fn post(&self) -> Option<Post> {
                None
            }
        }

        let n = Cell::new(0);
        let _ = render(&Counted(&Solid, &n), &cfg(), &Flat);
        assert_eq!(n.get(), 64, "one evaluation per pixel, no probes");

        // And the shaded case does pay: three per pixel.
        n.set(0);
        let _ = render(&Counted(&Solid, &n), &cfg(), &Grey);
        assert_eq!(n.get(), 64 * 3, "probe both sides, every pixel");
    }

    #[test]
    fn threshold_distance_is_the_gap_to_a_changed_byte() {
        // Exactly on a rounding boundary: the smallest possible gap.
        assert_eq!(threshold_distance(2.5), 0.0);
        // A tenth either side of it.
        assert!((threshold_distance(2.4) - 0.1).abs() < 1e-12);
        assert!((threshold_distance(2.6) - 0.1).abs() < 1e-12);
        // Below zero the clamp is the thing to cross, not a half-integer.
        assert_eq!(threshold_distance(-0.3), 0.3);
        // And above 255 likewise.
        assert!((threshold_distance(255.25) - 0.25).abs() < 1e-12);
        assert_eq!(threshold_distance(Real::NAN), 0.0);
    }

    #[test]
    fn a_grainless_frame_cannot_report_a_threshold_distance() {
        // With grain off, bytes are palette entries: there is no rounding, so
        // there is no distance to quote and the diagnostic says so.
        let (_, diag) = render_with_diagnostics(&Solid, &cfg(), &Grey);
        assert_eq!(diag.min_threshold_distance, None);
    }

    #[test]
    fn a_grainy_frame_reports_the_smallest_gap_it_had() {
        let cfg = Config {
            res: 32,
            grain: true,
            ..Config::default()
        };
        let (_, diag) = render_with_diagnostics(&Empty, &cfg, &Grey);
        let d = diag.min_threshold_distance.expect("grain frames round");
        assert!((0.0..0.5).contains(&d), "distance {d} is not a rounding gap");
    }

    #[test]
    fn vignette_and_grain_darken_the_corners_and_not_the_centre() {
        let cfg = Config {
            res: 16,
            grain: true,
            ..Config::default()
        };
        let img = render(&Empty, &cfg, &Grey);
        // Same backdrop colour at two positions, differing only by vignette and
        // grain. The centre must be brighter than the corner — grain alone is
        // symmetric and cannot produce that on its own.
        let centre = img.pixel(8, 8)[0] as i32;
        let corner = img.pixel(0, 0)[0] as i32;
        assert!(centre > corner, "centre {centre} corner {corner}");
    }

    #[test]
    fn a_style_with_no_post_draws_flat_bytes_even_with_grain_asked_for() {
        // `Config::grain` asks; the style decides. A style with no post stack
        // leaves the frame exact, and the diagnostic says there is nothing to
        // prove.
        struct NoPost;
        impl Style for NoPost {
            fn ramp(&self, _t: Tone) -> Ramp {
                RAMP
            }
            fn field_ramp(&self) -> Ramp {
                RAMP
            }
            fn ink(&self) -> Rgb {
                [0, 0, 0]
            }
            fn paper(&self) -> Rgb {
                [200, 200, 200]
            }
            fn iso(&self) -> Rgb {
                [150, 150, 150]
            }
            fn backdrop(&self, _x: Real, _y: Real, _t: Real) -> Backdrop {
                Backdrop {
                    rgb: [200, 200, 200],
                    iso: true,
                }
            }
            fn post(&self) -> Option<Post> {
                None
            }
        }
        let cfg = Config {
            res: 8,
            grain: true,
            ..Config::default()
        };
        let (img, diag) = render_with_diagnostics(&Empty, &cfg, &NoPost);
        assert_eq!(diag.min_threshold_distance, None);
        assert!(img.rgb.chunks(3).all(|c| c == [200, 200, 200]));
    }

    #[test]
    fn mask_mode_is_two_colours_only() {
        let cfg = Config {
            res: 8,
            mode: Mode::Mask,
            grain: false,
            ..Config::default()
        };
        let solid = render(&Solid, &cfg, &Grey);
        assert!(solid.rgb.chunks(3).all(|c| c == Grey.ink()));
        let empty = render(&Empty, &cfg, &Grey);
        assert!(empty.rgb.chunks(3).all(|c| c == Grey.paper()));
    }

    #[test]
    fn field_mode_inks_the_zero_band() {
        let cfg = Config {
            res: 64,
            mode: Mode::Field,
            grain: false,
            ..Config::default()
        };
        let img = render(&FacingDown, &cfg, &Grey);
        // Row 32 sits at y = −0.0156, within one pixel (0.03125) of the edge.
        assert_eq!(img.pixel(0, 32), Grey.ink());
        // Far from the edge it is a band of the field, never ink.
        assert_ne!(img.pixel(0, 60), Grey.ink());
    }

    #[test]
    fn an_outline_rings_the_shape_without_filling_it() {
        let cfg = Config {
            res: 64,
            outline: true,
            grain: false,
            ..Config::default()
        };
        let img = render(&FacingDown, &cfg, &Grey);
        let ink = Grey.ink();
        // Row 32 is inside by less than a pixel: outlined.
        assert_eq!(img.pixel(0, 32), ink);
        // Row 40 is well inside: untouched.
        assert_ne!(img.pixel(0, 40), ink);
        // And well outside, far from the boundary: untouched.
        assert_ne!(img.pixel(0, 5), ink);
    }

    #[test]
    fn iso_contours_appear_only_outside_the_shape() {
        let cfg = Config {
            res: 128,
            mode: Mode::Iso,
            grain: false,
            ..Config::default()
        };
        let img = render(&FacingDown, &cfg, &Grey);
        // There is at least one contour pixel above the edge, and none inside.
        let above = (0..60).any(|j| img.pixel(0, j) == Grey.iso());
        let inside = (70..128).any(|j| img.pixel(0, j) == Grey.iso());
        assert!(above, "expected a contour above the edge");
        assert!(!inside, "no contour should fall inside the shape");
    }

    // ---------------------------------------------------------------- regions

    /// A field with real structure: a body, a head, an eye and a patch, in four
    /// tones. Enough that shading, outlines and contours all have something to
    /// disagree about between one tiling and another — which a flat field would
    /// not give them.
    struct Blobs;

    impl Field for Blobs {
        fn eval(&self, x: Real, y: Real) -> Sample {
            let body = Sample::new(crate::sdf::circle(x, y + 0.10, 0.42), BODY);
            let head = Sample::new(crate::sdf::circle(x, y - 0.58, 0.24), Tone(4));
            let eye = Sample::new(crate::sdf::circle(x - 0.10, y - 0.64, 0.05), Tone(5));
            body.smooth_union(head, 0.08)
                .paint(crate::sdf::circle(x + 0.16, y + 0.02, 0.07), Tone(6))
                .union(eye)
        }
    }

    /// Draw the frame as a grid of tiles, each into the shared frame buffer at
    /// its own offset, keeping the frame's stride — the way a tiled renderer has
    /// to — and hand back the assembled bytes.
    fn render_in_tiles(
        field: &dyn Field,
        cfg: &Config,
        style: &dyn Style,
        cols: &[u32],
        rows: &[u32],
    ) -> Vec<u8> {
        let width = cfg.width();
        let height = cfg.res;
        assert_eq!(
            cols.iter().sum::<u32>(),
            width,
            "columns must cover the frame"
        );
        assert_eq!(
            rows.iter().sum::<u32>(),
            height,
            "rows must cover the frame"
        );
        let mut frame = vec![0u8; (width * height * 3) as usize];
        let mut y = 0;
        for &h in rows {
            let mut x = 0;
            for &w in cols {
                // The tile's slice starts at its own first frame row, and the
                // stride handed over is the frame's: a tile is not a frame.
                let start = (y * width * 3) as usize;
                render_region_into(
                    field,
                    cfg,
                    style,
                    Region { x, y, w, h },
                    width as usize,
                    &mut frame[start..],
                );
                x += w;
            }
            y += h;
        }
        frame
    }

    fn assert_tiles_match(
        label: &str,
        field: &dyn Field,
        cfg: &Config,
        style: &dyn Style,
        cols: &[u32],
        rows: &[u32],
    ) {
        let whole = render(field, cfg, style);
        let tiled = render_in_tiles(field, cfg, style, cols, rows);
        let first = tiled.iter().zip(whole.rgb.iter()).position(|(a, b)| a != b);
        assert!(
            first.is_none(),
            "{label}: first differing byte at {first:?} of {} — {cols:?}×{rows:?} \
             tiles are not the whole frame",
            whole.rgb.len()
        );
    }

    /// The acceptance test for region rendering: a frame drawn as tiles is the
    /// frame drawn whole, byte for byte, grain included.
    ///
    /// Four tilings on four configurations, and the shapes are chosen for what
    /// they can hide. 1×1 proves the region path *is* the whole-frame path. The
    /// 4×4 grid is the obvious one. 3×5 on a 37-pixel frame is non-square,
    /// uneven, and divides by neither count. And the ragged cut gives a
    /// one-pixel row and a one-pixel column, where a grain index taken from the
    /// tile's own origin is wrong on the first pixel rather than by a little.
    ///
    /// Grain is on for half of them, and that is the point: `grain_at` hashes
    /// the *frame's* flat index, so a tiled renderer that renumbers its pixels
    /// draws a different picture — and this is the test that says so.
    #[test]
    fn tiles_assemble_to_the_frame_they_were_cut_from() {
        let grainy = Config {
            res: 32,
            grain: true,
            ..Config::default()
        };
        // No post stack: every byte is a palette entry, and the outline sits one
        // pixel either side of a boundary.
        let drawn = Config {
            res: 37,
            grain: false,
            outline: true,
            iso_lines: true,
            ..Config::default()
        };
        let contoured = Config {
            res: 32,
            mode: Mode::Iso,
            grain: true,
            ..Config::default()
        };
        let banded = Config {
            res: 32,
            mode: Mode::Field,
            grain: false,
            ..Config::default()
        };

        let cases: [(&str, Config, &[u32], &[u32]); 8] = [
            ("1×1 grain", grainy, &[32], &[32]),
            ("1×1 outline+iso", drawn, &[37], &[37]),
            ("1×1 iso mode", contoured, &[32], &[32]),
            ("1×1 field mode", banded, &[32], &[32]),
            ("4×4 grain", grainy, &[8, 8, 8, 8], &[8, 8, 8, 8]),
            (
                "3×5 uneven outline+iso",
                drawn,
                &[13, 12, 12],
                &[8, 8, 7, 7, 7],
            ),
            ("ragged field mode", banded, &[5, 1, 26], &[1, 7, 24]),
            ("one-pixel column iso mode", contoured, &[1, 31], &[16, 16]),
        ];
        for (label, cfg, cols, rows) in cases {
            assert_tiles_match(label, &Blobs, &cfg, &Grey, cols, rows);
        }
    }

    #[test]
    fn the_whole_frame_region_is_the_whole_frame_render() {
        // The wrapper is only a wrapper: same bytes, same certificate.
        let cfg = Config {
            res: 24,
            grain: true,
            ..Config::default()
        };
        let (img, diag) = render_with_diagnostics(&Blobs, &cfg, &Grey);
        let mut rgb = vec![0u8; 24 * 24 * 3];
        let region_diag =
            render_region_into(&Blobs, &cfg, &Grey, Region::whole(24, 24), 24, &mut rgb);
        assert_eq!(rgb, img.rgb);
        assert_eq!(region_diag, diag);
        assert!(
            diag.min_threshold_distance.is_some(),
            "a grainy frame has rounding to report"
        );
    }

    // ---------------------------------------------------------------- aspect

    /// One colour everywhere: every ramp step equal, so no light probe colours
    /// anything, and a backdrop with no detail. What is left per pixel is the
    /// post stack — the vignette and the grain — which is what makes a
    /// hand-computed expectation possible.
    struct Flat;

    const FLAT: Rgb = [90, 90, 90];

    impl Style for Flat {
        fn ramp(&self, _tone: Tone) -> Ramp {
            [FLAT; 3]
        }
        fn field_ramp(&self) -> Ramp {
            [FLAT; 3]
        }
        fn ink(&self) -> Rgb {
            [0, 0, 0]
        }
        fn paper(&self) -> Rgb {
            FLAT
        }
        fn iso(&self) -> Rgb {
            FLAT
        }
        fn backdrop(&self, _x: Real, _y: Real, _t: Real) -> Backdrop {
            Backdrop {
                rgb: FLAT,
                iso: true,
            }
        }
        fn post(&self) -> Option<Post> {
            Some(Post {
                vignette_k: 0.17,
                grain_amplitude: 16.0,
            })
        }
    }

    /// The grain hash as it was before the frame had a shape, transcribed here
    /// rather than called: a square frame's flat index, `row·width + col`, and
    /// the same `sin` the reference uses.
    fn square_grain(width: usize, index: usize) -> Real {
        let column = (index % width) as Real;
        let raw = (index as Real * 12.9898 + column * 78.233).sin() * 43758.5453;
        (raw - raw.floor() - 0.5) * 16.0
    }

    /// The reduction, checked against a hand-rolled square renderer.
    ///
    /// At aspect 1.0 the frame must be exactly the square frame it was before
    /// `aspect` existed: `x = (i + ½)·px − 1`, the grain indexed `row·res + col`,
    /// and the vignette a plain `1 − k(x² + y²)`. This asserts that against its
    /// own loop and its own transcription of the hash — a guard that called the
    /// renderer's own helpers would only prove a function equals itself.
    ///
    /// Two configurations, because two different things enter: a coordinate-only
    /// one (`Mode::Mask`, so each byte is a palette entry and no quantisation is
    /// involved) and a post-stack one (grain and vignette on, where the aspect
    /// also divides and the grain index is the frame's).
    #[test]
    fn aspect_one_is_the_square_renderer_it_replaced() {
        struct Diagonal;
        impl Field for Diagonal {
            fn eval(&self, x: Real, y: Real) -> Sample {
                Sample::new(x + y - 0.1, BODY)
            }
        }

        let cfg = Config {
            res: 24,
            mode: Mode::Mask,
            grain: false,
            ..Config::default()
        };
        let img = render(&Diagonal, &cfg, &Grey);
        assert_eq!((img.width, img.height), (24, 24));
        let px = 2.0 / 24.0;
        for j in 0..24u32 {
            let y = 1.0 - (j as Real + 0.5) * px;
            for i in 0..24u32 {
                let x = (i as Real + 0.5) * px - 1.0;
                let want = if x + y - 0.1 < 0.0 {
                    Grey.ink()
                } else {
                    Grey.paper()
                };
                assert_eq!(img.pixel(i, j), want, "pixel {i},{j}");
            }
        }

        let cfg = Config {
            res: 16,
            grain: true,
            ..Config::default()
        };
        let img = render(&Solid, &cfg, &Flat);
        let px = 2.0 / 16.0;
        for j in 0..16u32 {
            let y = 1.0 - (j as Real + 0.5) * px;
            for i in 0..16u32 {
                let x = (i as Real + 0.5) * px - 1.0;
                let v = 1.0 - 0.17 * (x * x + y * y);
                let gg = square_grain(16, (j * 16 + i) as usize);
                for (k, channel) in FLAT.iter().enumerate() {
                    let want = to_u8_clamped(*channel as Real * v + gg);
                    assert_eq!(img.pixel(i, j)[k], want, "grainy pixel {i},{j} channel {k}");
                }
            }
        }
    }

    /// The wallpaper's shape: 270 rows at 16:9 is a 480 × 270 frame, and the
    /// world it shows really is `x ∈ −16/9 … +16/9` — more world, not stretched
    /// world.
    ///
    /// The proof is a field that paints only beyond `|x| = 1.75`. A square frame
    /// never reaches there, so it must come out blank; the wide frame reaches
    /// there only in its outermost columns, so the paint must be four columns
    /// wide at each end and full height. A stretched `x`, a `px` taken from the
    /// width instead of the rows, or an off-by-one in the rounding moves or
    /// empties those columns, and each of those is a bug this frame is shaped to
    /// catch.
    #[test]
    fn a_wide_frame_shows_more_world_rather_than_stretching_it() {
        struct RightEar;
        impl Field for RightEar {
            fn eval(&self, x: Real, _y: Real) -> Sample {
                Sample::new(1.75 - x, BODY)
            }
        }
        struct LeftEar;
        impl Field for LeftEar {
            fn eval(&self, x: Real, _y: Real) -> Sample {
                // Inside where x < −1.75, which is `d < 0` at x + 1.75.
                Sample::new(x + 1.75, BODY)
            }
        }

        // (painted pixels, min column, max column, min row, max row)
        let painted = |field: &dyn Field, cfg: &Config| -> (usize, u32, u32, u32, u32) {
            let img = render(field, cfg, &Grey);
            let ink = Grey.ink();
            let (mut n, mut x0, mut x1, mut y0, mut y1) = (0, u32::MAX, 0, u32::MAX, 0);
            for j in 0..img.height {
                for i in 0..img.width {
                    if img.pixel(i, j) == ink {
                        n += 1;
                        x0 = x0.min(i);
                        x1 = x1.max(i);
                        y0 = y0.min(j);
                        y1 = y1.max(j);
                    }
                }
            }
            (n, x0, x1, y0, y1)
        };

        let wide = Config {
            res: 270,
            aspect: 16.0 / 9.0,
            mode: Mode::Mask,
            grain: false,
            ..Config::default()
        };
        assert_eq!((wide.res, wide.width()), (270, 480));

        let square = Config {
            res: 270,
            mode: Mode::Mask,
            grain: false,
            ..Config::default()
        };
        assert_eq!(square.width(), 270);

        // Nothing in a square frame reaches |x| > 1.75: the unit box is all it has.
        assert_eq!(
            painted(&RightEar, &square).0,
            0,
            "a square frame ends at 1.0"
        );
        assert_eq!(painted(&LeftEar, &square).0, 0);

        // The wide frame reaches it, at both ends, four columns each and every row.
        assert_eq!(painted(&RightEar, &wide), (4 * 270, 476, 479, 0, 269));
        assert_eq!(painted(&LeftEar, &wide), (4 * 270, 0, 3, 0, 269));
    }

    /// The grain field for a frame that is not square: `width · height` values,
    /// every index the renderer uses inside them, and the renderer's frame equal
    /// to the table walked `row · width + col`.
    #[test]
    fn the_grain_field_covers_a_non_square_frame_exactly() {
        let (width, height) = (480usize, 270usize);
        let field = grain(width, height, 16.0);
        assert_eq!(field.len(), width * height);

        // The per-index function and the table agree — across a row boundary and
        // at the last valid index, which are the two places an index taken from
        // the wrong width shows up.
        for index in [
            0,
            width - 2,
            width - 1,
            width,
            width + 1,
            width * height - 1,
        ] {
            assert_eq!(field[index], grain_at(width, index, 16.0), "index {index}");
        }

        let cfg = Config {
            res: 270,
            aspect: 16.0 / 9.0,
            grain: true,
            ..Config::default()
        };
        let img = render(&Solid, &cfg, &Flat);
        assert_eq!((img.width, img.height), (480, 270));
        let px = 2.0 / 270.0;
        let aspect = cfg.aspect;
        for j in 0..270u32 {
            let y = 1.0 - (j as Real + 0.5) * px;
            for i in 0..480u32 {
                let x = (i as Real + 0.5) * px - aspect;
                let v = 1.0 - 0.17 * (x * x / (aspect * aspect) + y * y);
                let gg = field[j as usize * width + i as usize];
                for (k, channel) in FLAT.iter().enumerate() {
                    let want = to_u8_clamped(*channel as Real * v + gg);
                    assert_eq!(img.pixel(i, j)[k], want, "pixel {i},{j} channel {k}");
                }
            }
        }
    }

    #[test]
    #[should_panic(expected = "aspect must be a positive, finite number")]
    fn a_frameless_aspect_is_refused() {
        let cfg = Config {
            res: 8,
            aspect: 0.0,
            ..Config::default()
        };
        let _ = render(&Solid, &cfg, &Grey);
    }

    #[test]
    fn bands_tile_the_frame_exactly() {
        // No row twice, no row missed, whatever the frame and the count — which
        // is what "no shared mutable state" needs in order to be safe and what
        // "one thread per band" needs in order to be complete. Frames are given
        // as (width, rows), and several of them are not square: a band spans the
        // frame's whole width and is cut over its rows, so the two axes have to
        // be independent here or the wide case is untested.
        for (width, height) in [
            (1u32, 1u32),
            (7, 1),
            (1, 7),
            (37, 96),
            (96, 37),
            (8, 8),
            (480, 270),
        ] {
            for count in 1..=9u32 {
                let mut next = 0;
                let mut seen = 0;
                for index in 0..count {
                    let b = Region::band(width, height, index, count);
                    assert_eq!((b.x, b.w), (0, width), "a band spans the full width");
                    assert_eq!(
                        b.y, next,
                        "band {index} of {count} at {width}×{height} starts where the last ended"
                    );
                    next += b.h;
                    seen += b.h;
                }
                assert_eq!(
                    next, height,
                    "{count} bands of {height} rows cover the frame"
                );
                assert_eq!(seen, height);
            }
        }
    }

    #[test]
    #[should_panic(expected = "the stride is the whole frame's width")]
    fn a_tile_width_stride_is_refused() {
        // The exact mistake the signature is shaped to catch: a four-column tile
        // handed four columns of stride.
        let cfg = cfg();
        let mut dst = vec![0u8; 8 * 8 * 3];
        let _ = render_region_into(
            &Solid,
            &cfg,
            &Grey,
            Region {
                x: 4,
                y: 0,
                w: 4,
                h: 4,
            },
            4,
            &mut dst,
        );
    }

    #[test]
    #[should_panic(expected = "does not fit")]
    fn a_region_outside_the_frame_is_refused() {
        let cfg = cfg();
        let mut dst = vec![0u8; 8 * 8 * 3];
        let _ = render_region_into(
            &Solid,
            &cfg,
            &Grey,
            Region {
                x: 6,
                y: 0,
                w: 4,
                h: 4,
            },
            8,
            &mut dst,
        );
    }

    // ------------------------------------------------------------------ bands

    /// The acceptance test for row bands: they are not merely close to the
    /// serial frame, they are the serial frame — bytes and certificate both.
    ///
    /// The matrix is the configurations the conformance gate draws, crossed with
    /// resolutions that divide evenly by the band counts asked for and
    /// resolutions that do not, because a remainder is exactly where a band
    /// split goes wrong and silently leaves a row out or draws it twice.
    #[test]
    fn row_bands_reproduce_the_serial_frame() {
        let modes = [Mode::Full, Mode::Flat, Mode::Field, Mode::Mask, Mode::Iso];
        // A square frame, a 16:9 one and a portrait one: bands are cut over
        // rows, and the width they carry may now be larger or smaller than the
        // rows, either of which an index or a stride could get wrong.
        let aspects = [1.0, 16.0 / 9.0, 0.5];
        // The four boolean-ish axes as one list, so the matrix reads as what it
        // is rather than as six nested loops.
        let mut shapes = Vec::new();
        for mode in modes {
            for grain in [false, true] {
                for outline in [false, true] {
                    for iso_lines in [false, true] {
                        shapes.push((mode, grain, outline, iso_lines));
                    }
                }
            }
        }

        let mut compared = 0;
        for res in [1u32, 7, 96] {
            for aspect in aspects {
                for &(mode, grain, outline, iso_lines) in &shapes {
                    let cfg = Config {
                        res,
                        aspect,
                        mode,
                        grain,
                        outline,
                        iso_lines,
                        time: 0.5,
                    };
                    let (serial, serial_diag) = render_with_diagnostics(&Blobs, &cfg, &Grey);
                    for bands in [1, 2, 3, 8] {
                        let (banded, banded_diag) =
                            render_bands_with_diagnostics(&Blobs, &cfg, &Grey, bands);
                        assert_eq!(
                            banded.rgb, serial.rgb,
                            "res {res}, aspect {aspect}, {mode:?}, grain {grain}, \
                             outline {outline}, iso lines {iso_lines}, {bands} bands"
                        );
                        assert_eq!(
                            banded_diag, serial_diag,
                            "the certificate has to survive the split: res {res}, \
                             aspect {aspect}, {mode:?}, {bands} bands"
                        );
                        compared += 1;
                    }
                }
            }
        }
        assert_eq!(compared, 3 * 3 * 5 * 2 * 2 * 2 * 4, "the whole matrix ran");
    }

    /// A field expensive enough for threads to be worth it: the fixture's own
    /// shape, five primitives and three smooth unions, so the field dominates
    /// the pixel loop the way a real subject does.
    struct Heavy;

    impl Field for Heavy {
        fn eval(&self, x: Real, y: Real) -> Sample {
            let mut s = Sample::new(crate::sdf::circle(x, y - 0.05, 0.40), BODY);
            s = s.smooth_union(
                Sample::new(crate::sdf::circle(x, y - 0.58, 0.26), Tone(4)),
                0.10,
            );
            s = s.smooth_union(
                Sample::new(crate::sdf::ell(x, y - 0.46, 0.30, 0.10), Tone(5)),
                0.06,
            );
            s = s.smooth_union(
                Sample::new(
                    crate::sdf::taper(x, y, -0.22, -0.30, -0.20, -0.74, 0.055, 0.035),
                    Tone(6),
                ),
                0.03,
            );
            s.smooth_union(
                Sample::new(
                    crate::sdf::taper(x, y, 0.22, -0.30, 0.20, -0.74, 0.055, 0.035),
                    Tone(7),
                ),
                0.03,
            )
        }
    }

    /// Wall clock of the two paths, for the record.
    ///
    /// Not a correctness check: it asserts only that the two frames are the same
    /// frame — so the thing being timed is the thing it claims to time — and
    /// otherwise prints. Ignored by default, because the number it produces is
    /// evidence about one machine rather than a property of the code:
    ///
    /// ```text
    /// cargo test --release -p krawa-core -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "timing evidence for one host, not a correctness check"]
    fn row_bands_wall_clock() {
        use std::time::Instant;

        let cfg = Config {
            res: 1024,
            grain: true,
            ..Config::default()
        };
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);

        // What is timed: one full 1024×1024 frame, Mode::Full, grain on and
        // vignette on, over `Heavy`. Both paths are warmed once first.
        let serial_warm = render(&Heavy, &cfg, &Grey);
        let banded_warm = render_threaded(&Heavy, &cfg, &Grey);
        assert_eq!(
            banded_warm.rgb, serial_warm.rgb,
            "the timed frames must be the same frame"
        );

        let runs = 7;
        let mut serial_ms = Vec::with_capacity(runs);
        let mut banded_ms = Vec::with_capacity(runs);
        for _ in 0..runs {
            let started = Instant::now();
            let img = render(&Heavy, &cfg, &Grey);
            serial_ms.push(started.elapsed().as_secs_f64() * 1e3);
            std::hint::black_box(&img);

            let started = Instant::now();
            let img = render_threaded(&Heavy, &cfg, &Grey);
            banded_ms.push(started.elapsed().as_secs_f64() * 1e3);
            std::hint::black_box(&img);
        }

        let median = |v: &mut Vec<f64>| {
            v.sort_by(|a, b| a.partial_cmp(b).expect("finite timings"));
            v[v.len() / 2]
        };
        let serial_median = median(&mut serial_ms);
        let banded_median = median(&mut banded_ms);

        println!("res {}, Mode::Full, grain on, over Heavy", cfg.res);
        println!("available_parallelism: {cores}");
        println!("serial   ms: {serial_ms:.1?}");
        println!("banded   ms: {banded_ms:.1?}");
        println!(
            "median serial {serial_median:.1} ms, median banded {banded_median:.1} ms, \
             speedup {:.2}x over {} runs",
            serial_median / banded_median,
            runs
        );
    }
}
