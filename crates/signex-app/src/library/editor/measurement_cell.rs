//! The editor of one measurement parameter: the joined measurement slot of
//! the Edit Component dialog (mockup row 139), a number-only field with
//! the unit menu as its right segment. A template slot fixes the unit, so
//! its menu holds only the prefixes; a custom row picks prefix and unit in
//! one menu. A unit is never typed; a `k`, `M` or `u` (`µ`) typed at the
//! end of the number stays in the field, the menu face shows it, and the
//! commit stores it as the prefix.

use iced::widget::column;
use iced::{Element, Length, Widget};
use signex_i18n::{I18n, ids, t};
use signex_library::{ParamSlot, ParamValue, param_edit::typed_number_and_prefix, slot_unit};
use signex_types::quantity::{SiPrefix, Unit};
use signex_types::theme::ThemeTokens;
use signex_widgets::theme_ext;
use signex_widgets::{raw, text};

use super::super::measurement_slot::{SlotNumber, measurement_slot, unit_label};
use super::super::messages::{EditorMsg, LibraryMessage};
use super::super::state::{EditorAddress, RowEditor};
use super::super::unit_choice::unit_of_token;
use super::super::unit_menu::{UnitMenu, measurement_menu, prefix_menu};

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// The unit token the row edits in: the slot's, else the stored value's.
fn row_unit(
    state: RowEditor<'_>,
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
/// value's number in the prefix the menu face shows.
fn field_text(
    state: RowEditor<'_>,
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

/// What sits right of a row's number: one control, as in the dialog.
#[derive(Debug, PartialEq)]
enum Segment {
    /// A unit that takes prefixes, fixed by the slot (or read from the
    /// stored value of a slot without one): the Prefix menu.
    Prefixes(Unit),
    /// A custom row's known unit, or none: the joined prefix and unit menu.
    Menu(Option<Unit>),
    /// A unit without prefixes, or one the build does not know: its text.
    Label(String),
    /// A slot with no unit at all.
    Nothing,
}

fn segment_of(slot: Option<&ParamSlot>, unit_token: &str) -> Segment {
    let is_custom = slot.is_none();
    let unit = match slot.and_then(slot_unit) {
        Some(fixed) => Ok(Some(fixed)),
        None => unit_of_token(unit_token),
    };
    match unit {
        Ok(selected) if is_custom => Segment::Menu(selected),
        Ok(Some(u)) if u.takes_prefix() => Segment::Prefixes(u),
        Ok(Some(u)) => Segment::Label(u.glyph().to_string()),
        Ok(None) => Segment::Nothing,
        Err(written) => Segment::Label(written.to_string()),
    }
}

/// The row's slot, with its error or note line under it.
pub(super) fn view<'a>(
    state: RowEditor<'a>,
    name: &str,
    unit: Option<String>,
    slot: Option<&ParamSlot>,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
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
    // The menu face mirrors a prefix letter still pending at the field's end.
    let picked = state.measurement_prefix(name);
    let shown_prefix = known
        .as_ref()
        .map_or(picked, |u| typed_number_and_prefix(&buf, picked, u).1);

    let input_slot = slot.cloned();
    let (input_address, input_name) = (address.clone(), name.to_string());
    let number = SlotNumber {
        value: buf,
        placeholder: t!(i18n, ids::LIBRARY_EDIT_ROW_VALUE_PLACEHOLDER),
        on_input: Box::new(move |s| {
            super::params::editor_event(
                &input_address,
                EditorMsg::ParamSetMeasurementBuf {
                    name: input_name.clone(),
                    buf: s,
                    slot: input_slot.clone(),
                },
            )
        }),
        on_submit: Some(super::params::editor_event(
            address,
            EditorMsg::ParamCommitMeasurement {
                name: name.to_string(),
                unit: unit_token.clone(),
            },
        )),
        // The header pill focuses a field whose pending edit does not parse.
        id: Some(super::unparsed_field_id(address, name)),
        is_refused: state.gui.params_error.contains_key(name),
    };
    let row = RowEvents {
        state,
        address,
        name,
        unit_token: &unit_token,
        slot,
    };
    let picker = right_segment(
        &row,
        segment_of(slot, &unit_token),
        shown_prefix,
        tokens,
        i18n,
    );
    // The keypad's decimal key types `.` on a comma layout too (#2182).
    let field =
        signex_widgets::numpad_point::numpad_point(measurement_slot(number, picker, tokens));
    let mut lines = column![field].spacing(SP.xs).width(Length::Fill);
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

/// The row a menu belongs to and what its events carry.
struct RowEvents<'r> {
    state: RowEditor<'r>,
    address: &'r EditorAddress,
    name: &'r str,
    unit_token: &'r str,
    slot: Option<&'r ParamSlot>,
}

impl RowEvents<'_> {
    fn event(&self, msg: EditorMsg) -> LibraryMessage {
        super::params::editor_event(self.address, msg)
    }

    fn menu(&self, selected: Option<Unit>, i18n: &I18n) -> UnitMenu<LibraryMessage> {
        // "no unit" stays offered only while the row has none.
        let offers_no_unit = selected.is_none();
        UnitMenu {
            title: Some(crate::library::range_filter::parameter_caption(
                i18n, self.name,
            )),
            selected,
            offers_no_unit,
            is_open: self.state.gui.params_unit_menu.as_deref() == Some(self.name),
            on_open: self.event(EditorMsg::ParamUnitMenuOpened {
                name: self.name.to_string(),
            }),
            on_dismiss: self.event(EditorMsg::ParamUnitMenuDismissed),
        }
    }

    fn on_prefix(&self) -> impl Fn(SiPrefix) -> LibraryMessage + '_ {
        move |prefix| {
            self.event(EditorMsg::ParamPrefixPicked {
                name: self.name.to_string(),
                unit: self.unit_token.to_string(),
                prefix,
                slot: self.slot.cloned(),
            })
        }
    }

    fn on_unit(&self) -> impl Fn(String) -> LibraryMessage + '_ {
        move |unit| {
            self.event(EditorMsg::ParamUnitPicked {
                name: self.name.to_string(),
                unit,
            })
        }
    }
}

/// The right segment of the slot, `None` for a slot with no unit.
fn right_segment<'a>(
    row: &RowEvents<'_>,
    segment: Segment,
    prefix: SiPrefix,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Option<Element<'a, LibraryMessage>> {
    match segment {
        Segment::Prefixes(unit) => prefix_menu(
            row.menu(Some(unit), i18n),
            prefix,
            row.on_prefix(),
            tokens,
            i18n,
        ),
        Segment::Menu(selected) => Some(measurement_menu(
            row.menu(selected, i18n),
            prefix,
            row.on_prefix(),
            row.on_unit(),
            tokens,
            i18n,
        )),
        Segment::Label(glyph) => Some(unit_label(&glyph, tokens)),
        Segment::Nothing => None,
    }
}

#[cfg(test)]
#[path = "measurement_cell_tests.rs"]
mod tests;
