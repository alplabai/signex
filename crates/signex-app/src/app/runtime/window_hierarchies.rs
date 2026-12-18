//! The sheet hierarchy of a project an undocked window shows (#2021).
//!
//! The Navigator's hierarchy follows the focused document's project. A
//! window on a sheet of another project needs that project's own hierarchy
//! to know the sheet's placements, so one is assembled off-thread per such
//! project (see `state/window_hierarchies.rs`).

use std::path::Path;

use iced::Task;

use super::super::*;
use super::navigator_ctx::assemble_navigator;
use crate::app::project_sheets::{open_sheets_snapshot, project_root_sheet_path};
use crate::app::sheet_hierarchy::SheetHierarchy;
use crate::app::state::WindowKind;
use crate::app::state::navigator_job::{NavigatorAssembly, NavigatorRequest};

impl Signex {
    /// Record which projects' hierarchies the undocked windows need: the
    /// owners of their sheets, except the one the Navigator already holds.
    pub(super) fn want_window_hierarchies(&mut self) {
        want_window_hierarchies(self)
    }

    /// Start the assemblies `want_window_hierarchies` asked for.
    pub(crate) fn start_window_hierarchy_assemblies(&mut self) -> Vec<Task<Message>> {
        start_window_hierarchy_assemblies(self)
    }

    /// An assembly landed: keep it if it is still wanted, then redraw the
    /// windows' designators from it.
    pub(crate) fn handle_window_hierarchy_assembled(
        &mut self,
        root: &Path,
        generation: u64,
        assembly: Result<Box<NavigatorAssembly>, String>,
    ) -> Task<Message> {
        handle_window_hierarchy_assembled(self, root, generation, assembly)
    }

    /// Run the wanted window assemblies inline, as the Tasks would. For
    /// tests; production never calls it, so `update` stays free of disk reads.
    #[doc(hidden)]
    pub(super) fn settle_window_hierarchies(&mut self) {
        settle_window_hierarchies(self)
    }

    /// The hierarchy that describes the project owning the sheet at `path`,
    /// and whether it is current (nothing is rebuilding it):
    /// - the Navigator's while it holds that sheet's own project;
    /// - else the one assembled for the undocked windows;
    /// - for a sheet no project owns, the Navigator's when it is focused.
    pub(crate) fn hierarchy_describing(&self, path: &Path) -> Option<(&SheetHierarchy, bool)> {
        hierarchy_describing(self, path)
    }

    /// Why a designator write on the sheet at `path` that resolved no
    /// placement must not fall back to the shared `reference`, if it must not:
    /// the sheet belongs to a project whose hierarchy is being read (or could
    /// not be), so the sheet may be placed more than once. Nothing is refused
    /// for a loose sheet, a project with no root sheet (no hierarchy will
    /// come), or the root sheet itself (always the root chain).
    pub(crate) fn designator_write_refusal(&self, path: &Path) -> Option<&'static str> {
        designator_write_refusal(self, path)
    }
}

fn want_window_hierarchies(app: &mut Signex) {
    let navigator_root = app.navigator_project_scope().map(|(root, ..)| root);
    let mut requests: Vec<NavigatorRequest> = Vec::new();
    let paths: Vec<_> = app
        .ui_state
        .windows
        .values()
        .filter_map(|kind| match kind {
            WindowKind::UndockedTab { path, .. } => Some(path.clone()),
            _ => None,
        })
        .collect();
    for path in paths {
        let Some((root, pages, fold, project_name)) = app
            .document_state
            .document_project(&path)
            .and_then(Signex::project_scope_of)
        else {
            continue;
        };
        if Some(&root) == navigator_root.as_ref() || requests.iter().any(|r| r.root == root) {
            continue;
        }
        let fingerprint = app.navigator_fingerprint(&root, &pages, fold, &project_name);
        requests.push(NavigatorRequest {
            fingerprint,
            root,
            pages,
            fold,
            project_name,
        });
    }
    app.document_view
        .window_hierarchies
        .want(requests, navigator_root.as_slice());
}

fn start_window_hierarchy_assemblies(app: &mut Signex) -> Vec<Task<Message>> {
    let started = app.document_view.window_hierarchies.begin_all();
    if started.is_empty() {
        return Vec::new();
    }
    // One snapshot shared by every assembly, not a deep copy per window.
    let open = std::sync::Arc::new(open_sheets_snapshot(&app.document_state));
    started
        .into_iter()
        .map(|(generation, request)| {
            let (open, root) = (open.clone(), request.root.clone());
            Task::perform(
                async move {
                    crate::io_ports::worker::run_job(move || assemble_navigator(&open, request))
                        .await
                        .map_err(|error| error.to_string())
                },
                move |assembly| {
                    Message::Project(ProjectMsg::WindowHierarchyAssembled(
                        root.clone(),
                        generation,
                        assembly.map(Box::new),
                    ))
                },
            )
        })
        .collect()
}

fn handle_window_hierarchy_assembled(
    app: &mut Signex,
    root: &Path,
    generation: u64,
    assembly: Result<Box<NavigatorAssembly>, String>,
) -> Task<Message> {
    if let Err(reason) = &assembly {
        crate::diagnostics::log_warning(format!(
            "Window: the sheet hierarchy of {} could not be built ({reason})",
            root.display()
        ));
    }
    let applied = app
        .document_view
        .window_hierarchies
        .finish(root, generation, assembly);
    if applied {
        app.refresh_window_designators();
        app.refresh_window_not_fitted();
        app.refresh_all_variant_values();
    }
    // `update` starts any follow-up assembly once this message is handled.
    Task::none()
}

fn settle_window_hierarchies(app: &mut Signex) {
    app.want_window_hierarchies();
    app.document_view.window_hierarchies.abandon_running();
    loop {
        let started = app.document_view.window_hierarchies.begin_all();
        if started.is_empty() {
            break;
        }
        let open = open_sheets_snapshot(&app.document_state);
        for (generation, request) in started {
            let root = request.root.clone();
            let assembly = assemble_navigator(&open, request);
            app.document_view
                .window_hierarchies
                .finish(&root, generation, Ok(Box::new(assembly)));
        }
    }
    app.refresh_window_designators();
    app.refresh_window_not_fitted();
    app.refresh_all_variant_values();
}

fn hierarchy_describing<'app>(
    app: &'app Signex,
    path: &Path,
) -> Option<(&'app SheetHierarchy, bool)> {
    let ds = &app.document_state;
    let document_view = &app.document_view;
    let navigator = document_view.panel_ctx.navigator.hierarchy.as_ref();
    let Some(owner_root) = ds.document_project(path).and_then(project_root_sheet_path) else {
        return navigator
            .filter(|_| ds.active_path.as_deref() == Some(path))
            .map(|h| (h, app.navigator_is_settled()));
    };
    let navigator_is_owners = |h: &&SheetHierarchy| {
        h.root
            .as_ref()
            .is_some_and(|node| node.is_at(&owner_root, h.fold))
    };
    match navigator.filter(navigator_is_owners) {
        Some(h) => Some((h, app.navigator_is_settled())),
        None => document_view
            .window_hierarchies
            .hierarchy_of(&owner_root)
            .map(|h| (h, document_view.window_hierarchies.is_settled(&owner_root))),
    }
}

fn designator_write_refusal(app: &Signex, path: &Path) -> Option<&'static str> {
    let ds = &app.document_state;
    let document_view = &app.document_view;
    let project = ds.document_project(path)?;
    let root = project_root_sheet_path(project)?;
    let key = |p: &Path| crate::app::sheet_hierarchy::sheet_path_key(p, project.case_fold);
    if key(path) == key(&root) || app.hierarchy_describing(path).is_some() {
        return None;
    }
    // No job known for the project: fail closed, as if still being read.
    let exhausted = if document_view.navigator_job.wanted_root() == Some(root.as_path()) {
        document_view.navigator_job.is_exhausted()
    } else {
        document_view
            .window_hierarchies
            .is_exhausted(&root)
            .unwrap_or(false)
    };
    Some(if exhausted {
        concat!(
            "the sheet's project could not be read, so it is not known which ",
            "placement this is, and writing the shared reference could rename ",
            "every placement of the sheet"
        )
    } else {
        concat!(
            "the sheet's project is still being read to tell which placement ",
            "this is, and writing the shared reference could rename every ",
            "placement of the sheet; try again in a moment"
        )
    })
}
