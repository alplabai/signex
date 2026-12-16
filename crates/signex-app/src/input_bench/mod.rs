//! The time from the mouse to the screen (#3946), a dev/QA mode in two forms.
//! Unset, nothing here runs. How to run them and read the numbers:
//! `docs/PERFORMANCE.md`.
//!
//! - `SIGNEX_BENCH_RECORD=<seconds>` records while a person uses the app:
//!   from the arrival of each mouse event to the frame that shows it.
//! - `SIGNEX_BENCH_INPUT=<a document, or "sample">` opens a copy of the
//!   document and moves the real pointer over its own window itself: a
//!   sheet, a board, a footprint, a symbol or a library. With
//!   `SIGNEX_BENCH_VIEW=3d` a board is shown and measured in 3D.
//!
//! [`script`] and [`report`] are pure. [`inject`] talks to the operating
//! system, [`log`] listens to the event loop, and
//! `app/handlers/input_bench.rs` ties them to the app.

mod check;
mod inject;
mod log;
mod report;
mod script;
#[cfg(test)]
mod tests;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub use check::{Check, Expects, Facts, Picture, Shown, act, checks, compare};
pub use log::{Sent, frames, listen};
use report::rows;
pub use report::{Row, csv_text, table_text};
use script::Action;
pub use script::{Step, Targets, script};

pub use crate::input_bench_env::{
    ENV_ALSO, ENV_DOCUMENT, ENV_EDGE_PAN, ENV_RECORD, ENV_SELECTED, ENV_VIEW,
};
/// The sheet that comes with the app.
pub const SAMPLE: &str = "sample";
/// Where the table goes beside the terminal (default: nowhere). Every single
/// time goes into a `.csv` next to it.
pub const ENV_OUT: &str = crate::pan_zoom_bench::ENV_OUT;

/// How long the document may take to open before the bench gives up.
pub const LOAD_TIMEOUT: Duration = Duration::from_secs(120);
/// From the open document to the first move, so that nothing of the start is
/// in the numbers.
pub const SETTLE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Sample,
    Document(PathBuf),
    /// No script: a person uses the app for so long.
    Person(Duration),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputBenchConfig {
    pub source: Source,
    pub out: Option<PathBuf>,
    /// A board is measured in its 3D view.
    pub view_3d: bool,
    /// The moves are measured with the part selected.
    pub selected: bool,
    /// A second document, opened before the first one.
    pub also: Option<PathBuf>,
    /// The edge pan preference is off for the run.
    pub edge_pan_off: bool,
}

impl InputBenchConfig {
    /// The bench asked for by the process environment, relative paths
    /// resolved against the working directory.
    pub fn from_env() -> Option<Result<Self, String>> {
        let cwd = std::env::current_dir().unwrap_or_default();
        Self::from_vars(|key| std::env::var_os(key), &cwd)
    }

    /// `None` when neither mode is set; `Err` names a bad value.
    pub fn from_vars(
        get: impl Fn(&str) -> Option<OsString>,
        cwd: &Path,
    ) -> Option<Result<Self, String>> {
        let value = |key| get(key).filter(|value| !value.is_empty());
        let script_only = crate::input_bench_env::SCRIPT_ONLY;
        let orphan = script_only.into_iter().find(|key| value(key).is_some());
        let source = match (value(ENV_RECORD), value(ENV_DOCUMENT)) {
            (None, None) => {
                return orphan.map(|key| Err(format!("{key} needs {ENV_DOCUMENT}")));
            }
            // A recording plays no script: what only a script reads, and
            // the script's document, have nothing to do.
            (Some(_), document) if document.is_some() || orphan.is_some() => {
                let key = orphan.unwrap_or(ENV_DOCUMENT);
                return Some(Err(format!("{key} is for a script, not {ENV_RECORD}")));
            }
            (Some(raw), _) => match raw.to_str().and_then(|raw| raw.trim().parse().ok()) {
                Some(seconds) if (1..=3600).contains(&seconds) => {
                    Source::Person(Duration::from_secs(seconds))
                }
                _ => {
                    return Some(Err(format!(
                        "{ENV_RECORD} must be 1 to 3600 whole seconds, got {raw:?}"
                    )));
                }
            },
            (None, Some(document)) if document == SAMPLE => Source::Sample,
            (None, Some(document)) => {
                let document = cwd.join(PathBuf::from(document));
                if !document.is_file() {
                    return Some(Err(format!("{ENV_DOCUMENT}: no such file")));
                }
                Source::Document(document)
            }
        };
        let out = value(ENV_OUT).map(|out| cwd.join(PathBuf::from(out)));
        let view_3d = match value(ENV_VIEW) {
            None => false,
            Some(view) if view == "3d" => true,
            Some(view) => return Some(Err(format!("{ENV_VIEW} must be 3d, got {view:?}"))),
        };
        let selected = match value(ENV_SELECTED) {
            None => false,
            Some(on) if on == "1" => true,
            Some(on) => return Some(Err(format!("{ENV_SELECTED} must be 1, got {on:?}"))),
        };
        let also = match value(ENV_ALSO).map(|also| cwd.join(PathBuf::from(also))) {
            Some(also) if !also.is_file() => {
                return Some(Err(format!("{ENV_ALSO}: no such file")));
            }
            also => also,
        };
        let edge_pan_off = match value(ENV_EDGE_PAN) {
            None => false,
            Some(off) if off == "off" => true,
            Some(off) => return Some(Err(format!("{ENV_EDGE_PAN} must be off, got {off:?}"))),
        };
        Some(Ok(Self {
            source,
            out,
            view_3d,
            selected,
            also,
            edge_pan_off,
        }))
    }

    /// For a script: a folder of its own with a copy of the document, and the
    /// app's settings in there too, so that the person's are neither used nor
    /// changed. Before anything reads a setting. The document to open.
    pub fn set_up(&self, folder: &Path) -> Result<Option<PathBuf>, String> {
        if let Source::Person(_) = self.source {
            return Ok(None);
        }
        let settings = folder.join("settings");
        std::fs::create_dir_all(&settings).map_err(|error| error.to_string())?;
        crate::config_root::set_config_root_override(settings)
            .map_err(|error| format!("{error:?}"))?;
        // As on the second day: the card of the first start is closed.
        crate::fonts::write_first_run_tour_dismissed(true);
        if self.edge_pan_off {
            crate::fonts::write_edge_pan_pref(crate::app::edge_pan::EdgePanPrefs {
                enabled: false,
                ..Default::default()
            });
        }
        match &self.source {
            // A library brings its folder: its parts are files beside it.
            Source::Document(document) if is_library(document) => {
                let from = document.parent().unwrap_or(Path::new("."));
                let to = folder.join("library");
                copy_tree(from, &to).map_err(|error| error.to_string())?;
                Ok(Some(to.join(document.file_name().unwrap_or_default())))
            }
            Source::Document(document) => {
                let name = document.file_name().unwrap_or_default();
                let copy = folder.join(name);
                std::fs::copy(document, &copy).map_err(|error| error.to_string())?;
                Ok(Some(copy))
            }
            Source::Sample | Source::Person(_) => {
                let (_, sheet) = crate::sample_project::ensure_extracted(&folder.join("sample"))
                    .map_err(|error| format!("{error:#}"))?;
                Ok(Some(sheet))
            }
        }
    }
}

impl InputBenchConfig {
    /// A copy of the second document, if one is asked for, in a folder of
    /// its own beside the first one's.
    pub fn set_up_also(&self, folder: &Path) -> Result<Option<PathBuf>, String> {
        let Some(also) = &self.also else {
            return Ok(None);
        };
        let into = folder.join("also");
        let name = also.file_name().unwrap_or_default();
        if is_library(also) {
            let from = also.parent().unwrap_or(Path::new("."));
            copy_tree(from, &into).map_err(|error| error.to_string())?;
        } else {
            std::fs::create_dir_all(&into).map_err(|error| error.to_string())?;
            std::fs::copy(also, into.join(name)).map_err(|error| error.to_string())?;
        }
        Ok(Some(into.join(name)))
    }
}

fn is_library(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == "snxlib")
}

/// `from` and all in it, as `to`.
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// What the bench reports to the app.
#[derive(Debug, Clone)]
pub enum InputBenchMsg {
    /// The recording begins, or it is over.
    Recorded,
    /// Looks whether the document is open.
    Ticked(iced::time::Instant),
    /// The native window, its scale, and the labels in it.
    Located {
        window: u64,
        scale: f32,
        labels: Vec<(String, iced::Rectangle)>,
    },
    /// The check at hand did its part; the screen before and after.
    Acted(Result<Shown, String>),
    /// What it left on the screen was up to date, or not.
    Compared(Result<(), String>),
    /// The script ended; what it sent.
    Finished(Result<Vec<Sent>, String>),
    /// The pause after a theme switch is over.
    ThemeRested,
    /// The table is out.
    Written(Result<(), String>),
}

/// Where the run is.
#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    Loading { since: Option<iced::time::Instant> },
    Settling { until: iced::time::Instant },
    Running,
}

#[derive(Debug, Clone)]
pub struct InputBench {
    pub config: InputBenchConfig,
    pub phase: Phase,
    /// What the diagnostics said at the start of the run, before newer lines
    /// took its place.
    pub adapter: String,
    pub run: Option<Run>,
    /// What the script sent, kept while the app switches themes.
    pub sent: Vec<Sent>,
    /// When each theme switch was handled.
    pub themes: Vec<iced::time::Instant>,
}

/// The checks and then the script, once it is known where to point.
#[derive(Clone)]
pub struct Run {
    pub player: std::sync::Arc<std::sync::Mutex<Player>>,
    pub steps: Vec<Step>,
    pub checks: Vec<Check>,
    /// The check at hand.
    pub at: usize,
    /// What the app knew before it.
    pub before: Facts,
}

impl std::fmt::Debug for Run {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Run(check {} of {})", self.at, self.checks.len())
    }
}

impl InputBench {
    pub fn new(config: InputBenchConfig) -> Self {
        Self {
            config,
            phase: Phase::Loading { since: None },
            adapter: String::new(),
            run: None,
            sent: Vec::new(),
            themes: Vec::new(),
        }
    }
}

/// The documents to open, the bench and its folder: see
/// [`from_env_at_launch`].
pub type AtLaunch = (
    Vec<PathBuf>,
    Option<InputBenchConfig>,
    Option<tempfile::TempDir>,
);

/// The bench the environment asks for at launch, with the folder its script
/// runs in, and the documents to open: a script's own copy, after its second
/// document. Its settings are in that folder, so this comes before anything
/// reads one. `other_bench`: the pan/zoom bench was asked for too.
pub fn from_env_at_launch(
    other_bench: bool,
    startup_paths: Vec<PathBuf>,
) -> Result<AtLaunch, String> {
    let Some(config) = InputBenchConfig::from_env().transpose()? else {
        return Ok((startup_paths, None, None));
    };
    if other_bench {
        return Err(format!(
            "{} and the input bench cannot run together",
            crate::pan_zoom_bench::ENV_BOARD
        ));
    }
    let folder = tempfile::Builder::new()
        .prefix("signex-bench-")
        .tempdir()
        .map_err(|error| error.to_string())?;
    // A refusal drops the folder with it.
    let startup_paths = match config.set_up(folder.path())? {
        // The second document opens first, so the first one's tab is in
        // front.
        Some(document) => {
            let also = config.set_up_also(folder.path())?;
            also.into_iter().chain([document]).collect()
        }
        None => startup_paths,
    };
    Ok((startup_paths, Some(config), Some(folder)))
}

/// Drops what the event loop did so far.
pub fn forget() {
    log::take();
}

/// The row of the theme switches the app makes after the script.
pub const THEME_ROW: &str = "theme switch (by the app)";
/// How many, an even number so the run ends in the theme it began with.
pub const THEME_SWITCHES: usize = 10;
/// The pause after each, for the app to rest.
pub const THEME_REST: Duration = Duration::from_millis(600);

/// The rows of the table for what was `sent`, and the theme switches made
/// at `themes`.
pub fn measured(sent: &[Sent], themes: &[iced::time::Instant]) -> Vec<Row> {
    let log = log::finish();
    let mut rows = rows(sent, &log);
    rows.extend(report::app_row(THEME_ROW, themes, &log));
    rows
}

/// The rows for what a person did since [`forget`].
pub fn recorded() -> Vec<Row> {
    report::recorded_rows(&log::finish())
}

/// How long `steps` take on a computer that keeps up.
pub fn length(steps: &[Step]) -> Duration {
    steps.iter().map(|step| step.then).sum()
}

/// Moves the mouse over one window. However it ends, no button stays down.
pub struct Player {
    pointer: inject::Pointer,
    pub scale: f32,
    /// The release a button held down still needs.
    holds: Option<Action>,
}

impl Player {
    /// For the native `window`.
    pub fn new(window: u64, scale: f32) -> Result<Self, String> {
        Ok(Self {
            pointer: inject::Pointer::new(window)?,
            scale,
            holds: None,
        })
    }

    /// The window as it is on the screen.
    pub fn picture(&self) -> Result<Picture, String> {
        self.pointer.picture()
    }

    /// Plays `steps`. Blocking; not for the thread of the event loop. It ends
    /// at the first step that finds the window not in front any more, or the
    /// pointer moved by somebody else.
    pub fn play(&mut self, steps: &[Step]) -> Result<Vec<Sent>, String> {
        let played = self.play_steps(steps);
        // A run that stops lets go of the button at once.
        if played.is_err()
            && let Some(release) = self.holds
            && let Err(why) = self.send(release)
        {
            tracing::error!(why, "the input bench could not release the button");
        }
        played
    }

    fn play_steps(&mut self, steps: &[Step]) -> Result<Vec<Sent>, String> {
        // A pointer may lag behind what was sent.
        let mut sent_to = std::collections::VecDeque::new();
        let mut sent = Vec::with_capacity(steps.len());
        let mut due = std::time::Instant::now();
        let mut rested = true;
        // When the last input that the system passes on was sent: a move to
        // where the pointer already is makes no event.
        let mut awaited = None;
        let mut checked = None;
        for step in steps {
            wait_until(due);
            if rested {
                wait_for_arrival(awaited);
                wait_for_rest();
            }
            if check_due(rested, checked, std::time::Instant::now()) {
                self.pointer.still_ours()?;
                checked = Some(std::time::Instant::now());
            }
            rested = step.settles();
            let at = self.pointer.place()?;
            let ours = |to: &iced::Point| to.distance(at) <= 3.0;
            if !sent_to.is_empty() && !sent_to.iter().any(ours) {
                return Err("stopped: the mouse was moved".into());
            }
            let action = step.action.in_pixels(self.scale);
            if let Action::Move(to) = action {
                if sent_to.len() == 64 {
                    sent_to.pop_front();
                }
                sent_to.push_back(to);
            }
            let comes = !matches!(action, Action::Move(to) if to.distance(at) < 0.5);
            let at = std::time::Instant::now();
            self.send(action)?;
            if comes {
                awaited = Some(at);
            }
            sent.push(Sent {
                at,
                name: step.name,
                action,
                settles: step.settles(),
            });
            // A late step does not make the next ones come faster.
            due = due.max(at - Duration::from_millis(1)) + step.then;
        }
        wait_until(due);
        wait_for_arrival(awaited);
        Ok(sent)
    }

    fn send(&mut self, action: Action) -> Result<(), String> {
        self.holds = match action {
            Action::Press | Action::PressRight => action.release(),
            Action::Release | Action::ReleaseRight => None,
            _ => self.holds,
        };
        self.pointer.send(action)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        if let Some(release) = self.holds
            && let Err(why) = self.pointer.send(release)
        {
            tracing::error!(why, "the input bench could not release the button");
        }
    }
}

/// How often a stream of steps checks that the window is still ours: each
/// check asks the window system several times, which would slow a fast row.
const CHECK_EVERY: Duration = Duration::from_millis(50);

/// Whether the window is checked before this step: after a rest, always;
/// within a stream, every [`CHECK_EVERY`].
fn check_due(rested: bool, checked: Option<std::time::Instant>, now: std::time::Instant) -> bool {
    rested || checked.is_none_or(|at| now.duration_since(at) >= CHECK_EVERY)
}

/// Until the event loop has received what was sent last: a loop stuck in a
/// long piece of work tells nothing, and that would look like rest.
fn wait_for_arrival(sent: Option<std::time::Instant>) {
    let Some(sent) = sent else {
        return;
    };
    let give_up = std::time::Instant::now() + Duration::from_secs(30);
    while std::time::Instant::now() < give_up && !log::arrived_since(sent) {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A slow build is still drawing after the pause between two steps. The next
/// one would stand in a queue that the script made.
fn wait_for_rest() {
    let give_up = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < give_up && !log::rests() {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Sleeps, and spins at the end: a system may sleep some ms too long, and a
/// fast mouse sends every ms.
fn wait_until(due: std::time::Instant) {
    let left = due.saturating_duration_since(std::time::Instant::now());
    if left > Duration::from_millis(20) {
        std::thread::sleep(left - Duration::from_millis(20));
    }
    while std::time::Instant::now() < due {
        std::hint::spin_loop();
    }
}
