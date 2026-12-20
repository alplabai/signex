//! The in-window menu row's measured width (#4039), which the title bar
//! budgets its extension items and its search field against. Measured in
//! `update` once per language, edition label, UI font and interface scale,
//! never per frame; the view reads it back.

use std::sync::Arc;

use super::UiState;

/// What the measured width depends on. The catalog is held, not just its
/// address, so a later catalog can never reuse the address of this one.
#[derive(Clone)]
struct MenuRowKey {
    i18n: Arc<signex_i18n::I18n>,
    edition: Option<String>,
    font: iced::Font,
    ui_scale: f32,
}

impl MenuRowKey {
    fn of(ui: &UiState, font: iced::Font) -> Self {
        Self {
            i18n: Arc::clone(&ui.i18n),
            edition: ui.branding.edition().map(str::to_owned),
            font,
            ui_scale: ui.ui_scale,
        }
    }

    fn matches(&self, ui: &UiState, font: iced::Font) -> bool {
        Arc::ptr_eq(&self.i18n, &ui.i18n)
            && self.edition.as_deref() == ui.branding.edition()
            && self.font == font
            && self.ui_scale == ui.ui_scale
    }
}

/// The menu row's width and what it was measured for.
#[derive(Clone)]
pub(crate) struct MenuRowWidth {
    key: MenuRowKey,
    width: f32,
}

impl UiState {
    /// Measure the menu row again when its language, edition label, font or
    /// scale changed since the last measure. Before the main window opens
    /// the app's faces are not loaded yet, so nothing is cached.
    pub(crate) fn refresh_menu_row_width(&mut self) {
        let font = signex_widgets::ui_font::regular();
        if !self.main_window_opened {
            self.menu_row_width = None;
            return;
        }
        if self
            .menu_row_width
            .as_ref()
            .is_some_and(|cached| cached.key.matches(self, font))
        {
            return;
        }
        let width = measure(self, font);
        self.menu_row_width = Some(Box::new(MenuRowWidth {
            key: MenuRowKey::of(self, font),
            width,
        }));
    }

    /// The menu row's width in the font the title bar draws in: the cached
    /// measure while it still fits the language, label, font and scale in
    /// force, else measured now (a state `update` has not refreshed yet).
    pub(crate) fn menu_row_width(&self) -> f32 {
        let font = signex_widgets::ui_font::regular();
        match &self.menu_row_width {
            Some(cached) if cached.key.matches(self, font) => cached.width,
            _ => measure(self, font),
        }
    }

    /// The cached measure, for the tests that pin when it is taken.
    #[cfg(test)]
    pub(crate) fn cached_menu_row_width(&self) -> Option<f32> {
        let font = signex_widgets::ui_font::regular();
        self.menu_row_width
            .as_ref()
            .filter(|cached| cached.key.matches(self, font))
            .map(|cached| cached.width)
    }
}

fn measure(ui: &UiState, font: iced::Font) -> f32 {
    crate::menu_bar::measured_menu_bar_width(&ui.i18n, ui.branding.edition(), font)
}
