//! The Net Parameters section of a selected power port (#3482): its snapshot,
//! and its events. The Add menu places a Net Parameters directive on the
//! port's net through `PlaceDirective`, one undo step; Go to selects a listed
//! directive and shows it.

use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind};

use super::super::super::*;
use super::place_directive::net_parameters_directive;
use crate::ignore::IgnoreResult;
use crate::panels::{PortNetParams, PortNetParamsMsg};

/// Where a Net Parameters directive for power port `port` goes: the port's
/// own connection point when a wire of its net runs through it, else the
/// start of the net's first wire on the sheet; `None` when the net has no
/// wire here.
pub(crate) fn port_net_point(sheet: &SchematicSheet, port: uuid::Uuid) -> Option<Point> {
    let symbol = sheet
        .symbols
        .iter()
        .find(|s| s.uuid == port && s.is_power)?;
    let netlist = signex_net::build_netlist(sheet);
    let net = netlist.nets.iter().find(|n| n.name == symbol.value)?;
    let on_net_wire = signex_net::wire_at_point(sheet, &symbol.position)
        .is_some_and(|wire| net.wires.contains(&wire));
    if on_net_wire {
        return Some(symbol.position);
    }
    net.wires
        .iter()
        .find_map(|id| sheet.wires.iter().find(|w| w.uuid == *id))
        .map(|wire| wire.start)
}

impl Signex {
    /// Rebuild the Net Parameters section of the selected power port,
    /// keeping its tab and open Add menu while the same port stays selected.
    pub(crate) fn refresh_port_net_params(&mut self) {
        let previous = self.document_view.panel_ctx.port_net_params.take();
        let selected = &self.interaction_state.active_canvas().selected;
        let [item] = selected.as_slice() else {
            return;
        };
        if item.kind != SelectedKind::Symbol {
            return;
        }
        let id = item.uuid;
        let Some(engine) = self.document_state.edit_engine() else {
            return;
        };
        let Some(mut panel) = PortNetParams::build(engine.document(), id) else {
            return;
        };
        if let Some(old) = previous.filter(|old| old.port == id) {
            panel.tab = old.tab;
            panel.add_open = old.add_open;
        }
        self.document_view.panel_ctx.port_net_params = Some(Box::new(panel));
    }

    /// An event of a power port's Net Parameters section.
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
            PortNetParamsMsg::DirectiveAddChosen(port) => {
                if let Some(panel) = self.document_view.panel_ctx.port_net_params.as_mut() {
                    panel.add_open = false;
                }
                self.add_net_parameters_for_port(*port);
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

    /// Place a Net Parameters directive on the net of power port `port`, as
    /// one undo step, or say in Messages why not.
    fn add_net_parameters_for_port(&mut self, port: uuid::Uuid) {
        let at = self
            .document_state
            .edit_engine()
            .and_then(|engine| port_net_point(engine.document(), port));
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
