//! Editor modals — the Custom Selection Filter. Rename, Enable Version
//! Control and Grid Properties live in `rename.rs`, `version_control.rs` and
//! `grid_properties/`.
//!
//! Methods of the same `Signex` view impl, split across sibling files
//! (ADR-0001, issue #164).

use super::*;
use crate::library::editor::footprint::SelectionFilterKind;
use iced::widget::{Space, column, container, row};
use iced::{Element, Length};
use signex_i18n::{MessageId, ids, t};
use signex_widgets::text;

use crate::kit::{FooterAction, FooterKind};
use crate::styles::dialog_body;

/// Default type / spacing scales; equal to the old literals at the default size.
const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

impl Signex {
    /// Custom Selection Filter modal: a 2-column grid of toggle tiles for
    /// the eight footprint kinds, All / None, a preset name, then Cancel /
    /// Apply. Apply writes the draft into `editor.gui.state.selection_filter`
    /// and saves it as a preset under the typed name.
    pub(in crate::app::view) fn view_selection_filter_custom_dialog(&self) -> Element<'_, Message> {
        let Some((spec, body)) = self.selection_filter_custom_parts() else {
            return container(Space::new()).boxed();
        };
        crate::kit::modal::modal(&self.document_view.panel_ctx.tokens, spec, body, None)
    }

    /// The card in the main window, or the content of its own window (no
    /// title bar; the native one has the title).
    pub(in crate::app::view) fn view_selection_filter_custom_body(&self) -> Element<'_, Message> {
        let Some((spec, body)) = self.selection_filter_custom_parts() else {
            return container(Space::new()).boxed();
        };
        crate::kit::modal::modal_card(&self.document_view.panel_ctx.tokens, spec, body, None)
    }

    /// The dialog's kit spec (title and subtitle, drag, the selectable count
    /// as the footer note, Cancel / Apply) and its body; `None` while it is
    /// closed.
    fn selection_filter_custom_parts(
        &self,
    ) -> Option<(
        crate::kit::modal::ModalSpec<'_, Message>,
        Element<'_, Message>,
    )> {
        let st = self.ui_state.selection_filter_custom.as_ref()?;
        let tokens = &self.document_view.panel_ctx.tokens;
        let i18n = self.ui_state.i18n.as_ref();
        let r = crate::styles::tokens::resolve(tokens);
        let msg = Message::SelectionFilter;

        // "Selectable kinds" with All / None beside it: the kit's small
        // bordered buttons.
        let heading = row![
            text(t!(i18n, ids::DIALOG_SELECTION_FILTER_INTRO))
                .size(TS.section)
                .style(crate::styles::section_label(tokens))
                .width(Length::Fill),
            crate::kit::button::small_labelled(
                t!(i18n, ids::DIALOG_SELECTION_FILTER_ALL).into(),
                crate::kit::small(tokens),
                Some(msg(SelectionFilterMsg::CustomKindsAllSet(true))),
            ),
            crate::kit::button::small_labelled(
                t!(i18n, ids::DIALOG_SELECTION_FILTER_NONE).into(),
                crate::kit::small(tokens),
                Some(msg(SelectionFilterMsg::CustomKindsAllSet(false))),
            ),
        ]
        .spacing(SP.xs)
        .align_y(iced::Alignment::Center);

        // Two columns of toggle tiles, in the dialog's kind order.
        let tiles: Vec<Element<'_, Message>> = crate::app::SelectionFilterCustomState::SHOWN
            .iter()
            .filter_map(|&kind| {
                kind_label(kind).map(|label| kind_tile(kind, label, st.is_on(kind), tokens, i18n))
            })
            .collect();
        let mut grid = column![].spacing(SP.s);
        let mut tiles = tiles.into_iter();
        while let Some(left) = tiles.next() {
            let right = tiles
                .next()
                .unwrap_or_else(|| Space::new().width(Length::Fill).boxed());
            grid = grid.push(row![left, right].spacing(SP.s).boxed());
        }

        let preset = row![
            text(t!(i18n, ids::DIALOG_SELECTION_FILTER_PRESET_NAME))
                .size(TS.label)
                .color(r.ink3)
                .width(Length::Fixed(TS.label * PRESET_LABEL_EM)),
            signex_widgets::text_input(
                t!(i18n, ids::DIALOG_SELECTION_FILTER_PRESET_NAME),
                st.preset_name.as_str(),
            )
            .style(crate::panels::form_look::text_input_style)
            .size(TS.label)
            .padding([SP.xs, SP.s])
            .width(Length::Fill)
            .on_input(move |name| msg(SelectionFilterMsg::CustomPresetNameEdited(name)))
            .on_submit(msg(SelectionFilterMsg::ApplyCustom)),
        ]
        .spacing(SP.m)
        .align_y(iced::Alignment::Center);

        let body = column![
            heading,
            grid,
            preset,
            text(t!(i18n, ids::DIALOG_SELECTION_FILTER_HELP))
                .size(TS.caption)
                .color(r.ink3),
        ]
        .spacing(SP.m);

        let count = st.shown_on_count();
        let total = crate::app::SelectionFilterCustomState::SHOWN.len();
        let selectable = t!(
            i18n,
            ids::DIALOG_SELECTION_FILTER_SELECTABLE,
            "count" => count,
            "total" => total
        );
        let action = |kind, label: signex_i18n::Localized, message| FooterAction {
            kind,
            label: label.into(),
            on_press: Some(message),
            icon: None,
        };

        let mut spec = self
            .kit_dialog_spec(
                "selection-filter-custom",
                crate::app::state::ModalId::SelectionFilterCustom,
                t!(i18n, ids::DIALOG_SELECTION_FILTER_TITLE).into(),
                msg(SelectionFilterMsg::CloseCustom),
                super::sizes::SELECTION_FILTER_CUSTOM,
            )
            .subtitle(t!(i18n, ids::DIALOG_SELECTION_FILTER_SUBTITLE).into())
            .hint(selectable.into());
        spec.actions = vec![
            action(
                FooterKind::Cancel,
                t!(i18n, ids::DIALOG_BUTTON_CANCEL),
                msg(SelectionFilterMsg::CloseCustom),
            ),
            action(
                FooterKind::Primary,
                t!(i18n, ids::DIALOG_BUTTON_APPLY),
                msg(SelectionFilterMsg::ApplyCustom),
            ),
        ];
        Some((spec, dialog_body(body)))
    }
}

/// Width of the "Preset name" label, in label-size ems.
const PRESET_LABEL_EM: f32 = 7.0;

/// The catalog id naming `kind` in the Custom Selection Filter; `None` for
/// the kinds the dialog does not show.
fn kind_label(kind: SelectionFilterKind) -> Option<MessageId> {
    use SelectionFilterKind as K;
    match kind {
        K::Pads => Some(ids::DIALOG_SELECTION_FILTER_PADS),
        K::Tracks => Some(ids::DIALOG_SELECTION_FILTER_TRACKS),
        K::Arcs => Some(ids::DIALOG_SELECTION_FILTER_ARCS),
        K::Pours => Some(ids::DIALOG_SELECTION_FILTER_POURS),
        K::Bodies3d => Some(ids::DIALOG_SELECTION_FILTER_BODIES_3D),
        K::Keepouts => Some(ids::DIALOG_SELECTION_FILTER_KEEPOUTS),
        K::Cutouts => Some(ids::DIALOG_SELECTION_FILTER_CUTOUTS),
        K::Texts => Some(ids::DIALOG_SELECTION_FILTER_TEXTS),
        K::Vias | K::Regions | K::Fills | K::Other => None,
    }
}

/// Whether the canvas hit-test honours `kind` today; the rest are stored
/// for later and carry a "not wired" pill.
fn is_kind_wired(kind: SelectionFilterKind) -> bool {
    matches!(kind, SelectionFilterKind::Pads)
}

/// One toggle tile of the kind grid: checkbox, name and, for a kind the
/// canvas does not filter by yet, a "not wired" pill. On = the `selected` fill.
fn kind_tile<'a>(
    kind: SelectionFilterKind,
    label: MessageId,
    on: bool,
    tokens: &signex_types::theme::ThemeTokens,
    i18n: &signex_i18n::I18n,
) -> Element<'a, Message> {
    let toggle = Message::SelectionFilter(SelectionFilterMsg::ToggleCustomKind(kind));
    let r = crate::styles::tokens::resolve(tokens);
    let check = signex_widgets::checkbox(on)
        .style(crate::panels::form_look::checkbox_style)
        .size(TS.body)
        .on_toggle({
            let toggle = toggle.clone();
            move |_| toggle.clone()
        });
    let mut line = row![
        check,
        text(t!(i18n, label)).size(TS.label).color(if on {
            r.selected_ink
        } else {
            crate::styles::ti(tokens.text)
        }),
        Space::new().width(Length::Fill),
    ]
    .spacing(SP.s)
    .align_y(iced::Alignment::Center);
    if !is_kind_wired(kind) {
        line = line.push(
            container(text(t!(i18n, ids::DIALOG_SELECTION_FILTER_NOT_WIRED)).size(TS.caption))
                .padding(crate::kit::inset::horizontal(SP.s))
                .style(crate::styles::pill(
                    tokens,
                    crate::styles::PillTone::Neutral,
                ))
                .boxed(),
        );
    }
    let (fill, line_c) = if on {
        (r.selected, r.ink4)
    } else {
        (r.field, crate::styles::ti(tokens.border))
    };
    iced::widget::mouse_area(
        container(line)
            .padding([SP.s, SP.m])
            .width(Length::Fill)
            .style(move |_: &iced::Theme| container::Style {
                background: Some(iced::Background::Color(fill)),
                border: iced::Border {
                    width: 1.0,
                    color: line_c,
                    radius: crate::styles::Radii::GRAPHITE.control.into(),
                    ..iced::Border::default()
                },
                ..container::Style::default()
            }),
    )
    .on_press(toggle)
    .boxed()
}

#[cfg(test)]
mod selection_filter_tests {
    use super::*;
    use crate::app::SelectionFilterCustomState as Draft;

    /// Only Pads is wired; every other shown kind gets the pill.
    #[test]
    fn only_pads_is_wired() {
        let unwired = Draft::SHOWN.iter().filter(|k| !is_kind_wired(**k)).count();
        assert_eq!(unwired, Draft::SHOWN.len() - 1);
        assert!(is_kind_wired(SelectionFilterKind::Pads));
    }

    /// Each shown kind has its own name.
    #[test]
    fn every_shown_kind_has_its_own_label() {
        let labels: std::collections::HashSet<_> =
            Draft::SHOWN.iter().filter_map(|k| kind_label(*k)).collect();
        assert_eq!(labels.len(), Draft::SHOWN.len());
    }
}
