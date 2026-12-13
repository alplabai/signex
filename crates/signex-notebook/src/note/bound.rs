//! A note compile with a time limit (#3248, the note side of #3020). Typst
//! caps a `while` loop but not a `for` loop and has no step counter to hook,
//! so a note such as `#for i in range(100000) { for j in range(100000) {} }`
//! would spin a core for hours. Every note compile (the sheet's, the
//! editor's, `compile_rich_note`'s, the SVG, PDF and print exports') runs on
//! a large-stack thread of its own, takes one of at most
//! [`MAX_RUNNING_NOTE_COMPILES`] slots first, and is reported as stopped at
//! its limit. A stopped compile keeps its slot until its thread ends, so a
//! looping note holds at most that many cores. A source whose stopped compile
//! still runs is answered as stopped at once, with no thread, so one looping
//! note holds one slot, not every one (#3275). The limit is on time only, not
//! memory: see `docs/architecture/snxsch-note-format.md`, "Time limit".

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::{NoteCompilation, NoteInput, Unfinished, compile_main, error_at_top};
use crate::bounded::{Bounded, Slots, run_bounded};

/// How long one note compile may run.
pub const NOTE_COMPILE_TIME_LIMIT: Duration = Duration::from_secs(20);

/// How many note compile threads may run at once, those past their limit
/// included. A compile that finds every slot taken waits for one while a
/// holder is still within its limit, and is refused as busy when every
/// holder is past it.
pub const MAX_RUNNING_NOTE_COMPILES: usize = 2;

/// What a note compile that panicked reports (#3080).
pub(crate) const PANICKED_NOTE: &str = "the note compiler failed with an internal error";

/// Compiles notes within a time limit. Clones share one set of slots.
#[derive(Debug, Clone)]
pub struct NoteCompiler {
    limit: Duration,
    slots: Arc<Slots>,
    /// The sources whose compile was stopped and still runs; shared with
    /// the slots, so clones and [`Self::with_limit`] see the same.
    stuck: Arc<Mutex<Vec<String>>>,
}

/// Takes a source off the stuck list when its compile thread ends, a panic
/// included, and marks that compile done so it is never put on it after.
struct Unstuck {
    stuck: Arc<Mutex<Vec<String>>>,
    done: Arc<AtomicBool>,
    key: String,
}

impl Drop for Unstuck {
    fn drop(&mut self) {
        let mut stuck = self.stuck.lock().unwrap_or_else(PoisonError::into_inner);
        self.done.store(true, Ordering::SeqCst);
        stuck.retain(|key| *key != self.key);
    }
}

impl PartialEq for NoteCompiler {
    fn eq(&self, other: &Self) -> bool {
        self.limit == other.limit && Arc::ptr_eq(&self.slots, &other.slots)
    }
}

/// The compiler [`super::compile_note`] uses: a resource governor shared by
/// the process, like a thread pool, so the app and the exports share slots.
static SHARED: LazyLock<NoteCompiler> =
    LazyLock::new(|| NoteCompiler::new(NOTE_COMPILE_TIME_LIMIT, MAX_RUNNING_NOTE_COMPILES));

impl Default for NoteCompiler {
    /// The shared one.
    fn default() -> Self {
        Self::shared()
    }
}

impl NoteCompiler {
    /// A compiler of its own: `limit` per compile, at most `max_running`
    /// compile threads at once.
    #[must_use]
    pub fn new(limit: Duration, max_running: usize) -> Self {
        Self {
            limit,
            slots: Arc::new(Slots::new(max_running)),
            stuck: Arc::default(),
        }
    }

    /// The compiler every caller shares by default, with
    /// [`NOTE_COMPILE_TIME_LIMIT`] and [`MAX_RUNNING_NOTE_COMPILES`].
    #[must_use]
    pub fn shared() -> Self {
        SHARED.clone()
    }

    /// The same slots with another time limit.
    #[must_use]
    pub fn with_limit(&self, limit: Duration) -> Self {
        Self {
            limit,
            slots: self.slots.clone(),
            stuck: self.stuck.clone(),
        }
    }

    /// The time one compile may take.
    #[must_use]
    pub fn limit(&self) -> Duration {
        self.limit
    }

    /// How many compile threads may run at once.
    #[must_use]
    pub fn max_running(&self) -> usize {
        self.slots.max()
    }

    /// How many compile threads run now, stopped ones included.
    #[must_use]
    pub fn running(&self) -> usize {
        self.slots.count().running
    }

    /// How many stopped compiles are still running.
    #[must_use]
    pub fn overdue(&self) -> usize {
        self.slots.count().overdue
    }

    /// How many compile threads have ended: it moves whenever a slot frees,
    /// so a compile refused as [`Unfinished::Busy`] is worth trying again.
    #[must_use]
    pub fn ended(&self) -> u64 {
        self.slots.count().ended
    }

    /// Compile `input` and lower it to vector paths, within the limit.
    #[must_use]
    pub fn compile(&self, input: &NoteInput<'_>) -> NoteCompilation {
        let main = input.main_text();
        let key = main.clone();
        self.compile_keyed(key, move || compile_main(&main))
    }

    /// [`Self::compile_with`] for the source `key`. While an earlier compile
    /// of the same source was stopped and still runs, the answer is stopped
    /// at once, with no thread: the source would loop again (#3275).
    #[must_use]
    pub(crate) fn compile_keyed(
        &self,
        key: String,
        work: impl FnOnce() -> NoteCompilation + Send + 'static,
    ) -> NoteCompilation {
        if self.stuck_list().contains(&key) {
            return self.stopped();
        }
        let done = Arc::new(AtomicBool::new(false));
        let unstuck = Unstuck {
            stuck: self.stuck.clone(),
            done: done.clone(),
            key: key.clone(),
        };
        let compiled = self.compile_with(move || {
            let _unstuck = unstuck;
            work()
        });
        if compiled.unfinished == Some(Unfinished::Stopped) {
            let mut stuck = self.stuck_list();
            if !done.load(Ordering::SeqCst) && !stuck.contains(&key) {
                stuck.push(key);
            }
        }
        compiled
    }

    fn stuck_list(&self) -> MutexGuard<'_, Vec<String>> {
        self.stuck.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stopped(&self) -> NoteCompilation {
        unfinished(
            Unfinished::Stopped,
            format!(
                "the note did not finish compiling within {} s and was stopped",
                self.limit.as_secs_f64()
            ),
        )
    }

    /// Run `work` as one note compile: in a slot, within the limit. What
    /// [`Self::compile`] runs; tests hand it work they control.
    #[must_use]
    pub fn compile_with(
        &self,
        work: impl FnOnce() -> NoteCompilation + Send + 'static,
    ) -> NoteCompilation {
        match run_bounded("note-compile", self.limit, Some(self.slots.clone()), work) {
            Bounded::Done(compiled) => compiled,
            // No thread to start counts as busy: never compile unbounded.
            Bounded::Busy | Bounded::NoThread => unfinished(
                Unfinished::Busy,
                "the note was not compiled: earlier notes that did not finish are still running"
                    .to_string(),
            ),
            Bounded::Stopped => self.stopped(),
            // A panic ran to its end: an error, not an unfinished compile.
            Bounded::Panicked(detail) => panicked(&detail),
        }
    }
}

/// What a note compile that panicked with `detail` answers: the error, and
/// the panic's own text as its hint (#3080).
fn panicked(detail: &str) -> NoteCompilation {
    let mut error = error_at_top(PANICKED_NOTE.to_string());
    error.hints = vec![crate::bounded::panic_hint(detail)];
    NoteCompilation {
        drawing: None,
        diagnostics: vec![error],
        unfinished: None,
    }
}

fn unfinished(why: Unfinished, message: String) -> NoteCompilation {
    let mut error = error_at_top(message);
    error.hints = vec!["a loop that never ends, or one too long, is the usual cause".into()];
    NoteCompilation {
        drawing: None,
        diagnostics: vec![error],
        unfinished: Some(why),
    }
}
