//! The Object List panel (#1259): its picks, its rows kept in step with the
//! documents, and a row click, which selects through the same paths the Find
//! results use (select in place, or open the sheet and focus the object).
//!
//! Rows are read only when their source changes: the sheet in view is read
//! here, the Project scope's sheets on a blocking thread (unopened sheets come
//! from disk). Filtering, counting and the selection marks are rebuilt only
//! when the rows, the picks or the selection change.
//!
//! Each undocked document window keeps rows of its own and lists the sheet it
//! shows (#2630); names and values read as that sheet's canvas draws them.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use uuid::Uuid;

use super::super::*;
use crate::app::handlers::canvas::{AfterOpen, SheetOpen};
use crate::app::project_sheets::{self, OpenSheets};
use crate::app::state::WindowKind;
use crate::app::state::net_nav::ProjectNetData;
use crate::app::state::scope::CaseFold;
use crate::canvas::CanvasSlot;
use crate::panels::object_list::model::{self, ROW_PAGE, SheetLook, SheetLooks};
use crate::panels::{
    KindChip, ObjectListMsg, ObjectListStatus, ObjectListView, ObjectRef, ObjectRow, ObjectScope,
    PanelKind, PanelMsg,
};

/// What a Project scope read needs, captured from `update` (memory only).
struct ProjectRead {
    open: OpenSheets,
    pages: Vec<PathBuf>,
    root: PathBuf,
    fold: CaseFold,
    active: Option<PathBuf>,
    nets: Option<Arc<ProjectNetData>>,
    looks: SheetLooks,
}

/// Which Object List: the one in the main slots (the main window's, or the
/// acting window's inside its swap) or an undocked window's, read in place
/// outside any swap.
#[derive(Debug, Clone, Copy)]
enum ListSlot {
    Main,
    Window(iced::window::Id),
}

/// The net a wire or bus of the sheet at `path` is on, from the cached index.
fn wire_net_of(nets: Option<&ProjectNetData>, path: &Path, id: Uuid) -> Option<String> {
    let data = nets?;
    let key = data.key_of(path)?;
    let net = *data.index.nets_of(&key, id).first()?;
    let name = &data.index.net(net)?.name;
    (!name.is_empty()).then(|| name.clone())
}

/// Whether `held` and `now` are the same net index, by identity.
fn same_nets(held: &Option<Arc<ProjectNetData>>, now: &Option<Arc<ProjectNetData>>) -> bool {
    match (held, now) {
        (Some(held), Some(now)) => Arc::ptr_eq(held, now),
        (None, None) => true,
        _ => false,
    }
}

/// Whether `a` and `b` differ at most in their document facts (the clock
/// and the files' modified dates).
fn same_but_document_facts(
    a: &crate::canvas::SpecialStrings,
    b: &crate::canvas::SpecialStrings,
) -> bool {
    let mut a = a.clone();
    a.metadata.document_facts = b.metadata.document_facts.clone();
    a == *b
}

/// Whether a text of `sheet` the Object List lists could resolve a token: a
/// value or a note holding `${`, or an `=` expression.
fn lists_a_token(sheet: &signex_types::schematic::SchematicSheet) -> bool {
    let computed = |text: &str| text.contains("${") || text.trim_start().starts_with('=');
    sheet.symbols.iter().any(|s| computed(&s.value))
        || sheet.text_notes.iter().any(|t| computed(&t.text))
}

/// Every project sheet's rows, the sheet in view first and the rest by path.
fn read_project_rows(read: ProjectRead) -> Vec<ObjectRow> {
    let set = project_sheets::assemble_project_sheets_quiet_from(
        &read.open,
        &read.pages,
        &read.root,
        read.fold,
    );
    let mut paths = project_sheets::ordered_project_sheet_paths(&set, read.active.as_deref());
    if let Some(active) = read.active.as_ref()
        && let Some(at) = paths.iter().position(|p| p == active)
    {
        let first = paths.remove(at);
        paths.insert(0, first);
    }
    let nets = read.nets.as_deref();
    let mut rows = Vec::new();
    for path in paths {
        let Some(sheet) = set.sheets.get(&path).or_else(|| read.open.get(&path)) else {
            continue;
        };
        let look = read.looks.of(&path);
        rows.extend(model::sheet_rows(sheet, &path, look, &|id: Uuid| {
            wire_net_of(nets, &path, id)
        }));
    }
    rows
}

impl Signex {
    pub(crate) fn handle_object_list_message(&mut self, msg: ObjectListMsg) -> Task<Message> {
        handle_object_list_message(self, msg)
    }

    /// Select `target` on the canvas; `zoom` also frames it. An object on
    /// another sheet opens that sheet and lands on it once it shows.
    fn go_to_object(&mut self, target: &ObjectRef, zoom: bool) -> Task<Message> {
        go_to_object(self, target, zoom)
    }

    /// Whether a listed text of an open sheet `scope` reads from `active`
    /// could resolve a token, so the clock or a modified date may change
    /// it. A sheet with no open document is read with no special strings.
    fn object_texts_use_tokens(&self, active: &Path, scope: ObjectScope) -> bool {
        object_texts_use_tokens(self, active, scope)
    }

    /// The cached net index of the project that owns `path`, if one is built.
    fn object_list_nets(&self, path: &Path) -> Option<Arc<ProjectNetData>> {
        object_list_nets(self, path)
    }

    /// The window whose rows `slot` lists; `None` for the main window's.
    fn list_owner(&self, slot: ListSlot) -> Option<iced::window::Id> {
        list_owner(self, slot)
    }

    /// The canvas the sheet of `slot` is drawn on.
    fn list_canvas(&self, slot: ListSlot) -> Option<&CanvasSlot> {
        list_canvas(self, slot)
    }

    /// The schematic `slot` lists; `None` for a board or no document.
    fn list_sheet(&self, slot: ListSlot) -> Option<PathBuf> {
        list_sheet(self, slot)
    }

    /// The panel view `slot` draws.
    fn list_view(&self, slot: ListSlot) -> Option<&ObjectListView> {
        list_view(self, slot)
    }

    fn list_view_mut(&mut self, slot: ListSlot) -> Option<&mut ObjectListView> {
        list_view_mut(self, slot)
    }

    /// How the canvas draws the sheet at `path`, with `special` as what its
    /// `${TOKEN}`s resolve to and the active variant's values (#2948).
    pub(crate) fn sheet_look(
        &self,
        path: &Path,
        special: Option<crate::canvas::SpecialStrings>,
    ) -> SheetLook {
        sheet_look(self, path, special)
    }

    /// The looks of a Project read of `active`'s project: every page, every
    /// sheet its hierarchy places and `active` itself, whose `${TOKEN}`s are
    /// its canvas's (`active_special`).
    fn project_looks(
        &self,
        active: &Path,
        pages: &[PathBuf],
        active_special: Option<crate::canvas::SpecialStrings>,
    ) -> SheetLooks {
        project_looks(self, active, pages, active_special)
    }

    /// Stamp of what the rows of `scope` are read from, listed for the sheet
    /// at `active`. The net index is not in it: the source holds the index
    /// it read with and compares it by identity.
    fn object_rows_stamp(&self, active: &Path, scope: ObjectScope) -> u64 {
        object_rows_stamp(self, active, scope)
    }

    /// Keep every Object List's rows in step with the documents, and its view
    /// with the rows, the picks and its canvas's selection: the main slots'
    /// list, then, outside a window's swap, each undocked window's. Runs from
    /// every `finish_update`; does nothing while the panel is closed or
    /// nothing a list reads changed.
    pub(crate) fn sync_object_list(&mut self) -> Task<Message> {
        sync_object_list(self)
    }

    /// [`Self::sync_object_list`] for the list of `slot`.
    fn sync_object_list_in(&mut self, slot: ListSlot) -> Task<Message> {
        sync_object_list_in(self, slot)
    }

    /// Read the rows of `slot` again when their source changed: at once for
    /// the sheet in view, on a blocking thread for the project.
    fn refresh_object_rows(&mut self, slot: ListSlot, active: &Path) -> Task<Message> {
        refresh_object_rows(self, slot, active)
    }

    /// Build the view of `slot` again when its rows, the picks, the sheet in
    /// view or its canvas's selection changed.
    fn refresh_object_list_view(&mut self, slot: ListSlot, active: PathBuf) {
        refresh_object_list_view(self, slot, active)
    }
}

fn handle_object_list_message(app: &mut Signex, msg: ObjectListMsg) -> Task<Message> {
    let state = &mut app.ui_state.object_list;
    match msg {
        ObjectListMsg::FilterChanged(filter) => {
            state.filter = filter;
            state.shown = ROW_PAGE;
        }
        ObjectListMsg::ScopePicked(scope) => {
            state.scope = scope;
            state.shown = ROW_PAGE;
        }
        ObjectListMsg::KindChipToggled(KindChip::All) => state.kinds.clear(),
        ObjectListMsg::KindChipToggled(KindChip::Kind(kind)) => {
            state.kinds.toggle(kind);
        }
        ObjectListMsg::MoreToggled => state.more_open = !state.more_open,
        ObjectListMsg::MoreRowsShown => state.shown = state.row_limit() + ROW_PAGE,
        ObjectListMsg::RowClicked(target) => return app.go_to_object(&target, false),
        ObjectListMsg::RowDoubleClicked(target) => return app.go_to_object(&target, true),
        ObjectListMsg::CellEdit(edit) => return app.handle_object_list_cell_edit(edit),
        ObjectListMsg::ProjectRowsRead {
            window,
            generation,
            rows,
        } => {
            // A window that has closed since has no rows to land in.
            let source = match window {
                None => Some(&mut state.source),
                Some(window) => state.windows.get_mut(&window),
            };
            let Some(source) = source.filter(|s| s.generation == generation) else {
                return Task::none();
            };
            source.reading = false;
            match rows {
                Ok(rows) => {
                    source.rows = rows;
                    source.failed = false;
                }
                Err(why) => {
                    // The stamp stays: a read that fails every time is
                    // tried again when its source changes, not on every
                    // update.
                    source.failed = true;
                    crate::diagnostics::log_warning(why);
                }
            }
        }
    }
    Task::none()
}

fn go_to_object(app: &mut Signex, target: &ObjectRef, zoom: bool) -> Task<Message> {
    let held = app.resolve_held_spelling(target.sheet.clone());
    if app.document_state.active_path.as_deref() == Some(held.as_path()) {
        if zoom {
            return app.handle_focus_at(target.at.x, target.at.y, Some(target.item));
        }
        app.replace_selection(vec![target.item]);
        return Task::none();
    }
    let placement = app
        .document_view
        .panel_ctx
        .navigator
        .hierarchy
        .as_ref()
        .and_then(|h| crate::app::state::default_placement(h.placements_of(&held)));
    let then = AfterOpen::FocusAt {
        x: target.at.x,
        y: target.at.y,
        item: Some(target.item),
    };
    let open = SheetOpen::at(placement).then(then);
    // A window cannot switch sheets inside its swap: the open is queued
    // to the main window, as Find's is.
    if app.interaction_state.acting_window.is_some() {
        return Task::done(Message::Project(ProjectMsg::SheetOpenRequested {
            path: target.sheet.clone(),
            open: Box::new(open),
        }));
    }
    app.open_sheet(target.sheet.clone(), open)
}

fn object_texts_use_tokens(app: &Signex, active: &Path, scope: ObjectScope) -> bool {
    let engines = &app.document_state.engines;
    match scope {
        ObjectScope::ThisSheet => engines
            .get(active)
            .is_some_and(|engine| lists_a_token(engine.document())),
        ObjectScope::Project => engines
            .values()
            .any(|engine| lists_a_token(engine.document())),
    }
}

fn object_list_nets(app: &Signex, path: &Path) -> Option<Arc<ProjectNetData>> {
    let project = app.document_state.document_project(path)?.id;
    app.document_view.net_nav.index.latest(project)
}

fn list_owner(app: &Signex, slot: ListSlot) -> Option<iced::window::Id> {
    match slot {
        ListSlot::Main => app.interaction_state.acting_window,
        ListSlot::Window(window) => Some(window),
    }
}

fn list_canvas(app: &Signex, slot: ListSlot) -> Option<&CanvasSlot> {
    match slot {
        ListSlot::Main => Some(app.interaction_state.active_canvas()),
        ListSlot::Window(window) => app.interaction_state.canvases.get(&window),
    }
}

fn list_sheet(app: &Signex, slot: ListSlot) -> Option<PathBuf> {
    match slot {
        ListSlot::Main => app
            .document_state
            .active_path
            .clone()
            .filter(|_| app.has_active_schematic() && !app.has_active_pcb()),
        ListSlot::Window(window) => match app.ui_state.windows.get(&window) {
            Some(WindowKind::UndockedTab { path, .. })
                if app.document_state.engines.contains_key(path) =>
            {
                Some(path.clone())
            }
            _ => None,
        },
    }
}

fn list_view(app: &Signex, slot: ListSlot) -> Option<&ObjectListView> {
    match slot {
        ListSlot::Main => Some(&app.document_view.panel_ctx.object_list),
        ListSlot::Window(window) => app
            .document_view
            .window_panel_ctx
            .get(&window)
            .map(|ctx| &ctx.object_list),
    }
}

fn list_view_mut(app: &mut Signex, slot: ListSlot) -> Option<&mut ObjectListView> {
    match slot {
        ListSlot::Main => Some(&mut app.document_view.panel_ctx.object_list),
        ListSlot::Window(window) => app
            .document_view
            .window_panel_ctx
            .get_mut(&window)
            .map(|ctx| &mut ctx.object_list),
    }
}

fn sheet_look(
    app: &Signex,
    path: &Path,
    special: Option<crate::canvas::SpecialStrings>,
) -> SheetLook {
    let variant_values = app.variant_values_for_path(path);
    SheetLook {
        placement: app.shown_placement(path),
        special,
        standard: app.document_state.designator_standard_for(path),
        variant_values: (!variant_values.is_empty()).then_some(variant_values),
    }
}

fn project_looks(
    app: &Signex,
    active: &Path,
    pages: &[PathBuf],
    active_special: Option<crate::canvas::SpecialStrings>,
) -> SheetLooks {
    let mut paths: Vec<PathBuf> = pages.to_vec();
    if let Some((hierarchy, _)) = app.hierarchy_describing(active) {
        paths.extend(hierarchy.node_paths().into_iter().map(Path::to_path_buf));
    }
    let mut by_path = std::collections::HashMap::new();
    for path in paths {
        if path == active || by_path.contains_key(&path) {
            continue;
        }
        let special = app.special_strings_for_path(&path);
        let look = app.sheet_look(&path, special);
        by_path.insert(path, look);
    }
    let look = app.sheet_look(active, active_special);
    by_path.insert(active.to_path_buf(), look);
    SheetLooks {
        by_path,
        fallback: SheetLook {
            standard: app.document_state.designator_standard_for(active),
            ..SheetLook::default()
        },
    }
}

fn object_rows_stamp(app: &Signex, active: &Path, scope: ObjectScope) -> u64 {
    let ds = &app.document_state;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    scope.hash(&mut h);
    active.hash(&mut h);
    // What the names and values are drawn with (#2630).
    app.shown_placement(active).hash(&mut h);
    ds.designator_standard_for(active).hash(&mut h);
    let project = ds.document_project(active);
    project.map(|p| &p.data.parameters).hash(&mut h);
    // The active variant's own values (#2948).
    if let Some(data) = project.map(|p| &p.data) {
        data.active_variant_name().hash(&mut h);
        for part in &data.variant_settings.parts {
            (
                &part.variant,
                &part.designator,
                &part.part,
                &part.parameters,
            )
                .hash(&mut h);
        }
    }
    let engine_stamp = |path: &Path, h: &mut std::collections::hash_map::DefaultHasher| {
        if let Some(engine) = ds.engines.get(path) {
            (path, engine.instance_id(), engine.revision()).hash(h);
        }
    };
    match scope {
        ObjectScope::ThisSheet => engine_stamp(active, &mut h),
        ObjectScope::Project => {
            let mut open: Vec<&PathBuf> = ds.engines.keys().collect();
            open.sort();
            for path in open {
                engine_stamp(path, &mut h);
            }
            project_sheets::project_pages(project).hash(&mut h);
            // The other sheets' placements come with their hierarchy.
            let hierarchy = app.hierarchy_describing(active);
            let placed = hierarchy.map(|(tree, settled)| (tree.node_paths(), settled));
            placed.hash(&mut h);
        }
    }
    h.finish()
}

fn sync_object_list(app: &mut Signex) -> Task<Message> {
    let main = app.sync_object_list_in(ListSlot::Main);
    // Inside a window's swap the main slots hold that window's list.
    if app.interaction_state.acting_window.is_some() {
        return main;
    }
    let ui = &mut app.ui_state;
    ui.object_list
        .windows
        .retain(|window, _| ui.windows.contains_key(window));
    let windows: Vec<iced::window::Id> = app
        .document_view
        .window_panel_ctx
        .keys()
        .copied()
        .filter(|window| app.is_document_window(*window))
        .collect();
    let mut tasks = vec![main];
    for window in windows {
        tasks.push(app.sync_object_list_in(ListSlot::Window(window)));
    }
    Task::batch(tasks)
}

fn sync_object_list_in(app: &mut Signex, slot: ListSlot) -> Task<Message> {
    let owner = app.list_owner(slot);
    if !app.is_panel_open(PanelKind::ObjectList) {
        let source = app.ui_state.object_list.source_of_mut(owner);
        if source.stamp.is_some() {
            source.reset();
            if let Some(view) = app.list_view_mut(slot) {
                *view = ObjectListView::default();
            }
        }
        return Task::none();
    }
    let Some(active) = app.list_sheet(slot) else {
        let source = app.ui_state.object_list.source_of_mut(owner);
        if source.stamp.is_some() {
            source.reset();
        }
        if let Some(view) = app.list_view_mut(slot)
            && view.status != ObjectListStatus::NoSchematic
        {
            *view = ObjectListView::default();
        }
        return Task::none();
    };
    let task = app.refresh_object_rows(slot, &active);
    app.refresh_object_list_view(slot, active);
    task
}

fn refresh_object_rows(app: &mut Signex, slot: ListSlot, active: &Path) -> Task<Message> {
    let owner = app.list_owner(slot);
    let ds = &app.document_state;
    // A loose sheet has no project: Project lists the sheet itself.
    let root = ds
        .document_project(active)
        .map(|_| project_sheets::resolve_netlist_root_for(ds, active));
    let scope = match root {
        Some(_) => app.ui_state.object_list.scope,
        None => ObjectScope::ThisSheet,
    };
    let stamp = app.object_rows_stamp(active, scope);
    let canvas_special = app
        .list_canvas(slot)
        .and_then(|canvas| canvas.special_strings.as_ref());
    let nets = app.object_list_nets(active);
    let source = app.ui_state.object_list.source_of(owner);
    let read_from = source.filter(|s| s.stamp == Some(stamp) && same_nets(&s.nets, &nets));
    if read_from.is_some_and(|s| s.special.as_ref() == canvas_special) {
        return Task::none();
    }
    let special = canvas_special.cloned();
    // The clock ticks and every save moves a modified date: rows no
    // listed text of which uses a token read the same (#2630).
    // A first read before the canvas had its strings reads the same too.
    if let Some(read) = read_from
        && match (read.special.as_ref(), special.as_ref()) {
            (Some(read), Some(now)) => same_but_document_facts(read, now),
            (None, _) => true,
            (Some(_), None) => false,
        }
        && !app.object_texts_use_tokens(active, scope)
    {
        app.ui_state.object_list.source_of_mut(owner).special = special;
        return Task::none();
    }
    // Wire rows name their net from the project index (#3039): build one
    // when none is current; when it lands, `same_nets` no longer matches
    // the held index, so the rows are read again.
    let warm = app.warm_net_index_of(active);
    if scope == ObjectScope::ThisSheet {
        let look = app.sheet_look(active, special.clone());
        let rows = match app.document_state.engines.get(active) {
            Some(engine) => model::sheet_rows(engine.document(), active, &look, &|id: Uuid| {
                wire_net_of(nets.as_deref(), active, id)
            }),
            None => Vec::new(),
        };
        let source = app.ui_state.object_list.source_of_mut(owner);
        source.stamp = Some(stamp);
        source.nets = nets;
        source.special = special;
        source.generation += 1;
        source.rows = Arc::new(rows);
        source.reading = false;
        source.failed = false;
        return warm;
    }
    let Some(root) = root else {
        return warm;
    };
    let ds = &app.document_state;
    let project = ds.document_project(active);
    let pages = project_sheets::project_pages(project);
    let read = ProjectRead {
        open: project_sheets::open_sheets_snapshot(ds),
        looks: app.project_looks(active, &pages, special.clone()),
        pages,
        root,
        fold: crate::app::state::project_case::fold_of(project),
        active: Some(active.to_path_buf()),
        nets: nets.clone(),
    };
    let source = app.ui_state.object_list.source_of_mut(owner);
    source.stamp = Some(stamp);
    source.nets = nets;
    source.special = special;
    source.generation += 1;
    source.reading = true;
    let generation = source.generation;
    let read = Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || read_project_rows(read))
                .await
                .map(Arc::new)
                .map_err(|e| format!("Object List: the project read failed: {e}"))
        },
        move |rows| {
            Message::Dock(crate::dock::DockMessage::Panel(PanelMsg::ObjectList(
                ObjectListMsg::ProjectRowsRead {
                    window: owner,
                    generation,
                    rows,
                },
            )))
        },
    );
    Task::batch([warm, read])
}

fn refresh_object_list_view(app: &mut Signex, slot: ListSlot, active: PathBuf) {
    let owner = app.list_owner(slot);
    let state = &app.ui_state.object_list;
    let (Some(canvas), Some(source), Some(shown)) = (
        app.list_canvas(slot),
        state.source_of(owner),
        app.list_view(slot),
    ) else {
        return;
    };
    // A parameter text stands as its part (#4070): it is no row of its own,
    // so it never counts as selected but not listed.
    let by_part = match canvas.active_snapshot() {
        Some(sheet) => sheet.texts_with_their_parts(&canvas.selected),
        None => canvas.selected.clone(),
    };
    let selected = &by_part;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    state.picks_stamp().hash(&mut h);
    // The filter folds by the language's rules.
    app.ui_state.i18n.locale().hash(&mut h);
    let listing = h.finish();
    (source.reading, &active, selected).hash(&mut h);
    let stamp = h.finish();
    // The rows are compared by the Arc the view holds, never by an
    // address hashed into a stamp: a freed address can come back.
    let listed = shown.lists(&source.rows, listing);
    if listed && source.view_stamp == Some(stamp) {
        return;
    }
    let status = if source.reading && source.rows.is_empty() {
        ObjectListStatus::Reading
    } else {
        ObjectListStatus::Ready
    };
    let view = if listed {
        None
    } else {
        let i18n = &app.ui_state.i18n;
        let mut view =
            ObjectListView::build(state, source, status, Some(active.clone()), selected, i18n);
        view.listing_stamp = Some(listing);
        Some(view)
    };
    let (rows, reading) = (Arc::clone(&source.rows), source.reading);
    let selected = selected.clone();
    app.ui_state.object_list.source_of_mut(owner).view_stamp = Some(stamp);
    let Some(slot_view) = app.list_view_mut(slot) else {
        return;
    };
    match view {
        Some(view) => *slot_view = view,
        None => slot_view.select(&rows, reading, status, Some(active), &selected),
    }
}

#[cfg(test)]
#[path = "object_list_tests.rs"]
mod tests;
