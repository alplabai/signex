//! Replace with another font... across the project, the power rail rename's
//! steps (`rail_rename/apply.rs`): read the project's sheets, state the closed
//! ones holding the family again, then change every sheet holding it as one
//! undo group. A read overtaken by a document opened, saved, closed or moved,
//! or by a closed sheet written on disk, is read again, a bounded number of
//! times; a stale read is never applied. Anything else that stops it changes
//! nothing and is said in Messages.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_engine::font_uses::{
    body_texts_asking_for, has_replaceable_text, replace_family_commands,
};
use signex_i18n::{MessageId, ids, t};
use signex_types::schematic::SchematicSheet;

use super::MissingFontMsg;
use crate::app::path_op_jobs::run_blocking;
use crate::app::project_sheets::{DiskStamps, ProjectSheetPlan, fold_key, plan_project_sheets_for};
use crate::app::sheet_write::{SheetWrite, SheetWriteRefusal, disk_changed};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex, UndoGroupKind};
use crate::library::closed_sheets::FileStamp;

/// The grouped write's log label.
const LABEL: &str = "Replace font";

/// Reads a Replace may start before it gives up on sheets that keep changing.
pub(super) const MAX_READS: u8 = 3;

/// One Replace: the notice's sheet, the missing family and the one picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontReplace {
    pub(crate) sheet: PathBuf,
    pub(crate) family: String,
    pub(crate) with: String,
    /// Reads started and superseded so far.
    pub(crate) attempts: u8,
}

/// The project as a Replace's read found it.
#[derive(Debug, Default)]
pub struct FontSheetsRead {
    /// The project's sheets an engine held when the read started.
    pub(crate) open: Vec<PathBuf>,
    /// The closed sheets holding the family.
    pub(crate) loaded: HashMap<PathBuf, SchematicSheet>,
    /// The stamp of each `loaded` file, taken just before it was read.
    pub(crate) stamps: DiskStamps,
    /// Sheets that exist but could not be parsed: `(path, why)`.
    pub(crate) unreadable: Vec<(PathBuf, String)>,
    /// The symbol body texts of the closed sheets asking for the family,
    /// which the Replace leaves; a sheet holding only those is not loaded.
    pub(crate) body_texts: usize,
}

/// The Replace whose read is running.
struct RunningReplace {
    job: u64,
    replace: FontReplace,
    /// The project of the notice's sheet when the read started.
    project: ProjectId,
    epoch: u64,
    read: Option<Arc<FontSheetsRead>>,
}

/// Replaces waiting for their project's sheets, one running at a time.
#[derive(Default)]
pub struct FontReplaces {
    queue: VecDeque<FontReplace>,
    running: Option<RunningReplace>,
    next_job: u64,
}

impl FontReplaces {
    fn is_running(&self, job: u64) -> bool {
        self.running.as_ref().is_some_and(|r| r.job == job)
    }
}

/// Why a Replace changed nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ReplaceProblem {
    Stale,
    ReadFailed(String),
    Unreadable(PathBuf),
    /// A sheet of the Replace is also part of another open project, named
    /// (its file name) when it is known (#3401 Q11).
    Shared(PathBuf, Option<String>),
    Refused(SheetWriteRefusal),
}

impl ReplaceProblem {
    /// The catalog line, the text its `$path` shows and its `$project`.
    fn why(&self, i18n: &signex_i18n::I18n) -> (MessageId, String, String) {
        let shown = |path: &PathBuf| path.display().to_string();
        let (id, path) = match self {
            Self::Shared(path, other) => {
                let project = other.clone().unwrap_or_else(|| {
                    t!(i18n, ids::PROJECT_FONTS_REPLACE_ANOTHER_PROJECT).into_string()
                });
                return (ids::PROJECT_FONTS_REPLACE_WHY_SHARED, shown(path), project);
            }
            Self::Stale => (ids::PROJECT_FONTS_REPLACE_WHY_STALE, String::new()),
            Self::ReadFailed(why) => (ids::PROJECT_FONTS_REPLACE_WHY_READ_FAILED, why.clone()),
            Self::Unreadable(p) => (ids::PROJECT_FONTS_REPLACE_WHY_UNREADABLE, shown(p)),
            Self::Refused(SheetWriteRefusal::Busy(p)) => {
                (ids::PROJECT_FONTS_REPLACE_WHY_BUSY, shown(p))
            }
            Self::Refused(SheetWriteRefusal::ReadOnly(p)) => {
                (ids::PROJECT_FONTS_REPLACE_WHY_READ_ONLY, shown(p))
            }
            Self::Refused(SheetWriteRefusal::NotLoaded(p)) => {
                (ids::PROJECT_FONTS_REPLACE_WHY_NOT_LOADED, shown(p))
            }
            Self::Refused(SheetWriteRefusal::NotChanged(p)) => {
                (ids::PROJECT_FONTS_REPLACE_WHY_NOT_CHANGED, shown(p))
            }
        };
        (id, path, String::new())
    }
}

/// The disk half: the project's sheets an engine holds, and copies of the
/// closed ones asking for `family` with the stamps they were read at.
fn read_font_sheets(
    plan: &ProjectSheetPlan,
    open: &HashSet<PathBuf>,
    family: &str,
) -> FontSheetsRead {
    let fold = plan.fold();
    let held: HashMap<String, &PathBuf> = open.iter().map(|p| (fold_key(p, fold), p)).collect();
    let (set, mut read_stamps) = plan.assemble_stamped_by_fold();
    let mut read = FontSheetsRead {
        unreadable: set.unreadable,
        ..FontSheetsRead::default()
    };
    for (path, sheet) in set.sheets {
        // The engine's spelling: the walk has the sheet symbol's.
        if let Some(held_path) = held.get(&fold_key(&path, fold)) {
            read.open.push((*held_path).clone());
            continue;
        }
        read.body_texts += body_texts_asking_for(&sheet, family);
        if has_replaceable_text(&sheet, family) {
            let stamp = read_stamps.remove(&path).flatten();
            read.stamps.insert(path.clone(), stamp);
            read.loaded.insert(path, sheet);
        }
    }
    read
}

impl Signex {
    /// Replace with another font...: every text of the project of the sheet
    /// at `document` that asks for `family` asks for `with` instead, as one
    /// undo step (Caner, 2026-12-02, #3401 Q1). A sheet in no project is the
    /// whole scope and changes at once; a project's Replace is queued for
    /// [`Self::start_font_replace`], which reads its sheets first.
    pub(crate) fn replace_missing_font(
        &mut self,
        document: &Path,
        family: &str,
        with: &str,
    ) -> Task<Message> {
        let with = with.trim();
        if with.is_empty() {
            return Task::none();
        }
        let replace = FontReplace {
            sheet: document.to_path_buf(),
            family: family.to_string(),
            with: with.to_string(),
            attempts: 0,
        };
        if self.document_state.document_project(document).is_some() {
            self.document_view.font_replaces.queue.push_back(replace);
            return Task::none();
        }
        if !self.document_state.engines.contains_key(document) {
            self.log_font_sheet_not_open(document);
            return Task::none();
        }
        let kept = self.open_body_texts([document], family);
        let edits = BTreeMap::from([(document.to_path_buf(), ())]);
        self.write_font_replace(&replace, edits, &HashMap::new(), kept);
        Task::none()
    }

    /// Start the next queued Replace's read, unless one is running. Run by
    /// the update loop after every message.
    pub(crate) fn start_font_replace(&mut self) -> Task<Message> {
        let state = &mut self.document_view.font_replaces;
        if state.running.is_some() {
            return Task::none();
        }
        let Some(replace) = state.queue.pop_front() else {
            return Task::none();
        };
        // The project closed while the Replace waited.
        let Some(project) = (self.document_state)
            .document_project(&replace.sheet)
            .map(|p| p.id)
        else {
            self.refuse_font_replace(&replace, &ReplaceProblem::Stale);
            return Task::none();
        };
        let plan = plan_project_sheets_for(&self.document_state, &replace.sheet);
        let open: HashSet<PathBuf> = self.document_state.engines.keys().cloned().collect();
        let epoch = self.document_state.documents_epoch;
        let from = replace.family.clone();
        let state = &mut self.document_view.font_replaces;
        state.next_job += 1;
        let job = state.next_job;
        state.running = Some(RunningReplace {
            job,
            replace,
            project,
            epoch,
            read: None,
        });
        Task::perform(
            run_blocking(move || read_font_sheets(&plan, &open, &from)),
            move |result| {
                Message::from(MissingFontMsg::ReplaceRead {
                    job,
                    result: result.map(Arc::new),
                })
            },
        )
    }

    pub(super) fn font_replace_read(
        &mut self,
        job: u64,
        result: Result<Arc<FontSheetsRead>, String>,
    ) -> Task<Message> {
        if !self.document_view.font_replaces.is_running(job) {
            return Task::none();
        }
        let read = match result {
            Ok(read) => read,
            Err(why) => {
                self.stop_font_replace(&ReplaceProblem::ReadFailed(why));
                return Task::none();
            }
        };
        if self.font_replace_is_stale() {
            self.read_font_replace_again();
            return Task::none();
        }
        // An unreadable sheet may hold texts in the family: all or nothing.
        if let Some((path, _)) = read.unreadable.first() {
            self.stop_font_replace(&ReplaceProblem::Unreadable(path.clone()));
            return Task::none();
        }
        let to_check: Vec<(PathBuf, Option<FileStamp>)> =
            read.stamps.iter().map(|(p, s)| (p.clone(), *s)).collect();
        if to_check.is_empty() {
            self.write_running_font_replace(&read);
            return Task::none();
        }
        if let Some(running) = self.document_view.font_replaces.running.as_mut() {
            running.read = Some(read);
        }
        Task::perform(
            run_blocking(move || disk_changed(&to_check)),
            move |result| Message::from(MissingFontMsg::ReplaceDiskChecked { job, result }),
        )
    }

    pub(super) fn font_replace_disk_checked(
        &mut self,
        job: u64,
        result: Result<Vec<PathBuf>, String>,
    ) {
        if !self.document_view.font_replaces.is_running(job) {
            return;
        }
        match result {
            Err(why) => self.stop_font_replace(&ReplaceProblem::ReadFailed(why)),
            Ok(changed) if !changed.is_empty() || self.font_replace_is_stale() => {
                self.read_font_replace_again();
            }
            Ok(_) => {
                let running = self.document_view.font_replaces.running.as_ref();
                if let Some(read) = running.and_then(|r| r.read.clone()) {
                    self.write_running_font_replace(&read);
                }
            }
        }
    }

    /// A document was opened, saved, closed or moved since the read.
    fn font_replace_is_stale(&self) -> bool {
        let epoch = self.document_state.documents_epoch;
        (self.document_view.font_replaces.running.as_ref()).is_some_and(|r| r.epoch != epoch)
    }

    /// Put the running Replace back to be read again, a bounded number of
    /// times; past that it is refused, its stale read never applied.
    fn read_font_replace_again(&mut self) {
        let Some(running) = self.document_view.font_replaces.running.take() else {
            return;
        };
        let mut replace = running.replace;
        replace.attempts += 1;
        if replace.attempts >= MAX_READS {
            self.refuse_font_replace(&replace, &ReplaceProblem::Stale);
        } else {
            self.document_view.font_replaces.queue.push_front(replace);
        }
    }

    fn stop_font_replace(&mut self, problem: &ReplaceProblem) {
        if let Some(running) = self.document_view.font_replaces.running.take() {
            self.refuse_font_replace(&running.replace, problem);
        }
    }

    /// The running Replace's read holds: change its sheets.
    fn write_running_font_replace(&mut self, read: &FontSheetsRead) {
        if let Some(running) = self.document_view.font_replaces.running.take() {
            self.write_read_font_replace(&running.replace, running.project, read);
        }
    }

    /// Every sheet asking for the family now: the open ones by their live
    /// document, the closed ones as read, and the notice's sheet. A sheet
    /// also part of another open project refuses the whole Replace before
    /// any write, as the rail rename does (Caner, 2026-12-02, #3401 Q11).
    fn write_read_font_replace(
        &mut self,
        replace: &FontReplace,
        project: ProjectId,
        read: &FontSheetsRead,
    ) {
        let engines = &self.document_state.engines;
        let asks = |path: &PathBuf| {
            (engines.get(path))
                .is_some_and(|engine| has_replaceable_text(engine.document(), &replace.family))
        };
        let open = (read.open.iter())
            .chain(std::iter::once(&replace.sheet))
            .filter(|path| asks(path))
            .cloned();
        let edits: BTreeMap<PathBuf, ()> = open
            .chain(read.loaded.keys().cloned())
            .map(|path| (path, ()))
            .collect();
        if let Some(problem) = self.shared_font_sheet(project, &edits) {
            self.refuse_font_replace(replace, &problem);
            return;
        }
        let open = (read.open.iter()).chain(std::iter::once(&replace.sheet));
        let open = open.map(PathBuf::as_path);
        let kept = read.body_texts + self.open_body_texts(open, &replace.family);
        self.write_font_replace(replace, edits, &read.loaded, kept);
    }

    /// How many symbol body texts asking for `family` the open sheets among
    /// `paths` hold, each sheet counted once.
    fn open_body_texts<'a>(
        &self,
        paths: impl IntoIterator<Item = &'a Path>,
        family: &str,
    ) -> usize {
        let paths: HashSet<&Path> = paths.into_iter().collect();
        let engines = &self.document_state.engines;
        (paths.into_iter())
            .filter_map(|path| engines.get(path))
            .map(|engine| body_texts_asking_for(engine.document(), family))
            .sum()
    }

    /// The first sheet of `edits` another open project also holds, with
    /// that project's name when it is known.
    fn shared_font_sheet(
        &self,
        project: ProjectId,
        edits: &BTreeMap<PathBuf, ()>,
    ) -> Option<ReplaceProblem> {
        edits.keys().find_map(|path| {
            let other = self.project_sharing(project, path)?;
            let name = (other.and_then(|id| self.document_state.project_by_id(id))).map(|p| {
                let named = p.data.name.trim();
                if named.is_empty() {
                    p.path.display().to_string()
                } else {
                    named.to_string()
                }
            });
            Some(ReplaceProblem::Shared(path.clone(), name))
        })
    }

    /// One undo group over `edits`, all or nothing. `kept` is how many symbol
    /// body texts of the scope ask for the family: the Replace leaves them,
    /// and its answer says so.
    fn write_font_replace(
        &mut self,
        replace: &FontReplace,
        edits: BTreeMap<PathBuf, ()>,
        loaded: &HashMap<PathBuf, SchematicSheet>,
        kept: usize,
    ) {
        if edits.is_empty() {
            self.log_no_replace_texts(replace, kept);
            return;
        }
        let write = SheetWrite {
            label: LABEL,
            outcome: "changed",
            kind: UndoGroupKind::FontReplace,
            loaded,
        };
        let (from, to) = (replace.family.as_str(), replace.with.as_str());
        match self.write_sheets_as_group(&write, edits, |doc, _| {
            replace_family_commands(doc, from, to)
        }) {
            Ok(0) => self.log_no_replace_texts(replace, kept),
            Ok(sheets) => {
                let line = t!(
                    &self.ui_state.i18n,
                    ids::PROJECT_FONTS_REPLACED,
                    "family" => from,
                    "with" => to,
                    "sheets" => sheets
                );
                crate::diagnostics::log_info(line.into_string());
                self.log_kept_body_texts(replace, kept);
                self.report_missing_fonts_for_active_document();
            }
            Err(refusal) => self.refuse_font_replace(replace, &ReplaceProblem::Refused(refusal)),
        }
    }

    /// Say how many symbol body texts keep the family, if any: they are
    /// changed in the library symbol, not by the Replace (#4401).
    fn log_kept_body_texts(&self, replace: &FontReplace, kept: usize) {
        if kept == 0 {
            return;
        }
        let line = t!(
            &self.ui_state.i18n,
            ids::PROJECT_FONTS_BODY_TEXTS_KEPT,
            "family" => replace.family.as_str(),
            "count" => kept
        );
        crate::diagnostics::log_info(line.into_string());
    }

    /// Say that no text asks for the family any more: on the sheet when it is
    /// in no project, else in the project. When symbol body texts still ask
    /// for it, say that instead.
    fn log_no_replace_texts(&self, replace: &FontReplace, kept: usize) {
        if kept > 0 {
            self.log_kept_body_texts(replace, kept);
            return;
        }
        if self
            .document_state
            .document_project(&replace.sheet)
            .is_none()
        {
            self.log_no_font_texts(&replace.sheet, &replace.family);
            return;
        }
        let line = t!(
            &self.ui_state.i18n,
            ids::PROJECT_FONTS_NO_TEXTS_IN_PROJECT,
            "family" => replace.family.as_str()
        );
        crate::diagnostics::log_info(line.into_string());
    }

    /// Say in Messages that nothing changed and why; the line is kept whole,
    /// since the reason follows a sheet's path.
    fn refuse_font_replace(&self, replace: &FontReplace, problem: &ReplaceProblem) {
        let (id, path, project) = problem.why(&self.ui_state.i18n);
        let why = t!(&self.ui_state.i18n, id, "path" => path, "project" => project).into_string();
        crate::diagnostics::log_worded_warning(
            t!(
                &self.ui_state.i18n,
                ids::PROJECT_FONTS_REPLACE_REFUSED,
                "family" => replace.family.as_str(),
                "with" => replace.with.as_str(),
                "why" => why.as_str()
            )
            .into_string(),
        );
    }
}
