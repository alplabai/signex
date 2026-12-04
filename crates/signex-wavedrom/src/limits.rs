//! Size caps on input, so pasted or mistyped text can never make the
//! renderer allocate without bound. Going over one is an error, never a
//! silent cut.

/// Longest source accepted.
pub(crate) const MAX_SOURCE_BYTES: usize = 1 << 20;
/// Deepest nesting of arrays and objects.
pub(crate) const MAX_DEPTH: usize = 64;
/// Most lanes (signals and spacers) in one diagram.
pub(crate) const MAX_LANES: usize = 1024;
/// Most groups (nested arrays).
pub(crate) const MAX_GROUPS: usize = 1024;
/// Most half-cycle bricks in one lane, after period and hscale.
pub(crate) const MAX_BRICKS_PER_LANE: usize = 16_384;
/// Most half-cycle bricks in the whole diagram.
pub(crate) const MAX_BRICKS: usize = 262_144;
/// Most edges.
pub(crate) const MAX_EDGES: usize = 4096;
/// Deepest nesting of rich-text `tspan` arrays in one text.
pub(crate) const MAX_TEXT_DEPTH: usize = 8;
/// Longest `over` or `under` string (one character per cycle).
pub(crate) const MAX_BAR_CHARS: usize = 4096;
/// Most bars all `over` and `under` strings of a diagram start (each
/// character but `.` and `0` starts one).
pub(crate) const MAX_BARS: usize = 65_536;
/// Most distinct unknown `gaps` words warned about one by one; the rest
/// get one summary warning.
pub(crate) const MAX_GAP_WORD_WARNINGS: usize = 16;
/// Most marks the root `gaps` string draws, an `s` counting once per lane
/// it marks.
pub(crate) const MAX_GAP_MARKS: usize = 16_384;
/// Most commands and numbers in one piece-wise path.
pub(crate) const MAX_PATH_NUMBERS_PER_LANE: usize = 4096;
/// Most commands and numbers in all piece-wise paths of a diagram.
pub(crate) const MAX_PATH_NUMBERS: usize = 65_536;

/// `hscale` is rounded and clamped to this range, as upstream does.
pub(crate) const HSCALE_MAX: f64 = 100.0;
/// `vscale` range (a Signex extension).
pub(crate) const VSCALE_MIN: f64 = 0.25;
pub(crate) const VSCALE_MAX: f64 = 4.0;
/// `period` range.
pub(crate) const PERIOD_MAX: f64 = 64.0;
/// Largest `phase` magnitude.
pub(crate) const PHASE_MAX: f64 = 4096.0;
/// Largest tick/tock offset or step magnitude.
pub(crate) const TICK_MAX: f64 = 1e9;
/// `config.arcFontSize` range.
pub(crate) const ARC_FONT_MIN: f64 = 4.0;
pub(crate) const ARC_FONT_MAX: f64 = 72.0;

/// Most bits in a register diagram: the fields' sum and `config.bits`.
pub(crate) const MAX_REG_BITS: usize = 1024;
/// Most lanes a register is split into.
pub(crate) const MAX_REG_LANES: usize = 256;
/// Most texts a register draws: two bit numbers, the name and each
/// attribute row per field per lane; a number drawn as binary counts one
/// per bit, a `null` row one.
pub(crate) const MAX_REG_LABELS: usize = 65_536;
/// Most bytes of label text a register draws, counting a name or row once
/// per lane it is drawn in, and lane labels once per lane.
pub(crate) const MAX_REG_TEXT_BYTES: usize = 4 << 20;
/// Most attribute rows under one field (each adds a row of lane height).
pub(crate) const MAX_REG_ATTR_ROWS: usize = 64;
/// Most legend entries.
pub(crate) const MAX_REG_LEGEND: usize = 256;
/// `hspace` range (the minimum is upstream's); `vspace` and margins share
/// the maximum.
pub(crate) const REG_HSPACE_MIN: f64 = 40.0;
pub(crate) const REG_SPACE_MAX: f64 = 100_000.0;
/// `fontsize` range (the minimum is upstream's).
pub(crate) const REG_FONT_MIN: f64 = 6.0;
pub(crate) const REG_FONT_MAX: f64 = 200.0;
/// Largest `trim` character width.
pub(crate) const REG_TRIM_MAX: f64 = 1000.0;
/// Largest bit-number or lane-label offset magnitude.
pub(crate) const REG_OFFSET_MAX: f64 = 1e9;
/// Largest name rotation magnitude, in degrees.
pub(crate) const REG_ROTATE_MAX: f64 = 3600.0;
