//! New PCB in a project (`new_pcb_document`): one board per project, named
//! after the project, starting from the project defaults (#2232). It opens
//! as an unsaved tab; nothing is written until the user saves. Add PCB makes
//! it from the project setup with no dialog when there is one (#3475).

use signex_i18n::RenderTranslatable;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use iced::Task;
use signex_engine::pcb::BoardEngine;
use signex_i18n::{Translatable, ids, t};
use signex_types::pcb::PcbBoard;
use signex_types::project::{FabTemplate, PcbDefaults, SetupProfile};

use super::state::{Phase, file_name};
use super::{NewPcbTab, UpdatePcbMsg};
use crate::app::document_setup::has_saved_setup;
use crate::app::state::{ErrorNotice, ProjectId};
use crate::app::toast::ToastOpens;
use crate::app::view::dialogs::new_project::summary::summary_line;
use crate::app::{Message, SetupKind, Signex};

/// Copper layers of a new board in a project with no PCB defaults: the
/// Standard profile's.
const FALLBACK_LAYERS: u8 = 4;

impl Signex {
    /// New PCB for `project`, else the project in view: check the board's
    /// path on the worker before anything is made. A board the project
    /// names but that is neither open nor on disk is made at that path.
    pub(crate) fn request_new_pcb(
        &mut self,
        project: Option<ProjectId>,
        rules: Option<PcbDefaults>,
        fab: Option<FabTemplate>,
    ) -> Task<Message> {
        request_new_pcb(self, project, rules, fab)
    }

    /// Add PCB (`new_pcb_document`, Projects ▸ Add New ▸ PCB) for `project`,
    /// else the project in view (#3475). A project with a saved setup gets
    /// its board from that setup at once, through the path the New PCB
    /// dialog's Create takes, and a toast names the setup. A project with
    /// none, or whose board rules the dialog would not create, opens the
    /// dialog.
    pub(crate) fn add_pcb(&mut self, project: Option<ProjectId>) -> Task<Message> {
        add_pcb(self, project)
    }

    /// [`Self::request_new_pcb`] at `asked` (the `name` operand, #2470) when
    /// the project names no board yet; the board it names wins.
    pub(crate) fn request_new_pcb_at(
        &mut self,
        project: Option<ProjectId>,
        asked: Option<PathBuf>,
        rules: Option<PcbDefaults>,
        fab: Option<FabTemplate>,
    ) -> Task<Message> {
        request_new_pcb_at(self, project, asked, rules, fab)
    }

    /// [`Self::request_new_pcb_at`]; `setup_summary` is Add PCB's, made from
    /// the project setup with no dialog, which the board's toast names.
    /// `tab` says where the board's tab goes once the check lands (#4168).
    pub(super) fn request_new_pcb_checked(
        &mut self,
        project: Option<ProjectId>,
        asked: Option<PathBuf>,
        (rules, fab): (Option<PcbDefaults>, Option<FabTemplate>),
        setup_summary: Option<String>,
        tab: NewPcbTab,
    ) -> Task<Message> {
        request_new_pcb_checked(self, project, asked, (rules, fab), setup_summary, tab)
    }

    /// The path check landed: open the new board as an unsaved tab and name
    /// it in the project (the project is then unsaved too). A board Add PCB
    /// made from the project setup (`setup_summary`) gets a toast naming
    /// the setup, whose "Change…" opens the project's rules (#3475).
    pub(super) fn new_pcb_path_checked(
        &mut self,
        project: ProjectId,
        path: PathBuf,
        exists: Result<bool, String>,
        rules: Option<PcbDefaults>,
        fab: Option<FabTemplate>,
        setup_summary: Option<String>,
    ) -> Task<Message> {
        new_pcb_path_checked(self, project, path, exists, rules, fab, setup_summary)
    }

    /// [`Self::new_pcb_path_checked`] without the toast: whether the board
    /// was made. Its tab comes to the `front`, or stays behind the person's
    /// tab (#4168); `asked_by` names the command client that asked for a
    /// board made behind, in its Messages line.
    pub(super) fn make_new_pcb(
        &mut self,
        project: ProjectId,
        path: PathBuf,
        exists: Result<bool, String>,
        (rules, fab): (Option<PcbDefaults>, Option<FabTemplate>),
        (front, asked_by): (bool, Option<String>),
    ) -> bool {
        let Some(loaded) = self.document_state.project_by_id(project) else {
            return false;
        };
        let named = Self::project_board(loaded);
        if named.as_ref().is_some_and(|named| *named != path) {
            // The project names another board since the check started.
            crate::diagnostics::log_info(format!(
                "New PCB: the project now names another board; {} was not created",
                path.display()
            ));
            return false;
        }
        let taken = self.document_state.holds_pcb(&path) || self.is_board_opening(&path);
        match exists {
            Err(why) => {
                self.refuse_new_pcb(
                    Translatable::new(ids::NEW_PCB_CHECK_FAILED)
                        .arg("file", file_name(&path))
                        .arg("why", why),
                );
                return false;
            }
            Ok(true) => {
                self.refuse_new_pcb_taken(&path, named.is_some());
                return false;
            }
            Ok(false) if taken => {
                self.refuse_new_pcb_taken(&path, named.is_some());
                return false;
            }
            Ok(false) => {}
        }
        // Naming the board or seeding its fab tier changes the project
        // file: a held one refuses the whole New PCB (#3076).
        let changes_project = named.is_none() || fab.is_some();
        let edit = crate::extension::EditKind::Edit;
        if changes_project && let Some(line) = self.refuse_if_project_leased(project, edit) {
            self.document_view.error_notice = Some(ErrorNotice::new(
                ids::NEW_PCB_TITLE,
                crate::app::state::untranslated(line),
            ));
            return false;
        }
        let Some(loaded) = self.document_state.project_by_id_mut(project) else {
            return false;
        };
        let board = rules
            .as_ref()
            .map(PcbDefaults::new_board)
            .or_else(|| loaded.data.new_board())
            .unwrap_or_else(|| SetupProfile::Standard.pcb(FALLBACK_LAYERS).new_board());
        let project_path = loaded.path.clone();
        if loaded.data.pcb_file.is_none() {
            loaded.data.pcb_file = Some(file_name(&path));
            self.document_state.mark_document_dirty(&project_path);
        }
        let opened = self.open_new_pcb_tab(path.clone(), board, front);
        if let Some(tier) = fab {
            self.seed_tier_rules(project, tier);
        }
        // A board made behind the person's tab names who asked (#4168).
        let (board, named_in) = (file_name(&path), file_name(&project_path));
        let i18n = &self.ui_state.i18n;
        let made = match asked_by.filter(|_| !front) {
            Some(client) => t!(
                i18n,
                ids::NEW_PCB_CREATED_BEHIND,
                "board" => board,
                "project" => named_in,
                "client" => client
            ),
            None => t!(i18n, ids::NEW_PCB_CREATED, "board" => board, "project" => named_in),
        };
        crate::diagnostics::log_info(made.into_string());
        self.refresh_panel_ctx();
        // The Update PCB dialog that offered Create PCB, or said the named
        // board is missing, now has its board.
        if let Some(state) = self.ui_state.update_pcb.as_mut()
            && state.project == project
            && matches!(state.phase, Phase::NoBoard | Phase::Failed(_))
            && state.board.as_ref().is_none_or(|board| *board == path)
        {
            state.core.board = Some(path);
            state.core.phase = Phase::Opening;
        }
        opened
    }

    /// A tab for a board that is not on disk yet: dirty from the start, its
    /// history unknown to any file. Whether the tab opened. Not `front`, it
    /// is added behind the person's tab as an open behind adds one (#2984,
    /// #4168): the active tab, the view and the typing stay.
    fn open_new_pcb_tab(&mut self, path: PathBuf, board: PcbBoard, front: bool) -> bool {
        open_new_pcb_tab(self, path, board, front)
    }

    /// `path` is open or on disk: the project's board (`named`) or a file
    /// in the way of a new one.
    pub(crate) fn refuse_new_pcb_taken(&mut self, path: &Path, named: bool) {
        refuse_new_pcb_taken(self, path, named)
    }

    pub(crate) fn refuse_new_pcb(&mut self, why: Translatable) {
        refuse_new_pcb(self, why)
    }
}

fn request_new_pcb(
    app: &mut Signex,
    project: Option<ProjectId>,
    rules: Option<PcbDefaults>,
    fab: Option<FabTemplate>,
) -> Task<Message> {
    app.request_new_pcb_at(project, None, rules, fab)
}

fn add_pcb(app: &mut Signex, project: Option<ProjectId>) -> Task<Message> {
    let kind = SetupKind::Pcb;
    let Some(id) = project.or_else(|| app.project_in_view()) else {
        return app.open_document_setup(kind, project);
    };
    let saved = app
        .document_state
        .project_by_id(id)
        .is_some_and(|loaded| has_saved_setup(&loaded.data.project_defaults, kind));
    if !saved {
        return app.open_document_setup(kind, Some(id));
    }
    let Some(resolved) = app.resolved_project_setup(id) else {
        return Task::none();
    };
    let setup = resolved.setup;
    if !setup.pcb.problems().is_empty() {
        return app.open_document_setup(kind, Some(id));
    }
    app.interaction_state.context_menu = None;
    let users = &app.document_state.setup_profiles;
    let summary = summary_line(&setup, kind, users, &app.ui_state.i18n).into_string();
    let rules = (Some(setup.pcb), setup.fab);
    app.request_new_pcb_checked(Some(id), None, rules, Some(summary), NewPcbTab::Front)
}

fn request_new_pcb_at(
    app: &mut Signex,
    project: Option<ProjectId>,
    asked: Option<PathBuf>,
    rules: Option<PcbDefaults>,
    fab: Option<FabTemplate>,
) -> Task<Message> {
    app.request_new_pcb_checked(project, asked, (rules, fab), None, NewPcbTab::Front)
}

fn request_new_pcb_checked(
    app: &mut Signex,
    project: Option<ProjectId>,
    asked: Option<PathBuf>,
    (rules, fab): (Option<PcbDefaults>, Option<FabTemplate>),
    setup_summary: Option<String>,
    tab: NewPcbTab,
) -> Task<Message> {
    let Some(project) = project.or_else(|| app.project_in_view()) else {
        app.refuse_new_pcb(ids::NEW_PCB_NO_PROJECT.into());
        return Task::none();
    };
    let Some(loaded) = app.document_state.project_by_id(project) else {
        return Task::none();
    };
    let named = Signex::project_board(loaded);
    let path = named
        .clone()
        .or(asked)
        .unwrap_or_else(|| new_board_path(&loaded.path));
    if app.document_state.holds_pcb(&path) || app.is_board_opening(&path) {
        app.refuse_new_pcb_taken(&path, named.is_some());
        return Task::none();
    }
    let disk: &dyn BoardFile = &DiskBoardFile;
    Task::perform(disk.taken(path.clone()), move |exists| match tab {
        NewPcbTab::Front => Message::from(UpdatePcbMsg::NewPcbPathChecked {
            project,
            path,
            exists,
            rules,
            fab,
            setup_summary,
        }),
        NewPcbTab::Behind(waiting) => {
            let checked = super::NewPcbBehindChecked {
                project,
                path,
                exists,
                rules,
                fab,
                waiting,
            };
            Message::from(UpdatePcbMsg::NewPcbBehindChecked(Box::new(checked)))
        }
    })
}

/// Whether a file is already at a new board's path: an error is why that
/// could not be told.
type BoardFileCheck = Pin<Box<dyn Future<Output = Result<bool, String>> + Send>>;

/// How New PCB checks the disk for its board's file, so the request holds
/// no file IO of its own. Its method is not named like a path probe, which
/// the IO census would count as IO at the call (ADR-0006: a `dyn` call is a
/// port call).
trait BoardFile {
    /// Off the update thread: whether something is at `checked`, so its
    /// name is taken.
    fn taken(&self, checked: PathBuf) -> BoardFileCheck;
}

struct DiskBoardFile;

impl BoardFile for DiskBoardFile {
    fn taken(&self, checked: PathBuf) -> BoardFileCheck {
        Box::pin(async move {
            // ast-grep-ignore: no-raw-blocking-spawn (try_exists on this line is the IO; census edit rule)
            tokio::task::spawn_blocking(move || checked.try_exists().map_err(|e| e.to_string()))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
        })
    }
}

fn new_pcb_path_checked(
    app: &mut Signex,
    project: ProjectId,
    path: PathBuf,
    exists: Result<bool, String>,
    rules: Option<PcbDefaults>,
    fab: Option<FabTemplate>,
    setup_summary: Option<String>,
) -> Task<Message> {
    if !app.make_new_pcb(project, path.clone(), exists, (rules, fab), (true, None)) {
        return Task::none();
    }
    let Some(setup) = setup_summary else {
        return Task::none();
    };
    let text = Translatable::new(ids::NEW_PCB_CREATED_FROM_SETUP)
        .arg("board", file_name(&path))
        .arg("setup", setup);
    app.show_link_toast(text, ToastOpens::ProjectRules(project))
}

fn open_new_pcb_tab(app: &mut Signex, path: PathBuf, board: PcbBoard, front: bool) -> bool {
    if front {
        app.park_active_schematic_session();
    }
    let project_id = app.document_state.project_for_path(&path).map(|p| p.id);
    let revision = app.document_state.stamp_pcb_revision(&path);
    let pushed = app.document_state.push_pcb_tab(
        file_name(&path),
        path.clone(),
        project_id,
        BoardEngine::unsaved(board, revision),
    );
    // The caller refused a path already open; a board that slips through
    // is kept and the new one is refused the same way (#2971).
    if pushed.is_err() {
        app.refuse_new_pcb_taken(&path, false);
        return false;
    }
    if front {
        app.document_state.active_tab = app.document_state.tabs.len() - 1;
        app.apply_loaded_pcb_document(true, true);
    } else {
        // It fits when its tab first shows (#3474), as a board opened behind.
        let awaiting_fit = &mut app.interaction_state.boards_awaiting_fit;
        awaiting_fit.insert(path.clone());
    }
    app.document_state.mark_document_dirty(&path);
    app.reconcile_document_ids();
    true
}

fn refuse_new_pcb_taken(app: &mut Signex, path: &Path, named: bool) {
    let why = if named {
        Translatable::new(ids::NEW_PCB_HAS_BOARD).arg("board", file_name(path))
    } else {
        Translatable::new(ids::NEW_PCB_EXISTS).arg("file", file_name(path))
    };
    app.refuse_new_pcb(why);
}

fn refuse_new_pcb(app: &mut Signex, why: Translatable) {
    crate::diagnostics::log_warning(why.render_en_us());
    app.document_view.error_notice = Some(ErrorNotice::new(ids::NEW_PCB_TITLE, why));
}

/// `<project folder>/<project name>.snxpcb`.
pub(crate) fn new_board_path(project: &Path) -> PathBuf {
    let stem = project
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    project.with_file_name(format!("{stem}.snxpcb"))
}
