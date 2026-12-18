//! The layer strip under a board canvas (#2379, #2394): the layer tab menu,
//! the layer set button's menu, the tab names and the saved layer sets.
//! What a set or a menu row shows is the board view's (`pcb_view`), never the
//! board's; the tab names and the saved sets are per user, in `prefs.json`.

use std::path::PathBuf;

use iced::Task;
use iced::widget::operation;
use signex_renderer::pcb::{LayerSetId, PcbLayerView, ShownLayerSet, listed_layers};
use signex_types::pcb::LayerDef;
use signex_types::pcb_layer::PcbLayer;

use crate::app::contracts::LAYER_SET_NAME_INPUT_ID;
use crate::app::{
    LayerSetCard, LayerSetMenu, LayerSetMenuMsg, LayerSetMsg, LayerStripMsg, LayerTabMenu,
    LayerTabMenuMsg, Message, PcbViewMsg, Signex,
};

/// The catalog command the layer tab menu's Layer stack... row runs (#2401).
pub(crate) const LAYER_STACK_COMMAND: &str = "board_layer_stack";

/// The board whose view a layer set acts on: the board a window shows (a
/// menu, `None`: the main window), or an open board a command names.
pub(crate) enum BoardViewTarget {
    Window(Option<iced::window::Id>),
    Board(PathBuf),
}

impl Signex {
    /// The right-click menu of a layer tab: it opens at the pointer, one
    /// menu at a time, and a picked row changes the view of the board of
    /// the window it was opened in, or the strip's settings.
    pub(crate) fn handle_layer_tab_menu(&mut self, event: LayerTabMenuMsg) -> Task<Message> {
        handle_layer_tab_menu(self, event)
    }

    /// The layer set button's menu: pick a set, save the shown layers as a
    /// set, or delete saved sets.
    pub(crate) fn handle_layer_set_menu(&mut self, event: LayerSetMenuMsg) -> Task<Message> {
        handle_layer_set_menu(self, event)
    }

    /// Save current as set…: a typed name saves the set and closes the
    /// menu; a blank one keeps the field open.
    fn submit_layer_set_name(&mut self) -> Task<Message> {
        submit_layer_set_name(self)
    }

    /// Change the strip's tab names, then keep them for the next launch.
    pub(crate) fn apply_layer_strip_setting(&mut self, setting: LayerStripMsg) -> Task<Message> {
        apply_layer_strip_setting(self, setting)
    }

    /// Save, show or delete a saved layer set. A save or a delete is kept
    /// for the next launch.
    pub(crate) fn handle_layer_set(&mut self, event: LayerSetMsg) -> Task<Message> {
        handle_layer_set(self, event)
    }

    /// Edit the view of the board `target` names. Whether there is one.
    fn edit_target_view(
        &mut self,
        target: &BoardViewTarget,
        edit: impl FnOnce(&mut PcbLayerView, &[LayerDef]),
    ) -> bool {
        edit_target_view(self, target, edit)
    }

    /// Save current as set...: save the layers the board view of `target`
    /// shows as the set `name`, which it then shows, and keep the set for
    /// the next launch. A blank name saves nothing.
    pub(crate) fn save_layer_set(&mut self, target: &BoardViewTarget, name: &str) -> Task<Message> {
        save_layer_set(self, target, name)
    }

    /// Show the saved set `name` on the board view of `target`. Whether
    /// there was such a set and such a board.
    pub(crate) fn show_saved_layer_set(&mut self, target: &BoardViewTarget, name: &str) -> bool {
        show_saved_layer_set(self, target, name)
    }

    /// Whether a saved set called `name` exists: what `show_layer_set`
    /// accepts besides the built-in sets.
    pub(crate) fn has_saved_layer_set(&self, name: &str) -> bool {
        has_saved_layer_set(self, name)
    }

    /// Write the strip's settings in the background.
    fn persist_layer_strip(&self) -> Task<Message> {
        persist_layer_strip(self)
    }
}

fn handle_layer_tab_menu(app: &mut Signex, event: LayerTabMenuMsg) -> Task<Message> {
    match event {
        LayerTabMenuMsg::Opened { window, layer } => {
            app.close_all_context_menus();
            // The menu takes the cursor: a card the canvas showed goes.
            app.clear_canvas_hover();
            let (x, y) = app.interaction_state.last_mouse_pos;
            app.interaction_state.pcb_layer_tab_menu = Some(LayerTabMenu {
                x,
                y,
                layer,
                window,
                submenu: None,
            });
        }
        LayerTabMenuMsg::Dismissed => app.interaction_state.pcb_layer_tab_menu = None,
        LayerTabMenuMsg::SubmenuOpened(submenu) => {
            if let Some(menu) = app.interaction_state.pcb_layer_tab_menu.as_mut() {
                menu.submenu = Some(submenu);
            }
        }
        LayerTabMenuMsg::Picked(view_event) => {
            if let Some(menu) = app.interaction_state.pcb_layer_tab_menu.take() {
                app.apply_pcb_view_event(menu.window, view_event);
            }
        }
        LayerTabMenuMsg::SettingPicked(setting) => {
            app.interaction_state.pcb_layer_tab_menu = None;
            return app.apply_layer_strip_setting(setting);
        }
        LayerTabMenuMsg::LayerStackPicked => {
            if let Some(menu) = app.interaction_state.pcb_layer_tab_menu.take()
                && let Ok(id) = crate::keymap::AppCommandId::new(LAYER_STACK_COMMAND)
            {
                let args = crate::app::command::CommandArgs::none();
                return app.dispatch_command(&id, args, menu.window);
            }
        }
        LayerTabMenuMsg::ColourEditRequested(layer) => {
            app.interaction_state.pcb_layer_tab_menu = None;
            let active = app
                .active_tab_path()
                .map(|p| app.pcb_layer_view(&p).active());
            if let Some(layer) = layer.or(active) {
                return app.open_layer_colour(layer);
            }
        }
    }
    Task::none()
}

fn handle_layer_set_menu(app: &mut Signex, event: LayerSetMenuMsg) -> Task<Message> {
    match event {
        LayerSetMenuMsg::Opened { window } => {
            app.close_all_context_menus();
            app.clear_canvas_hover();
            // The set button is the strip's first control, so the card
            // sits on the strip's top edge at its left end.
            let area = app.canvas_bounds_in(window);
            let strip_top = area.y + area.height - crate::app::view::pcb_strip::STRIP_HEIGHT;
            app.interaction_state.pcb_layer_set_menu = Some(LayerSetMenu {
                x: area.x,
                y: strip_top,
                window,
                card: LayerSetCard::Sets,
            });
        }
        LayerSetMenuMsg::Dismissed => app.interaction_state.pcb_layer_set_menu = None,
        LayerSetMenuMsg::BuiltinPicked(set) => {
            if let Some(menu) = app.interaction_state.pcb_layer_set_menu.take() {
                app.apply_pcb_view_event(menu.window, PcbViewMsg::BuiltinLayerSetShown(set));
            }
        }
        LayerSetMenuMsg::SavedPicked(name) => {
            if let Some(menu) = app.interaction_state.pcb_layer_set_menu.take() {
                let window = menu.window;
                return app.handle_layer_set(LayerSetMsg::Shown { window, name });
            }
        }
        LayerSetMenuMsg::SaveStarted => {
            if let Some(menu) = app.interaction_state.pcb_layer_set_menu.as_mut() {
                menu.card = LayerSetCard::Naming(String::new());
                let input = LAYER_SET_NAME_INPUT_ID.clone();
                return operation::focus(input);
            }
        }
        LayerSetMenuMsg::NameEdited(text) => {
            if let Some(LayerSetMenu {
                card: LayerSetCard::Naming(name),
                ..
            }) = app.interaction_state.pcb_layer_set_menu.as_mut()
            {
                *name = text;
            }
        }
        LayerSetMenuMsg::NameSubmitted => return app.submit_layer_set_name(),
        LayerSetMenuMsg::ManageStarted => {
            if let Some(menu) = app.interaction_state.pcb_layer_set_menu.as_mut() {
                menu.card = LayerSetCard::Managing;
            }
        }
        LayerSetMenuMsg::DeletePicked(name) => {
            return app.handle_layer_set(LayerSetMsg::Deleted(name));
        }
    }
    Task::none()
}

fn submit_layer_set_name(app: &mut Signex) -> Task<Message> {
    let Some(LayerSetMenu {
        window,
        card: LayerSetCard::Naming(name),
        ..
    }) = app.interaction_state.pcb_layer_set_menu.as_ref()
    else {
        return Task::none();
    };
    if name.trim().is_empty() {
        return Task::none();
    }
    let (window, name) = (*window, name.clone());
    app.interaction_state.pcb_layer_set_menu = None;
    app.handle_layer_set(LayerSetMsg::Saved { window, name })
}

fn apply_layer_strip_setting(app: &mut Signex, setting: LayerStripMsg) -> Task<Message> {
    let strip = &mut app.ui_state.layer_strip;
    match setting {
        LayerStripMsg::NameStyleSet(style) => strip.name_style = style,
        LayerStripMsg::LayerNumbersToggled => strip.show_numbers = !strip.show_numbers,
    }
    app.persist_layer_strip()
}

fn handle_layer_set(app: &mut Signex, event: LayerSetMsg) -> Task<Message> {
    match event {
        LayerSetMsg::Saved { window, name } => {
            app.save_layer_set(&BoardViewTarget::Window(window), &name)
        }
        LayerSetMsg::Shown { window, name } => {
            app.show_saved_layer_set(&BoardViewTarget::Window(window), &name);
            Task::none()
        }
        LayerSetMsg::Deleted(name) => {
            if !app.ui_state.layer_strip.delete_set(&name) {
                return Task::none();
            }
            // A view that shows the deleted set lists every layer again.
            let gone = LayerSetId::Saved(name.trim().to_string());
            for view in app.ui_state.pcb_layer_views.values_mut() {
                if view.layer_set().is_some_and(|set| set.id == gone) {
                    view.forget_layer_set();
                }
            }
            app.persist_layer_strip()
        }
    }
}

fn edit_target_view(
    app: &mut Signex,
    target: &BoardViewTarget,
    edit: impl FnOnce(&mut PcbLayerView, &[LayerDef]),
) -> bool {
    match target {
        BoardViewTarget::Window(window) => {
            let mut edited = false;
            app.edit_pcb_view(*window, |view, layers| {
                edit(view, layers);
                edited = true;
            });
            edited
        }
        BoardViewTarget::Board(path) => app.edit_pcb_view_at(path, edit),
    }
}

fn save_layer_set(app: &mut Signex, target: &BoardViewTarget, name: &str) -> Task<Message> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Task::none();
    }
    let mut saved: Option<Vec<PcbLayer>> = None;
    app.edit_target_view(target, |view, defs| {
        let listed = listed_layers(defs);
        let shown: Vec<PcbLayer> = listed
            .iter()
            .copied()
            .filter(|&layer| !view.is_hidden(layer))
            .collect();
        let set = ShownLayerSet {
            id: LayerSetId::Saved(name.clone()),
            layers: shown.clone(),
        };
        view.show_set(&listed, set);
        saved = Some(shown);
    });
    let Some(layers) = saved else {
        return Task::none();
    };
    app.ui_state.layer_strip.save_set(&name, layers);
    app.persist_layer_strip()
}

fn show_saved_layer_set(app: &mut Signex, target: &BoardViewTarget, name: &str) -> bool {
    let Some(set) = app.ui_state.layer_strip.saved_set(name).cloned() else {
        return false;
    };
    app.edit_target_view(target, |view, defs| {
        let shown = ShownLayerSet {
            id: LayerSetId::Saved(set.name),
            layers: set.layers,
        };
        view.show_set(&listed_layers(defs), shown);
    })
}

fn has_saved_layer_set(app: &Signex, name: &str) -> bool {
    app.ui_state.layer_strip.saved_set(name).is_some()
}

fn persist_layer_strip(app: &Signex) -> Task<Message> {
    let prefs = app.ui_state.layer_strip.clone();
    crate::fonts::background_pref_write(crate::fonts::LAYER_STRIP_PREF_KEY, move || {
        crate::fonts::write_layer_strip_pref(&prefs)
    })
}
