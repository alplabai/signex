//! The Net Parameters section of a selected net (#3482): its snapshot and its
//! events. A power port, a net label or a wire of the net shows it. Add puts
//! a parameter or a Net Parameters directive on the net, and every edit is an
//! engine command, so one undo step; Go to selects a listed directive and
//! shows it.

use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind};

use super::super::super::*;
use super::place_directive::net_parameters_directive;
use crate::app::sheet_hierarchy::SheetNodeKind;
use crate::ignore::IgnoreResult;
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
    let netlist = signex_net::build_netlist(sheet);
    let net = netlist.nets.iter().find(|n| n.name == net_name)?;
    let on_net_wire =
        signex_net::wire_at_point(sheet, &own).is_some_and(|wire| net.wires.contains(&wire));
    if on_net_wire {
        return Some(own);
    }
    net.wires
        .iter()
        .find_map(|id| sheet.wires.iter().find(|w| w.uuid == *id))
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
        let Some(hierarchy) = self.document_view.panel_ctx.navigator.hierarchy.as_ref() else {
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
                if let Some(engine) = self.document_state.engines.get(&node.path) {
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

    /// Rebuild the Net Parameters section of the selected power port, net
    /// label or wire, keeping its tab, open Add menu and typed name while the
    /// same object stays selected, and the list of parameters kept for nets
    /// that are not on the sheet.
    pub(crate) fn refresh_port_net_params(&mut self) {
        let previous = self.document_view.panel_ctx.port_net_params.take();
        let (panel, orphans) = self.net_parameters_snapshot();
        self.document_view.panel_ctx.orphan_net_parameters = orphans;
        let Some(mut panel) = panel else {
            return;
        };
        match previous.filter(|old| old.owner == panel.owner) {
            Some(old) => {
                panel.tab = old.tab;
                panel.add_open = old.add_open;
                panel.name_draft = old
                    .name_draft
                    .filter(|(name, _)| panel.parameters.iter().any(|p| p.here && &p.name == name));
            }
            None => self.log_net_parameter_conflicts(&panel),
        }
        self.document_view.panel_ctx.port_net_params = Some(Box::new(panel));
    }

    fn net_parameters_snapshot(
        &self,
    ) -> (
        Option<PortNetParams>,
        Vec<crate::panels::OrphanNetParameters>,
    ) {
        let Some(engine) = self.document_state.edit_engine() else {
            return (None, Vec::new());
        };
        let active = engine.document();
        let orphans = orphan_parameters(active);
        let selected = &self.interaction_state.active_canvas().selected;
        let [item] = selected.as_slice() else {
            return (None, orphans);
        };
        if !matches!(
            item.kind,
            SelectedKind::Symbol | SelectedKind::Label | SelectedKind::Wire
        ) {
            return (None, orphans);
        }
        let here = self
            .document_state
            .active_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let sheets = self.sheets_root_most_first();
        let panel = PortNetParams::build(active, &here, item.uuid, &sheets);
        (panel, orphans)
    }

    /// One Messages line for each parameter of a freshly selected net that a
    /// sheet nearer the root overrides.
    fn log_net_parameter_conflicts(&self, panel: &PortNetParams) {
        for row in &panel.parameters {
            let Some(winner) = &row.overridden_by else {
                continue;
            };
            let line = signex_i18n::t!(
                self.ui_state.i18n,
                signex_i18n::ids::PROPERTIES_NET_PARAMS_CONFLICT,
                "net" => panel.net.as_str(),
                "name" => row.name.as_str(),
                "sheet" => row.sheet.as_str(),
                "winner" => winner.as_str()
            );
            crate::diagnostics::log_info(line.into_string());
        }
    }

    /// An event of a net's Net Parameters section.
    pub(crate) fn port_net_params_event(&mut self, event: &PortNetParamsMsg) {
        self.refresh_port_net_params();
        match event {
            PortNetParamsMsg::TabPicked(tab) => {
                if let Some(panel) = self.document_view.panel_ctx.port_net_params.as_mut() {
                    panel.tab = *tab;
                }
            }
            PortNetParamsMsg::AddMenuToggled => {
                if let Some(panel) = self.document_view.panel_ctx.port_net_params.as_mut() {
                    panel.add_open = !panel.add_open;
                }
            }
            PortNetParamsMsg::DirectiveAddChosen(owner) => {
                self.close_net_parameters_menu();
                self.add_net_parameters_directive(*owner);
            }
            PortNetParamsMsg::ParameterAddChosen => {
                self.close_net_parameters_menu();
                self.add_net_parameter();
            }
            PortNetParamsMsg::ParameterValueTyped { name, value } => {
                self.update_net_parameter(name, None, Some(value.clone()));
            }
            PortNetParamsMsg::ParameterNameTyped { name, text } => {
                if let Some(panel) = self.document_view.panel_ctx.port_net_params.as_mut() {
                    panel.name_draft = Some((name.clone(), text.clone()));
                }
            }
            PortNetParamsMsg::ParameterNameSubmitted { name } => {
                let typed = self
                    .document_view
                    .panel_ctx
                    .port_net_params
                    .as_mut()
                    .and_then(|panel| panel.name_draft.take())
                    .filter(|(stored, _)| stored == name)
                    .map(|(_, text)| text);
                if let Some(text) = typed {
                    self.update_net_parameter(name, Some(text), None);
                }
            }
            PortNetParamsMsg::ParameterRemoveClicked { net, name } => {
                // The gateway logs a refusal itself.
                self.apply_engine_command_reporting(
                    signex_engine::Command::RemoveNetParameter {
                        net: net.clone(),
                        name: name.clone(),
                    },
                    true,
                    true,
                );
            }
            PortNetParamsMsg::GoToDirectiveClicked(id) => {
                let Some(at) = self.placed_directive(*id).map(|d| d.anchor()) else {
                    return;
                };
                self.focus_world_point(
                    at.x,
                    at.y,
                    Some(SelectedItem::new(*id, SelectedKind::Directive)),
                );
            }
        }
    }

    fn close_net_parameters_menu(&mut self) {
        if let Some(panel) = self.document_view.panel_ctx.port_net_params.as_mut() {
            panel.add_open = false;
        }
    }

    /// Add a parameter with a free name and no value to the selected net.
    fn add_net_parameter(&mut self) {
        let Some(panel) = self.document_view.panel_ctx.port_net_params.as_ref() else {
            return;
        };
        let net = panel.net.clone();
        let taken: Vec<String> = panel
            .parameters
            .iter()
            .filter(|p| p.here)
            .map(|p| p.name.clone())
            .collect();
        // The gateway logs a refusal itself.
        self.apply_engine_command_reporting(
            signex_engine::Command::AddNetParameter {
                net,
                name: free_parameter_name(&taken),
                value: String::new(),
            },
            true,
            true,
        );
    }

    /// Rename (`new_name`) or revalue (`value`) a parameter of the selected
    /// net. A run of value edits is one undo step.
    fn update_net_parameter(
        &mut self,
        name: &str,
        new_name: Option<String>,
        value: Option<String>,
    ) {
        let Some(net) = self
            .document_view
            .panel_ctx
            .port_net_params
            .as_ref()
            .map(|panel| panel.net.clone())
        else {
            return;
        };
        // The gateway logs a refusal itself.
        self.apply_engine_command_reporting(
            signex_engine::Command::UpdateNetParameter {
                net,
                name: name.to_string(),
                new_name,
                value,
            },
            true,
            true,
        );
    }

    /// Place a Net Parameters directive on the net of `owner`, as one undo
    /// step, or say in Messages why not.
    fn add_net_parameters_directive(&mut self, owner: uuid::Uuid) {
        let at = self
            .document_state
            .edit_engine()
            .and_then(|engine| net_directive_point(engine.document(), owner));
        let Some(at) = at else {
            let line = signex_i18n::t!(
                self.ui_state.i18n,
                signex_i18n::ids::PROPERTIES_NET_PARAMS_NO_WIRE
            );
            crate::diagnostics::log_info(line.into_string());
            return;
        };
        // The gateway logs a refusal itself.
        self.place_net_parameters(net_parameters_directive(at))
            .ignore("the gateway logs a refusal itself");
    }
}
