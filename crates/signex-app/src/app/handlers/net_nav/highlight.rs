//! The persistent net highlight: set it from a point or the selection, step
//! through the net's members across sheets, clear it, and keep what each
//! canvas draws bright in step with it.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_i18n::{ids, t};
use signex_net::NetMemberKind;
use signex_types::schematic::{InstancePath, SelectedItem};

use crate::app::state::net_nav::{NetHighlight, PendingNetAction, ProjectNetData};
use crate::app::state::{ProjectId, WindowKind};

use super::super::super::*;
use super::index_job::IndexLookup;
use super::messages;
use super::navigate::{describe_member, selected_kind_of};
use super::target::{NetTarget, net_of_target};

/// What stays bright for net `net`, per sheet placement.
pub(super) fn bright_elements(
    data: &ProjectNetData,
    net: usize,
) -> HashMap<(PathBuf, InstancePath), Arc<HashSet<uuid::Uuid>>> {
    data.index
        .highlight_elements(net)
        .into_iter()
        .filter_map(|((key, placement), ids)| {
            Some((
                (data.path_of(&key)?.to_path_buf(), placement),
                Arc::new(ids),
            ))
        })
        .collect()
}

impl Signex {
    /// Highlight the net under the cursor on every sheet (else the selection's).
    pub(crate) fn highlight_net_under_cursor(&mut self) -> Task<Message> {
        highlight_net_under_cursor(self)
    }

    /// Highlight the net of what lies at the world point `at` on every sheet
    /// (else the selection's): a context menu's row, aimed at where the menu
    /// was opened, not where the pointer went to pick the row (#2419).
    pub(crate) fn highlight_net_at(&mut self, at: (f64, f64)) -> Task<Message> {
        highlight_net_at(self, at)
    }

    /// Highlight the selection's net (else the cursor's), and select what is
    /// on it on this sheet.
    pub(crate) fn highlight_related_net_objects(&mut self) -> Task<Message> {
        highlight_related_net_objects(self)
    }

    pub(super) fn highlight_target(
        &mut self,
        target: Option<NetTarget>,
        action: PendingNetAction,
        select_here: bool,
    ) -> Task<Message> {
        highlight_target(self, target, action, select_here)
    }

    fn highlight_with(
        &mut self,
        project: ProjectId,
        data: &ProjectNetData,
        target: &NetTarget,
        select_here: bool,
    ) {
        highlight_with(self, project, data, target, select_here)
    }

    /// Draw `net` bright on every sheet it reaches, named `name` and found
    /// again by `anchor` after a rebuild, and say where it is.
    pub(super) fn set_net_highlight(
        &mut self,
        project: ProjectId,
        data: &ProjectNetData,
        net: usize,
        name: String,
        anchor: signex_net::NetAnchor,
    ) {
        set_net_highlight(self, project, data, net, name, anchor)
    }

    /// Select the members of `net` that sit on the focused sheet.
    fn select_net_members_here(
        &mut self,
        data: &ProjectNetData,
        key: &signex_net::SheetKey,
        net: usize,
        occurrence: Option<&signex_types::schematic::InstancePath>,
    ) {
        select_net_members_here(self, data, key, net, occurrence)
    }

    /// Step to the next or previous member of the highlighted net, across
    /// sheets, opening each sheet it is on.
    pub(crate) fn step_net_highlight(&mut self, forward: bool) -> Task<Message> {
        step_net_highlight(self, forward)
    }

    fn step_with(&mut self, data: &ProjectNetData, forward: bool) -> Task<Message> {
        step_with(self, data, forward)
    }

    /// A schematic Net Inspector row's Highlight (mockup row 58), as a board
    /// row's: draw net `name` bright on every sheet of the project listed,
    /// or no longer when it is the net already highlighted. Nothing moves
    /// and nothing is selected.
    pub(super) fn highlight_listed_net(&mut self, name: &str) -> Task<Message> {
        highlight_listed_net(self, name)
    }

    /// Remove the net highlight.
    pub(crate) fn clear_net_highlight(&mut self) -> Task<Message> {
        clear_net_highlight(self)
    }

    /// A rebuilt index re-resolves the highlighted net, so an edit that adds
    /// or removes members changes what is bright; a net that no longer exists
    /// drops its highlight.
    pub(super) fn refresh_highlight_from(&mut self, project: ProjectId, data: &ProjectNetData) {
        refresh_highlight_from(self, project, data)
    }

    /// Push what stays bright into every schematic canvas: the main one shows
    /// the focused sheet, an undocked window its own. A sheet the net does not
    /// reach (or of another project) shows everything dimmed.
    pub(crate) fn sync_net_highlight_to_canvases(&mut self) {
        sync_net_highlight_to_canvases(self)
    }
}

fn highlight_net_under_cursor(app: &mut Signex) -> Task<Message> {
    let target = app
        .target_under_cursor()
        .or_else(|| app.target_from_selection());
    app.highlight_target(target, PendingNetAction::HighlightUnderCursor, false)
}

fn highlight_net_at(app: &mut Signex, at: (f64, f64)) -> Task<Message> {
    let target = app
        .target_at(at.0, at.1)
        .or_else(|| app.target_from_selection());
    app.highlight_target(target, PendingNetAction::HighlightAtPoint, false)
}

fn highlight_related_net_objects(app: &mut Signex) -> Task<Message> {
    let target = app
        .target_from_selection()
        .or_else(|| app.target_under_cursor());
    app.highlight_target(target, PendingNetAction::HighlightRelated, true)
}

fn highlight_target(
    app: &mut Signex,
    target: Option<NetTarget>,
    action: PendingNetAction,
    select_here: bool,
) -> Task<Message> {
    let Some(target) = target else {
        crate::diagnostics::log_info(messages::nothing_pointed_at());
        return Task::none();
    };
    let Some(project) = app.project_of_sheet(&target.sheet) else {
        crate::diagnostics::log_info(messages::no_project("net highlight"));
        return Task::none();
    };
    app.document_view.net_nav.index.clear_failed(project);
    match app.net_index_lookup(project) {
        IndexLookup::Ready(data) => {
            app.highlight_with(project, &data, &target, select_here);
            Task::none()
        }
        IndexLookup::Building(build) => {
            let task = app.wait_for_net_index(project, action, build);
            // A request aimed at a point is about that point, wherever
            // the pointer goes while the index builds.
            if action == PendingNetAction::HighlightAtPoint
                && let Some(pending) = app.document_view.net_nav.pending.as_mut()
            {
                pending.cursor = Some((target.at.x, target.at.y));
            }
            task
        }
        IndexLookup::Unavailable => {
            crate::diagnostics::log_warning(messages::index_unavailable());
            Task::none()
        }
    }
}

fn highlight_with(
    app: &mut Signex,
    project: ProjectId,
    data: &ProjectNetData,
    target: &NetTarget,
    select_here: bool,
) {
    let placement = app.net_occurrence(data, &target.sheet);
    let pin = app.pin_under(&target.sheet, &target.item, target.at);
    let net = data.key_of(&target.sheet).and_then(|key| {
        let net = net_of_target(data, &key, &target.item, pin.as_deref(), placement.as_ref())?;
        Some((key, net))
    });
    let Some((key, net)) = net else {
        crate::diagnostics::log_info(messages::on_no_net());
        return;
    };
    let name = data
        .index
        .net(net)
        .map(|n| n.name.clone())
        .unwrap_or_default();
    let anchor = data
        .index
        .anchor_in(net, &key, target.item.uuid)
        .or_else(|| data.index.anchor_of(net));
    let Some(anchor) = anchor else {
        crate::diagnostics::log_info(messages::on_no_net());
        return;
    };
    if select_here {
        app.select_net_members_here(data, &key, net, placement.as_ref());
    }
    app.set_net_highlight(project, data, net, name, anchor);
}

fn set_net_highlight(
    app: &mut Signex,
    project: ProjectId,
    data: &ProjectNetData,
    net: usize,
    name: String,
    anchor: signex_net::NetAnchor,
) {
    let elements = bright_elements(data, net);
    let places = elements.len();
    let sheets = elements
        .keys()
        .map(|(path, _)| path)
        .collect::<HashSet<_>>()
        .len();
    let said = messages::highlighted(&name, places, sheets);
    app.document_view.net_nav.highlight = Some(NetHighlight {
        project,
        name,
        anchor,
        cursor: None,
        elements,
    });
    app.sync_net_highlight_to_canvases();
    crate::diagnostics::log_info(said);
}

fn select_net_members_here(
    app: &mut Signex,
    data: &ProjectNetData,
    key: &signex_net::SheetKey,
    net: usize,
    occurrence: Option<&signex_types::schematic::InstancePath>,
) {
    let Some(members) = data.index.net(net).map(|n| &n.members) else {
        return;
    };
    let mut items: Vec<SelectedItem> = Vec::new();
    for member in members
        .iter()
        .filter(|m| &m.sheet == key && occurrence.is_none_or(|o| &m.occurrence == o))
    {
        let item = SelectedItem::new(member.id, selected_kind_of(member));
        if !items.contains(&item) {
            items.push(item);
        }
    }
    app.replace_selection(items);
}

fn step_net_highlight(app: &mut Signex, forward: bool) -> Task<Message> {
    let Some(project) = app
        .document_view
        .net_nav
        .highlight
        .as_ref()
        .map(|h| h.project)
    else {
        crate::diagnostics::log_info(messages::nothing_highlighted());
        return Task::none();
    };
    app.document_view.net_nav.index.clear_failed(project);
    match app.net_index_lookup(project) {
        IndexLookup::Ready(data) => app.step_with(&data, forward),
        IndexLookup::Building(build) => {
            app.wait_for_net_index(project, PendingNetAction::StepHighlight { forward }, build)
        }
        IndexLookup::Unavailable => {
            crate::diagnostics::log_warning(messages::index_unavailable());
            Task::none()
        }
    }
}

fn step_with(app: &mut Signex, data: &ProjectNetData, forward: bool) -> Task<Message> {
    let Some(highlight) = app.document_view.net_nav.highlight.as_mut() else {
        return Task::none();
    };
    let Some(net) = data.index.resolve(&highlight.name, &highlight.anchor) else {
        app.document_view.net_nav.highlight = None;
        app.sync_net_highlight_to_canvases();
        crate::diagnostics::log_info(messages::highlight_gone());
        return Task::none();
    };
    let steps = data.index.steps(net);
    let Some(at) = highlight.step(steps.len(), forward) else {
        crate::diagnostics::log_info(messages::net_has_no_members());
        return Task::none();
    };
    let (name, total) = (highlight.name.clone(), steps.len());
    let member = steps[at].clone();
    let sheet = data.sheet_label(&member.sheet);
    let what = describe_member(&member);
    let Some(path) = data
        .path_of(&member.sheet)
        .map(std::path::Path::to_path_buf)
    else {
        crate::diagnostics::log_warning(messages::net_sheet_has_no_file(&name, &sheet));
        return Task::none();
    };
    let Some(task) = app.go_to_member(data, &path, &member) else {
        return Task::none();
    };
    let kind = match member.kind {
        NetMemberKind::Pin { .. } => "pin",
        NetMemberKind::Label(_) => "label",
        NetMemberKind::SheetPin { .. } => "sheet entry",
        _ => "item",
    };
    crate::diagnostics::log_info(messages::stepped(&name, kind, &what, &sheet, at + 1, total));
    task
}

fn highlight_listed_net(app: &mut Signex, name: &str) -> Task<Message> {
    let Some(project) = app.inspected_project() else {
        crate::diagnostics::log_info(messages::no_project("the Net Inspector"));
        return Task::none();
    };
    let highlight = &app.document_view.net_nav.highlight;
    if highlight
        .as_ref()
        .is_some_and(|h| h.project == project && h.name == name)
    {
        return app.clear_net_highlight();
    }
    // The index the panel lists the row from. A row is listed only
    // from an index, so none here means it could not be read.
    let Some(data) = app.net_inspector_source().1 else {
        crate::diagnostics::log_warning(messages::index_unavailable());
        return Task::none();
    };
    let net = (0..data.index.net_count())
        .find(|&net| data.index.net(net).is_some_and(|n| n.name == name));
    let Some((net, anchor)) = net.and_then(|net| Some((net, data.index.anchor_of(net)?))) else {
        let i18n = &app.ui_state.i18n;
        let line = t!(i18n, ids::PANELS_NET_INSPECTOR_NET_GONE, "net" => name.to_string());
        crate::diagnostics::log_info(line.into_string());
        return Task::none();
    };
    app.set_net_highlight(project, &data, net, name.to_string(), anchor);
    Task::none()
}

fn clear_net_highlight(app: &mut Signex) -> Task<Message> {
    if app.document_view.net_nav.highlight.take().is_none() {
        crate::diagnostics::log_info(messages::nothing_to_clear());
        return Task::none();
    }
    app.sync_net_highlight_to_canvases();
    crate::diagnostics::log_info(messages::cleared());
    Task::none()
}

fn refresh_highlight_from(app: &mut Signex, project: ProjectId, data: &ProjectNetData) {
    let Some(highlight) = app.document_view.net_nav.highlight.as_mut() else {
        return;
    };
    if highlight.project != project {
        return;
    }
    match data.index.resolve(&highlight.name, &highlight.anchor) {
        Some(net) => {
            highlight.elements = bright_elements(data, net);
            if let Some(n) = data.index.net(net) {
                highlight.name.clone_from(&n.name);
            }
            // Anchor on something that still exists, so the next rebuild
            // does not depend on an element that may be gone by then.
            if let Some(anchor) = data.index.anchor_of(net) {
                highlight.anchor = anchor;
            }
        }
        None => {
            app.document_view.net_nav.highlight = None;
            crate::diagnostics::log_info(messages::highlight_gone());
        }
    }
    app.sync_net_highlight_to_canvases();
}

fn sync_net_highlight_to_canvases(app: &mut Signex) {
    // A hovered timing lane's net shows in its place (#3522).
    let highlight = super::named::shown_highlight(&app.document_view.net_nav);
    let main_path = app.sheet_in_view().map(std::path::Path::to_path_buf);
    let mut per_window: Vec<(iced::window::Id, Option<std::path::PathBuf>)> = Vec::new();
    for id in app.interaction_state.canvases.keys() {
        let path = match app.ui_state.windows.get(id) {
            Some(WindowKind::UndockedTab { path, .. }) => Some(path.clone()),
            _ => None,
        };
        per_window.push((*id, path));
    }
    let bright = |path: Option<&std::path::Path>| {
        let highlight = highlight?;
        let path = path?;
        if app.project_of_sheet(path) != Some(highlight.project) {
            return None;
        }
        // The placement is read once, as hover, jumps and the target read it.
        let data = app.document_view.net_nav.index.latest(highlight.project)?;
        let placement = app.net_occurrence(&data, path);
        Some(highlight.bright_on(path, placement.as_ref()))
    };
    let main = bright(main_path.as_deref());
    let windows: Vec<_> = per_window
        .iter()
        .map(|(id, path)| (*id, bright(path.as_deref())))
        .collect();
    app.interaction_state.canvas.set_net_highlight(main);
    for (id, bright) in windows {
        if let Some(slot) = app.interaction_state.canvases.get_mut(&id) {
            slot.set_net_highlight(bright);
        }
    }
}
