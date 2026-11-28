//! The editor of one measurement parameter: a number-only field, an SI
//! prefix picker and the unit (fixed by the class template's slot, or
//! the row's own). A unit is never typed; a `k`, `M` or `u` (`µ`) typed at
//! the end of the number stays in the field, the picker shows it, and the
//! commit stores it as the prefix (mockup row 139).

use iced::widget::{column, row};
use iced::{Element, Length, Widget};
use signex_library::{ParamSlot, ParamValue, param_edit::typed_number_and_prefix, slot_unit};
use signex_types::quantity::Unit;
use signex_types::theme::ThemeTokens;
use signex_widgets::theme_ext;
use signex_widgets::{raw, text, text_input};

use super::super::messages::{EditorMsg, LibraryMessage};
use super::super::prefix_picker::prefix_picker;
use super::super::state::{ComponentPreviewState, EditorAddress};

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// The unit token the row edits in: the slot's, else the stored value's.
fn row_unit(
    state: &ComponentPreviewState,
    name: &str,
    unit: Option<String>,
    slot: Option<&ParamSlot>,
) -> String {
    if let Some(u) = slot.and_then(|s| s.unit.clone()) {
        return u;
    }
    match (unit, state.draft.row.parameters.get(name)) {
        (Some(u), _) => u,
        (None, Some(ParamValue::Measurement { unit, .. })) => unit.clone(),
        _ => String::new(),
    }
}

/// What the number field shows: the pending buffer, else the stored
/// value's number in the prefix the picker shows.
fn field_text(
    state: &ComponentPreviewState,
    name: &str,
    typed_unit: bool,
    slot_unit: Option<&Unit>,
) -> String {
    if let Some(buf) = state.gui.params_edit_buf.get(name) {
        return buf.clone();
    }
    // A slot's field shows the seed the commit compares against.
    if let (Some(unit), Some(v)) = (slot_unit, state.draft.row.parameters.get(name)) {
        return signex_library::slot_field_seed(v, unit).0;
    }
    match state.draft.row.parameters.get(name) {
        Some(v) if typed_unit && v.measurement_parts().is_some() => v
            .measurement_parts()
            .map(|p| p.mantissa)
            .unwrap_or_default(),
        Some(ParamValue::Measurement { value, .. }) => value.to_string(),
        Some(other) => other.display(),
        None => String::new(),
    }
}

pub(super) fn view<'a>(
    state: &'a ComponentPreviewState,
    name: &str,
    unit: Option<String>,
    slot: Option<&ParamSlot>,
    tokens: &'a ThemeTokens,
    address: &EditorAddress,
) -> Element<'a, LibraryMessage> {
    let unit_token = row_unit(state, name, unit, slot);
    let known: Option<Unit> = slot
        .and_then(slot_unit)
        .or_else(|| Unit::from_alias(unit_token.trim()));
    let buf = field_text(
        state,
        name,
        known.is_some(),
        slot.and_then(slot_unit).as_ref(),
    );
    let event = |msg| super::params::editor_event(address, msg);
    // The picker mirrors a prefix letter still pending at the field's end.
    let picked = state.measurement_prefix(name);
    let shown_prefix = known
        .as_ref()
        .map_or(picked, |u| typed_number_and_prefix(&buf, picked, u).1);

    let input_slot = slot.cloned();
    let (input_address, input_name) = (address.clone(), name.to_string());
    // A pending edit that does not parse gets the error outline:
    // the header pill focuses this field by its id.
    let refused = state.gui.params_error.contains_key(name);
    let error_c = theme_ext::error_color(tokens);
    let field = text_input(raw(""), buf)
        .id(super::unparsed_field_id(address, name))
        .style(move |theme: &iced::Theme, status| {
            let mut style = iced::widget::text_input::default(theme, status);
            if refused {
                style.border.color = error_c;
                style.border.width = 1.0;
            }
            style
        })
        .on_input(move |s| {
            super::params::editor_event(
                &input_address,
                EditorMsg::ParamSetMeasurementBuf {
                    name: input_name.clone(),
                    buf: s,
                    slot: input_slot.clone(),
                },
            )
        })
        .on_submit(event(EditorMsg::ParamCommitMeasurement {
            name: name.to_string(),
            unit: unit_token.clone(),
        }))
        .padding([SP.s, SP.m])
        .size(TS.body);

    let pick_slot = slot.cloned();
    let (pick_address, pick_name, pick_unit) =
        (address.clone(), name.to_string(), unit_token.clone());
    let picker = known.and_then(|u| {
        prefix_picker(&u, shown_prefix, move |prefix| {
            super::params::editor_event(
                &pick_address,
                EditorMsg::ParamPrefixPicked {
                    name: pick_name.clone(),
                    unit: pick_unit.clone(),
                    prefix,
                    slot: pick_slot.clone(),
                },
            )
        })
    });
    let line: Element<'a, LibraryMessage> = match picker {
        Some(pick) => row![field, pick]
            .spacing(SP.s)
            .align_y(iced::Alignment::Center)
            .boxed(),
        None => field.boxed(),
    };
    let mut lines = column![line].spacing(SP.xs).width(Length::Fill);
    if let Some(why) = state.gui.params_error.get(name) {
        lines = lines.push(
            text(raw(why.clone()))
                .size(TS.caption)
                .color(theme_ext::error_color(tokens))
                .boxed(),
        );
    } else if let Some(note) = state.gui.params_note.get(name) {
        lines = lines.push(
            text(raw(note.clone()))
                .size(TS.caption)
                .color(theme_ext::text_secondary(tokens))
                .boxed(),
        );
    }
    lines.boxed()
}
