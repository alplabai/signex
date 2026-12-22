//! What the installed extensions add to each surface, read by the views and
//! the dock: their panels, menu and Active Bar rows, Start-screen sections
//! and preference values. Every list is in install order, then in the order
//! each extension added its entries.

use std::collections::BTreeMap;

use iced::widget::Space;
use iced::{Element, Task, Widget as _};

use super::points::{
    ActiveBarRow, ExtensionPanelKind, FullWindowSurfaceKind, FullWindowSurfaceLeft, MenuRow,
    PcbBarGroup, Preferences, StartScreenSlot,
};
use super::{
    ExtensionHost, ExtensionMsg, PanelHeader, PreferenceValues, StatusReadout, ViewContext,
};
use crate::app::Message;
use crate::keymap::{AppCommandId, ExtensionCommandName, ExtensionCommandNames};
use signex_i18n::MessageId;

impl ExtensionHost {
    /// Every installed extension's dock panels, in install order: the
    /// Extensions group of the panel list and of the View menu.
    pub fn panels(&self) -> Vec<ExtensionPanelKind> {
        self.points()
            .flat_map(|points| points.panels.kinds())
            .collect()
    }

    /// The installed commands as the palette and the keymap surfaces name
    /// them: the extension's name and the command's label, by id.
    pub fn command_names(&self) -> ExtensionCommandNames {
        let mut names = ExtensionCommandNames::default();
        for entry in &self.installed {
            for command in entry.points.commands.iter() {
                let metadata = command.metadata();
                let Ok(id) = AppCommandId::new(metadata.id) else {
                    continue;
                };
                names.insert(
                    id,
                    ExtensionCommandName {
                        extension: entry.id.name().to_owned(),
                        label: metadata.label,
                        category: metadata.category,
                    },
                );
            }
        }
        names
    }
}

/// One Start-screen section, drawn: its heading and its body.
pub(crate) struct DrawnSection<'a> {
    pub title: MessageId,
    pub body: Element<'a, ExtensionMsg>,
}

impl ExtensionHost {
    /// The registered panel saved under `key`, if an installed extension
    /// added one.
    pub fn panel(&self, key: &str) -> Option<ExtensionPanelKind> {
        self.points().find_map(|points| points.panels.find(key))
    }

    /// Draw the panel `kind`. A kind no installed extension registered
    /// draws as empty space.
    pub(crate) fn view_panel<'a>(
        &'a self,
        kind: ExtensionPanelKind,
        cx: ViewContext<'a>,
    ) -> Element<'a, ExtensionMsg> {
        let cx = cx.with_context(self.context());
        self.installed
            .iter()
            .find_map(|entry| {
                let view = entry.points.panels.view(kind.key())?;
                Some(view.view(cx.with_shown(&self.shown, &entry.id)))
            })
            .unwrap_or_else(|| Space::new().boxed())
    }

    /// Draw a panel registered with `PanelChrome::OwnHeader`: its header,
    /// if its view gave one, and its body. A kind no installed extension
    /// registered draws as empty space with no header.
    pub(crate) fn view_panel_header<'a>(
        &'a self,
        kind: ExtensionPanelKind,
        cx: ViewContext<'a>,
    ) -> (Option<PanelHeader<'a>>, Element<'a, ExtensionMsg>) {
        let cx = cx.with_context(self.context());
        self.installed
            .iter()
            .find_map(|entry| {
                let view = entry.points.panels.view(kind.key())?;
                Some(view.view_with_header(cx.with_shown(&self.shown, &entry.id)))
            })
            .unwrap_or_else(|| (None, Space::new().boxed()))
    }

    /// The full-window surface `key`, if an installed extension added one
    /// (#3070).
    pub fn full_window_surface(&self, key: &str) -> Option<FullWindowSurfaceKind> {
        self.points()
            .find_map(|points| points.full_window.find(key))
    }

    /// Tell the full-window surface `kind` it is no longer on screen
    /// (#4178): its own view `update` receives a [`FullWindowSurfaceLeft`],
    /// and the task it returns passes the guard. A kind no installed
    /// extension registered is told nothing.
    pub(crate) fn full_window_surface_left(
        &mut self,
        kind: FullWindowSurfaceKind,
    ) -> Task<Message> {
        let from_agent = self.agent_origin;
        let Some(entry) = self
            .installed
            .iter_mut()
            .find(|entry| entry.points.full_window.find(kind.key()) == Some(kind))
        else {
            return Task::none();
        };
        let message = ExtensionMsg::for_view(
            entry.id.clone(),
            kind.key(),
            FullWindowSurfaceLeft::new(kind),
        );
        let Some(view) = entry.points.full_window.view_mut(kind.key()) else {
            return Task::none();
        };
        super::task_guard::guard(view.update(message), from_agent, &entry.id)
    }

    /// Draw the full-window surface `kind`. A kind no installed extension
    /// registered draws as empty space.
    pub(crate) fn view_full_window<'a>(
        &'a self,
        kind: FullWindowSurfaceKind,
        cx: ViewContext<'a>,
    ) -> Element<'a, ExtensionMsg> {
        let cx = cx.with_context(self.context());
        self.installed
            .iter()
            .find_map(|entry| {
                let view = entry.points.full_window.view(kind.key())?;
                Some(view.view(cx.with_shown(&self.shown, &entry.id)))
            })
            .unwrap_or_else(|| Space::new().boxed())
    }

    /// What the full-window surface `kind` says of its own view for the
    /// status bar (#4109); `None` when it says nothing or no installed
    /// extension registered the kind.
    pub(crate) fn status_readout_full_window<'a>(
        &'a self,
        kind: FullWindowSurfaceKind,
        cx: ViewContext<'a>,
    ) -> Option<StatusReadout> {
        let cx = cx.with_context(self.context());
        self.installed.iter().find_map(|entry| {
            let view = entry.points.full_window.view(kind.key())?;
            view.status_readout(cx.with_shown(&self.shown, &entry.id))
        })
    }

    /// Every menu bar row the extensions added. Owned: the menu context and
    /// the native menu's state keep them. With no extension it allocates
    /// nothing.
    pub fn menu_rows(&self) -> Vec<MenuRow> {
        self.points()
            .flat_map(|points| points.menu_rows.menu().iter().cloned())
            .collect()
    }

    /// Every Active Bar row the extensions added.
    pub fn active_bar_rows(&self) -> Vec<ActiveBarRow> {
        self.points()
            .flat_map(|points| points.menu_rows.active_bar().iter().cloned())
            .collect()
    }

    /// The Active Bar rows of the PCB tool group `group`.
    pub(crate) fn active_bar_rows_of(
        &self,
        group: PcbBarGroup,
    ) -> impl Iterator<Item = &ActiveBarRow> {
        self.points()
            .flat_map(|points| points.menu_rows.active_bar())
            .filter(move |row| row.group == group)
    }

    /// The shown sections of the Start-screen slot `slot`, drawn. Empty when
    /// no extension added one or each one reports itself hidden, so the
    /// Start screen draws nothing there.
    pub(crate) fn view_start_screen_slot<'a>(
        &'a self,
        slot: StartScreenSlot,
        cx: ViewContext<'a>,
    ) -> Vec<DrawnSection<'a>> {
        let cx = cx.with_context(self.context());
        self.installed
            .iter()
            .flat_map(|entry| {
                let cx = cx.with_shown(&self.shown, &entry.id);
                entry
                    .points
                    .start_screen
                    .in_slot(slot)
                    .filter(move |(_, _, view)| !view.is_hidden(cx))
                    .map(move |(_, title, view)| DrawnSection {
                        title,
                        body: view.view(cx),
                    })
            })
            .collect()
    }

    /// Hand each extension its preference values from `stored`, the
    /// `extensions` object of `prefs.json` (a key it did not add is not
    /// read; a missing one reads as its default). Called once at launch,
    /// before the first window; an extension that added no preference is
    /// not called.
    pub fn load_preferences(&mut self, stored: &BTreeMap<String, serde_json::Value>) {
        for entry in &mut self.installed {
            if entry.points.preferences.is_empty() {
                continue;
            }
            let values = entry.points.preferences.values_from(stored);
            entry.extension.preferences_loaded(&values);
            entry.preference_values = Some(values);
        }
    }

    /// The name of the extension installed at `index`.
    pub fn name_at(&self, index: usize) -> Option<&str> {
        self.installed.get(index).map(|entry| entry.id.name())
    }

    /// The Preferences page of each installed extension that added
    /// preferences, in install order.
    pub fn preference_pages(&self) -> impl Iterator<Item = PreferencePage<'_>> {
        (0..self.installed.len()).filter_map(|index| self.preference_page(index))
    }

    /// The Preferences page of the extension installed at `index`: its
    /// values as last loaded or saved, else its defaults. `None` when it
    /// added no preference.
    pub fn preference_page(&self, index: usize) -> Option<PreferencePage<'_>> {
        let entry = self.installed.get(index)?;
        if entry.points.preferences.is_empty() {
            return None;
        }
        let values = entry
            .preference_values
            .clone()
            .unwrap_or_else(|| entry.points.preferences.values_from(&BTreeMap::new()));
        Some(PreferencePage {
            index,
            name: entry.id.name(),
            values,
            preferences: &entry.points.preferences,
        })
    }
}

/// One installed extension's Preferences page (#2495).
#[derive(Debug, Clone)]
pub struct PreferencePage<'a> {
    /// The extension's install index (`PrefNav::Extension`).
    pub index: usize,
    /// The extension's name.
    pub name: &'a str,
    /// Its preferences and their values.
    pub values: PreferenceValues,
    /// What it added: each preference's label and help.
    pub preferences: &'a Preferences,
}
