//! A timing Source draft its sheet refused (a lock, a read-only sheet) is
//! never dropped silently (#3578, #3579): the person's close of its sheet,
//! Remove from Project, a branch switch and a quit ask first, and a headless
//! end says each one. An agent's or a typed close of a sheet holding one is
//! refused at the close itself. Rules:
//! `docs/architecture/snxsch-timing-diagram.md`, "Properties".

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{Translatable, ids, t};
use uuid::Uuid;

use crate::app::project_git::SwitchRequest;
use crate::app::state::{ErrorNotice, NoticeAction, ProjectId};
use crate::app::{Message, RemoveChoice, Signex};
use crate::panels::TimingSource;

/// A typed timing source its sheet refused, kept in Properties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldTimingDraft {
    pub sheet: PathBuf,
    pub diagram: Uuid,
    /// What Messages calls its diagram.
    pub name: String,
    /// Why the sheet refused it.
    pub reason: String,
}

/// What waits on the person's answer about held drafts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeldDraftsWait {
    /// The person's close of the tabs of these documents; `cancels_reads`
    /// for Close All, which cancels the reads in flight first.
    Tabs {
        closing: Vec<PathBuf>,
        cancels_reads: bool,
    },
    /// Close Project.
    Project(ProjectId),
    /// Close Project asked again once its sheet read landed: its
    /// before-close Export Jobs already ran, so they do not run again.
    ProjectAfterRead(ProjectId),
    /// A quit.
    Quit,
    /// A branch switch, not started yet.
    BranchSwitch(Box<SwitchRequest>),
    /// Remove from Project's choice on the dialog for `target`, which stays
    /// open meanwhile.
    Remove {
        choice: RemoveChoice,
        target: PathBuf,
    },
}

impl HeldDraftsWait {
    /// The card's sentence after the list: what its choices do.
    fn note(&self) -> signex_i18n::MessageId {
        match self {
            Self::Tabs { .. } => ids::TIMING_DRAFT_HELD_CLOSE_NOTE,
            Self::Project(_) | Self::ProjectAfterRead(_) => ids::TIMING_DRAFT_HELD_PROJECT_NOTE,
            Self::Quit => ids::TIMING_DRAFT_HELD_QUIT_NOTE,
            Self::BranchSwitch(_) => ids::TIMING_DRAFT_HELD_SWITCH_NOTE,
            Self::Remove { .. } => ids::TIMING_DRAFT_HELD_REMOVE_NOTE,
        }
    }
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
                diagram: draft.diagram,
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
    /// yet. `cancels_reads`: Close All, replayed the same way. `true` when it
    /// asked.
    pub(crate) fn ask_before_closing_tabs(
        &mut self,
        indices: &[usize],
        cancels_reads: bool,
    ) -> bool {
        let tabs = &self.document_state.tabs;
        let closing: Vec<PathBuf> = (indices.iter())
            .filter_map(|&index| tabs.get(index))
            .map(|tab| tab.path.clone())
            .collect();
        let picks = |sheet: &Path| closing.iter().any(|path| path == sheet);
        let held = self.land_timing_drafts_holding(&picks);
        let wait = HeldDraftsWait::Tabs {
            closing,
            cancels_reads,
        };
        self.ask_if_any(held, wait)
    }

    /// The person's close of `sheet`'s tab, its drafts just tried: a refused
    /// one asks instead. `true` when it asked.
    pub(crate) fn ask_if_held_on(&mut self, sheet: &Path) -> bool {
        let held = self.held_timing_drafts_where(&|s: &Path| s == sheet);
        let wait = HeldDraftsWait::Tabs {
            closing: vec![sheet.to_path_buf()],
            cancels_reads: false,
        };
        self.ask_if_any(held, wait)
    }

    /// Close Project of `project`: a refused timing draft on a sheet it
    /// closes asks first, a sheet its tabs hold or its files list. `true`
    /// when it asked. `after_read`: asked again once its sheet read landed,
    /// past its before-close Export Jobs.
    pub(crate) fn ask_before_closing_project(
        &mut self,
        project: ProjectId,
        after_read: bool,
    ) -> bool {
        let state = &self.document_state;
        let tabs: Vec<PathBuf> = (state.tabs.iter())
            .filter(|tab| tab.project_id == Some(project))
            .map(|tab| tab.path.clone())
            .collect();
        let sheets: Vec<PathBuf> = (self.timing_draft_sheets().into_iter())
            .filter(|sheet| {
                tabs.contains(sheet)
                    || (state.document_project(sheet)).is_some_and(|p| p.id == project)
            })
            .collect();
        let picks = |sheet: &Path| sheets.iter().any(|path| path == sheet);
        let held = self.land_timing_drafts_holding(&picks);
        let wait = if after_read {
            HeldDraftsWait::ProjectAfterRead(project)
        } else {
            HeldDraftsWait::Project(project)
        };
        self.ask_if_any(held, wait)
    }

    /// A branch switch of the repository at `request.root`, before it
    /// starts: a refused timing draft under it asks first, since the switch
    /// closes and reopens its projects. `true` when it asked.
    pub(crate) fn ask_before_switching_branch(&mut self, request: &SwitchRequest) -> bool {
        let root = request.root.clone();
        let held = self.held_timing_drafts_where(&|sheet: &Path| sheet.starts_with(&root));
        let wait = HeldDraftsWait::BranchSwitch(Box::new(request.clone()));
        self.ask_if_any(held, wait)
    }

    /// Remove from Project of `target` (a sheet, or a folder holding some):
    /// its timing drafts land first, so the unsaved prompt sees them, and a
    /// refused one asks. `true` when it asked.
    pub(crate) fn ask_before_removing(&mut self, target: &Path, choice: RemoveChoice) -> bool {
        let under = |sheet: &Path| sheet.starts_with(target);
        let held = self.land_timing_drafts_holding(&under);
        let wait = HeldDraftsWait::Remove {
            choice,
            target: target.to_path_buf(),
        };
        self.ask_if_any(held, wait)
    }

    /// A quit, after `prepare_quit` tried every draft again: a refused one
    /// asks first. Save All cannot write it, so the card offers none.
    /// `true` when it asked.
    pub(crate) fn ask_before_quitting_with_held_drafts(&mut self) -> bool {
        let held = self.held_timing_drafts_where(&|_: &Path| true);
        self.ask_if_any(held, HeldDraftsWait::Quit)
    }

    /// The card over `held` when there is any. `true` when the caller
    /// waits: the card is up, or another card waits on its own choice.
    fn ask_if_any(&mut self, held: Vec<HeldTimingDraft>, wait: HeldDraftsWait) -> bool {
        if held.is_empty() {
            return false;
        }
        self.ask_about_held_timing_drafts(held, wait);
        true
    }

    /// Where Messages and the card name `sheet`: its path in its project,
    /// else its whole path, so two sheets of one name read apart.
    fn sheet_place(&self, sheet: &Path) -> String {
        let project = self.document_state.document_project(sheet);
        let inner = project.and_then(|project| sheet.strip_prefix(project.dir()).ok());
        inner.unwrap_or(sheet).display().to_string()
    }

    /// The card over `held`, with `wait` waiting on its answer: one line per
    /// draft, its sheet and why the sheet refused it. A card already up
    /// with a choice of its own is not replaced: the close or quit waits,
    /// Messages says so, and it comes back once that card is answered
    /// (`resume_held_drafts_wait`, #3579).
    fn ask_about_held_timing_drafts(&mut self, held: Vec<HeldTimingDraft>, wait: HeldDraftsWait) {
        if self.a_choice_card_waits() {
            self.queue_held_drafts_wait(&held, wait);
            return;
        }
        let lines: Vec<String> = (held.iter())
            .map(|draft| {
                t!(self.ui_state.i18n, ids::TIMING_DRAFT_HELD_LINE,
                    "sheet" => self.sheet_place(&draft.sheet),
                    "name" => draft.name.as_str(),
                    "reason" => draft.reason.as_str())
                .into_string()
            })
            .collect();
        let detail =
            Translatable::new(ids::TIMING_DRAFT_HELD_DETAIL).arg("drafts", lines.join("; "));
        let mut notice = ErrorNotice::new(ids::TIMING_DRAFT_HELD_TITLE, detail);
        notice.note = Some(wait.note());
        self.ui_state.timing.shown_held = Some(wait.clone());
        notice.action = Some(NoticeAction::HeldTimingDrafts { held, wait });
        self.document_view.error_notice = Some(notice);
    }

    /// The held-drafts card was dismissed (Cancel, Esc, its window closed):
    /// what it asked about does not come back.
    pub(crate) fn held_drafts_card_dismissed(&mut self) {
        let shown = self.document_view.error_notice.as_ref();
        if shown.is_some_and(|n| matches!(n.action, Some(NoticeAction::HeldTimingDrafts { .. }))) {
            self.ui_state.timing.shown_held = None;
        }
    }

    /// A held-drafts card that went without an answer (another card set
    /// over it, by a task or a handler) puts its request back at the head
    /// of the queue, so it is never forgotten.
    fn requeue_replaced_held_card(&mut self) {
        let Some(wait) = self.ui_state.timing.shown_held.clone() else {
            return;
        };
        let up = (self.document_view.error_notice.as_ref()).is_some_and(|notice| {
            matches!(&notice.action, Some(NoticeAction::HeldTimingDrafts { wait: w, .. }) if *w == wait)
        });
        if up {
            return;
        }
        self.ui_state.timing.shown_held = None;
        let queue = &mut self.ui_state.timing.waiting_held;
        if !queue.contains(&wait) {
            queue.push_front(wait);
        }
    }

    /// Whether a card waiting on a choice is up: File Changed on Disk, a
    /// trust or Save Project As card, or a held-drafts card of its own. A
    /// queued File Changed on Disk card waiting for its re-check counts as
    /// up, so nothing resumes ahead of it (#3749).
    fn a_choice_card_waits(&self) -> bool {
        let view = &self.document_view;
        view.disk_card_recheck.is_some()
            || (view.error_notice.as_ref()).is_some_and(|notice| notice.action.is_some())
    }

    /// `wait` waits behind the card that is up: queued once, in order, and
    /// said in Messages. The same request again, or the one the card up is
    /// asking about, is not queued twice.
    fn queue_held_drafts_wait(&mut self, held: &[HeldTimingDraft], wait: HeldDraftsWait) {
        let shown =
            (self.document_view.error_notice.as_ref()).and_then(|notice| match &notice.action {
                Some(NoticeAction::HeldTimingDrafts { wait, .. }) => Some(wait),
                _ => None,
            });
        let queue = &self.ui_state.timing.waiting_held;
        if shown == Some(&wait) || queue.contains(&wait) {
            return;
        }
        for draft in held {
            crate::diagnostics::log_worded_warning(
                t!(self.ui_state.i18n, ids::TIMING_DRAFT_HELD_WAITING,
                    "sheet" => self.sheet_place(&draft.sheet))
                .into_string(),
            );
        }
        self.ui_state.timing.waiting_held.push_back(wait);
    }

    /// Run after every message: the closes, quits, branch switches and
    /// Removes that waited behind a card come back, in order, once no card
    /// waits on a choice; each until one asks again (its card is then up,
    /// and the rest wait for its answer). A branch switch's checkout holds
    /// the rest until it ends, as the app is modal meanwhile.
    pub(crate) fn resume_held_drafts_wait(&mut self) -> Task<Message> {
        self.requeue_replaced_held_card();
        let mut tasks = Vec::new();
        while !self.a_choice_card_waits() && self.document_state.branch_switch.is_none() {
            let Some(wait) = self.ui_state.timing.waiting_held.pop_front() else {
                break;
            };
            // A quit that does not exit (its unsaved prompt) lets the rest
            // wait for the next message.
            let quit = wait == HeldDraftsWait::Quit;
            tasks.push(self.resume_one_held_drafts_wait(wait));
            if quit {
                break;
            }
        }
        Task::batch(tasks)
    }

    /// Whether the open Remove dialog is the one for `target`.
    fn remove_dialog_targets(&self, target: &Path) -> bool {
        (self.ui_state.remove_dialog.as_ref()).is_some_and(|d| d.target_path == target)
    }

    /// One waiting request through its own entry, which tries the drafts
    /// again and asks about what is still refused; what the answer closed
    /// or reloaded is not asked about, and a close with nothing left held
    /// goes on.
    fn resume_one_held_drafts_wait(&mut self, wait: HeldDraftsWait) -> Task<Message> {
        match wait {
            HeldDraftsWait::Tabs {
                closing,
                cancels_reads,
            } => {
                let picks = |sheet: &Path| closing.iter().any(|path| path == sheet);
                let held = self.land_timing_drafts_holding(&picks);
                let again = HeldDraftsWait::Tabs {
                    closing: closing.clone(),
                    cancels_reads,
                };
                if self.ask_if_any(held, again) {
                    return Task::none();
                }
                self.close_tabs_of(&closing, cancels_reads)
            }
            other => self.go_on_after_held_drafts(other),
        }
    }

    /// What waited goes on through its own entry: Close Project (past its
    /// Export Jobs when they ran), the quit, the branch switch, or the
    /// Remove on its own dialog; a Remove whose dialog closed or now names
    /// another target is dropped.
    fn go_on_after_held_drafts(&mut self, wait: HeldDraftsWait) -> Task<Message> {
        match wait {
            HeldDraftsWait::Tabs {
                closing,
                cancels_reads,
            } => self.close_tabs_of(&closing, cancels_reads),
            HeldDraftsWait::Project(project) => self.close_project_by_id(project, true),
            HeldDraftsWait::ProjectAfterRead(project) => self.close_project_by_id(project, false),
            HeldDraftsWait::Quit => self.handle_app_quit_requested(),
            HeldDraftsWait::BranchSwitch(request) => self.request_branch_switch(*request),
            HeldDraftsWait::Remove { choice, target } if self.remove_dialog_targets(&target) => {
                self.handle_remove_confirm(choice)
            }
            HeldDraftsWait::Remove { .. } => Task::none(),
        }
    }

    /// The held drafts' card, taken down: what it held and what waits.
    fn take_held_drafts_card(&mut self) -> Option<(Vec<HeldTimingDraft>, HeldDraftsWait)> {
        let notice = self.document_view.error_notice.take_if(|notice| {
            matches!(notice.action, Some(NoticeAction::HeldTimingDrafts { .. }))
        })?;
        self.ui_state.timing.shown_held = None;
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
            HeldDraftsWait::Tabs {
                closing,
                cancels_reads,
            } => {
                let rest: Vec<PathBuf> = (closing.into_iter())
                    .filter(|path| !held.iter().any(|draft| &draft.sheet == path))
                    .collect();
                self.close_tabs_of(&rest, cancels_reads)
            }
            // Not offered there: nothing goes on.
            HeldDraftsWait::Project(_)
            | HeldDraftsWait::ProjectAfterRead(_)
            | HeldDraftsWait::Quit
            | HeldDraftsWait::BranchSwitch(_)
            | HeldDraftsWait::Remove { .. } => Task::none(),
        }
    }

    /// Discard draft: the drafts the card listed are dropped, each said in
    /// Messages, then what waited goes on. A draft typed since the card
    /// opened is not one of them and stays.
    pub(crate) fn held_drafts_discarded(&mut self) -> Task<Message> {
        let Some((held, wait)) = self.take_held_drafts_card() else {
            return Task::none();
        };
        let listed = |draft: &TimingSource| {
            draft.refused && held.iter().any(|h| draft.is_of(&h.sheet, h.diagram))
        };
        self.drop_timing_drafts_matching(&listed);
        self.go_on_after_held_drafts(wait)
    }

    /// The person's close of every tab of the documents `paths`, the last
    /// first so the indices still to visit stay where they were; Close All
    /// cancels the reads in flight first, as it does unasked.
    fn close_tabs_of(&mut self, paths: &[PathBuf], cancels_reads: bool) -> Task<Message> {
        if cancels_reads {
            self.cancel_in_flight_reads();
        }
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
    /// Messages (#3579), once and whole: the full path would push the
    /// reason past the 160-byte record cut. A worded warning is printed on
    /// standard error too.
    pub(crate) fn say_unwritten_timing_drafts(&self) {
        for line in self.unwritten_timing_draft_lines() {
            crate::diagnostics::log_worded_warning(line);
        }
    }
}
