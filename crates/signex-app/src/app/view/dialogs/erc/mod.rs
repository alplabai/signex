//! Electrical Rules Check (ERC) modal (#2413): the source strip (where the
//! rules come from, plus severity count chips), the shared rule editor body
//! (per-rule severities and the pin-connection matrix), the profile forms and
//! the footer (Profile menu, Undo / Redo, Close, Run ERC).

use super::*;
use iced::widget::{Stack, column, container};
use iced::{Element, Length, Widget};
use signex_i18n::{UserText, ids, t};

use super::rule_editor::{RuleEditor, rule_editor_columns, shipped_rules};
use super::widgets::fit_modal_size;

mod footer;
mod layout_page;
#[cfg(test)]
mod layout_page_tests;
#[cfg(test)]
mod layout_tests;
mod profile_forms;
mod strip;

impl Signex {
    pub(in crate::app::view) fn view_erc_dialog(&self) -> Element<'_, Message> {
        let dialog = self.view_erc_dialog_body_inner(true);
        self.wrap_dialog(
            crate::app::state::ModalId::ErcDialog,
            dialog,
            self.erc_modal_size(),
        )
    }

    /// The in-window ERC modal: 1000 x 600 where the window allows, capped
    /// to the window otherwise (#1227).
    pub(in crate::app::view) fn erc_modal_size(&self) -> (f32, f32) {
        fit_modal_size(self.ui_state.window_size, (1000.0, 600.0))
    }

    pub(in crate::app::view) fn view_erc_dialog_body(&self) -> Element<'_, Message> {
        self.view_erc_dialog_body_inner(false)
    }

    fn view_erc_dialog_body_inner(&self, draggable: bool) -> Element<'_, Message> {
        let tokens = &self.document_view.panel_ctx.tokens;

        // A project that stores its own rules shows (and edits) those; the
        // machine preferences only back a project without a rule set.
        let stored = self
            .document_state
            .active_document_project()
            .and_then(|p| p.data.rules.as_ref())
            .map(|rules| signex_erc::project_rules::resolve(&rules.erc));
        let (severity_map, pin_map) = match &stored {
            Some(resolved) => (&resolved.severity, &resolved.pin_matrix),
            None => (
                &self.document_state.machine_rules.severity,
                &self.document_state.machine_rules.pin_matrix,
            ),
        };

        // The shared rule editor: rules table on the left, pin-connection
        // matrix on the right. Preferences ▸ Rule Profiles draws the same one.
        let body = rule_editor_columns(RuleEditor {
            i18n: &self.ui_state.i18n,
            tokens,
            severity: severity_map,
            pin_matrix: pin_map,
            shipped: shipped_rules(),
            editable: true,
            changed_only: self.ui_state.erc_rule_list.changed_only,
            filter: &self.ui_state.erc_rule_list.query,
            on_severity: |rule, severity| Message::Erc(ErcMsg::SeverityChanged(rule, severity)),
            on_pin_cell: |row, col| Message::Erc(ErcMsg::PinMatrixCellCycled { row, col }),
            on_changed_only: |on| Message::Erc(ErcMsg::RulesChangedOnlyToggled(on)),
            on_filter: |query| Message::Erc(ErcMsg::RuleFilterChanged(query)),
            on_open_rule: None,
            // The matrix is beside the list here.
            on_open_matrix: None,
        });

        // In-window: sized to the window-capped card, dragged by its title
        // bar. Detached: the OS window owns the size, so fill it. The body
        // scrolls; the footer holds the buttons and stays outside the
        // scrollable (#1227).
        let modal = crate::app::state::ModalId::ErcDialog;
        let in_window = draggable.then(|| self.erc_modal_size());
        let (modal_w, modal_h): (Length, Length) = match in_window {
            Some((w, h)) => (Length::Fixed(w), Length::Fixed(h)),
            None => (Length::Fill, Length::Fill),
        };
        let i18n = self.ui_state.i18n.as_ref();
        let mut spec = self.kit_detachable_spec(
            "erc",
            modal,
            t!(i18n, ids::DIALOG_TITLE_ERC).into(),
            Message::Erc(ErcMsg::CloseDialog),
            in_window,
        );
        if draggable && let Some(subtitle) = self.detached_modal_subtitle(modal) {
            spec = spec.subtitle(UserText::new(subtitle).into());
        }
        // #3666: the Layout page replaces the rule list and the matrix, and
        // has a footer of its own.
        let layout = match self.ui_state.schematic_layout.erc_page {
            crate::app::schematic_layout::ErcPage::Layout => {
                self.ui_state.schematic_layout.page.as_ref()
            }
            crate::app::schematic_layout::ErcPage::Rules => None,
        };
        let (body, footer) = match layout {
            Some(page) => (
                self.view_erc_layout_page(page, tokens),
                self.view_erc_layout_footer(page, tokens),
            ),
            None => (body, self.view_erc_footer(stored.is_some(), tokens)),
        };
        let spec = spec.footer_element(footer);
        let content = column![
            self.view_erc_source_strip(stored.is_some(), tokens),
            self.view_erc_page_switch(tokens),
            // The list and the matrix column each scroll on their own.
            container(body).width(Length::Fill).height(Length::Fill),
            self.view_profile_update_panel(tokens),
            self.view_profile_save_panel(tokens),
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        let card = crate::kit::modal_card(tokens, spec, content.boxed(), None);

        // The open Profile menu floats over the card, just above its button.
        let mut layers: Stack<Element<'_, Message>> =
            Stack::new().width(modal_w).height(modal_h).push(card);
        if let Some(menu) = self.view_erc_profile_menu(tokens) {
            layers = layers.push(menu);
        }
        layers.boxed()
    }
}
