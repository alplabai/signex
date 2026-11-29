//! The limits a cell runs under (DECISIONS 2026-11-27, Q63): 10 s per
//! cell, 120 s per Run all or export, 1 GiB of memory, 1 MB of printed
//! text, 20 figures of at most 5 MB each. The two time limits are the
//! person's to change in Preferences ▸ Notebook; the others are fixed.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// The limits of one run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellLimits {
    /// Wall time of one cell, in seconds.
    pub cell_seconds: u32,
    /// Wall time of a Run all or an export, in seconds.
    pub run_seconds: u32,
    /// Address space of the worker, in bytes.
    pub memory_bytes: u64,
    /// What a cell may print, in bytes.
    pub text_bytes: u64,
    pub figures: u32,
    /// Bytes of one figure's SVG.
    pub figure_bytes: u64,
}

impl CellLimits {
    pub const DEFAULT: CellLimits = CellLimits {
        cell_seconds: 10,
        run_seconds: 120,
        memory_bytes: 1 << 30,
        text_bytes: 1_000_000,
        figures: 20,
        figure_bytes: 5_000_000,
    };

    /// The largest file a worker may write (`RLIMIT_FSIZE`, Unix): 256 MiB,
    /// far past the 1 MB of text and 20 × 5 MB of figures a cell returns,
    /// so a data file a cell writes under `notebook/cell-output/` fits and a runaway
    /// loop does not fill the disk with one file (security review
    /// 2026-11-27, minor 5). It caps each file, not their total.
    pub const FILE_BYTES: u64 = 256 << 20;

    /// How far `notebook/cell-output/` and `.signex/cells/` may grow in one
    /// run, all files together, before the cell is stopped: 512 MiB. The
    /// folders are counted about every half second while a cell runs and
    /// once after it, so a cell is stopped once past it, and what it wrote
    /// before the count saw it stays (security review 2, minor 9; the
    /// wording, review of PR #3276, minor 4).
    pub const WRITE_GROWTH_BYTES: u64 = 512 << 20;

    /// The most files a worker holds open (`RLIMIT_NOFILE`, Unix): enough
    /// for Python and its libraries, few enough that no pile of open files
    /// holds memory past the caps (security review 2, major 3).
    pub const OPEN_FILES: u64 = 64;

    /// The range Preferences ▸ Notebook offers for the time limits.
    pub const SECONDS_RANGE: std::ops::RangeInclusive<u32> = 1..=3600;

    /// The limits with the person's time limits, each kept in
    /// [`Self::SECONDS_RANGE`] and a cell's never past a run's.
    pub fn with_times(cell_seconds: u32, run_seconds: u32) -> Self {
        let clamp = |s: u32| s.clamp(*Self::SECONDS_RANGE.start(), *Self::SECONDS_RANGE.end());
        let run_seconds = clamp(run_seconds);
        CellLimits {
            cell_seconds: clamp(cell_seconds).min(run_seconds),
            run_seconds,
            ..Self::DEFAULT
        }
    }

    pub fn cell_time(&self) -> Duration {
        Duration::from_secs(u64::from(self.cell_seconds))
    }

    pub fn run_time(&self) -> Duration {
        Duration::from_secs(u64::from(self.run_seconds))
    }

    /// The most a worker's answer can be: the text, every figure, and room
    /// for the rest of the JSON.
    pub fn reply_bytes(&self) -> u64 {
        const ROOM: u64 = 1 << 20;
        self.text_bytes
            .saturating_mul(2)
            .saturating_add(
                u64::from(self.figures).saturating_mul(self.figure_bytes.saturating_mul(2)),
            )
            .saturating_add(ROOM)
    }
}

impl Default for CellLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::CellLimits;

    #[test]
    fn the_decided_limits_are_the_default() {
        let limits = CellLimits::default();
        assert_eq!(limits.cell_seconds, 10);
        assert_eq!(limits.run_seconds, 120);
        assert_eq!(limits.memory_bytes, 1024 * 1024 * 1024);
        assert_eq!(limits.text_bytes, 1_000_000);
        assert_eq!(limits.figures, 20);
        assert_eq!(limits.figure_bytes, 5_000_000);
        assert_eq!(CellLimits::FILE_BYTES, 256 * 1024 * 1024);
        assert!(CellLimits::FILE_BYTES > limits.reply_bytes());
        assert_eq!(CellLimits::WRITE_GROWTH_BYTES, 512 * 1024 * 1024);
        assert_eq!(CellLimits::OPEN_FILES, 64);
    }

    #[test]
    fn the_time_limits_stay_in_range_and_a_cell_within_its_run() {
        let limits = CellLimits::with_times(0, 100_000);
        assert_eq!((limits.cell_seconds, limits.run_seconds), (1, 3600));
        let limits = CellLimits::with_times(300, 60);
        assert_eq!((limits.cell_seconds, limits.run_seconds), (60, 60));
        assert_eq!(limits.memory_bytes, CellLimits::DEFAULT.memory_bytes);
    }
}
