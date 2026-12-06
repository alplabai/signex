//! A timing Source draft its sheet refused (a lock, a read-only sheet) is
//! never dropped silently (#3578, #3579): the person's close of its sheet
//! and a quit ask first, and a headless end says each one. An agent's close
//! of a sheet holding any draft is refused at the close itself. Rules:
//! `docs/architecture/snxsch-timing-diagram.md`, "Properties".

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{Translatable, ids, t};

use crate::app::state::{ErrorNotice, NoticeAction, ProjectId};
use crate::app::{Message, Signex};

/// A typed timing source its sheet refused, kept in Properties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldTimingDraft {
    pub sheet: PathBuf,
    /// What Messages calls its diagram.
    pub name: String,
    /// Why the sheet refused it.
    pub reason: String,
}

/// What waits on the person's answer about held drafts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeldDraftsWait {
    /// The person's close of the tabs of these documents.
    Tabs { closing: Vec<PathBuf> },
    /// Close Project.
    Project(ProjectId),
    /// A quit.
    Quit,
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

impl Signex {
    /// The refused timing drafts of the sheets `matches` picks.
    pub(crate) fn held_timing_drafts_where(
        &self,
        matches: &dyn Fn(&Path) -> bool,
    ) -> Vec<HeldTimingDraft> {
        (self.timing_drafts())
            .filter(|draft| draft.refused && matches(&draft.sheet))
            .map(|draft| HeldTimingDraft {
                sheet: draft.sheet.clone(),
                name: self.timing_draft_label(draft),
                reason: draft.refusal.clone().unwrap_or_default(),
            })
            .collect()
    }

    /// Land the timing drafts of the sheets `matches` picks; the refused
    /// ones stay in their Properties and are returned.
    fn land_timing_drafts_holding(
        &mut self,
        matches: &dyn Fn(&Path) -> bool,
    ) -> Vec<HeldTimingDraft> {
        self.commit_timing_drafts_where(matches);
        self.held_timing_drafts_where(matches)
    }

    /// The person's close of the tabs `indices`: their sheets' timing drafts
    /// land first, and when one is refused the close asks and closes nothing
    /// yet. `true` when it asked.
    pub(crate) fn ask_before_closing_tabs(&mut self, indices: &[usize]) -> bool {
        let tabs = &self.document_state.tabs;
        let closing: Vec<PathBuf> = (indices.iter())
            .filter_map(|&index| tabs.get(index))
            .map(|tab| tab.path.clone())
            .collect();
        let picks = |sheet: &Path| closing.iter().any(|path| path == sheet);
        let held = self.land_timing_drafts_holding(&picks);
        if held.is_empty() {
            return false;
        }
        self.ask_about_held_timing_drafts(held, HeldDraftsWait::Tabs { closing });
        true
    }

    /// The person's close of `sheet`'s tab, its drafts just tried: a refused
    /// one asks instead. `true` when it asked.
    pub(crate) fn ask_if_held_on(&mut self, sheet: &Path) -> bool {
        let held = self.held_timing_drafts_where(&|s: &Path| s == sheet);
        if held.is_empty() {
            return false;
        }
        let closing = vec![sheet.to_path_buf()];
        self.ask_about_held_timing_drafts(held, HeldDraftsWait::Tabs { closing });
        true
    }

    /// Close Project of `project`: a refused timing draft on one of its
    /// sheets asks first. `true` when it asked.
    pub(crate) fn ask_before_closing_project(&mut self, project: ProjectId) -> bool {
        let state = &self.document_state;
        let sheets: Vec<PathBuf> = (self.timing_draft_sheets().into_iter())
            .filter(|sheet| {
                state
                    .document_project(sheet)
                    .is_some_and(|p| p.id == project)
            })
            .collect();
        let picks = |sheet: &Path| sheets.iter().any(|path| path == sheet);
        let held = self.land_timing_drafts_holding(&picks);
        if held.is_empty() {
            return false;
        }
        self.ask_about_held_timing_drafts(held, HeldDraftsWait::Project(project));
        true
    }

    /// A quit, after `prepare_quit` tried every draft again: a refused one
    /// asks first. Save All cannot write it, so the card offers none.
    /// `true` when it asked.
    pub(crate) fn ask_before_quitting_with_held_drafts(&mut self) -> bool {
        let held = self.held_timing_drafts_where(&|_: &Path| true);
        if held.is_empty() {
            return false;
        }
        self.ask_about_held_timing_drafts(held, HeldDraftsWait::Quit);
        true
    }

    /// The card over `held`, with `wait` waiting on its answer: one line per
    /// draft, its sheet and why the sheet refused it.
    fn ask_about_held_timing_drafts(&mut self, held: Vec<HeldTimingDraft>, wait: HeldDraftsWait) {
        let i18n = &self.ui_state.i18n;
        let lines: Vec<String> = (held.iter())
            .map(|draft| {
                t!(i18n, ids::TIMING_DRAFT_HELD_LINE,
                    "sheet" => file_name(&draft.sheet),
                    "name" => draft.name.as_str(),
                    "reason" => draft.reason.as_str())
                .into_string()
            })
            .collect();
        let detail =
            Translatable::new(ids::TIMING_DRAFT_HELD_DETAIL).arg("drafts", lines.join("; "));
        let mut notice = ErrorNotice::new(ids::TIMING_DRAFT_HELD_TITLE, detail);
        notice.note = Some(match wait {
            HeldDraftsWait::Tabs { .. } => ids::TIMING_DRAFT_HELD_CLOSE_NOTE,
            HeldDraftsWait::Project(_) => ids::TIMING_DRAFT_HELD_PROJECT_NOTE,
            HeldDraftsWait::Quit => ids::TIMING_DRAFT_HELD_QUIT_NOTE,
        });
        notice.action = Some(NoticeAction::HeldTimingDrafts { held, wait });
        self.document_view.error_notice = Some(notice);
    }

    /// The held drafts' card, taken down: what it held and what waits.
    fn take_held_drafts_card(&mut self) -> Option<(Vec<HeldTimingDraft>, HeldDraftsWait)> {
        let notice = self.document_view.error_notice.take_if(|notice| {
            matches!(notice.action, Some(NoticeAction::HeldTimingDrafts { .. }))
        })?;
        match notice.action {
            Some(NoticeAction::HeldTimingDrafts { held, wait }) => Some((held, wait)),
            _ => None,
        }
    }

    /// Keep open: the held drafts' sheets stay open with their drafts, and
    /// the other tabs the close named close.
    pub(crate) fn held_drafts_kept_open(&mut self) -> Task<Message> {
        let Some((held, wait)) = self.take_held_drafts_card() else {
            return Task::none();
        };
        match wait {
            HeldDraftsWait::Tabs { closing } => {
                let rest: Vec<PathBuf> = (closing.into_iter())
                    .filter(|path| !held.iter().any(|draft| &draft.sheet == path))
                    .collect();
                self.close_tabs_of(&rest)
            }
            // Not offered there: the project or the app stays open.
            HeldDraftsWait::Project(_) | HeldDraftsWait::Quit => Task::none(),
        }
    }

    /// Discard draft: the held drafts are dropped, each said in Messages,
    /// then the close or quit goes on.
    pub(crate) fn held_drafts_discarded(&mut self) -> Task<Message> {
        let Some((held, wait)) = self.take_held_drafts_card() else {
            return Task::none();
        };
        let sheets: Vec<PathBuf> = held.into_iter().map(|draft| draft.sheet).collect();
        self.drop_timing_drafts_where(&|sheet: &Path| sheets.iter().any(|path| path == sheet));
        match wait {
            HeldDraftsWait::Tabs { closing } => self.close_tabs_of(&closing),
            HeldDraftsWait::Project(project) => self.close_project_by_id(project),
            HeldDraftsWait::Quit => self.handle_app_quit_requested(),
        }
    }

    /// The person's close of every tab of the documents `paths`, the last
    /// first so the indices still to visit stay where they were.
    fn close_tabs_of(&mut self, paths: &[PathBuf]) -> Task<Message> {
        let indices: Vec<usize> = (self.document_state.tabs.iter().enumerate())
            .filter(|(_, tab)| paths.contains(&tab.path))
            .map(|(index, _)| index)
            .rev()
            .collect();
        let tasks: Vec<Task<Message>> = (indices.into_iter())
            .map(|index| self.close_tab_parking_dirty(index))
            .collect();
        Task::batch(tasks)
    }

    /// What a headless end says for each refused timing draft it leaves
    /// unwritten: the caller exits with a failure status when there is any
    /// (`docs/CLI.md`, the exit code).
    pub fn unwritten_timing_draft_lines(&self) -> Vec<String> {
        (self.held_timing_drafts_where(&|_: &Path| true).into_iter())
            .map(|draft| {
                t!(self.ui_state.i18n, ids::TIMING_DRAFT_UNWRITTEN_AT_END,
                    "name" => draft.name,
                    "sheet" => draft.sheet.display().to_string(),
                    "reason" => draft.reason)
                .into_string()
            })
            .collect()
    }

    /// A headless session ends: each refused timing draft is said in
    /// Messages (#3579), whole: the full path would push the reason past
    /// the 160-byte record cut. `signex-cli` prints it on standard error.
    pub(crate) fn say_unwritten_timing_drafts(&self) {
        for line in self.unwritten_timing_draft_lines() {
            crate::diagnostics::log_worded_warning(line);
        }
    }
}
