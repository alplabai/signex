//! The variables of the input bench (#3946), in every build: one with the
//! `input-bench` feature reads them, one without refuses them.

/// The document to open, or `sample`; setting it starts the script.
pub const ENV_DOCUMENT: &str = "SIGNEX_BENCH_INPUT";
/// How many seconds to record a person's use.
pub const ENV_RECORD: &str = "SIGNEX_BENCH_RECORD";
/// `3d`: the board is measured in its 3D view.
pub const ENV_VIEW: &str = "SIGNEX_BENCH_VIEW";
/// `1`: the moves are measured with the part selected.
pub const ENV_SELECTED: &str = "SIGNEX_BENCH_SELECTED";
/// A second document opened beside the first: its tab and the first one's
/// are switched between.
pub const ENV_ALSO: &str = "SIGNEX_BENCH_ALSO";
/// `off`: the canvas does not pan at its edge (a preference), so nothing
/// but a release itself draws what the release changes.
pub const ENV_EDGE_PAN: &str = "SIGNEX_BENCH_EDGE_PAN";

/// Every variable of the bench.
pub const ALL: [&str; 6] = [
    ENV_DOCUMENT,
    ENV_RECORD,
    ENV_VIEW,
    ENV_SELECTED,
    ENV_ALSO,
    ENV_EDGE_PAN,
];

/// What changes how a script runs: meaningless without `ENV_DOCUMENT`.
pub const SCRIPT_ONLY: [&str; 4] = [ENV_VIEW, ENV_SELECTED, ENV_ALSO, ENV_EDGE_PAN];
