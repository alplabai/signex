use iced::Task;

use crate::dock::DockMessage;

use super::super::*;

#[cfg(test)]
mod batch_of_one_tests;
mod child_sheet_identity;
mod color_hex;
#[cfg(test)]
mod color_hex_tests;
mod commit_quit_wait;
mod doc_grid;
#[cfg(test)]
mod doc_grid_tests;
mod drawing_field_edit;
#[cfg(test)]
mod drawing_field_edit_tests;
mod export_quit_wait;
mod floating_layout;
mod harness_panel;
#[cfg(test)]
pub(crate) use harness_panel::HARNESS_FACT_BUILDS;
mod keymap_quit_wait;
#[cfg(test)]
mod keymap_quit_wait_tests;
pub(crate) mod last_quit_wait;
#[cfg(test)]
mod last_quit_wait_tests;
mod layout_persist;
#[cfg(test)]
mod layout_persist_tests;
mod library_browser;
#[cfg(test)]
mod live_edit_persist_tests;
mod multi_edit;
mod navigator;
mod net_classes;
#[cfg(test)]
mod note_draft_persist_tests;
#[cfg(test)]
mod note_draft_window_close_tests;
pub(crate) mod panel_command;
mod panel_controls;
#[cfg(test)]
mod panel_controls_tests;
mod panel_open;
mod part_actions;
mod part_field_issues;
mod placed_edit;
#[cfg(test)]
mod port_name_tests;
mod pre_placement_position;
pub(crate) mod project_navigation;
mod property_editor;
#[cfg(test)]
mod property_row_tests;
mod quit_prompt_mark;
#[cfg(test)]
mod quit_prompt_mark_tests;
pub(crate) mod row_edit;
mod sch_library;
mod search_prefs_persist;
#[cfg(test)]
mod sheet_draft_save_all_tests;
#[cfg(test)]
mod sheet_font_row_tests;
mod sheet_variables;
#[cfg(test)]
mod text_style_row_tests;
#[cfg(test)]
mod title_block_persist_tests;
mod title_menu;
#[cfg(test)]
mod title_menu_tests;
mod variants_panel;
#[cfg(test)]
mod variants_panel_tests;
#[cfg(test)]
mod zone_draft_persist_tests;
mod zone_drafts;

impl Signex {
    pub(crate) fn handle_dock_message(&mut self, msg: DockMessage) -> Task<Message> {
        handle_dock_message(self, msg)
    }
}

fn handle_dock_message(app: &mut Signex, msg: DockMessage) -> Task<Message> {
    // v0.9 Library — bubbled from the Library dock panel via
    // DockMessage::Library(LibraryMessage). Re-dispatch through
    // the library subsystem.
    if let DockMessage::ScopedToWindow(window, inner) = msg {
        return app.handle_dock_message_in_window(window, *inner);
    }
    if let DockMessage::Library(lib_msg) = msg.clone() {
        return app.dispatch_library_message(lib_msg);
    }
    // An extension panel's message goes to its extension alone (#2495).
    if let DockMessage::Extension(extension_msg) = msg {
        return app.route_extension_message(extension_msg);
    }
    // The pointer crossing an extension panel's body changes nothing else
    // (#4151).
    if let DockMessage::ExtensionPanelPointerEntered(key) = msg {
        app.extensions.pointer_entered(key);
        return Task::none();
    }
    if let DockMessage::ExtensionPanelPointerLeft(key) = msg {
        app.extensions.pointer_left(key);
        return Task::none();
    }
    if let Some(task) = app.handle_dock_title_menu_message(&msg) {
        return Task::batch([task, app.finish_update()]);
    }

    if let DockMessage::Panel(panel_msg) = &msg {
        // Panel-control, project-navigation, and SCH-library handlers
        // return an optional follow-up task (from a re-entrant
        // self.update, or from opening a project-tree document);
        // batch it with the finish_update so queued async work isn't
        // dropped. The two remaining middle handlers have no such
        // follow-up and stay bool.
        // "Update from library" reads the library off-thread.
        if let crate::panels::PanelMsg::UpdateSymbolFromLibrary(uuid) = panel_msg {
            let task = app.update_symbol_from_library(*uuid, false);
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::UpdateSymbolFromLibraryOnly(uuid) = panel_msg {
            let task = app.update_symbol_from_library(*uuid, true);
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::PlacedPartAction(action) = panel_msg {
            return app.dispatch_library_message(crate::library::LibraryMessage::PlacedPart(
                crate::library::PlacedPartMsg::ActionRequested(*action),
            ));
        }
        if let crate::panels::PanelMsg::SwitchSymbolChoice(uuid, lib_id) = panel_msg {
            let task = app.handle_switch_symbol_choice(*uuid, lib_id);
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::SwitchFootprintChoice(uuid, binding) = panel_msg {
            let task = app.handle_switch_footprint_choice(*uuid, binding);
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::NetInspector(inspector_msg) = panel_msg {
            let task = app.handle_net_inspector_message(inspector_msg.clone());
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::CompiledDesign(msg) = panel_msg {
            return app.dispatch_compiled_design_message(msg.clone());
        }
        if let crate::panels::PanelMsg::Unions(unions_msg) = panel_msg {
            let task = app.handle_unions_message(unions_msg.clone());
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::Layout(layout_msg) = panel_msg {
            use crate::app::schematic_layout::PanelLayoutMsg;
            let task = match layout_msg.clone() {
                PanelLayoutMsg::Modules(msg) => app.handle_modules_message(msg),
                PanelLayoutMsg::RuleOpened(msg) => app.handle_layout_rules_message(msg),
            };
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::Variants(variants_msg) = panel_msg {
            let task = app.handle_variants_panel_message(variants_msg.clone());
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::ObjectList(list_msg) = panel_msg {
            let task = app.handle_object_list_message(list_msg.clone());
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::Part(part_msg) = panel_msg {
            let task = app.handle_dock_part_message(part_msg);
            return Task::batch([task, app.finish_update()]);
        }
        if let Some(task) = app.handle_dock_selection_form_message(panel_msg) {
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::CommandLog(log_msg) = panel_msg {
            let task = app.handle_command_log_message(log_msg.clone());
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::Annotations(annotations_msg) = panel_msg {
            let task = app.handle_annotations_message(annotations_msg.clone());
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::Snippets(snippets_msg) = panel_msg {
            let task = app.handle_snippets_message(snippets_msg.clone());
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::Todo(todo_msg) = panel_msg {
            let task = app.handle_todo_message(todo_msg.clone());
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::NotebookReferences(reference_msg) = panel_msg {
            let task = app.handle_notebook_reference_message(reference_msg.clone());
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::History(history_msg) = panel_msg {
            let task = app.handle_history_panel(history_msg.clone());
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::ColorHex(hex_msg) = panel_msg {
            // Finishes the update itself, once, also for an applied pick.
            return app.handle_color_hex(hex_msg.clone());
        }
        if let Some(task) = app.handle_dock_panel_control_message(panel_msg) {
            return Task::batch([task, app.finish_update()]);
        }
        if let Some(task) = app.handle_dock_project_navigation_panel_message(panel_msg) {
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::NavigatorPanel(navigator_msg) = panel_msg {
            let task = app.handle_navigator_message(navigator_msg.clone());
            return Task::batch([task, app.finish_update()]);
        }
        if let Some(task) = app.handle_dock_navigator_panel_message(panel_msg) {
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::PcbFootprintText(msg) = panel_msg {
            app.handle_pcb_footprint_text(msg);
            return app.finish_update();
        }
        if let crate::panels::PanelMsg::PcbPanel(msg) = panel_msg {
            let task = app.handle_pcb_panel(msg.clone());
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::PcbBoard(msg) = panel_msg {
            let task = app.handle_pcb_board_panel(msg);
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::DocGrid(msg) = panel_msg {
            let task = app.handle_doc_grid(msg);
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::Drc(msg) = panel_msg {
            let task = app.handle_drc_panel(msg.clone());
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::BoardNetClass(msg) = panel_msg {
            app.handle_board_net_class(msg.clone());
            return app.finish_update();
        }
        if let crate::panels::PanelMsg::PcbComponent(msg) = panel_msg {
            let task = app.handle_pcb_component(msg);
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::PcbPrimitive(msg) = panel_msg {
            app.handle_pcb_primitive(msg);
            return app.finish_update();
        }
        // #3497: the Interactive Routing page.
        if let crate::panels::PanelMsg::RoutePage(msg) = panel_msg {
            let task = app.handle_route_page(msg);
            return Task::batch([task, app.finish_update()]);
        }
        // #2457: Room Properties.
        if let crate::panels::PanelMsg::Room(msg) = panel_msg {
            let task = app.handle_room(msg.clone());
            return Task::batch([task, app.finish_update()]);
        }
        if let crate::panels::PanelMsg::LayerStack(msg) = panel_msg {
            let task = app.handle_layer_stack(msg);
            return Task::batch([task, app.finish_update()]);
        }
        // #2797: the Length Matching tab and its dock panel.
        if let crate::panels::PanelMsg::LengthMatching(msg) = panel_msg {
            let task = app.handle_length_matching(msg.clone());
            return Task::batch([task, app.finish_update()]);
        }
        if let Some(task) = app.handle_dock_harness_message(panel_msg) {
            return Task::batch([task, app.finish_update()]);
        }
        // Edit… of a rich note: its editor, with the focus (#1114).
        if let crate::panels::PanelMsg::PlacedEdit(
            crate::panels::PlacedEditMsg::RichNoteEditRequested { item },
        ) = panel_msg
        {
            let task = (app.request_rich_note_editor(item.uuid, 0)).unwrap_or_else(|why| {
                crate::diagnostics::log_warning(why);
                Task::none()
            });
            return Task::batch([task, app.finish_update()]);
        }
        // The mirror boxes of a placed part: X is top to bottom, `mirror_y`.
        let mirror = match panel_msg {
            crate::panels::PanelMsg::ToggleSymbolMirrorX(part) => Some(("mirror_y", *part)),
            crate::panels::PanelMsg::ToggleSymbolMirrorY(part) => Some(("mirror_x", *part)),
            _ => None,
        };
        if let Some((command, part)) = mirror {
            let task = app.mirror_part_in_view(command, part);
            return Task::batch([task, app.finish_update()]);
        }
        if app.handle_dock_library_browser_message(panel_msg)
            || app.handle_dock_multi_edit_message(panel_msg)
            || app.handle_dock_placed_edit_message(panel_msg)
            || app.handle_dock_property_editor_message(panel_msg)
        {
            return app.finish_update();
        }
        let replay_probe = app.probe_panel_edit(panel_msg);
        let handled = app.handle_dock_sch_library_message(panel_msg);
        app.finish_panel_edit(replay_probe);
        if let Some(task) = handled {
            return Task::batch([task, app.finish_update()]);
        }
    }

    if app.handle_dock_floating_layout_message(&msg) {
        return app.finish_update();
    }

    app.document_view.dock.update(msg);
    // Persist the layout so it survives restart — only when it really
    // changed, debounced, and off the UI thread (#692).
    let persist = app.persist_dock_layout_soon();
    Task::batch([persist, app.finish_update()])
}
