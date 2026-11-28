//! A note compile with a time limit (#3248, the note side of #3020). Typst
//! caps a `while` loop but not a `for` loop and has no step counter to hook,
//! so a note such as `#for i in range(100000) { for j in range(100000) {} }`
//! would spin a core for hours. Every note compile (the sheet's, the
//! editor's, `compile_rich_note`'s, the SVG, PDF and print exports') runs on
//! a large-stack thread of its own and is reported as stopped at its limit;
//! while [`MAX_OVERDUE_NOTE_COMPILES`] stopped ones still spin, a new
//! compile is refused at once instead of starting another thread.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use super::{NoteCompilation, NoteInput, compile_main, error_at_top};
use crate::bounded::{Bounded, Overdue, run_bounded};

/// How long one note compile may run.
pub const NOTE_COMPILE_TIME_LIMIT: Duration = Duration::from_secs(20);

/// How many note compiles past their limit may still be running before a
/// new compile is refused without starting.
pub const MAX_OVERDUE_NOTE_COMPILES: usize = 2;

/// Compiles notes within a time limit. Clones share one count of the
/// compiles left running past it.
#[derive(Debug, Clone)]
pub struct NoteCompiler {
    limit: Duration,
    max_overdue: usize,
    overdue: Arc<Overdue>,
}

impl PartialEq for NoteCompiler {
    fn eq(&self, other: &Self) -> bool {
        self.limit == other.limit
            && self.max_overdue == other.max_overdue
            && Arc::ptr_eq(&self.overdue, &other.overdue)
    }
}

/// The compiler [`super::compile_note`] uses.
static SHARED: LazyLock<NoteCompiler> =
    LazyLock::new(|| NoteCompiler::new(NOTE_COMPILE_TIME_LIMIT, MAX_OVERDUE_NOTE_COMPILES));

impl Default for NoteCompiler {
    /// The shared one.
    fn default() -> Self {
        Self::shared()
    }
}

impl NoteCompiler {
    /// A compiler of its own: `limit` per compile, at most `max_overdue`
    /// stopped compiles still running.
    #[must_use]
    pub fn new(limit: Duration, max_overdue: usize) -> Self {
        Self {
            limit,
            max_overdue,
            overdue: Arc::new(Overdue::default()),
        }
    }

    /// The compiler every caller shares by default, with
    /// [`NOTE_COMPILE_TIME_LIMIT`] and [`MAX_OVERDUE_NOTE_COMPILES`].
    #[must_use]
    pub fn shared() -> Self {
        SHARED.clone()
    }

    /// The time one compile may take.
    #[must_use]
    pub fn limit(&self) -> Duration {
        self.limit
    }

    /// How many stopped compiles are still running.
    #[must_use]
    pub fn overdue(&self) -> usize {
        self.overdue.count()
    }

    /// Compile `input` and lower it to vector paths, within the limit.
    #[must_use]
    pub fn compile(&self, input: &NoteInput<'_>) -> NoteCompilation {
        if self.overdue() >= self.max_overdue {
            return stopped(
                "the note was not compiled: earlier notes that did not finish are still running"
                    .to_string(),
            );
        }
        let main = input.main_text();
        let overdue = Some(self.overdue.clone());
        match run_bounded("note-compile", self.limit, overdue, move || {
            compile_main(&main)
        }) {
            Bounded::Done(compiled) => compiled,
            Bounded::NoThread => compile_main(&input.main_text()),
            Bounded::Stopped => stopped(format!(
                "the note did not finish compiling within {} s and was stopped",
                self.limit.as_secs_f64()
            )),
        }
    }
}

fn stopped(message: String) -> NoteCompilation {
    let mut error = error_at_top(message);
    error.hints = vec!["a loop that never ends, or one too long, is the usual cause".into()];
    NoteCompilation {
        drawing: None,
        diagnostics: vec![error],
    }
}
