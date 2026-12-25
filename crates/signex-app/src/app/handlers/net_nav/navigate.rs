//! Jumping between sheets: to a port's partner, back and forward through the
//! sheets visited, and the shared "go to this member" step.

use iced::Task;
use signex_net::{NetMember, NetMemberKind};
use signex_types::schematic::{SelectedItem, SelectedKind};

use std::sync::Arc;

use crate::app::state::net_nav::{JumpCursor, PendingNetAction, ProjectNetData};

use super::super::super::*;
use super::index_job::IndexLookup;
use super::messages;
use super::target::NetTarget;
use crate::app::handlers::canvas::{AfterOpen, SheetOpen};

/// The selection kind a net member is picked as on its sheet.
pub(super) fn selected_kind_of(member: &NetMember) -> SelectedKind {
    member.selected_kind()
}

/// A member in words, for the Messages panel: `R1.2`, a label's text, a sheet
/// entry's name.
pub(super) fn describe_member(member: &NetMember) -> String {
    match &member.kind {
        NetMemberKind::Pin { reference, pin } => format!("{reference}.{pin}"),
        NetMemberKind::Wire => "a wire".to_string(),
        NetMemberKind::Junction => "a junction".to_string(),
        NetMemberKind::PowerPort | NetMemberKind::Label(_) | NetMemberKind::SheetPin { .. } => {
            member.text.clone()
        }
    }
}

impl Signex {
    /// Go to net partner: from the selected (else pointed-at) port, global
    /// label, hierarchical label or sheet entry to the next one on its net,
    /// cycling when there are several.
    pub(crate) fn jump_to_partner(&mut self) -> Task<Message> {
        jump_to_partner(self)
    }

    /// The selection, else the pointed-at object, when it is a label or sheet
    /// entry.
    fn port_target(&self) -> Option<NetTarget> {
        port_target(self)
    }

    fn jump_with(&mut self, data: &Arc<ProjectNetData>, target: &NetTarget) -> Task<Message> {
        jump_with(self, data, target)
    }

    /// Open `path` at `member`'s placement, select the member and centre on
    /// it. A sheet not open yet is read on a worker and the jump lands when it
    /// arrives. `None` when the sheet could not be opened (said in Messages).
    pub(super) fn go_to_member(
        &mut self,
        data: &ProjectNetData,
        path: &std::path::Path,
        member: &NetMember,
    ) -> Option<Task<Message>> {
        go_to_member(self, data, path, member)
    }

    /// Back / forward through the sheets visited. A sheet that can no longer
    /// be opened is dropped from the history and said so.
    pub(crate) fn step_sheet_history(&mut self, forward: bool) -> Task<Message> {
        step_sheet_history(self, forward)
    }

    /// A history step's sheet could not be read: forget the entry rather than
    /// meet it on every pass, and say so.
    /// Returns whether the entry was dropped: it is only when it is still the
    /// one a step would go to (the stack may have moved while the read ran).
    pub(crate) fn drop_unreadable_history_entry(
        &mut self,
        forward: bool,
        path: &std::path::Path,
    ) -> bool {
        drop_unreadable_history_entry(self, forward, path)
    }

    /// A schematic sheet came into focus: record it as the current one in the
    /// history, and show the net highlight the way that sheet sees it.
    pub(crate) fn note_sheet_focused(&mut self) {
        note_sheet_focused(self)
    }
}

fn jump_to_partner(app: &mut Signex) -> Task<Message> {
    let Some(target) = app.port_target() else {
        crate::diagnostics::log_info(messages::no_port_selected());
        return Task::none();
    };
    let Some(project) = app.project_of_sheet(&target.sheet) else {
        crate::diagnostics::log_info(messages::no_project("Go to net partner"));
        return Task::none();
    };
    // The user asked: a build that failed before may work now.
    app.document_view.net_nav.index.clear_failed(project);
    match app.net_index_lookup(project) {
        IndexLookup::Ready(data) => app.jump_with(&data, &target),
        IndexLookup::Building(build) => {
            app.wait_for_net_index(project, PendingNetAction::JumpToPartner, build)
        }
        IndexLookup::Unavailable => {
            crate::diagnostics::log_warning(messages::index_unavailable());
            Task::none()
        }
    }
}

fn port_target(app: &Signex) -> Option<NetTarget> {
    // A placed symbol is a candidate for its power port; the index says
    // whether it is one.
    let is_port_kind = |t: &NetTarget| {
        matches!(
            t.item.kind,
            SelectedKind::Label | SelectedKind::SheetPin | SelectedKind::Symbol
        )
    };
    app.target_from_selection()
        .filter(is_port_kind)
        .or_else(|| app.target_under_cursor().filter(is_port_kind))
}

fn jump_with(app: &mut Signex, data: &Arc<ProjectNetData>, target: &NetTarget) -> Task<Message> {
    let Some(key) = data.key_of(&target.sheet) else {
        crate::diagnostics::log_warning(messages::sheet_not_in_project());
        return Task::none();
    };
    let placement = app.net_occurrence(data, &target.sheet);
    let occurrence = placement.as_ref();
    let member = data.index.member(&key, target.item.uuid, occurrence);
    let Some(source) = member.filter(|m| m.is_port()) else {
        let name = member.map(describe_member).unwrap_or_default();
        crate::diagnostics::log_info(messages::not_a_port(&name));
        return Task::none();
    };
    let name = describe_member(source);
    // Carry on the lap this jump continues, or start one from this port.
    let anchor = (key.clone(), target.item.uuid, source.occurrence.clone());
    let nav = &mut app.document_view.net_nav;
    if !nav
        .jump
        .as_ref()
        .is_some_and(|c| c.continues(data, &anchor))
    {
        let partners: Vec<NetMember> = data
            .index
            .jump_ring(&key, target.item.uuid, occurrence)
            .into_iter()
            .cloned()
            .collect();
        if partners.is_empty() {
            nav.jump = None;
            crate::diagnostics::log_info(messages::no_partner(&name));
            return Task::none();
        }
        nav.jump = Some(JumpCursor::start(
            Arc::clone(data),
            source.clone(),
            partners,
        ));
    }
    let Some(cursor) = nav.jump.as_mut() else {
        return Task::none();
    };
    let total = cursor.lap_len() - 1;
    let first = cursor.advance().clone();
    let (member, sheet) = (first.clone(), data.sheet_label(&first.sheet));
    let Some(path) = data
        .path_of(&member.sheet)
        .map(std::path::Path::to_path_buf)
    else {
        crate::diagnostics::log_warning(messages::partner_has_no_file(&name, &sheet));
        return Task::none();
    };
    let was_open = app.has_tab_for(&app.resolve_held_spelling(path.clone()));
    let Some(task) = app.go_to_member(data, &path, &member) else {
        return Task::none();
    };
    crate::diagnostics::log_info(if was_open {
        messages::jumped(&name, total, &sheet)
    } else {
        messages::opening_for_jump(&name, total, &sheet)
    });
    task
}

fn go_to_member(
    app: &mut Signex,
    data: &ProjectNetData,
    path: &std::path::Path,
    member: &NetMember,
) -> Option<Task<Message>> {
    let held = app.resolve_held_spelling(path.to_path_buf());
    // Another placement of the same file is another sheet instance: switch
    // to the member's own, not just to the file.
    let shows_it = app.net_occurrence(data, &held).as_ref() == Some(&member.occurrence);
    let shown = app.document_state.active_path.as_deref() == Some(held.as_path());
    let item = SelectedItem::new(member.id, selected_kind_of(member));
    if shown && shows_it {
        return Some(app.handle_focus_at(member.at.x, member.at.y, Some(item)));
    }
    let then = AfterOpen::FocusAt {
        x: member.at.x,
        y: member.at.y,
        item: Some(item),
    };
    let (task, refused) = app.open_sheet_outcome(
        path.to_path_buf(),
        SheetOpen::at(Some(member.occurrence.clone())).then(then),
    );
    if refused {
        crate::diagnostics::log_warning(messages::cannot_open(path));
        return None;
    }
    Some(task)
}

fn step_sheet_history(app: &mut Signex, forward: bool) -> Task<Message> {
    let history = &app.document_view.net_nav.history;
    let Some(path) = history.peek(forward).map(std::path::Path::to_path_buf) else {
        crate::diagnostics::log_info(messages::no_history(forward));
        return Task::none();
    };
    // A cross-probe from the Design Notebook put its file here (#3092).
    if let Some(task) = app.step_history_to_notebook(forward, &path) {
        return task;
    }
    // A second press before the first step's sheet is read would only
    // ask for the same sheet again; the first one is still on its way.
    if app.ui_state.pending_sheet_opens.get(&path).is_some_and(
        |d| matches!(d.requested_then(), AfterOpen::ArriveHistory { forward: f } if *f == forward),
    ) {
        crate::diagnostics::log_info(messages::step_in_progress(&path));
        return Task::none();
    }
    app.open_sheet(
        path,
        SheetOpen::plain().then(AfterOpen::ArriveHistory { forward }),
    )
}

fn drop_unreadable_history_entry(app: &mut Signex, forward: bool, path: &std::path::Path) -> bool {
    let history = &mut app.document_view.net_nav.history;
    if history.peek(forward) != Some(path) {
        return false;
    }
    history.drop_entry(forward);
    crate::diagnostics::log_warning(messages::history_skipped(path));
    true
}

fn note_sheet_focused(app: &mut Signex) {
    if let Some(tab) = app.document_state.tabs.get(app.document_state.active_tab)
        && matches!(tab.kind, TabKind::Schematic)
    {
        let path = tab.path.clone();
        app.document_view.net_nav.history.visit(&path);
    }
    app.sync_net_highlight_to_canvases();
    // A card read on the sheet just left is stale.
    app.document_view.net_nav.hover = Default::default();
    // So is a badge card, and a notebook cross-probe may have left its sheet.
    app.notebook_front_tab_changed();
}
