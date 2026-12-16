//! The benches a process can be started for: none, unless an environment
//! variable asked for one (`docs/PERFORMANCE.md`).

/// The bench of this process, if any.
#[derive(Default)]
pub struct Benches {
    /// The pan/zoom frame bench (#2472); `None` unless the process was
    /// started with `SIGNEX_BENCH_PAN_ZOOM` set.
    pub(crate) pan_zoom: Option<crate::pan_zoom_bench::PanZoomBench>,
    /// The input bench (#3946); `None` unless the process was started with
    /// `SIGNEX_BENCH_INPUT` set.
    #[cfg(feature = "input-bench")]
    pub(crate) input: Option<crate::input_bench::InputBench>,
}
