//! What the cells keep: per notebook tab, the last run, the run going on
//! and the answers given for this session; for the whole app, the
//! runtime as last checked and the person's Notebook preferences (the time
//! limits, whether agents may run cells, and the run answers kept with
//! them). The cell results themselves live in the project's cache file,
//! never here.

use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use signex_cell_runtime::{CellLimits, InstalledRuntime, RuntimeProblem, StopFlag};
use signex_commands::admission::Subject;
use signex_notebook::cell::{
    RunInputs, RunReport, RuntimeStatus, Trigger, TrustAnswers, TrustQuestion, TrustSession,
};

/// The installed runtime, as last checked.
#[derive(Debug, Clone, Default)]
pub enum RuntimeState {
    /// Not checked yet.
    #[default]
    Unknown,
    Checking,
    Ready(Arc<InstalledRuntime>),
    Missing(RuntimeProblem),
}

impl RuntimeState {
    /// What the cells' states read: ready with its version, else the slim
    /// install.
    pub fn status(&self) -> RuntimeStatus {
        match self {
            RuntimeState::Ready(runtime) => runtime.status(),
            RuntimeState::Unknown | RuntimeState::Checking | RuntimeState::Missing(_) => {
                RuntimeStatus::NotInstalled
            }
        }
    }
}

/// Preferences ▸ Notebook, as `prefs.json` keeps it under
/// [`super::prefs::KEY`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CellPrefs {
    pub cell_seconds: u32,
    pub run_seconds: u32,
    /// Off by default (DECISIONS 2026-11-27, Q66).
    pub agents_may_run: bool,
    /// The answers kept: Always for this notebook, and each project
    /// folder's first-run answer (Q67).
    pub trust: TrustAnswers,
}

impl Default for CellPrefs {
    fn default() -> Self {
        CellPrefs {
            cell_seconds: CellLimits::DEFAULT.cell_seconds,
            run_seconds: CellLimits::DEFAULT.run_seconds,
            agents_may_run: false,
            trust: TrustAnswers::default(),
        }
    }
}

impl CellPrefs {
    /// The limits a run starts with.
    pub fn limits(&self) -> CellLimits {
        CellLimits::with_times(self.cell_seconds, self.run_seconds)
    }
}

/// Preferences ▸ Notebook's draft while the dialog is open. The run
/// answers are not drafted: the banner may record one while the dialog is
/// open, so Save only forgets them when asked to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellPrefsDraft {
    pub cell_seconds: u32,
    pub run_seconds: u32,
    pub agents_may_run: bool,
    /// Forget answers was pressed.
    pub forget_answers: bool,
}

impl CellPrefsDraft {
    /// The draft of `prefs`, nothing changed.
    pub fn of(prefs: &CellPrefs) -> Self {
        CellPrefsDraft {
            cell_seconds: prefs.cell_seconds,
            run_seconds: prefs.run_seconds,
            agents_may_run: prefs.agents_may_run,
            forget_answers: false,
        }
    }

    /// Whether Save would change `prefs`.
    pub fn differs_from(&self, prefs: &CellPrefs) -> bool {
        *self != Self::of(prefs)
    }

    /// `prefs` with the draft applied, the time limits held to their range.
    pub fn applied_to(&self, prefs: &CellPrefs) -> CellPrefs {
        let limits = CellLimits::with_times(self.cell_seconds, self.run_seconds);
        CellPrefs {
            cell_seconds: limits.cell_seconds,
            run_seconds: limits.run_seconds,
            agents_may_run: self.agents_may_run,
            trust: if self.forget_answers {
                TrustAnswers::default()
            } else {
                prefs.trust.clone()
            },
        }
    }
}

impl Default for CellPrefsDraft {
    fn default() -> Self {
        Self::of(&CellPrefs::default())
    }
}

/// The app's cell state, beside the notebook tabs (boxed in `UiState`).
#[derive(Debug, Default)]
pub struct CellsShared {
    pub runtime: RuntimeState,
    pub prefs: CellPrefs,
    pub draft: CellPrefsDraft,
    /// Install Python runtime… is running.
    pub installing: bool,
    /// Why the last install did not finish.
    pub install_error: Option<signex_i18n::Translatable>,
    /// A headless run that holds `run-cells`: the person's own kept
    /// answers, read from their preferences by the CLI. `None` (every
    /// other headless run) runs no cell (security review 2026-11-27, M4).
    pub headless_answers: Option<TrustAnswers>,
    /// A headless run whose start could not read the person's record of the
    /// results of the project in this folder, and why: the project's saved
    /// results are then not trusted (#4205).
    pub unread_record: Option<(PathBuf, String)>,
    /// A test's stand-in for [`signex_cell_runtime::cells_run_here`]
    /// (`None`: the platform's own answer), so the gate below is tested on
    /// every platform, both ways.
    pub runs_here_as: Option<bool>,
}

impl CellsShared {
    /// Whether cells run on this platform (`cells_run_here`: Linux): where
    /// they do not, Run cell, Run all and the command write no label and
    /// start nothing (review of PR #3276, minor 7).
    pub fn runs_here(&self) -> bool {
        self.runs_here_as
            .unwrap_or_else(signex_cell_runtime::cells_run_here)
    }
}

/// A run going on.
#[derive(Debug, Clone)]
pub struct Running {
    pub generation: u64,
    pub trigger: Trigger,
    /// Who asked for it: a run checked again on landing is still theirs.
    pub asker: Subject,
    /// The folder it stays inside, if any: a run that starts again keeps
    /// what the first one was given.
    pub confine: Option<PathBuf>,
    pub stop: StopFlag,
}

/// One notebook tab's cells.
#[derive(Debug, Default)]
pub struct CellsTab {
    /// The answer of the last run, whose "ran" states the page shows.
    pub last_run: Option<Arc<RunReport>>,
    pub running: Option<Running>,
    /// Bumped on every run; a run that lands for an older one is dropped.
    pub generation: u64,
    /// Allow once and Don't run, for this session only.
    pub session: TrustSession,
    /// The question asked before the run `.1` can start.
    pub asking: Option<(TrustQuestion, Trigger)>,
    /// The inputs the open question is about: what Allow for this project
    /// keeps the answer for (Caner, 2026-11-28, trust scope (a)).
    pub asked: Option<RunInputs>,
    /// The inputs the last run found on disk when they had changed since
    /// the question: the next check uses them.
    pub found: Option<RunInputs>,
    /// The person said Don't run: cells show as not allowed.
    pub refused: bool,
    /// The last line a run left for the status bar, as a catalog message.
    pub notice: Option<signex_i18n::Translatable>,
}

impl CellsTab {
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Other text replaced the notebook's: its cells are as in a tab just
    /// opened. A run going on is stopped, and dropped when it lands.
    pub(in crate::app) fn start_over(&mut self) {
        if let Some(running) = &self.running {
            running.stop.stop();
        }
        // Counts on, so a run of the old text is never taken for a new one.
        *self = Self {
            generation: self.generation,
            ..Self::default()
        };
    }
}
