//! Mirrored playtest island and cardinal movement geometry.
pub const WIDTH: usize = 15;
pub(crate) const AREA: usize = WIDTH * WIDTH;
pub(crate) const STARTS: [usize; 4] = [48, 176, 56, 168];
const QUARTER: [&str; 8] = [
    "~~~~~~~~", "~~rggg~~", "~gggfggr", "~gggfggg", "~gfgggff", "~gggfggg", "~~ggfgfg", "~rggfggg",
];
pub(crate) fn terrain(i: usize) -> &'static str {
    let mirror = |v: usize| v.min(WIDTH - 1 - v);
    match QUARTER[mirror(i / WIDTH)].as_bytes()[mirror(i % WIDTH)] {
        b'g' => "meadow",
        b'f' => "grove",
        b'r' => "ridge",
        _ => "sea",
    }
}
pub(crate) fn dist(a: usize, b: usize) -> usize {
    (a % WIDTH).abs_diff(b % WIDTH) + (a / WIDTH).abs_diff(b / WIDTH)
}
