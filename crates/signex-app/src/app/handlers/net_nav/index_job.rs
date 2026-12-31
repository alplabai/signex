//! Building and caching the project net index off the UI thread.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;

use crate::app::project_sheets::{self, OpenSheets};
use crate::app::runtime::net_class_styles::{PlannedProject, plan_projects};
use crate::app::sheet_templates::TemplateSet;
use crate::app::state::ProjectId;
use crate::app::state::net_class_styles::ProjectKey;
use crate::app::state::net_nav::{IndexOutcome, Pending, PendingNetAction, ProjectNetData, Stored};
use crate::app::stitched_netlist::StitchSlot;

use super::super::super::*;
use super::messages;

/// What a caller gets when it needs a project's index.
pub(super) enum IndexLookup {
    Ready(Arc<ProjectNetData>),
    /// The build is under way (or just started): return the task and park the
    /// request as pending.
    Building(Task<Message>),
    /// No index can come: the project is gone or its last build failed.
    Unavailable,
}

/// A planned background build. [`NetIndexJob::run`] does the disk reads.
pub(crate) struct NetIndexJob {
    open: Arc<OpenSheets>,
    project: ProjectId,
    key: ProjectKey,
    /// `documents_epoch` now, before it reads a file.
    epoch: u64,
    project_dir: PathBuf,
    /// The project's saved channel naming; part of `key`'s stamp.
    naming: signex_types::project::ChannelNaming,
    /// The project's name, for the manual page numbers.
    project_name: String,
    /// The frame templates the cross-reference zones are read on (#3510).
    templates: TemplateSet,
    /// Shared with the net-class style job of the same project and key.
    stitch: StitchSlot,
}

impl NetIndexJob {
    /// Stitch the project and index its nets. Blocking.
    pub(crate) fn run(self) -> IndexOutcome {
        let Self {
            open,
            project,
            key,
            epoch,
            project_dir,
            naming,
            project_name,
            templates,
            stitch,
        } = self;
        let stitched = stitch.get_or_init(|| {
            crate::app::stitched_netlist::stitched_index_from(
                &open,
                &key.pages,
                &key.root,
                key.fold,
                Some(project_dir.clone()),
                &naming,
                &project_name,
                &templates,
            )
        });
        let result = match &stitched.index {
            Some(index) => Ok(Arc::new(ProjectNetData {
                index: index.clone(),
                paths: stitched.sheet_paths.clone(),
                base_dir: Some(project_dir),
                fold: key.fold,
                classes: key.classes.clone(),
                cross_refs: stitched.cross_refs.clone(),
            })),
            None => Err(format!(
                "the project's root sheet '{}' did not assemble",
                key.root.display()
            )),
        };
        IndexOutcome {
            project,
            key,
            epoch,
            result,
            warnings: stitched.warnings.clone(),
        }
    }
}

impl Signex {
    /// The cached index of `project` when it is current for its sheets. Never
    /// starts a build, so it is safe from `update` paths that return no task.
    pub(super) fn ready_net_data(&self, project: ProjectId) -> Option<Arc<ProjectNetData>> {
        ready_net_data(self, project)
    }

    /// Start a build of the active project's index when it has none current,
    /// for the Pins rows of a clicked symbol. The task's landing refreshes the
    /// rows (`refresh_pin_rows`); nothing is parked.
    pub(crate) fn warm_net_index_for_pin_rows(&mut self) -> Task<Message> {
        warm_net_index_for_pin_rows(self)
    }

    /// Start a build of the index of the project that owns `sheet` when it
    /// has none current, for a reader that shows nets when one lands (the
    /// Pins rows, the Object List's wire rows, #3039); nothing is parked.
    pub(crate) fn warm_net_index_of(&mut self, sheet: &std::path::Path) -> Task<Message> {
        warm_net_index_of(self, sheet)
    }

    /// A landed index fills the net of each pin of the selected symbol, or
    /// the Net Name of the selected wire or bus.
    fn refresh_pin_rows(&mut self) {
        refresh_pin_rows(self)
    }

    /// Plan a build of `project`'s index when the cache holds none for its
    /// current key. `None` when it is fresh, already building, or failed.
    fn plan_net_index_job(&mut self, project: ProjectId) -> Result<NetIndexJob, IndexLookup> {
        plan_net_index_job(self, project)
    }

    /// The build for a planned project: a snapshot of its open sheets.
    fn job_for(&mut self, planned: PlannedProject) -> NetIndexJob {
        job_for(self, planned)
    }

    /// The index of `project` for its current content, starting a build when
    /// there is none.
    pub(super) fn net_index_lookup(&mut self, project: ProjectId) -> IndexLookup {
        net_index_lookup(self, project)
    }

    /// [`Self::net_index_lookup`] for a caller that waits on the very task it
    /// is handed (a query a headless run settles): while a build another
    /// request started is in flight, a job of its own joins it, sharing its
    /// stitch, so the task handed back always lands.
    pub(super) fn net_index_lookup_owned(&mut self, project: ProjectId) -> IndexLookup {
        net_index_lookup_owned(self, project)
    }

    /// Park `action` and hand back the build's task. A command the user gave
    /// is never displaced by the hover's own timer.
    pub(super) fn wait_for_net_index(
        &mut self,
        project: ProjectId,
        action: PendingNetAction,
        build: Task<Message>,
    ) -> Task<Message> {
        wait_for_net_index(self, project, action, build)
    }

    /// Store a finished build and re-run what waited for it.
    pub(super) fn apply_net_index(&mut self, outcome: &IndexOutcome) -> Task<Message> {
        apply_net_index(self, outcome)
    }

    /// A branch switch changed files of the repository at `root`, or was
    /// refused and may have written some for a moment, which
    /// `documents_epoch` counts already. The net indexes of the projects that
    /// read there are built again, though no key moved: a kept one is of the
    /// files before, and one being built can be of both. The window keeps
    /// showing the old index until the new one lands, as after an edit.
    pub(crate) fn net_index_files_changed(&mut self, root: &std::path::Path) {
        net_index_files_changed(self, root)
    }

    /// Run the parked command when its own project's index lands, and only
    /// then, while that project is still open and in view. A command parked
    /// for another project waits for that one's build, or is dropped when it
    /// is gone; it never runs against a different project.
    fn run_pending_for(&mut self, landed: ProjectId) -> Task<Message> {
        run_pending_for(self, landed)
    }

    /// Whether `project` still has open sheets, so an index can still come.
    fn project_is_planned(&self, project: ProjectId) -> bool {
        project_is_planned(self, project)
    }

    /// Drop the parked command of `project` and say so, unless it was only
    /// the hover's.
    fn drop_pending_of(&mut self, project: ProjectId, line: String) {
        drop_pending_of(self, project, line)
    }

    /// Say which sheets would not read and what the stitch found. Each is said
    /// once until it clears, whichever of this and the net-class style refresh
    /// meets it first.
    fn report_index_warnings(&mut self, outcome: &IndexOutcome) {
        report_index_warnings(self, outcome)
    }

    /// Keep what the index holds in step with the projects, and a highlighted
    /// net's index fresh through edits so what stays bright follows the
    /// document. Does nothing on an update that changed no open sheet, project
    /// list, root or sheet list.
    pub(crate) fn refresh_net_nav(&mut self) -> Task<Message> {
        refresh_net_nav(self)
    }

    fn refresh_net_index(&mut self) -> Task<Message> {
        refresh_net_index(self)
    }

    /// A stamp over what the net index depends on: the open sheets'
    /// connectivity, and each project's root and sheet list.
    pub(super) fn net_nav_stamp(&self) -> u64 {
        net_nav_stamp(self)
    }

    /// Build and apply the active project's index on this thread, for a
    /// regression test that has no async runtime to run the spawned task.
    #[doc(hidden)]
    pub fn settle_net_index_blocking(&mut self) {
        settle_net_index_blocking(self)
    }
}

fn ready_net_data(app: &Signex, project: ProjectId) -> Option<Arc<ProjectNetData>> {
    let planned = plan_projects(&app.document_state)
        .into_iter()
        .find(|p| p.project == project)?;
    app.document_view.net_nav.index.fresh(project, &planned.key)
}

fn warm_net_index_for_pin_rows(app: &mut Signex) -> Task<Message> {
    match app.document_state.active_path.clone() {
        Some(active) => app.warm_net_index_of(&active),
        None => Task::none(),
    }
}

fn warm_net_index_of(app: &mut Signex, sheet: &std::path::Path) -> Task<Message> {
    let Some(project) = app.project_of_sheet(sheet) else {
        return Task::none();
    };
    match app.net_index_lookup(project) {
        IndexLookup::Building(build) => build,
        IndexLookup::Ready(_) | IndexLookup::Unavailable => Task::none(),
    }
}

fn refresh_pin_rows(app: &mut Signex) {
    use signex_types::schematic::SelectedKind as K;
    let reads_nets = matches!(
        app.interaction_state.active_canvas().selected.as_slice(),
        [item] if matches!(item.kind, K::Symbol | K::Wire | K::Bus)
    );
    if reads_nets {
        app.update_selection_info();
    }
}

fn plan_net_index_job(app: &mut Signex, project: ProjectId) -> Result<NetIndexJob, IndexLookup> {
    let planned = plan_projects(&app.document_state)
        .into_iter()
        .find(|p| p.project == project)
        .ok_or(IndexLookup::Unavailable)?;
    let cache = &mut app.document_view.net_nav.index;
    if let Some(data) = cache.fresh(project, &planned.key) {
        return Err(IndexLookup::Ready(data));
    }
    if !cache.want(project, &planned.key) {
        return Err(if cache.is_building(project, &planned.key) {
            IndexLookup::Building(Task::none())
        } else {
            IndexLookup::Unavailable
        });
    }
    Ok(app.job_for(planned))
}

fn job_for(app: &mut Signex, planned: PlannedProject) -> NetIndexJob {
    let open = project_sheets::open_sheets_snapshot_of(&app.document_state, &planned.open_paths);
    let stitch = app
        .document_view
        .net_nav
        .stitch_share
        .claim(planned.project, &planned.key);
    NetIndexJob {
        open: Arc::new(open),
        project: planned.project,
        key: planned.key,
        epoch: app.document_state.documents_epoch,
        project_dir: planned.project_dir,
        naming: planned.naming,
        project_name: planned.project_name,
        templates: app.ui_state.sheet_templates.set().clone(),
        stitch,
    }
}

fn net_index_lookup(app: &mut Signex, project: ProjectId) -> IndexLookup {
    match app.plan_net_index_job(project) {
        Ok(job) => IndexLookup::Building(index_job_task(job)),
        Err(lookup) => lookup,
    }
}

fn net_index_lookup_owned(app: &mut Signex, project: ProjectId) -> IndexLookup {
    let Some(planned) = plan_projects(&app.document_state)
        .into_iter()
        .find(|p| p.project == project)
    else {
        return IndexLookup::Unavailable;
    };
    if app
        .document_view
        .net_nav
        .index
        .is_building(project, &planned.key)
    {
        return IndexLookup::Building(index_job_task(app.job_for(planned)));
    }
    app.net_index_lookup(project)
}

fn wait_for_net_index(
    app: &mut Signex,
    project: ProjectId,
    action: PendingNetAction,
    build: Task<Message>,
) -> Task<Message> {
    let pending = Pending {
        project,
        action,
        sheet: app.document_state.active_path.clone(),
        selected: app.interaction_state.active_canvas().selected.clone(),
        cursor: app.cursor_world_now(),
    };
    let nav = &mut app.document_view.net_nav;
    if action != PendingNetAction::HoverDwell || nav.pending.is_none() {
        nav.pending = Some(pending);
    }
    build
}

fn apply_net_index(app: &mut Signex, outcome: &IndexOutcome) -> Task<Message> {
    // The Net Inspector lists what the cache holds: look again.
    app.document_view.net_nav.inspector_stamp = None;
    let stored = app.document_view.net_nav.index.apply(outcome);
    // Cross-reference queries (#1273) that waited for this build.
    let answered = app.answer_cross_ref_queries(outcome.project, &stored);
    let follow_up = match stored {
        // A newer key arrived while this one ran: build it now, once.
        Stored::Stale => match app.net_index_lookup(outcome.project) {
            IndexLookup::Building(build) => build,
            IndexLookup::Ready(data) => {
                let ready = Stored::Fresh(data);
                let answered = app.answer_cross_ref_queries(outcome.project, &ready);
                Task::batch([app.run_pending_for(outcome.project), answered])
            }
            IndexLookup::Unavailable => {
                app.drop_pending_of(outcome.project, messages::command_dropped_left());
                let gone = Stored::Failed(messages::command_dropped_left());
                app.answer_cross_ref_queries(outcome.project, &gone)
            }
        },
        Stored::Failed(reason) => {
            let nav = &mut app.document_view.net_nav;
            if nav
                .pending
                .as_ref()
                .is_some_and(|p| p.project == outcome.project)
            {
                nav.pending = None;
            }
            crate::diagnostics::log_warning(messages::index_failed(&reason));
            Task::none()
        }
        Stored::Fresh(data) => {
            app.report_index_warnings(outcome);
            app.refresh_highlight_from(outcome.project, &data);
            app.refresh_pin_rows();
            // The cross references the canvas draws come with the index.
            app.refresh_canvas_sheet_frame();
            app.run_pending_for(outcome.project)
        }
    };
    Task::batch([follow_up, answered])
}

fn net_index_files_changed(app: &mut Signex, root: &std::path::Path) {
    let epoch = app.document_state.documents_epoch;
    let nav = &mut app.document_view.net_nav;
    for project in app.document_state.projects_reading_under(root) {
        nav.index.files_changed(project, epoch);
        nav.stitch_share.forget(project);
    }
    // What shows an index asks for the new one at the end of this update.
    nav.refresh_stamp = None;
    nav.cross_ref_stamp = None;
    nav.inspector_stamp = None;
}

fn run_pending_for(app: &mut Signex, landed: ProjectId) -> Task<Message> {
    let Some(pending) = app.document_view.net_nav.pending.take() else {
        return Task::none();
    };
    let Pending {
        project,
        action,
        sheet,
        selected,
        cursor,
    } = pending.clone();
    let user_command = action != PendingNetAction::HoverDwell;
    if project != landed {
        if app.project_is_planned(project) {
            app.document_view.net_nav.pending = Some(pending);
        } else if user_command {
            crate::diagnostics::log_info(messages::command_dropped_left());
        }
        return Task::none();
    }
    let in_view = app
        .document_state
        .active_path
        .as_deref()
        .and_then(|p| app.project_of_sheet(p))
        == Some(project);
    if !in_view {
        if user_command {
            crate::diagnostics::log_info(messages::command_dropped_left());
        }
        return Task::none();
    }
    let same_context = sheet == app.document_state.active_path
        && selected == app.interaction_state.active_canvas().selected;
    if user_command && !same_context {
        crate::diagnostics::log_info(messages::command_dropped_moved());
        return Task::none();
    }
    // A command aimed at what is under the pointer is about that spot.
    if action == PendingNetAction::HighlightUnderCursor
        && pointer_moved(cursor, app.cursor_world_now())
    {
        crate::diagnostics::log_info(messages::command_dropped_pointer());
        return Task::none();
    }
    app.run_pending_net_action(action, cursor)
}

fn project_is_planned(app: &Signex, project: ProjectId) -> bool {
    plan_projects(&app.document_state)
        .iter()
        .any(|p| p.project == project)
}

fn drop_pending_of(app: &mut Signex, project: ProjectId, line: String) {
    let nav = &mut app.document_view.net_nav;
    if nav.pending.as_ref().is_some_and(|p| p.project == project) {
        let dropped = nav.pending.take();
        if dropped.is_some_and(|p| p.action != PendingNetAction::HoverDwell) {
            crate::diagnostics::log_info(line);
        }
    }
}

fn report_index_warnings(app: &mut Signex, outcome: &IndexOutcome) {
    let reported = &mut app.document_view.net_nav.reported;
    for warning in &outcome.warnings {
        if reported.claim(outcome.project, warning) {
            crate::diagnostics::log_warning(messages::index_warning(warning));
        }
    }
    reported.settle(outcome.project, &outcome.warnings);
}

fn refresh_net_nav(app: &mut Signex) -> Task<Message> {
    let build = app.refresh_net_index();
    let cross_refs = app.warm_net_index_for_cross_refs();
    app.sync_net_highlight_to_canvases();
    let inspector = app.sync_net_inspector();
    Task::batch([build, cross_refs, inspector])
}

fn refresh_net_index(app: &mut Signex) -> Task<Message> {
    let stamp = app.net_nav_stamp();
    if app.document_view.net_nav.refresh_stamp == Some(stamp) {
        return Task::none();
    }
    app.document_view.net_nav.refresh_stamp = Some(stamp);
    // A project that closed releases its index and its warning claims,
    // highlight or not.
    let open: Vec<ProjectId> = plan_projects(&app.document_state)
        .iter()
        .map(|p| p.project)
        .collect();
    app.document_view.net_nav.index.retain_projects(&open);
    app.document_view.net_nav.reported.retain_projects(&open);
    let Some(project) = app
        .document_view
        .net_nav
        .highlight
        .as_ref()
        .map(|h| h.project)
    else {
        return Task::none();
    };
    if app.document_state.project_by_id(project).is_none() {
        app.document_view.net_nav.highlight = None;
        crate::diagnostics::log_info(messages::project_closed());
        return Task::none();
    }
    match app.net_index_lookup(project) {
        IndexLookup::Building(task) => task,
        IndexLookup::Ready(_) | IndexLookup::Unavailable => Task::none(),
    }
}

fn net_nav_stamp(app: &Signex) -> u64 {
    use std::hash::{Hash, Hasher};
    let document = &app.document_state;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    crate::app::runtime::net_class_styles::connectivity_stamp(document).hash(&mut hasher);
    for project in &document.projects {
        project.id.hash(&mut hasher);
        project.data.schematic_root.hash(&mut hasher);
        for sheet in &project.data.sheets {
            sheet.filename.hash(&mut hasher);
        }
    }
    hasher.finish()
}

fn settle_net_index_blocking(app: &mut Signex) {
    let Some(project) = app
        .document_state
        .active_path
        .as_deref()
        .and_then(|p| app.project_of_sheet(p))
    else {
        return;
    };
    // The update that came before planned a task this test never ran:
    // build it here, whether or not the cache thinks one is in flight.
    let Some(planned) = plan_projects(&app.document_state)
        .into_iter()
        .find(|p| p.project == project)
    else {
        return;
    };
    let cache = &mut app.document_view.net_nav.index;
    if cache.fresh(project, &planned.key).is_some() {
        return;
    }
    cache.want(project, &planned.key);
    let job = app.job_for(planned);
    let outcome = job.run();
    let _follow_up = app.apply_net_index(&outcome);
}

/// Run `job` off the UI thread; its outcome lands as `IndexResolved`.
fn index_job_task(job: NetIndexJob) -> Task<Message> {
    let (project, key, epoch) = (job.project, job.key.clone(), job.epoch);
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || job.run())
                .await
                .unwrap_or_else(|e| IndexOutcome {
                    project,
                    key,
                    epoch,
                    result: Err(format!("the net index task failed: {e}")),
                    warnings: Vec::new(),
                })
        },
        |outcome| Message::Ui(UiMsg::NetNav(NetNavMsg::IndexResolved(Arc::new(outcome)))),
    )
}

/// How far the pointer may drift before it is aiming at something else, in mm.
const POINTER_DRIFT_MM: f64 = 0.5;

/// Whether the pointer left the spot a command was given at.
fn pointer_moved(then: Option<(f64, f64)>, now: Option<(f64, f64)>) -> bool {
    match (then, now) {
        (Some(a), Some(b)) => (a.0 - b.0).hypot(a.1 - b.1) > POINTER_DRIFT_MM,
        (None, None) => false,
        _ => true,
    }
}
