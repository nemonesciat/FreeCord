//! Isometric map renderer on Krawa, the 2D signed-distance-field engine.
//!
//! Every tile, tree, structure and scout is a subject: a field answering `(x, y) -> Sample`.
//! Krawa shades and outlines each one from its own silhouette, and subjects are composited
//! back to front. The only input is a seat-scoped `Replay`, so the fog rules in RENDERER.md
//! hold by construction: a null tile gets the same empty marker whatever lies under it.
use crate::replay::{Order, Replay, Tile};
use krawa_core::{
    Backdrop, Config, Field, Post, Ramp, Real, Rgb, Sample, Style, Tone, V2,
    render::{Region, render_region_into},
    sdf,
};

pub const WIDTH: u32 = 960;
pub const HEIGHT: u32 = 720;

// Theme. A tone is an index into RAMPS: [shadow, mid, light].
const fn flat(c: Rgb) -> Ramp {
    [c, c, c]
}
macro_rules! tones {
    ($($name:ident = $ramp:expr),* $(,)?) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms, clippy::enum_variant_names)]
        #[repr(u8)]
        enum T { $($name),* }
        $(const $name: Tone = Tone(T::$name as u8);)*
        const RAMPS: &[Ramp] = &[$($ramp),*];
    };
}
tones! {
    MEADOW = flat([0x77, 0x74, 0x42]),
    MEADOW_DRY = flat([0x91, 0x82, 0x4e]),
    MEADOW_DEEP = flat([0x5b, 0x60, 0x35]),
    MEADOW_L = flat([0x58, 0x47, 0x30]),
    MEADOW_R = flat([0x3b, 0x2f, 0x22]),
    GROVE = flat([0x49, 0x4d, 0x2c]),
    GROVE_DEEP = flat([0x35, 0x3b, 0x23]),
    GROVE_L = flat([0x47, 0x39, 0x27]),
    GROVE_R = flat([0x2f, 0x25, 0x1b]),
    RIDGE = flat([0x8b, 0x82, 0x70]),
    RIDGE_DEEP = flat([0x6a, 0x63, 0x56]),
    RIDGE_L = flat([0x66, 0x5d, 0x50]),
    RIDGE_R = flat([0x43, 0x3d, 0x35]),
    SEA = flat([0x34, 0x4c, 0x52]),
    SEA_DEEP = flat([0x25, 0x3a, 0x42]),
    SEA_L = flat([0x22, 0x35, 0x3b]),
    SEA_R = flat([0x17, 0x25, 0x2b]),
    FOAM = flat([0x5d, 0x72, 0x72]),
    TUFT = flat([0x5c, 0x5c, 0x31]),
    UNKNOWN = flat([0x17, 0x16, 0x14]),
    SHADE = flat([0x08, 0x07, 0x05]),
    LEAF = [[0x15, 0x1e, 0x14], [0x27, 0x33, 0x1f], [0x49, 0x53, 0x2e]],
    BARK = [[0x21, 0x19, 0x12], [0x3a, 0x2d, 0x20], [0x58, 0x46, 0x31]],
    ROCK = [[0x3f, 0x3b, 0x35], [0x70, 0x69, 0x5d], [0xa9, 0xa0, 0x8d]],
    STONE = [[0x4d, 0x48, 0x3f], [0x82, 0x7a, 0x6b], [0xb1, 0xa7, 0x93]],
    MORTAR = flat([0x45, 0x40, 0x38]),
    DAUB = [[0x66, 0x58, 0x42], [0x9b, 0x89, 0x68], [0xbd, 0xaa, 0x84]],
    TIMBER = flat([0x32, 0x25, 0x19]),
    THATCH = [[0x4e, 0x3d, 0x20], [0x80, 0x67, 0x38], [0xab, 0x8f, 0x54]],
    THATCH_LINE = flat([0x45, 0x35, 0x1c]),
    DOOR = flat([0x19, 0x12, 0x0d]),
    FIRE = [[0xb8, 0x3d, 0x12], [0xed, 0x8a, 0x25], [0xff, 0xd8, 0x7a]],
    SMOKE = flat([0x4b, 0x48, 0x44]),
    YOU = flat([0xd2, 0xa6, 0x48]),
    SKIN = [[0x78, 0x50, 0x3a], [0xad, 0x7c, 0x5d], [0xce, 0xa0, 0x7d]],
    SEAT0 = [[0x4c, 0x43, 0x36], [0x7d, 0x70, 0x5b], [0xa6, 0x97, 0x7c]],
    SEAT1 = [[0x72, 0x4e, 0x15], [0xb3, 0x82, 0x29], [0xd9, 0xad, 0x55]],
    SEAT2 = [[0x26, 0x3c, 0x4e], [0x48, 0x6c, 0x84], [0x7d, 0x9d, 0xaf]],
    SEAT3 = [[0x54, 0x21, 0x2c], [0x8c, 0x3f, 0x4c], [0xb8, 0x70, 0x78]],
}

fn hash(x: i64, y: i64) -> Real {
    let mut h =
        (x as u64).wrapping_mul(0x9e3779b97f4a7c15) ^ (y as u64).wrapping_mul(0xc2b2ae3d27d4eb4f);
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d049bb133111eb);
    ((h ^ (h >> 31)) >> 11) as Real / (1u64 << 53) as Real
}

fn noise(x: Real, y: Real) -> Real {
    let (ix, iy) = (x.floor(), y.floor());
    let ease = |t: Real| t * t * (3. - 2. * t);
    let (fx, fy) = (ease(x - ix), ease(y - iy));
    let (i, j) = (ix as i64, iy as i64);
    let a = hash(i, j) * (1. - fx) + hash(i + 1, j) * fx;
    let b = hash(i, j + 1) * (1. - fx) + hash(i + 1, j + 1) * fx;
    a * (1. - fy) + b * fy
}

fn fbm(x: Real, y: Real) -> Real {
    0.57 * noise(x, y)
        + 0.29 * noise(x * 2.7 + 11.3, y * 2.7 + 5.1)
        + 0.14 * noise(x * 7.1 + 3.7, y * 7.1 + 19.9)
}

struct Theme {
    remembered: bool,
    probe: V2,
}
impl Theme {
    fn tint(&self, c: Rgb) -> Rgb {
        if !self.remembered {
            return c;
        }
        // Last known: most of the colour drained, pulled toward the night behind the map.
        let grey = 0.3 * c[0] as Real + 0.59 * c[1] as Real + 0.11 * c[2] as Real;
        let night = [0x0c as Real, 0x0b as Real, 0x0a as Real];
        std::array::from_fn(|i| {
            let muted = c[i] as Real * 0.35 + grey * 0.65;
            (muted * 0.48 + night[i] * 0.52).round() as u8
        })
    }
}
impl Style for Theme {
    fn ramp(&self, tone: Tone) -> Ramp {
        RAMPS[tone.0 as usize].map(|c| self.tint(c))
    }
    fn field_ramp(&self) -> Ramp {
        flat([0x80; 3])
    }
    fn ink(&self) -> Rgb {
        self.tint([0x12, 0x0e, 0x0a])
    }
    fn paper(&self) -> Rgb {
        [0x0c, 0x0b, 0x0a]
    }
    fn iso(&self) -> Rgb {
        self.paper()
    }
    fn backdrop(&self, _: Real, _: Real, _: Real) -> Backdrop {
        Backdrop {
            rgb: self.paper(),
            iso: false,
        }
    }
    fn post(&self) -> Option<Post> {
        None
    }
    fn probe(&self) -> V2 {
        self.probe
    }
}

/// Tile space (x east, y south, z up) to the isometric plane (y up, a tile is 2 wide).
fn project(x: Real, y: Real, z: Real) -> (Real, Real) {
    (x - y, -(x + y) * 0.5 + z)
}

/// Signed distance to the intersection of a convex polygon's half-planes (either winding).
fn poly(x: Real, y: Real, p: &[(Real, Real)]) -> Real {
    let n = p.len();
    let area: Real = (0..n)
        .map(|i| p[i].0 * p[(i + 1) % n].1 - p[(i + 1) % n].0 * p[i].1)
        .sum();
    let s = area.signum();
    let mut d = Real::NEG_INFINITY;
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        let (ex, ey) = (b.0 - a.0, b.1 - a.1);
        let len = (ex * ex + ey * ey).sqrt();
        if len > 1e-12 {
            d = d.max(s * ((x - a.0) * ey - (y - a.1) * ex) / len);
        }
    }
    d
}

const NONE: Sample = Sample::new(1e6, Tone(0));
fn put(under: Sample, d: Real, tone: Tone) -> Sample {
    Sample::over(under, Sample::new(d, tone))
}

type Shape = Box<dyn Fn(Real, Real) -> Sample>;
struct Subject {
    /// x0, y0, x1, y1 on the isometric plane. Nothing is drawn outside it.
    bounds: [Real; 4],
    /// Darkens what is already drawn instead of painting over it.
    shadow: bool,
    remembered: bool,
    shape: Shape,
}

fn elevation(terrain: &str) -> Real {
    match terrain {
        "sea" => 0.10,
        "grove" => 0.34,
        "ridge" => 0.66,
        _ => 0.30,
    }
}

fn tile_subjects(
    out: &mut Vec<Subject>,
    (tx, ty): (usize, usize),
    tile: &Tile,
    viewer: usize,
    phase: Real,
    skip: Option<usize>,
    screening: bool,
) {
    let (x, y) = (tx as Real, ty as Real);
    let h = elevation(&tile.terrain);
    let [top, deep, left, right] = match tile.terrain.as_str() {
        "sea" => [SEA, SEA_DEEP, SEA_L, SEA_R],
        "grove" => [GROVE, GROVE_DEEP, GROVE_L, GROVE_R],
        "ridge" => [RIDGE, RIDGE_DEEP, RIDGE_L, RIDGE_R],
        _ => [MEADOW, MEADOW_DEEP, MEADOW_L, MEADOW_R],
    };
    let (n, e) = (project(x, y, h), project(x + 1., y, h));
    let (s, w) = (project(x + 1., y + 1., h), project(x, y + 1., h));
    let low = |p: (Real, Real)| (p.0, p.1 - h);
    let lf = [w, s, low(s), low(w)];
    let rf = [s, e, low(e), low(s)];
    let cap = [n, e, s, w];
    let terrain = tile.terrain.clone();
    let remembered = !tile.visible;
    // Remembered tiles are a memory, so nothing on them moves.
    let phase = if remembered { 0. } else { phase };
    let turn = std::f64::consts::TAU * phase;
    out.push(Subject {
        bounds: [w.0, s.1 - h, e.0, n.1],
        shadow: false,
        remembered,
        shape: Box::new(move |px, py| {
            let mut c = put(NONE, poly(px, py, &lf), left);
            c = put(c, poly(px, py, &rf), right);
            let t = poly(px, py, &cap);
            c = put(c, t, top);
            if t < 0. {
                // Ground coordinates, so patterns lie flat and run on across tiles.
                let (a, b) = (h - py, px);
                let (gx, gy) = (a + b / 2., a - b / 2.);
                let patch = fbm(gx * 1.3, gy * 1.3);
                if patch < 0.43 {
                    c.c = deep;
                }
                match terrain.as_str() {
                    "sea" => {
                        let (dx, dy) = (0.30 * turn.cos() - 0.30, 0.07 * turn.sin());
                        let (gx, gy) = (gx + dx, gy + dy);
                        let swell = noise(gx * 1.3, gy * 15.);
                        if swell > 0.72 && noise(gx * 4., gy * 9.) > 0.50 {
                            c.c = FOAM;
                        }
                    }
                    "meadow" => {
                        if patch > 0.58 {
                            c.c = MEADOW_DRY;
                        }
                        if noise(gx * 27., gy * 27.) > 0.77 {
                            c.c = TUFT;
                        }
                    }
                    "ridge" if (fbm(gx * 2.6 + 40., gy * 2.6) - 0.5).abs() < 0.018 => {
                        c.c = MORTAR;
                    }
                    _ => {}
                }
            }
            c
        }),
    });

    let mut add = |ox: Real, oy: Real, ext: [Real; 4], shadow: bool, f: Shape| {
        let (bx, by) = project(x + ox, y + oy, h);
        out.push(Subject {
            bounds: [bx + ext[0], by + ext[1], bx + ext[2], by + ext[3]],
            shadow,
            remembered,
            shape: Box::new(move |px, py| f(px - bx, py - by)),
        });
    };
    let shade = |len: Real, wide: Real| -> Shape {
        Box::new(move |u, v| {
            Sample::new(sdf::ell(u - len * 0.75, v + len * 0.16, len, wide), SHADE)
        })
    };
    let jit = |k: i64| hash(tx as i64 * 31 + k, ty as i64 * 57 - k);

    let built = tile.building.as_ref().map(|b| b.kind);
    match (tile.terrain.as_str(), built) {
        ("grove", None) => {
            let spots = [
                (0.50, 0.14),
                (0.20, 0.36),
                (0.80, 0.34),
                (0.48, 0.52),
                (0.22, 0.76),
                (0.76, 0.72),
            ];
            for (i, (ox, oy)) in spots.into_iter().enumerate() {
                // Trees standing in front of a building are cut back so it stays readable.
                let k = (0.66 + 0.42 * jit(i as i64)) * if screening { 0.5 } else { 1. };
                let (ox, oy) = (
                    ox + 0.12 * (jit(i as i64 + 10) - 0.5),
                    oy + 0.12 * (jit(i as i64 + 20) - 0.5),
                );
                add(
                    ox,
                    oy,
                    [-0.2, -0.35, 1.0, 0.25],
                    true,
                    shade(0.40 * k, 0.13 * k),
                );
                add(
                    ox,
                    oy,
                    [-0.5, -0.1, 0.5, 1.4],
                    false,
                    Box::new(move |u, v| {
                        let (u, v) = (u / k, v / k);
                        let gust = (2. * turn + ox * 4. + x * 0.9).sin()
                            + 0.4 * (5. * turn + oy * 7.).sin();
                        let u = u - 0.065 * gust * v * v;
                        let c = put(NONE, sdf::box_(u, v - 0.12, 0.04, 0.16, 0.01) * k, BARK);
                        let ragged = 0.07 * (noise(u * 9. + i as Real * 7., v * 9.) - 0.5);
                        let crown = poly(u, v, &[(-0.30, 0.18), (0.30, 0.18), (0.0, 0.68)])
                            .min(poly(u, v, &[(-0.23, 0.45), (0.23, 0.45), (0.0, 0.94)]))
                            .min(poly(u, v, &[(-0.16, 0.72), (0.16, 0.72), (0.0, 1.20)]));
                        put(c, (crown + ragged) * k, LEAF)
                    }),
                );
            }
        }
        ("ridge", None) => {
            add(0.55, 0.55, [-0.4, -0.55, 1.5, 0.3], true, shade(0.68, 0.25));
            let seed = 9. * jit(1);
            add(
                0.5,
                0.55,
                [-0.95, -0.4, 0.95, 1.1],
                false,
                Box::new(move |u, v| {
                    let rough = 0.10 * (fbm(u * 5. + seed, v * 5.) - 0.5);
                    let big = poly(
                        u,
                        v,
                        &[
                            (-0.72, 0.0),
                            (0.0, -0.20),
                            (0.56, 0.0),
                            (0.14, 0.70),
                            (-0.20, 0.82),
                        ],
                    );
                    let small = poly(
                        u,
                        v,
                        &[(0.08, -0.04), (0.48, -0.14), (0.80, 0.04), (0.50, 0.46)],
                    );
                    let mut c = put(NONE, big.min(small) + rough, ROCK);
                    if (fbm(u * 3.5 + seed, v * 7.) - 0.5).abs() < 0.022 {
                        c.c = MORTAR;
                    }
                    c
                }),
            );
        }
        _ => {}
    }

    // Owner is deliberately not read: own and rival structures are drawn alike.
    match built {
        Some(Order::Settle) => {
            // Back to front: (x, y, size, half width), with a cookfire in the middle.
            let huts = [
                (0.30, 0.10, 0.50, 0.60),
                (0.78, 0.20, 0.43, 0.48),
                (0.10, 0.52, 0.42, 0.48),
                (0.42, 0.90, 0.47, 0.56),
                (0.92, 0.60, 0.38, 0.46),
            ];
            for (i, (ox, oy, k, half)) in huts.into_iter().enumerate() {
                if i == 3 {
                    add(
                        0.50,
                        0.48,
                        [-0.5, -0.2, 0.7, 1.3],
                        false,
                        Box::new(move |u, v| {
                            let puff = [(0.04, 0.48, 0.09), (0.15, 0.70, 0.13), (0.31, 0.94, 0.17)]
                                .into_iter()
                                .map(|(a, b, r)| sdf::circle(u - a, v - b, r))
                                .fold(Real::MAX, Real::min);
                            let mut c = put(
                                NONE,
                                puff + 0.10
                                    * (fbm(u * 6. + 0.8 * turn.cos(), v * 6. + 0.8 * turn.sin())
                                        - 0.5),
                                SMOKE,
                            );
                            c = put(c, sdf::ell(u, v, 0.19, 0.095), MORTAR);
                            put(
                                c,
                                poly(u, v, &[(-0.11, 0.0), (0.11, 0.0), (0.02, 0.30)]),
                                FIRE,
                            )
                        }),
                    );
                }
                add(
                    ox,
                    oy,
                    [-0.2, -0.35, 1.1, 0.25],
                    true,
                    shade(0.72 * k, 0.27 * k),
                );
                add(
                    ox,
                    oy,
                    [-0.6, -0.2, 0.6, 0.75],
                    false,
                    Box::new(move |u, v| {
                        let (u, v) = (u / k, v / k);
                        let mut c = put(NONE, sdf::box_(u, v - 0.25, half, 0.28, 0.01) * k, DAUB);
                        let posts = [-0.93, -0.42, 0.42, 0.93]
                            .into_iter()
                            .map(|p| sdf::box_(u - p * half, v - 0.25, 0.035, 0.28, 0.0))
                            .fold(Real::MAX, Real::min);
                        c = c.paint(posts, TIMBER);
                        c = c.paint(sdf::box_(u, v - 0.16, 0.13, 0.19, 0.02), DOOR);
                        let eave = 0.42 + 0.05 * (noise(u * 6., i as Real * 3.) - 0.5);
                        let roof = poly(
                            u,
                            v,
                            &[
                                (-half - 0.20, eave),
                                (half + 0.20, eave),
                                (half - 0.22, 1.08),
                                (0.22 - half, 1.08),
                            ],
                        );
                        c = put(c, roof * k, THATCH);
                        if roof < 0. && noise(u * 17. + i as Real * 9., v * 2.5) > 0.62 {
                            c.c = THATCH_LINE;
                        }
                        c
                    }),
                );
            }
        }
        Some(Order::Beacon) => {
            add(0.6, 0.55, [-0.4, -0.65, 2.2, 0.35], true, shade(1.05, 0.24));
            add(
                0.5,
                0.5,
                [-0.7, -0.3, 1.3, 2.9],
                false,
                Box::new(move |u, v| {
                    let puff = [(0.12, 2.02, 0.17), (0.32, 2.28, 0.22), (0.62, 2.50, 0.25)]
                        .into_iter()
                        .map(|(a, b, r)| sdf::circle(u - a, v - b, r))
                        .fold(Real::MAX, Real::min);
                    let ragged =
                        0.16 * (fbm(u * 4. + 0.9 * turn.cos(), v * 4. + 0.9 * turn.sin()) - 0.5);
                    let mut c = put(NONE, puff + ragged, SMOKE);
                    let tower = poly(
                        u,
                        v,
                        &[
                            (-0.38, 0.0),
                            (0.0, -0.14),
                            (0.38, 0.0),
                            (0.28, 1.40),
                            (-0.28, 1.40),
                        ],
                    );
                    c = put(c, tower, STONE);
                    if tower < 0. {
                        let row = (v / 0.155).floor();
                        let shift = if row as i64 & 1 == 0 { 0. } else { 0.11 };
                        let joint = (v / 0.155 - row) < 0.13
                            || ((u + shift) / 0.22 - ((u + shift) / 0.22).floor()) < 0.09;
                        if joint {
                            c.c = MORTAR;
                        }
                    }
                    c = c.paint(sdf::box_(u, v - 0.98, 0.045, 0.14, 0.02), DOOR);
                    c = put(c, sdf::box_(u, v - 1.46, 0.39, 0.10, 0.01), TIMBER);
                    let flame = poly(u, v, &[(-0.25, 1.55), (0.25, 1.55), (0.04, 2.05)])
                        + 0.12
                            * (noise(
                                u * 8. + 2. * (3. * turn).cos(),
                                v * 8. + 2. * (3. * turn).sin(),
                            ) - 0.5);
                    put(c, flame, FIRE)
                }),
            );
        }
        _ => {}
    }

    if tile.visible {
        let count = tile.scouts.len();
        for (i, &seat) in tile.scouts.iter().enumerate() {
            if skip == Some(seat) {
                continue;
            }
            let spread = (i as Real - (count as Real - 1.) / 2.) * 0.28;
            let (off, size) = standing(built.is_some());
            let at = (x + off + spread, y + off - spread, h);
            scout_subjects(out, at, size, seat, seat == viewer);
        }
    }
}

/// Where a scout stands within its tile, and how large it is drawn.
fn standing(built: bool) -> (Real, Real) {
    if built { (0.98, 0.58) } else { (0.62, 1.) }
}

fn scout_subjects(
    out: &mut Vec<Subject>,
    (x, y, z): (Real, Real, Real),
    size: Real,
    seat: usize,
    you: bool,
) {
    let (bx, by) = project(x, y, z);
    let cloak = [SEAT0, SEAT1, SEAT2, SEAT3][seat.min(3)];
    let (len, wide) = (0.48 * size, 0.12 * size);
    out.push(Subject {
        bounds: [bx - 0.2, by - 0.35, bx + 1.2, by + 0.25],
        shadow: true,
        remembered: false,
        shape: Box::new(move |px, py| {
            let (u, v) = (px - bx, py - by);
            Sample::new(sdf::ell(u - len * 0.75, v + len * 0.16, len, wide), SHADE)
        }),
    });
    out.push(Subject {
        bounds: [bx - 0.65, by - 0.4, bx + 0.65, by + 1.55],
        shadow: false,
        remembered: false,
        shape: Box::new(move |px, py| {
            let (u, v) = ((px - bx) / size, (py - by) / size);
            let mut c = NONE;
            if you {
                c = put(c, sdf::ell(u, v, 0.52, 0.26).abs() - 0.035, YOU);
            }
            c = put(c, sdf::seg(u, v, 0.31, 0.0, 0.31, 1.33, 0.028), BARK);
            c = put(
                c,
                poly(u, v, &[(0.24, 1.29), (0.38, 1.29), (0.31, 1.52)]),
                STONE,
            );
            let body = poly(
                u,
                v,
                &[
                    (-0.28, 0.0),
                    (0.0, -0.08),
                    (0.28, 0.0),
                    (0.16, 0.82),
                    (-0.16, 0.82),
                ],
            );
            c = put(c, body, cloak);
            c = put(c, sdf::circle(u, v - 0.97, 0.19), cloak);
            c.paint(sdf::circle(u - 0.04, v - 0.94, 0.115), SKIN)
        }),
    });
}

/// The part of the isometric plane to show: everything this seat knows by the end of the turn,
/// so the camera holds still across the turn's frames.
fn camera(replay: &Replay, aspect: Real) -> (Real, Real, Real) {
    let mut b = [Real::MAX, Real::MAX, Real::MIN, Real::MIN];
    for frame in &replay.frames {
        for (i, _) in frame.tiles.iter().enumerate().filter(|(_, t)| t.is_some()) {
            let (x, y) = ((i % replay.width) as Real, (i / replay.width) as Real);
            let (cx, cy) = project(x + 0.5, y + 0.5, 0.);
            b = [
                b[0].min(cx - 1.),
                b[1].min(cy - 0.5),
                b[2].max(cx + 1.),
                b[3].max(cy + 1.5),
            ];
        }
    }
    if b[0] > b[2] {
        let (cx, cy) = project(replay.width as Real / 2., replay.height as Real / 2., 0.);
        b = [cx, cy, cx, cy];
    }
    let half_h = ((b[3] - b[1]) / 2. + 0.35)
        .max(((b[2] - b[0]) / 2. + 0.45) / aspect)
        .max(2.6);
    ((b[0] + b[2]) / 2., (b[1] + b[3]) / 2., half_h)
}

/// RGB pixels of one frame at `width` × `height`, or `None` when the frame does not exist
/// or the replay's dimensions do not match its tiles.
pub fn pixels(replay: &Replay, frame: usize, width: u32, height: u32) -> Option<Vec<u8>> {
    draw(replay, frame, width, height, 0., None)
}

/// `phase` runs 0..1 over one seamless loop of ambient motion. `walker` takes the viewer's scout
/// off its tile and draws it at a free position (x, y, z in tile space) and size instead.
fn draw(
    replay: &Replay,
    frame: usize,
    width: u32,
    height: u32,
    phase: Real,
    walker: Option<((Real, Real, Real), Real)>,
) -> Option<Vec<u8>> {
    let view = replay.frames.get(frame)?;
    if width == 0 || height == 0 || view.tiles.len() != replay.width.checked_mul(replay.height)? {
        return None;
    }
    let aspect = width as Real / height as Real;
    let (cam_x, cam_y, half_h) = camera(replay, aspect);
    let scale = 1. / half_h;
    let px = 2. / height as Real;

    // Back to front: by diagonal, and within a tile in push order.
    let mut order: Vec<usize> = (0..view.tiles.len()).collect();
    order.sort_by_key(|i| (i % replay.width + i / replay.width, i % replay.width));
    let mut subjects = Vec::new();
    for &i in &order {
        let (tx, ty) = (i % replay.width, i / replay.width);
        match &view.tiles[i] {
            Some(tile) => {
                let skip = walker.map(|_| replay.seat);
                let screening = [(1, 0), (0, 1), (1, 1)].into_iter().any(|(dx, dy)| {
                    let behind = tx.checked_sub(dx).zip(ty.checked_sub(dy));
                    behind
                        .and_then(|(x, y)| view.tiles[y * replay.width + x].as_ref())
                        .is_some_and(|t| t.building.is_some())
                });
                let at = (tx, ty);
                tile_subjects(&mut subjects, at, tile, replay.seat, phase, skip, screening)
            }
            None => {
                let (cx, cy) = project(tx as Real + 0.5, ty as Real + 0.5, 0.);
                subjects.push(Subject {
                    bounds: [cx - 1., cy - 0.5, cx + 1., cy + 0.5],
                    shadow: false,
                    remembered: false,
                    shape: Box::new(move |u, v| {
                        let (u, v) = ((u - cx).abs(), (v - cy).abs());
                        Sample::new((u + 2. * v - 0.90) / 5f64.sqrt(), UNKNOWN)
                    }),
                });
            }
        }
        if let Some((at, size)) = walker
            && (at.0.floor() as usize, at.1.floor() as usize) == (tx, ty)
        {
            scout_subjects(&mut subjects, at, size, replay.seat, true);
        }
    }

    let stride = width as usize;
    let mut rgb = [0x0c, 0x0b, 0x0a].repeat(stride * height as usize);
    let mut scratch = Vec::new();
    for subject in &subjects {
        let [x0, y0, x1, y1] = subject.bounds;
        let col = |x: Real| ((x - cam_x) * scale + aspect) / px;
        let row = |y: Real| (1. - (y - cam_y) * scale) / px;
        let c0 = (col(x0).floor() - 1.).clamp(0., width as Real) as u32;
        let c1 = (col(x1).ceil() + 1.).clamp(0., width as Real) as u32;
        let r0 = (row(y1).floor() - 1.).clamp(0., height as Real) as u32;
        let r1 = (row(y0).ceil() + 1.).clamp(0., height as Real) as u32;
        if c0 >= c1 || r0 >= r1 {
            continue;
        }
        let shape = &subject.shape;
        let field = move |u: Real, v: Real| {
            let s = shape(u / scale + cam_x, v / scale + cam_y);
            Sample::new(s.d * scale, s.c)
        };
        let config = Config {
            res: height,
            aspect,
            grain: false,
            outline: false,
            ..Config::default()
        };
        let theme = Theme {
            remembered: subject.remembered,
            probe: V2 {
                x: -0.075 * scale,
                y: 0.075 * scale,
            },
        };
        scratch.clear();
        scratch.resize((r1 - r0) as usize * stride * 3, 0);
        let region = Region {
            x: c0,
            y: r0,
            w: c1 - c0,
            h: r1 - r0,
        };
        render_region_into(&field, &config, &theme, region, stride, &mut scratch);
        for r in r0..r1 {
            let v = 1. - (r as Real + 0.5) * px;
            for c in c0..c1 {
                let d = field.eval((c as Real + 0.5) * px - aspect, v).d;
                if d >= 0. {
                    continue;
                }
                let from = ((r - r0) as usize * stride + c as usize) * 3;
                let to = (r as usize * stride + c as usize) * 3;
                if subject.shadow {
                    let soft = (-d / (0.13 * scale)).min(1.);
                    let keep = 1. - 0.48 * soft;
                    for k in 0..3 {
                        rgb[to + k] = (rgb[to + k] as Real * keep).round() as u8;
                    }
                } else {
                    // Grime, anchored to the map so it holds still between frames.
                    let (wx, wy) = (
                        ((c as Real + 0.5) * px - aspect) / scale + cam_x,
                        v / scale + cam_y,
                    );
                    let grime = 0.62 + 0.76 * fbm(wx * 4.2, wy * 6.5);
                    for k in 0..3 {
                        rgb[to + k] = (scratch[from + k] as Real * grime).round().min(255.) as u8;
                    }
                }
            }
        }
    }
    // Film grain and a vignette over the finished plate.
    for (i, pixel) in rgb.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let (c, r) = (i % stride, i / stride);
        let u = (c as Real + 0.5) / width as Real * 2. - 1.;
        let v = (r as Real + 0.5) / height as Real * 2. - 1.;
        let vignette = 1. - 0.24 * (u * u + v * v);
        let grain = 14. * (hash(c as i64, r as i64) - 0.5);
        for channel in pixel {
            *channel = (*channel as Real * vignette + grain)
                .round()
                .clamp(0., 255.) as u8;
        }
    }
    Some(rgb)
}

/// One frame as PNG bytes, ready to attach to a Discord message.
pub fn png(replay: &Replay, frame: usize) -> Option<Vec<u8>> {
    let rgb = pixels(replay, frame, WIDTH, HEIGHT)?;
    Some(krawa_png::encode_rgb8(WIDTH, HEIGHT, &rgb))
}

pub const GIF_WIDTH: u16 = 640;
pub const GIF_HEIGHT: u16 = 480;
/// Hundredths of a second per GIF frame.
const TICK: u16 = 8;

/// The whole turn as a looping GIF: the scout walks each order slot, fog opens on arrival,
/// and trees, water and fire keep moving throughout.
pub fn gif(replay: &Replay) -> Option<Vec<u8>> {
    let (w, h) = (GIF_WIDTH as u32, GIF_HEIGHT as u32);
    let last = replay.frames.len().checked_sub(1)?;
    // (frame, walk progress toward the next frame, fade toward the next frame)
    let mut shots: Vec<(usize, Real, Real)> = vec![(0, 0., 0.); 9];
    for i in 0..last {
        let moved = replay.frames[i].scout != replay.frames[i + 1].scout;
        if moved {
            shots.extend((1..=12).map(|k| (i, k as Real / 12., 0.)));
        }
        if replay.frames[i] != replay.frames[i + 1] {
            shots.extend((1..=4).map(|k| (i, 1., k as Real / 5.)));
        }
        shots.extend(vec![(i + 1, 0., 0.); 3]);
    }
    shots.extend(vec![(last, 0., 0.); 15]);

    let mut plates = Vec::with_capacity(shots.len());
    for (n, &(i, walk, fade)) in shots.iter().enumerate() {
        let phase = n as Real / shots.len() as Real;
        let walker = (walk > 0.).then(|| {
            let place = |f: &crate::replay::Frame| {
                let (x, y) = (f.scout % replay.width, f.scout / replay.width);
                let tile = f.tiles.get(f.scout).and_then(Option::as_ref);
                let (off, size) = standing(tile.is_some_and(|t| t.building.is_some()));
                let z = tile.map_or(0.3, |t| elevation(&t.terrain));
                (x as Real + off, y as Real + off, z, size)
            };
            let (a, b) = (place(&replay.frames[i]), place(&replay.frames[i + 1]));
            let t = walk * walk * (3. - 2. * walk);
            let mix = |p: Real, q: Real| p + (q - p) * t;
            let stride = 0.09 * (walk * 4. * std::f64::consts::PI).sin().abs();
            (
                (mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2) + stride),
                mix(a.3, b.3),
            )
        });
        let mut plate = draw(replay, i, w, h, phase, walker)?;
        if fade > 0. {
            let next = draw(replay, i + 1, w, h, phase, None)?;
            for (p, q) in plate.iter_mut().zip(next) {
                *p = (*p as Real + (q as Real - *p as Real) * fade).round() as u8;
            }
        }
        plates.push(plate);
    }

    // One palette for the whole loop, so colours do not shimmer between frames.
    let mut sample = Vec::new();
    for plate in plates.iter().step_by(6) {
        for p in plate.as_chunks::<3>().0.iter().step_by(3) {
            sample.extend_from_slice(&[p[0], p[1], p[2], 255]);
        }
    }
    let quant = color_quant::NeuQuant::new(10, 255, &sample);
    let mut palette = quant.color_map_rgb();
    palette.resize(256 * 3, 0);
    let clear = 255u8;

    let mut out = Vec::new();
    let mut encoder = gif::Encoder::new(&mut out, GIF_WIDTH, GIF_HEIGHT, &palette).ok()?;
    encoder.set_repeat(gif::Repeat::Infinite).ok()?;
    let mut shown: Vec<u8> = Vec::new();
    for plate in &plates {
        let indexed: Vec<u8> = plate
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| quant.index_of(&[p[0], p[1], p[2], 255]) as u8)
            .collect();
        // After the first frame, only pixels that changed are stored.
        let buffer: Vec<u8> = if shown.is_empty() {
            indexed.clone()
        } else {
            let pairs = indexed.iter().zip(&shown);
            pairs
                .map(|(new, old)| if new == old { clear } else { *new })
                .collect()
        };
        let frame = gif::Frame {
            width: GIF_WIDTH,
            height: GIF_HEIGHT,
            delay: TICK,
            dispose: gif::DisposalMethod::Keep,
            transparent: Some(clear),
            buffer: buffer.into(),
            ..gif::Frame::default()
        };
        encoder.write_frame(&frame).ok()?;
        shown = indexed;
    }
    drop(encoder);
    Some(out)
}
