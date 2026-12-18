//! Keeps the canvas's resolved net-class styles current.
//!
//! The join needs the project's stitched netlist, which reads every sheet
//! that is not open in a tab from disk. That never happens inside `update`:
//! the refresh snapshots what it needs, resolves on a blocking thread and
//! applies the answer through `UiMsg::NetClassStylesResolved`. Meanwhile the
//! previously resolved styles stay drawn.
//!
//! Only an edit that can change connectivity (the engine's
//! `connectivity_revision`), a class-table edit, or a change of a project's
//! sheet list or root asks for new work; moving a text note does not. Each
//! project is planned, resolved and applied on its own key, so one project's
//! edits never discard another's answer, and the open sheets of only the
//! projects being resolved are cloned for the worker.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_types::net_class::NetClassStyle;
use signex_types::project::ChannelNaming;
use uuid::Uuid;

use crate::app::contracts::{Message, UiMsg};
use crate::app::project_sheets::{self, OpenSheets};
use crate::app::sheet_templates::TemplateSet;
use crate::app::state::net_class_styles::{
    ProjectKey, ResolveFailed, ResolvedProject, ResolvedStyles,
};
use crate::app::state::project_case::fold_of;
use crate::app::state::{DocumentState, ProjectId};
use crate::app::stitched_netlist::StitchSlot;

use super::Signex;

/// A project with open sheets, and the key its resolution is cached under.
pub(in crate::app) struct PlannedProject {
    pub(in crate::app) project: ProjectId,
    pub(in crate::app) key: ProjectKey,
    pub(in crate::app) open_paths: Vec<PathBuf>,
    pub(in crate::app) project_dir: PathBuf,
    /// The project's saved channel naming, hashed into `key.connectivity`.
    pub(in crate::app) naming: ChannelNaming,
    /// The project's name, for the manual page numbers of the cross
    /// references (#1273).
    pub(in crate::app) project_name: String,
}

/// Everything a worker needs to stitch one project: owned, so it can leave
/// the UI thread.
struct ProjectJob {
    project: ProjectId,
    key: ProjectKey,
    /// The request number the answer is stamped with.
    seq: u64,
    project_dir: PathBuf,
    naming: ChannelNaming,
    project_name: String,
    /// Shared with the net index job of the same project and key.
    stitch: StitchSlot,
}

/// A planned background resolution. [`ClassStyleJob::run`] does the disk
/// reads; nothing else in this module does.
pub(crate) struct ClassStyleJob {
    open: Arc<OpenSheets>,
    /// The frame templates the cross-reference zones are read on (#3510).
    templates: TemplateSet,
    jobs: Vec<ProjectJob>,
}

impl ClassStyleJob {
    /// Stitch each project and join its class table. Blocking.
    pub(crate) fn run(self) -> ResolvedStyles {
        let (open, templates) = (self.open, self.templates);
        let projects = self
            .jobs
            .into_iter()
            .map(|job| resolve_project(&open, &templates, job))
            .collect();
        ResolvedStyles { projects }
    }

    /// `true` when no project needs a netlist, so the answer needs no IO.
    fn needs_no_io(&self) -> bool {
        self.jobs.iter().all(|job| job.key.classes.is_empty())
    }
}

fn resolve_project(open: &OpenSheets, templates: &TemplateSet, job: ProjectJob) -> ResolvedProject {
    let ProjectJob {
        project,
        key,
        seq,
        project_dir,
        naming,
        project_name,
        stitch,
    } = job;
    let mut resolved = ResolvedProject {
        project,
        key,
        seq,
        styles: Default::default(),
        nets: Default::default(),
        placed_styles: Default::default(),
        placed_nets: Default::default(),
        label_nets: Default::default(),
        placed_label_nets: Default::default(),
        warnings: Vec::new(),
    };
    if resolved.key.classes.is_empty() {
        return resolved;
    }
    let stitched = stitch.get_or_init(|| {
        crate::app::stitched_netlist::stitched_index_from(
            open,
            &resolved.key.pages,
            &resolved.key.root,
            resolved.key.fold,
            Some(project_dir),
            &naming,
            &project_name,
            templates,
        )
    });
    resolved.warnings = stitched.warnings.clone();
    if let Some(netlist) = &stitched.netlist {
        resolved.styles = signex_net::element_class_styles(netlist, &resolved.key.classes);
        resolved.nets = signex_net::element_net_names(netlist, &resolved.key.classes);
    }
    // The per-placement maps read the index: it is what knows which net a
    // shared element is on in each placement, so the style job needs it and
    // the net index job of the same inputs reads it for free.
    if let Some(index) = &stitched.index {
        resolved.placed_styles = signex_net::placement_class_styles(index, &resolved.key.classes);
        resolved.placed_nets = signex_net::placement_net_names(index);
        // The label picker reads each label's net from this same stitch, so
        // it never stitches on the UI thread (#2888).
        resolved.label_nets = signex_net::label_net_names(index, &resolved.key.classes);
        resolved.placed_label_nets = signex_net::placement_label_nets(index);
    }
    resolved
}

/// Stamp over every open sheet's identity and connectivity revision. Moves on
/// any edit that can change a net, and on a sheet opening, closing or being
/// replaced; not on an edit that leaves connectivity alone.
pub(in crate::app) fn connectivity_stamp(document: &DocumentState) -> u64 {
    let sheets = document.engines.iter().fold(0u64, |acc, (path, engine)| {
        let mut hasher = DefaultHasher::new();
        (path, engine.instance_id(), engine.connectivity_revision()).hash(&mut hasher);
        acc.wrapping_add(hasher.finish())
    });
    document.projects.iter().fold(sheets, |acc, project| {
        acc.wrapping_add(naming_stamp(&project.data.schematic_design.channel_naming))
    })
}

/// A saved naming renames channel parts and nets, so it counts as a
/// connectivity change for everything keyed on the stitch.
fn naming_stamp(naming: &ChannelNaming) -> u64 {
    let mut hasher = DefaultHasher::new();
    (&naming.designator_format, &naming.net_format).hash(&mut hasher);
    hasher.finish()
}

/// Every project that owns an open sheet, with the key to resolve it under.
pub(in crate::app) fn plan_projects(document: &DocumentState) -> Vec<PlannedProject> {
    struct Open {
        stamp: u64,
        paths: Vec<PathBuf>,
    }
    let mut open: std::collections::HashMap<ProjectId, Open> = Default::default();
    for (path, engine) in &document.engines {
        let Some(project) = document.document_project(path) else {
            continue;
        };
        let mut hasher = DefaultHasher::new();
        (path, engine.instance_id(), engine.connectivity_revision()).hash(&mut hasher);
        let entry = open.entry(project.id).or_insert_with(|| Open {
            stamp: 0,
            paths: Vec::new(),
        });
        entry.stamp = entry.stamp.wrapping_add(hasher.finish());
        entry.paths.push(path.clone());
    }
    document
        .projects
        .iter()
        .filter_map(|project| {
            let mut entry = open.remove(&project.id)?;
            // The first open sheet by path names the project when it has no
            // declared root.
            entry.paths.sort();
            let root = project_sheets::resolve_netlist_root_for(document, entry.paths.first()?);
            let naming = project.data.schematic_design.channel_naming.clone();
            Some(PlannedProject {
                project: project.id,
                key: ProjectKey {
                    connectivity: entry.stamp.wrapping_add(naming_stamp(&naming)),
                    pages: project_sheets::project_pages(Some(project)),
                    root,
                    fold: fold_of(Some(project)),
                    classes: project.data.net_classes.clone(),
                },
                open_paths: entry.paths,
                project_dir: project.dir().to_path_buf(),
                naming,
                project_name: project.data.name.clone(),
            })
        })
        .collect()
}

impl Signex {
    /// Plan the net-class style refresh after an update, or `None` when
    /// nothing needs resolving.
    ///
    /// A cheap stamp over the open sheets' connectivity revisions and the
    /// projects' class tables gates the work, so an update that edited neither
    /// (a pointer move, a text-note edit) does nothing. A session with no
    /// classes anywhere returns before gathering any input. Reads no file:
    /// the sheets of the projects to resolve are cloned, not loaded.
    pub(crate) fn plan_net_class_refresh(&mut self) -> Option<ClassStyleJob> {
        plan_net_class_refresh(self)
    }

    /// Re-resolve the net-class style of every project whose inputs changed
    /// after an update. Returns the background task that does the disk reads;
    /// the styles already drawn stay until its answer is applied.
    pub(crate) fn refresh_net_class_styles(&mut self) -> Task<Message> {
        refresh_net_class_styles(self)
    }

    /// Apply a finished resolution to the projects it is still the answer for.
    /// When anything drawn changed, the schematic canvases drop their content
    /// caches so the next frame repaints with the new style, and when a net
    /// name changed the panel context is rebuilt for the label picker.
    pub(crate) fn apply_net_class_styles(
        &mut self,
        result: &Result<ResolvedStyles, ResolveFailed>,
    ) {
        apply_net_class_styles(self, result)
    }

    /// The class styles the active sheet draws and hit-tests with.
    pub(crate) fn active_class_styles(&self) -> &std::collections::HashMap<Uuid, NetClassStyle> {
        active_class_styles(self)
    }

    /// [`Self::active_class_styles`]'s revision: moves when they change.
    pub(crate) fn active_class_revision(&self) -> u64 {
        active_class_revision(self)
    }

    /// The widths wires and buses of the active sheet are drawn, and so hit
    /// and boxed, at: its net classes and its project defaults (#2026).
    pub(crate) fn active_wire_widths(&self) -> crate::schematic_runtime::WireWidths<'_> {
        active_wire_widths(self)
    }

    pub(crate) fn clear_schematic_content_caches(&mut self) {
        clear_schematic_content_caches(self)
    }

    /// The failure a dead worker would report for `project`'s current request,
    /// for a regression test that cannot name a [`ProjectKey`].
    #[doc(hidden)]
    #[must_use]
    pub fn net_class_failure_of_current_request(
        &self,
        project: ProjectId,
        reason: &str,
    ) -> Option<ResolveFailed> {
        net_class_failure_of_current_request(self, project, reason)
    }

    /// Resolve and apply the net-class styles on this thread, for a regression
    /// test that has no async runtime to run the spawned task.
    #[doc(hidden)]
    pub fn settle_net_class_styles_blocking(&mut self) {
        settle_net_class_styles_blocking(self)
    }
}

fn plan_net_class_refresh(app: &mut Signex) -> Option<ClassStyleJob> {
    let document = &app.document_state;
    let any_classes = document
        .projects
        .iter()
        .any(|project| !project.data.net_classes.is_empty());
    if !any_classes && app.ui_state.net_class_styles.is_empty() {
        return None;
    }
    let stamp = connectivity_stamp(document);
    if !app
        .ui_state
        .net_class_styles
        .needs_refresh(stamp, &document.projects)
    {
        return None;
    }

    let planned = plan_projects(document);
    let keep: Vec<ProjectId> = planned.iter().map(|p| p.project).collect();
    let cache = &mut app.ui_state.net_class_styles;
    let pruned = cache.retain_projects(&keep);
    let mut snapshot_paths = Vec::new();
    let mut jobs = Vec::new();
    for project in planned {
        if !cache.want(project.project, &project.key) {
            continue;
        }
        if !project.key.classes.is_empty() {
            snapshot_paths.extend(project.open_paths);
        }
        let stitch = app
            .document_view
            .net_nav
            .stitch_share
            .claim(project.project, &project.key);
        jobs.push(ProjectJob {
            project: project.project,
            seq: cache.request_seq(project.project),
            key: project.key,
            project_dir: project.project_dir,
            naming: project.naming,
            project_name: project.project_name,
            stitch,
        });
    }
    if pruned {
        app.clear_schematic_content_caches();
    }
    if jobs.is_empty() {
        return None;
    }
    let open = project_sheets::open_sheets_snapshot_of(&app.document_state, &snapshot_paths);
    Some(ClassStyleJob {
        open: Arc::new(open),
        templates: app.ui_state.sheet_templates.set().clone(),
        jobs,
    })
}

fn refresh_net_class_styles(app: &mut Signex) -> Task<Message> {
    let Some(job) = app.plan_net_class_refresh() else {
        return Task::none();
    };
    if job.needs_no_io() {
        let resolved = job.run();
        app.apply_net_class_styles(&Ok(resolved));
        return Task::none();
    }
    let projects = job
        .jobs
        .iter()
        .map(|j| (j.project, j.key.clone()))
        .collect::<Vec<_>>();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || job.run())
                .await
                .map_err(|e| ResolveFailed {
                    projects,
                    reason: format!("the net-class style task failed: {e}"),
                })
        },
        |result| Message::Ui(UiMsg::NetClassStylesResolved(Arc::new(result))),
    )
}

fn apply_net_class_styles(app: &mut Signex, result: &Result<ResolvedStyles, ResolveFailed>) {
    let resolved = match result {
        Ok(resolved) => resolved,
        Err(failed) => {
            crate::diagnostics::log_warning(&failed.reason);
            app.ui_state.net_class_styles.give_up(&failed.projects);
            return;
        }
    };
    let applied = app.ui_state.net_class_styles.apply(resolved);
    // The net index stitches the same project: each warning is said once,
    // whichever of the two meets it first.
    for warning in &applied.warnings {
        let owner = resolved
            .projects
            .iter()
            .find(|p| p.warnings.contains(warning))
            .map(|p| p.project);
        let reported = &mut app.document_view.net_nav.reported;
        if owner.is_none_or(|project| reported.claim(project, warning)) {
            crate::diagnostics::log_warning(warning);
        }
    }
    // Only a project the job stitched says what is currently wrong with
    // it; one without classes was not, and the index owns its warnings.
    for entry in resolved
        .projects
        .iter()
        .filter(|e| !e.key.classes.is_empty())
    {
        app.document_view
            .net_nav
            .reported
            .settle(entry.project, &entry.warnings);
    }
    if applied.styles_changed {
        app.clear_schematic_content_caches();
    }
    if applied.styles_changed || applied.nets_changed {
        app.refresh_panel_ctx();
    }
}

fn active_class_styles(app: &Signex) -> &std::collections::HashMap<Uuid, NetClassStyle> {
    let placement = app
        .document_state
        .active_path
        .as_deref()
        .and_then(|path| app.shown_placement(path));
    app.ui_state.net_class_styles.styles_in(placement.as_ref())
}

fn active_class_revision(app: &Signex) -> u64 {
    let placement = app
        .document_state
        .active_path
        .as_deref()
        .and_then(|path| app.shown_placement(path));
    app.ui_state
        .net_class_styles
        .revision_in(placement.as_ref())
}

fn active_wire_widths(app: &Signex) -> crate::schematic_runtime::WireWidths<'_> {
    crate::schematic_runtime::WireWidths {
        class_styles: Some(app.active_class_styles()),
        defaults: app.document_state.active_schematic_defaults(),
        designator_standard: app
            .document_state
            .active_path
            .as_deref()
            .and_then(|path| app.document_state.designator_standard_for(path)),
        special_strings: app
            .interaction_state
            .active_canvas()
            .special_strings
            .as_ref(),
        rich_notes: Some(&app.ui_state.rich_notes.renders),
        variant_values: Some(&app.interaction_state.active_canvas().variant_values),
        directive_nets: (app.interaction_state.active_canvas().active_render_cache())
            .map(|c| c.directive_nets()),
    }
}

fn clear_schematic_content_caches(app: &mut Signex) {
    for canvas in app.interaction_state.all_schematic_canvases_mut() {
        canvas.clear_content_cache();
    }
}

fn net_class_failure_of_current_request(
    app: &Signex,
    project: ProjectId,
    reason: &str,
) -> Option<ResolveFailed> {
    let key = app.ui_state.net_class_styles.wanted_key(project)?.clone();
    Some(ResolveFailed {
        projects: vec![(project, key)],
        reason: reason.to_string(),
    })
}

fn settle_net_class_styles_blocking(app: &mut Signex) {
    // The update that came before planned a task this test never ran;
    // treat it as lost so the same inputs are planned again.
    app.ui_state.net_class_styles.give_up_pending();
    if let Some(job) = app.plan_net_class_refresh() {
        let resolved = job.run();
        app.apply_net_class_styles(&Ok(resolved));
    }
}
