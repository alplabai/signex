use iced::Task;

use super::super::*;

impl Signex {
    pub(super) fn dispatch_pcb_message(&mut self, message: PcbMsg) -> Task<Message> {
        dispatch_pcb_message(self, message)
    }

    /// The PCB Active Bar's dropdowns (#2352): one is open at a time, and a
    /// picked row runs its command as its menu row does.
    fn handle_pcb_bar(&mut self, event: PcbBarMsg) -> Task<Message> {
        handle_pcb_bar(self, event)
    }

    /// Note that `group` ran `command`, a live row of it, and write the
    /// change to `prefs.json` off the update thread (#2392). Nothing when
    /// the group already shows that row.
    pub(crate) fn remember_pcb_bar_row(
        &mut self,
        group: crate::app::pcb_bar_groups::PcbBarGroup,
        command: &str,
    ) -> Task<Message> {
        remember_pcb_bar_row(self, group, command)
    }
}

fn dispatch_pcb_message(app: &mut Signex, message: PcbMsg) -> Task<Message> {
    match message {
        PcbMsg::RatsnestNetVisibilityToggled(net) => {
            if let Some(path) = app.active_tab_path() {
                app.interaction_state.pcb_ratsnest.toggle_net(&path, net);
                // The cached lines stay; only the snapshot is rebuilt.
                app.sync_pcb_canvas_from_visible_board();
            }
            Task::none()
        }
        PcbMsg::DrcRequested => app.handle_pcb_drc_requested(),
        PcbMsg::DrcFinished {
            generation,
            loose,
            result,
        } => {
            app.handle_pcb_drc_finished(generation, loose, result);
            Task::none()
        }
        PcbMsg::BoardWorkDone {
            key,
            job,
            result,
            ticket,
        } => {
            let answered = app.handle_board_work_done(key, job, result);
            // Landed: the job no longer needs its slot held.
            drop(ticket);
            answered
        }
        PcbMsg::DrcViolationPicked(index) => {
            app.handle_pcb_drc_violation_picked(index);
            Task::none()
        }
        PcbMsg::PartHeightsRead(read) => app.handle_part_heights_read(*read),
        PcbMsg::DrcFixComputed(done) => app.handle_drc_fix_computed(*done),
        PcbMsg::CanvasInWindow { window, msg } => {
            app.run_in_window(window, false, |app| app.dispatch_pcb_canvas_message(msg))
        }
        PcbMsg::View(event) => {
            app.apply_pcb_view_event(None, event);
            Task::none()
        }
        PcbMsg::ViewInWindow { window, event } => {
            app.apply_pcb_view_event(Some(window), event);
            Task::none()
        }
        PcbMsg::ViewRotation(event) => app.apply_view_rotation(None, event),
        PcbMsg::ViewRotationInWindow { window, event } => app.run_in_window(window, false, |app| {
            app.apply_view_rotation(Some(window), event)
        }),
        PcbMsg::ViewSave(msg) => app.dispatch_board_view_save_message(msg),
        PcbMsg::Board3d(event) => app.handle_board_3d(event),
        PcbMsg::Sketch(event) => app.handle_board_sketch(event),
        PcbMsg::Reannotate(msg) => app.dispatch_board_reannotate_message(msg),
        PcbMsg::PadShapes(msg) => app.dispatch_pad_shapes_message(msg),
        PcbMsg::FabOutputs(msg) => app.dispatch_fab_outputs_message(msg),
        PcbMsg::Panel(msg) => app.dispatch_board_panel_message(msg),
        PcbMsg::BackAnnotate(msg) => app.dispatch_back_annotate_message(msg),
        PcbMsg::CompareBoard(msg) => app.dispatch_compare_board_message(msg),
        PcbMsg::Output(msg) => app.dispatch_board_output_message(msg),
        PcbMsg::Bar(event) => app.handle_pcb_bar(event),
        // #2505: Component arms nothing; it opens the part picker, and
        // the pick goes on the cursor as its footprint.
        PcbMsg::PlaceToolPicked(crate::app::pcb_tools::BoardPlaceTool::Component) => {
            app.update(Message::Library(crate::library::LibraryMessage::OpenPicker))
        }
        PcbMsg::PlaceToolPicked(tool) => {
            app.arm_board_tool(tool);
            // Properties shows what the next click places.
            let form = app.raise_board_tool_form();
            // From the bar, Place, a key or the palette alike, the
            // tool's bar group shows it next (#2392).
            let group = crate::app::pcb_bar_groups::PcbBarGroup::of_tool(tool);
            let remembered = match group {
                Some(group) => app.remember_pcb_bar_row(group, tool.command()),
                None => Task::none(),
            };
            Task::batch([form, remembered])
        }
        PcbMsg::RouteModeStepped => {
            app.step_route_mode();
            Task::none()
        }
        PcbMsg::RouteToggleFlipped(toggle) => {
            app.flip_route_toggle(toggle);
            Task::none()
        }
        PcbMsg::ArcModeStepped => {
            app.step_arc_mode();
            Task::none()
        }
        PcbMsg::RepourRequested { selected } => {
            app.repour_board_in_view(selected);
            Task::none()
        }
        PcbMsg::UnfillRequested => {
            app.unfill_selected_in_view();
            Task::none()
        }
        PcbMsg::FootprintSwap(event) => app.handle_footprint_swap(event),
        PcbMsg::DxfImport(event) => app.handle_dxf_import(event),
        PcbMsg::PartSwap(event) => app.handle_part_swap(event),
        PcbMsg::Room(event) => app.handle_room(event),
        PcbMsg::CreateRooms(event) => app.handle_create_rooms(event),
        PcbMsg::RoomTool(event) => app.handle_room_tool(event),
        PcbMsg::ReuseBlock(event) => app.handle_reuse_block(event),
        PcbMsg::LayerTabMenu(event) => app.handle_layer_tab_menu(event),
        PcbMsg::LayerSetMenu(event) => app.handle_layer_set_menu(event),
        PcbMsg::LayerStrip(setting) => app.apply_layer_strip_setting(setting),
        PcbMsg::LayerSet(event) => app.handle_layer_set(event),
        PcbMsg::LockRequested { locked } => {
            app.lock_pcb_selection(locked);
            Task::none()
        }
        PcbMsg::Origin(event) => {
            app.handle_board_origin(event);
            Task::none()
        }
        PcbMsg::Net(event) => {
            app.handle_board_net(event);
            Task::none()
        }
        PcbMsg::Tools(event) => app.handle_board_tools(event),
        PcbMsg::Tune(event) => {
            app.handle_tune(event);
            Task::none()
        }
    }
}

fn handle_pcb_bar(app: &mut Signex, event: PcbBarMsg) -> Task<Message> {
    let open = &mut app.interaction_state.pcb_bar_menu;
    match event {
        PcbBarMsg::MenuToggled(menu) => {
            *open = (*open != Some(menu)).then_some(menu);
            Task::none()
        }
        PcbBarMsg::MenuDismissed => {
            *open = None;
            Task::none()
        }
        PcbBarMsg::MenuRightPressed(menu) => {
            *open = (*open != Some(menu)).then_some(menu);
            app.set_swallow_right_release(true);
            Task::none()
        }
        PcbBarMsg::FlyoutRightPressed => {
            *open = None;
            app.set_swallow_right_release(true);
            Task::none()
        }
        PcbBarMsg::RightPressTaken => {
            app.set_swallow_right_release(true);
            Task::none()
        }
        PcbBarMsg::CommandPicked(command) => {
            let picked_from = open.take();
            let remembered = match picked_from {
                Some(PcbBarMenu::Group(group)) => app.remember_pcb_bar_row(group, command.as_str()),
                _ => Task::none(),
            };
            let ran = app.handle_menu_message(crate::menu_bar::MenuMessage::Command(command));
            Task::batch([remembered, ran])
        }
    }
}

fn remember_pcb_bar_row(
    app: &mut Signex,
    group: crate::app::pcb_bar_groups::PcbBarGroup,
    command: &str,
) -> Task<Message> {
    if !app.ui_state.pcb_bar_last_tools.remember(group, command) {
        return Task::none();
    }
    let last = app.ui_state.pcb_bar_last_tools.clone();
    crate::fonts::background_pref_write("pcb_bar_last_tools", move || {
        crate::fonts::write_pcb_bar_last_tools(&last)
    })
}
