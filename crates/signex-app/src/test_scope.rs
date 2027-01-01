//! One unit test's own config files and Messages lines (#4130, #4133).
//!
//! `cargo test` runs a crate's unit tests as threads of one process. The
//! diagnostics ring and the test config root are the process's, so a test
//! reading them sees what another test logged or persisted at the same
//! time, and the ring may drop a line before the test reads it. A
//! [`TestScope`] gives its thread a fresh config root (a booted app reads no
//! other test's prefs) and collects only the lines its thread logs. Begin it
//! before the app boots. Work run on a worker thread through
//! `io_ports::worker` follows the root; its log lines are not collected.
//! A test that already holds a config root takes [`OwnLines`] alone.

use std::path::Path;

use crate::config_root::scoped::TestConfigRoot;
use crate::diagnostics::{Capture, DiagnosticEntry};

/// The Messages lines this thread logs while it lives, with the logger
/// installed (#4487). Lines other threads log are not in it.
#[must_use = "the lines are collected until it drops"]
pub(crate) struct OwnLines(Capture);

impl OwnLines {
    /// Start collecting this thread's lines.
    pub(crate) fn begin() -> Self {
        let _ = crate::diagnostics::init_logging();
        Self(Capture::begin())
    }

    /// Every line this thread logged since it began, oldest first.
    pub(crate) fn lines(&self) -> Vec<DiagnosticEntry> {
        self.0.lines()
    }

    /// The text of every line, oldest first.
    pub(crate) fn messages(&self) -> Vec<String> {
        (self.lines().into_iter())
            .map(|line| line.message)
            .collect()
    }

    /// Whether a line holds `text`.
    pub(crate) fn said(&self, text: &str) -> bool {
        (self.lines().iter()).any(|line| line.message.contains(text))
    }

    /// How many lines hold `text`.
    pub(crate) fn count(&self, text: &str) -> usize {
        (self.lines().iter())
            .filter(|line| line.message.contains(text))
            .count()
    }

    /// Whether a line names `path` whole and holds `point`, with Fluent's
    /// isolation marks taken out: this thread's
    /// [`crate::diagnostics::said_whole`].
    pub(crate) fn said_whole(&self, path: &Path, point: &str) -> bool {
        let path = path.display().to_string();
        (self.messages().iter())
            .map(|line| line.replace(['\u{2068}', '\u{2069}'], ""))
            .any(|text| text.contains(&path) && text.contains(point))
    }
}

/// This thread's config root and Messages lines while it lives.
#[must_use = "the scope ends when it drops"]
pub(crate) struct TestScope {
    lines: OwnLines,
    root: TestConfigRoot,
}

impl TestScope {
    /// Start a scope: a fresh config root for this thread and an open
    /// capture of its lines, with the logger installed.
    pub(crate) fn begin() -> Self {
        Self {
            root: TestConfigRoot::fresh(),
            lines: OwnLines::begin(),
        }
    }

    /// The folder this thread's config files live in.
    pub(crate) fn config_root(&self) -> &Path {
        self.root.path()
    }

    /// Every line this thread logged since the scope began, oldest first.
    pub(crate) fn lines(&self) -> Vec<DiagnosticEntry> {
        self.lines.lines()
    }

    /// The lines logged after the ring entry `mark` (`None`: all of them),
    /// as `diagnostics::entries_since` reads the ring.
    pub(crate) fn lines_since(&self, mark: Option<u64>) -> Vec<DiagnosticEntry> {
        let after = mark.unwrap_or(0);
        let mut lines = self.lines();
        lines.retain(|line| line.id > after);
        lines
    }

    /// Whether a line logged after `mark` holds every one of `parts`.
    pub(crate) fn said_since(&self, mark: Option<u64>, parts: &[&str]) -> bool {
        (self.lines_since(mark).iter())
            .any(|line| parts.iter().all(|part| line.message.contains(part)))
    }

    /// Whether a line holds `text`.
    pub(crate) fn said(&self, text: &str) -> bool {
        self.lines.said(text)
    }

    /// How many lines hold `text`.
    pub(crate) fn count(&self, text: &str) -> usize {
        self.lines.count(text)
    }
}
