use iced::Task;

use super::super::super::*;
use super::super::editing_commands::run_one_edit;
use crate::app::command::RunShown;

impl Signex {
    pub(crate) fn handle_active_bar_action(
        &mut self,
        action: crate::active_bar::ActiveBarAction,
    ) -> Task<Message> {
        handle_active_bar_action(self, action)
    }
}

fn handle_active_bar_action(
    app: &mut Signex,
    action: crate::active_bar::ActiveBarAction,
) -> Task<Message> {
    use crate::active_bar::ActiveBarAction;

    app.interaction_state.active_bar_menu = None;
    // A planned tool is greyed everywhere it is shown, but the keymap,
    // the palette and a group button's last tool can still name it
    // (#1249). Refuse before anything is armed or remembered.
    if let Some(name) = crate::active_bar::planned_name(&action) {
        crate::diagnostics::log_info(crate::active_bar::refusal_line(name));
        return Task::none();
    }
    app.remember_active_bar_group(&action);

    match action {
        ActiveBarAction::ToolSelect => {
            app.update(Message::Tool(ToolMessage::SelectTool(Tool::Select)))
        }
        ActiveBarAction::DrawWire => app.update(Message::Tool(ToolMessage::SelectTool(Tool::Wire))),
        ActiveBarAction::DrawBus => app.update(Message::Tool(ToolMessage::SelectTool(Tool::Bus))),
        ActiveBarAction::PlaceNetLabel => {
            // Dispatch SelectTool so tool_preview, previous ghosts, and
            // other transient state get cleaned up centrally. Then arm
            // the label-specific ghost + clear any Global/Hier pending.
            let task = app.update(Message::Tool(ToolMessage::SelectTool(Tool::Label)));
            app.interaction_state.pending_port = None;
            app.interaction_state.active_canvas_mut().ghost_label =
                Some(signex_types::schematic::Label {
                    justify: signex_types::schematic::HAlign::Left,
                    justify_v: signex_types::schematic::VAlign::Bottom,
                    ..signex_types::schematic::Label::new(
                        "NET",
                        signex_types::schematic::Point::new(0.0, 0.0),
                        signex_types::schematic::LabelType::Net,
                    )
                });
            task
        }
        // No part in hand: choose one in the picker (#1767).
        ActiveBarAction::PlaceComponent => {
            app.update(Message::Library(crate::library::LibraryMessage::OpenPicker))
        }
        ActiveBarAction::PlaceTextString => {
            // Single-point text: the glyphs sit at one point.
            app.update(Message::Tool(ToolMessage::SelectTool(Tool::Text)))
        }
        ActiveBarAction::PlaceNote | ActiveBarAction::PlaceTextFrame => {
            // Text Frame = drag-rect bounded text (wraps),
            // Note = Text Frame with a default fill / border.
            // Standard stores these as `(text_box ...)` (Graphic::TextBox),
            // which is parsed/written today but not yet rendered or
            // placeable interactively — see MASTER_PLAN.md v0.7 entry.
            // For now we fall back to placing a plain TextNote so the
            // user still gets something visible, and log the limitation.
            let default_text = if matches!(action, ActiveBarAction::PlaceNote) {
                "Note"
            } else {
                "Text Frame"
            };
            crate::diagnostics::log_info(format!(
                "{default_text}: bounded text box (text_box) cannot be placed yet — placing a plain text note for now",
            ));
            let task = app.update(Message::Tool(ToolMessage::SelectTool(Tool::Text)));
            app.interaction_state.active_canvas_mut().ghost_text =
                Some(signex_types::schematic::TextNote {
                    uuid: uuid::Uuid::now_v7(),
                    text: default_text.to_string(),
                    position: signex_types::schematic::Point::new(0.0, 0.0),
                    rotation: 0.0,
                    font_size: signex_types::schematic::SCHEMATIC_TEXT_MM,
                    justify_h: signex_types::schematic::HAlign::Left,
                    justify_v: signex_types::schematic::VAlign::default(),
                    font_family: None,
                    style: Default::default(),
                    locked: false,
                    format: Default::default(),
                    rich: Default::default(),
                    fill: None,
                    border_color: None,
                    text_color: None,
                    author: None,
                });
            task
        }
        ActiveBarAction::DrawLine => app.update(Message::Tool(ToolMessage::SelectTool(Tool::Line))),
        ActiveBarAction::DrawRectangle => {
            app.update(Message::Tool(ToolMessage::SelectTool(Tool::Rectangle)))
        }
        ActiveBarAction::DrawFullCircle => {
            app.update(Message::Tool(ToolMessage::SelectTool(Tool::Circle)))
        }
        ActiveBarAction::RotateSelection => {
            app.update(Message::Edit(EditMsg::RotateSelectedCounterclockwise))
        }
        ActiveBarAction::RotateSelectionCW => {
            app.update(Message::Edit(EditMsg::RotateSelectedClockwise))
        }
        // Axes are crossed on purpose, like the `mirror_x` / `mirror_y`
        // keys: see the "Visual-flip semantics" note in command/bridge.rs.
        ActiveBarAction::FlipSelectedX => app.update(Message::Edit(EditMsg::MirrorSelectedY)),
        ActiveBarAction::FlipSelectedY => app.update(Message::Edit(EditMsg::MirrorSelectedX)),
        // "Select → Connection": if a wire/bus/junction/label is already
        // selected, expand it to its connected net geometry. Otherwise
        // fall through to the Select tool.
        ActiveBarAction::SelectConnection => {
            let seed = app
                .interaction_state
                .active_canvas()
                .selected
                .iter()
                .find(|i| signex_net::is_connection_kind(i.kind))
                .copied();
            match seed {
                Some(seed) => app.update(Message::Selection(
                    selection_request::SelectionRequest::SelectConnected { seed },
                )),
                None => app.update(Message::Tool(ToolMessage::SelectTool(Tool::Select))),
            }
        }
        // Lasso arms a multi-click polygon selection in
        // `ui_state.lasso_polygon`. The canvas handler grows it on
        // each click and commits on double-click / first-vertex
        // click. Escape / right-click cancels.
        ActiveBarAction::LassoSelect => {
            // Cleanly drop every prior tool's armed state (wire
            // drawing, pending power / port / net-colour, ghost
            // previews, editing_text, pre_placement) before
            // arming the lasso, THEN set lasso_polygon. The
            // helper also nulls lasso_polygon, so ordering
            // matters — arm after clearing.
            app.clear_transient_schematic_tool_state();
            app.interaction_state.current_tool = Tool::Select;
            app.ui_state.lasso_polygon = Some(Vec::new());
            app.sync_lasso_polygon_to_canvas();
            crate::diagnostics::log_info(
                "Lasso: click to anchor, move freely, click again to close (Enter / Esc shortcuts)",
            );
            Task::none()
        }
        // Other select-mode variants currently enter the normal Select
        // tool; distinct box modes are handled via SelectionMode
        // (Shift+S cycle). ToggleSelection inverts the selection.
        ActiveBarAction::InsideArea
        | ActiveBarAction::OutsideArea
        | ActiveBarAction::TouchingRectangle
        | ActiveBarAction::TouchingLine
        | ActiveBarAction::ToggleSelection => {
            app.update(Message::Tool(ToolMessage::SelectTool(Tool::Select)))
        }
        // "Drag" / "Drag Selection" — arm the next canvas click so it
        // begins a move-drag whether or not it lands on an already-
        // selected item. Requires a prior selection.
        ActiveBarAction::Drag | ActiveBarAction::DragSelection => app.update(Message::Selection(
            selection_request::SelectionRequest::ArmDrag,
        )),
        // Z-order: reorder the selection within its type vector.
        // Schematic render order = file order, so Bring-To-Front pushes
        // items to the end of their Vec; Send-To-Back moves them to the
        // front.
        ActiveBarAction::BringToFront | ActiveBarAction::MoveToFront => {
            if !app
                .interaction_state
                .active_canvas_mut()
                .selected
                .is_empty()
            {
                let items = app.interaction_state.active_canvas_mut().selected.clone();
                let command = signex_engine::Command::ReorderObjects {
                    items,
                    direction: signex_engine::ReorderDirection::ToFront,
                };
                run_one_edit(app, RunShown::ONE_EDIT_OVERLAY_KEPT, command);
            }
            Task::none()
        }
        ActiveBarAction::SendToBack => {
            if !app
                .interaction_state
                .active_canvas_mut()
                .selected
                .is_empty()
            {
                let items = app.interaction_state.active_canvas_mut().selected.clone();
                let command = signex_engine::Command::ReorderObjects {
                    items,
                    direction: signex_engine::ReorderDirection::ToBack,
                };
                run_one_edit(app, RunShown::ONE_EDIT_OVERLAY_KEPT, command);
            }
            Task::none()
        }
        // Reference picker — next canvas click on a qualifying item
        // becomes the z-order anchor. See `handle_canvas_left_click`
        // for the pick site.
        ActiveBarAction::BringToFrontOf => {
            if !app
                .interaction_state
                .active_canvas_mut()
                .selected
                .is_empty()
            {
                app.ui_state.reorder_picker =
                    Some(super::super::super::state::ReorderPicker::Above);
                app.interaction_state
                    .active_canvas_mut()
                    .reorder_picker_armed = true;
                app.interaction_state
                    .active_canvas_mut()
                    .clear_overlay_cache();
                crate::diagnostics::log_info(
                    "Click a reference object to bring the selection above it (Esc to cancel)",
                );
            }
            Task::none()
        }
        ActiveBarAction::SendToBackOf => {
            if !app
                .interaction_state
                .active_canvas_mut()
                .selected
                .is_empty()
            {
                app.ui_state.reorder_picker =
                    Some(super::super::super::state::ReorderPicker::Below);
                app.interaction_state
                    .active_canvas_mut()
                    .reorder_picker_armed = true;
                app.interaction_state
                    .active_canvas_mut()
                    .clear_overlay_cache();
                crate::diagnostics::log_info(
                    "Click a reference object to send the selection below it (Esc to cancel)",
                );
            }
            Task::none()
        }
        // Move / Move Selection → arm the interactive click-click
        // gestures (#271); the drop commits through MoveSelected.
        // On a board, Move carries footprints from click to click (#2240).
        ActiveBarAction::Move => {
            if !app.arm_pcb_move(true) {
                app.arm_move_pick(crate::canvas::MovePick::Object);
            }
            Task::none()
        }
        ActiveBarAction::MoveSelection => {
            if !app.arm_pcb_move(false) {
                app.arm_move_pick(crate::canvas::MovePick::Selection);
            }
            Task::none()
        }
        // Move Selection by X, Y... → open the dialog (numeric ΔX / ΔY
        // apply to every selected item through Command::MoveSelection).
        ActiveBarAction::MoveSelectionXY => {
            app.update(Message::MoveSelection(MoveSelectionMsg::Open))
        }
        ActiveBarAction::AlignLeft
        | ActiveBarAction::AlignRight
        | ActiveBarAction::AlignTop
        | ActiveBarAction::AlignBottom
        | ActiveBarAction::AlignHorizontalCenters
        | ActiveBarAction::AlignVerticalCenters
        | ActiveBarAction::DistributeHorizontally
        | ActiveBarAction::DistributeVertically
        | ActiveBarAction::AlignToGrid => {
            app.align_selected(&action);
            Task::none()
        }
        ActiveBarAction::SelectAll => app.update(Message::Selection(
            selection_request::SelectionRequest::SelectAll,
        )),
        _ => app.handle_active_bar_placement_preset(action),
    }
}
