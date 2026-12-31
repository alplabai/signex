//! The Net Parameters section of a selected net (#3482): its snapshot and its
//! events. A power port, a net label or a wire of the net shows it. Add puts
//! a parameter or a Net Parameters directive on the net, and every edit is an
//! engine command, so one undo step; Go to selects a listed directive and
//! shows it.

use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind};

use super::super::super::*;
use crate::app::command::RunShown;
use crate::app::handlers::dock::row_edit::row_edit;
use crate::app::sheet_hierarchy::SheetNodeKind;
use crate::panels::{PortNetParams, PortNetParamsMsg, net_of_object, orphan_parameters};

/// Where a Net Parameters directive for the net of `owner` goes: the object's
/// own point (a port or label position, a wire's middle) when a wire of its
/// net runs through it, else the start of the net's first wire on the sheet;
/// `None` when the net has no wire here.
pub(crate) fn net_directive_point(sheet: &SchematicSheet, owner: uuid::Uuid) -> Option<Point> {
    let net_name = net_of_object(sheet, owner)?;
    let own = sheet
        .symbols
        .iter()
        .find(|s| s.uuid == owner)
        .map(|s| s.position)
        .or_else(|| {
            sheet
                .labels
                .iter()
                .find(|l| l.uuid == owner)
                .map(|l| l.position)
        })
        .or_else(|| {
            sheet
                .wires
                .iter()
                .find(|w| w.uuid == owner)
                .map(|w| Point::new((w.start.x + w.end.x) / 2.0, (w.start.y + w.end.y) / 2.0))
        })?;
    let members = signex_net::sheet_net_members(sheet);
    let net = members.iter().find(|n| n.name == net_name)?;
    let on_net_wire =
        signex_net::wire_at_point(sheet, &own).is_some_and(|wire| net.holds_element(wire));
    if on_net_wire {
        return Some(own);
    }
    sheet
        .wires
        .iter()
        .find(|w| net.holds_element(w.uuid))
        .map(|wire| wire.start)
}

/// The first of "Parameter", "Parameter 2", ... that `taken` does not hold.
fn free_parameter_name(taken: &[String]) -> String {
    let mut name = "Parameter".to_string();
    let mut n = 1;
    while taken.contains(&name) {
        n += 1;
        name = format!("Parameter {n}");
    }
    name
}

impl Signex {
    /// The project's sheets that are open, root-most first (by depth, then
    /// project order), named by file: the order the parameters of a net
    /// merge in. Empty without a sheet hierarchy.
    fn sheets_root_most_first(&self) -> Vec<(String, &SchematicSheet)> {
        sheets_root_most_first(self)
    }

    /// Rebuild the Net Parameters section of the selected power port, net
    /// label or wire, keeping its tab, open Add menu and typed name while the
    /// same object on the same sheet stays selected, and the list of
    /// parameters kept for nets that are not on the sheet. Another selection
    /// keeps a typed name, as the name box's blur would, and ends a value's
    /// typing run, so a later edit is its own undo step.
    pub(crate) fn refresh_port_net_params(&mut self) {
        refresh_port_net_params(self)
    }

    /// Rename the parameter whose name `old`'s section was still typing when
    /// the selection moved on: a canvas click can land ahead of the name
    /// box's blur. Only while the sheet being edited is still the one the
    /// section was built on (after a tab switch the draft is dropped, never
    /// written to another sheet's net of that name), and only a parameter it
    /// still holds under the stored name; whether a rename was sent.
    fn keep_left_name_draft(&mut self, old: &PortNetParams) -> bool {
        keep_left_name_draft(self, old)
    }

    fn net_parameters_snapshot(
        &self,
    ) -> (
        Option<PortNetParams>,
        Vec<crate::panels::OrphanNetParameters>,
    ) {
        net_parameters_snapshot(self)
    }

    /// One Messages line for each parameter of a freshly selected net that a
    /// sheet nearer the root overrides.
    fn log_net_parameter_conflicts(&self, panel: &PortNetParams) {
        log_net_parameter_conflicts(self, panel)
    }

    /// An event of a net's Net Parameters section.
    pub(crate) fn port_net_params_event(&mut self, event: &PortNetParamsMsg) {
        port_net_params_event(self, event)
    }

    fn close_net_parameters_menu(&mut self) {
        close_net_parameters_menu(self)
    }

    /// Close the typing run of the sheet a parameter edit acts on.
    fn end_net_parameter_typing_run(&mut self) {
        end_net_parameter_typing_run(self)
    }

    /// Add a parameter to the selected net, named apart from every listed
    /// row, this sheet's or another's, and with no value. A net nothing names
    /// is refused, with the reason in Messages.
    fn add_net_parameter(&mut self) {
        add_net_parameter(self)
    }

    /// Rename (`new_name`) or revalue (`value`) a parameter of the selected
    /// net. A run of value edits is one undo step.
    fn update_net_parameter(
        &mut self,
        name: &str,
        new_name: Option<String>,
        value: Option<String>,
    ) {
        update_net_parameter(self, name, new_name, value)
    }

    /// Place a Net Parameters directive on the net of `owner`, as one undo
    /// step, or say in Messages why not.
    fn add_net_parameters_directive(&mut self, owner: uuid::Uuid) {
        add_net_parameters_directive(self, owner)
    }
}

fn sheets_root_most_first(app: &Signex) -> Vec<(String, &SchematicSheet)> {
    let Some(hierarchy) = app.document_view.panel_ctx.navigator.hierarchy.as_ref() else {
        return Vec::new();
    };
    let mut out: Vec<(String, &SchematicSheet)> = Vec::new();
    let mut seen: Vec<&std::path::Path> = Vec::new();
    let mut level: Vec<_> = hierarchy.top_level().collect();
    while !level.is_empty() {
        let mut next = Vec::new();
        for node in level {
            next.extend(node.children.iter());
            if matches!(node.kind, SheetNodeKind::Cycle | SheetNodeKind::Rejected)
                || seen.contains(&node.path.as_path())
            {
                continue;
            }
            seen.push(&node.path);
            if let Some(engine) = app.document_state.engines.get(&node.path) {
                let name = node
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                out.push((name, engine.document()));
            }
        }
        level = next;
    }
    out
}

fn refresh_port_net_params(app: &mut Signex) {
    let previous = app.document_view.panel_ctx.port_net_params.take();
    let (mut panel, mut orphans) = app.net_parameters_snapshot();
    let shown = panel.as_ref().map(|p| (p.owner, p.sheet.clone()));
    let is_same = |old: &PortNetParams| shown == Some((old.owner, old.sheet.clone()));
    if let Some(old) = previous.as_ref().filter(|old| !is_same(old)) {
        if app.keep_left_name_draft(old) {
            (panel, orphans) = app.net_parameters_snapshot();
        }
        match &old.sheet {
            Some(path) => app.document_state.end_typing_run_on(path),
            None => app.end_net_parameter_typing_run(),
        }
    }
    app.document_view.panel_ctx.orphan_net_parameters = orphans;
    let Some(mut panel) = panel else {
        return;
    };
    match previous.filter(|old| is_same(old)) {
        Some(old) => {
            panel.tab = old.tab;
            panel.add_open = old.add_open;
            panel.name_draft = old
                .name_draft
                .filter(|(name, _)| panel.parameters.iter().any(|p| p.here && &p.name == name));
        }
        None => app.log_net_parameter_conflicts(&panel),
    }
    app.document_view.panel_ctx.port_net_params = Some(Box::new(panel));
}

fn keep_left_name_draft(app: &mut Signex, old: &PortNetParams) -> bool {
    let Some((stored, text)) = old.name_draft.as_ref().filter(|(s, t)| s != t) else {
        return false;
    };
    if old.sheet.as_deref() != app.document_state.edit_path() {
        return false;
    }
    let held = app.document_state.edit_engine().is_some_and(|engine| {
        // Stored under the net's join key too (#3682): the engine edits
        // the list saved under VCC for the net shown as " VCC ".
        let params = &engine.document().net_parameters;
        params
            .iter()
            .filter(|(net, _)| signex_types::schematic::same_net_name(net, &old.net))
            .any(|(_, rows)| rows.iter().any(|row| &row.name == stored))
    });
    if !held {
        return false;
    }
    // Not through the selection refresh: this runs inside it. The run
    // logs a refusal itself.
    row_edit(
        app,
        RunShown::ONE_EDIT_PROPERTIES_KEPT,
        vec![signex_engine::Command::UpdateNetParameter {
            net: old.net.clone(),
            name: stored.clone(),
            new_name: Some(text.clone()),
            value: None,
        }],
    );
    true
}

fn net_parameters_snapshot(
    app: &Signex,
) -> (
    Option<PortNetParams>,
    Vec<crate::panels::OrphanNetParameters>,
) {
    let Some(engine) = app.document_state.edit_engine() else {
        return (None, Vec::new());
    };
    let active = engine.document();
    let orphans = orphan_parameters(active);
    let selected = &app.interaction_state.active_canvas().selected;
    let [item] = selected.as_slice() else {
        return (None, orphans);
    };
    if !matches!(
        item.kind,
        SelectedKind::Symbol | SelectedKind::Label | SelectedKind::Wire
    ) {
        return (None, orphans);
    }
    let here = app
        .document_state
        .active_path
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let sheets = app.sheets_root_most_first();
    let sheet = app
        .document_state
        .edit_path()
        .map(std::path::Path::to_path_buf);
    let panel = PortNetParams::build(active, &here, item.uuid, &sheets)
        .map(|panel| PortNetParams { sheet, ..panel });
    (panel, orphans)
}

fn log_net_parameter_conflicts(app: &Signex, panel: &PortNetParams) {
    for row in &panel.parameters {
        let Some(winner) = &row.overridden_by else {
            continue;
        };
        let line = signex_i18n::t!(
            app.ui_state.i18n,
            signex_i18n::ids::PROPERTIES_NET_PARAMS_CONFLICT,
            "net" => panel.net.as_str(),
            "name" => row.name.as_str(),
            "sheet" => row.sheet.as_str(),
            "winner" => winner.as_str()
        );
        crate::diagnostics::log_info(line.into_string());
    }
}

fn port_net_params_event(app: &mut Signex, event: &PortNetParamsMsg) {
    app.refresh_port_net_params();
    match event {
        PortNetParamsMsg::TabPicked(tab) => {
            if let Some(panel) = app.document_view.panel_ctx.port_net_params.as_mut() {
                panel.tab = *tab;
            }
        }
        PortNetParamsMsg::AddMenuToggled => {
            if let Some(panel) = app.document_view.panel_ctx.port_net_params.as_mut() {
                panel.add_open = !panel.add_open;
            }
        }
        PortNetParamsMsg::DirectiveAddChosen(owner) => {
            app.close_net_parameters_menu();
            app.add_net_parameters_directive(*owner);
        }
        PortNetParamsMsg::ParameterAddChosen => {
            app.close_net_parameters_menu();
            app.add_net_parameter();
        }
        PortNetParamsMsg::ParameterValueTyped { name, value } => {
            app.update_net_parameter(name, None, Some(value.clone()));
        }
        PortNetParamsMsg::ParameterValueLeft => app.end_net_parameter_typing_run(),
        PortNetParamsMsg::ParameterNameTyped { name, text } => {
            if let Some(panel) = app.document_view.panel_ctx.port_net_params.as_mut() {
                panel.name_draft = Some((name.clone(), text.clone()));
            }
        }
        PortNetParamsMsg::ParameterNameSubmitted { name } => {
            let typed = app
                .document_view
                .panel_ctx
                .port_net_params
                .as_mut()
                .and_then(|panel| panel.name_draft.take())
                .filter(|(stored, text)| stored == name && text != name)
                .map(|(_, text)| text);
            if let Some(text) = typed {
                app.update_net_parameter(name, Some(text), None);
            }
        }
        PortNetParamsMsg::ParameterNameCancelled { name } => {
            if let Some(panel) = app.document_view.panel_ctx.port_net_params.as_mut()
                && panel
                    .name_draft
                    .as_ref()
                    .is_some_and(|(stored, _)| stored == name)
            {
                panel.name_draft = None;
            }
        }
        PortNetParamsMsg::ParameterRemoveClicked { net, name } => {
            // The run logs a refusal itself.
            row_edit(
                app,
                RunShown::ONE_EDIT,
                vec![signex_engine::Command::RemoveNetParameter {
                    net: net.clone(),
                    name: name.clone(),
                }],
            );
        }
        PortNetParamsMsg::GoToDirectiveClicked(id) => {
            let Some(at) = app.placed_directive(*id).map(|d| d.anchor()) else {
                return;
            };
            app.focus_world_point(
                at.x,
                at.y,
                Some(SelectedItem::new(*id, SelectedKind::Directive)),
            );
        }
    }
}

fn close_net_parameters_menu(app: &mut Signex) {
    if let Some(panel) = app.document_view.panel_ctx.port_net_params.as_mut() {
        panel.add_open = false;
    }
}

fn end_net_parameter_typing_run(app: &mut Signex) {
    if let Some(sheet) = (app.document_state.edit_path()).map(std::path::Path::to_path_buf) {
        app.document_state.end_typing_run_on(&sheet);
    }
}

fn add_net_parameter(app: &mut Signex) {
    let Some(panel) = app.document_view.panel_ctx.port_net_params.as_ref() else {
        return;
    };
    let net = panel.net.clone();
    let taken: Vec<String> = panel.parameters.iter().map(|p| p.name.clone()).collect();
    let unnamed = app
        .document_state
        .edit_engine()
        .is_some_and(|engine| !signex_net::is_user_named_net(engine.document(), &net));
    if unnamed {
        let line = signex_i18n::t!(
            app.ui_state.i18n,
            signex_i18n::ids::PROPERTIES_NET_PARAMS_UNNAMED,
            "net" => net.as_str()
        );
        crate::diagnostics::log_info(line.into_string());
        return;
    }
    // The run logs a refusal itself.
    row_edit(
        app,
        RunShown::ONE_EDIT,
        vec![signex_engine::Command::AddNetParameter {
            net,
            name: free_parameter_name(&taken),
            value: String::new(),
        }],
    );
}

fn update_net_parameter(
    app: &mut Signex,
    name: &str,
    new_name: Option<String>,
    value: Option<String>,
) {
    let Some(net) = app
        .document_view
        .panel_ctx
        .port_net_params
        .as_ref()
        .map(|panel| panel.net.clone())
    else {
        return;
    };
    // The run logs a refusal itself.
    row_edit(
        app,
        RunShown::ONE_EDIT,
        vec![signex_engine::Command::UpdateNetParameter {
            net,
            name: name.to_string(),
            new_name,
            value,
        }],
    );
}

fn add_net_parameters_directive(app: &mut Signex, owner: uuid::Uuid) {
    let at = app
        .document_state
        .edit_engine()
        .and_then(|engine| net_directive_point(engine.document(), owner));
    let Some(at) = at else {
        let line = signex_i18n::t!(
            app.ui_state.i18n,
            signex_i18n::ids::PROPERTIES_NET_PARAMS_NO_WIRE
        );
        crate::diagnostics::log_info(line.into_string());
        return;
    };
    // The point is on a wire of the net, so the Net Parameters tool's
    // click places the flag there (its run logs a refusal itself).
    app.net_parameters_click(at);
}

#[cfg(test)]
#[path = "port_net_params_tests.rs"]
mod tests;
