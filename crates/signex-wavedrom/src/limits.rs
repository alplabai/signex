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
