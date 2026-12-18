use iced::Task;

use super::super::*;

mod action_groups;
mod filter_controls;
#[cfg(test)]
mod filter_scope_tests;
mod placement_presets;
#[cfg(test)]
mod planned_action_tests;
#[cfg(test)]
mod undocked_schematic_tests;

impl Signex {
    pub(crate) fn handle_active_bar_message(
        &mut self,
        msg: crate::active_bar::ActiveBarMsg,
    ) -> Task<Message> {
        handle_active_bar_message(self, msg)
    }

    /// Hold back the next right release from every canvas, or stop.
    pub(crate) fn set_swallow_right_release(&mut self, swallow: bool) {
        set_swallow_right_release(self, swallow)
    }

    fn remember_active_bar_group(&mut self, action: &crate::active_bar::ActiveBarAction) {
        remember_active_bar_group(self, action)
    }
}

fn handle_active_bar_message(
    app: &mut Signex,
    msg: crate::active_bar::ActiveBarMsg,
) -> Task<Message> {
    use crate::active_bar::ActiveBarMsg;

    match msg {
        ActiveBarMsg::ScopedToWindow(window, inner) => {
            let opens_menu = matches!(
                *inner,
                ActiveBarMsg::ToggleMenu(_) | ActiveBarMsg::MenuRightPressed(_)
            );
            // The owner is recorded inside the closure, so a message the
            // window drops (it is closing) never re-homes an open dropdown.
            app.run_in_window_document(window, |app| {
                let task = app.handle_active_bar_message(*inner);
                if opens_menu {
                    app.interaction_state.active_bar_menu_window = app.overlay_owner(window);
                }
                task
            })
        }
        ActiveBarMsg::ToggleMenu(menu) => {
            app.interaction_state.active_bar_menu = Some(menu);
            app.interaction_state.active_bar_menu_window = None;
            app.interaction_state.context_menu = None;
            Task::none()
        }
        ActiveBarMsg::CloseMenus => {
            app.interaction_state.active_bar_menu = None;
            Task::none()
        }
        ActiveBarMsg::MenuRightPressed(menu) => {
            app.set_swallow_right_release(true);
            app.handle_active_bar_message(ActiveBarMsg::ToggleMenu(menu))
        }
        ActiveBarMsg::FlyoutRightPressed => {
            app.set_swallow_right_release(true);
            app.handle_active_bar_message(ActiveBarMsg::CloseMenus)
        }
        ActiveBarMsg::RightPressTaken => {
            app.set_swallow_right_release(true);
            Task::none()
        }
        ActiveBarMsg::RightReleaseSwallowed => {
            app.set_swallow_right_release(false);
            Task::none()
        }
        ActiveBarMsg::ToggleFilter(filter) => app.handle_active_bar_filter_toggle(filter),
        ActiveBarMsg::ToggleAllFilters => app.handle_active_bar_all_filters_toggle(),
        ActiveBarMsg::AllFiltersPicked => app.set_all_selection_filters(true),
        ActiveBarMsg::NoFiltersPicked => app.set_all_selection_filters(false),
        ActiveBarMsg::ApplyCustomFilter(idx) => app.handle_click_custom_filter_preset(idx),
        ActiveBarMsg::FilterPresetSavePicked => app.handle_save_current_filter_preset(),
        ActiveBarMsg::CornerModePicked(mode) => {
            // The one path a corner change takes (#2632): the preview,
            // and a board track run's highlight, follow at once.
            let rule = signex_types::corner::CornerRule {
                mode,
                ..app.corner_rule_in_use()
            };
            app.set_corner_rule_in_use(rule);
            Task::none()
        }
        ActiveBarMsg::Action(action) => app.handle_active_bar_action(action),
    }
}

fn set_swallow_right_release(app: &mut Signex, swallow: bool) {
    app.interaction_state.swallow_right_release = swallow;
    for canvas in app.interaction_state.all_pcb_canvases_mut() {
        canvas.set_swallow_right_release(swallow);
    }
}

fn remember_active_bar_group(app: &mut Signex, action: &crate::active_bar::ActiveBarAction) {
    use crate::active_bar::ActiveBarAction;

    // A planned (greyed, inert) action must never become a group's
    // "last used" default, or the group button would point at a
    // disabled action and go dead (#1248).
    if crate::active_bar::is_planned(action) {
        return;
    }

    let group = match action {
        ActiveBarAction::DrawWire
        | ActiveBarAction::DrawBus
        | ActiveBarAction::PlaceBusEntry
        | ActiveBarAction::PlaceNetLabel
        | ActiveBarAction::PlaceJunction => Some("wiring"),
        ActiveBarAction::PlacePowerGND
        | ActiveBarAction::PlacePowerVCC
        | ActiveBarAction::PlacePowerPlus12
        | ActiveBarAction::PlacePowerPlus5
        | ActiveBarAction::PlacePowerMinus5
        | ActiveBarAction::PlacePowerArrow
        | ActiveBarAction::PlacePowerWave
        | ActiveBarAction::PlacePowerBar
        | ActiveBarAction::PlacePowerCircle
        | ActiveBarAction::PlacePowerSignalGND
        | ActiveBarAction::PlacePowerEarth
        | ActiveBarAction::PlacePowerChassis => Some("power"),
        ActiveBarAction::PlaceTextString
        | ActiveBarAction::PlaceTextFrame
        | ActiveBarAction::PlaceNote => Some("text"),
        ActiveBarAction::DrawArc
        | ActiveBarAction::DrawFullCircle
        | ActiveBarAction::DrawEllipticalArc
        | ActiveBarAction::DrawEllipse
        | ActiveBarAction::DrawLine
        | ActiveBarAction::DrawRectangle
        | ActiveBarAction::DrawRoundRectangle
        | ActiveBarAction::DrawPolygon
        | ActiveBarAction::DrawBezier
        | ActiveBarAction::DrawTable
        | ActiveBarAction::PlaceLinearDimension
        | ActiveBarAction::PlaceAlignedDimension
        | ActiveBarAction::PlaceGraphic => Some("shapes"),
        ActiveBarAction::PlaceSignalHarness
        | ActiveBarAction::PlaceHarnessConnector
        | ActiveBarAction::PlaceHarnessEntry => Some("harness"),
        ActiveBarAction::PlacePort | ActiveBarAction::PlaceOffSheetConnector => Some("port"),
        ActiveBarAction::PlaceSheetSymbol
        | ActiveBarAction::PlaceSheetEntry
        | ActiveBarAction::PlaceDeviceSheetSymbol
        | ActiveBarAction::PlaceReuseBlock => Some("sheet"),
        ActiveBarAction::PlaceParameterSet
        | ActiveBarAction::PlaceNoERC
        | ActiveBarAction::PlaceDiffPair
        | ActiveBarAction::PlaceBlanket
        | ActiveBarAction::PlaceCompileMask => Some("directives"),
        _ => None,
    };

    if let Some(group_name) = group {
        app.interaction_state
            .last_tool
            .insert(group_name.to_string(), action.clone());
    }
}
