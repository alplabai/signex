//! A text note's own colours and author in Properties (#4368): the Appearance
//! section with Fill, Border color and Text color, each a color field that
//! reads Default while the note draws in the theme's (Reset to Default sends
//! it back), and the Author box. A pick, a typed code and a typed author are
//! each one undo step through the note's props edit.

use std::rc::Rc;

use super::super::*;
use super::placed_rows::{RowLook, edit_box};
use crate::panels::wire_style_rows::{
    PopoverColorRow, WireColorPicker, color_to_rgba, popover_color_row, rgba_to_color,
};
use crate::panels::{ColorRowKey, HexEntry, NoteColorSlot, PlacedEditMsg, PlacedField};
use signex_i18n::{MessageId, ids, t};
use signex_types::schematic::SelectedItem;
use signex_widgets::Label;

/// The edit that gives the note `item` the colour `color` in `slot`.
fn picked(
    item: SelectedItem,
    slot: NoteColorSlot,
    color: Option<signex_types::theme::Color>,
) -> PanelMsg {
    PanelMsg::PlacedEdit(PlacedEditMsg::NoteLayoutPicked {
        item,
        layout: slot.pick(color),
    })
}

/// One colour field of the note `item`.
fn color_row<'a>(
    ctx: &'a PanelContext,
    item: SelectedItem,
    slot: NoteColorSlot,
    label: MessageId,
    current: Option<signex_types::theme::Color>,
) -> Element<'a, PanelMsg> {
    let hex_key = match slot {
        NoteColorSlot::Fill => ColorRowKey::NoteFill(item.uuid),
        NoteColorSlot::Border => ColorRowKey::NoteBorder(item.uuid),
        NoteColorSlot::Text => ColorRowKey::NoteText(item.uuid),
    };
    let picker = match ctx.placed.note_color_picker {
        Some((open, picker)) if open == slot => picker,
        _ => WireColorPicker::Closed,
    };
    let on_pick: Rc<dyn Fn([u8; 4]) -> PanelMsg + 'static> =
        Rc::new(move |rgba| picked(item, slot, Some(rgba_to_color(rgba))));
    popover_color_row(
        PopoverColorRow {
            label: t!(ctx.i18n, label),
            current: current.map(color_to_rgba),
            picker,
            hex: HexEntry::of(hex_key, ctx.color_hex_draft.as_ref()),
            on_toggle: PanelMsg::PlacedEdit(PlacedEditMsg::NoteColorPickerToggled { slot }),
            on_advanced: PanelMsg::PlacedEdit(PlacedEditMsg::NoteColorAdvancedOpened { slot }),
            on_cancel: PanelMsg::PlacedEdit(PlacedEditMsg::NoteColorPickerCancelled),
            on_pick,
            on_clear: current.is_some().then(|| picked(item, slot, None)),
        },
        &ctx.i18n,
    )
}

/// The Appearance section of the selected text note `item`, plain or rich.
pub(super) fn push_section<'a>(
    col: Column<Element<'a, PanelMsg>>,
    ctx: &'a PanelContext,
    item: SelectedItem,
    look: RowLook,
) -> Column<Element<'a, PanelMsg>> {
    let Some(style) = ctx.placed.note_style.as_ref() else {
        return col;
    };
    let i18n: &'a signex_i18n::I18n = &ctx.i18n;
    col.push(
        ctx.collapsible(
            "sel_note_appearance",
            ids::PROPERTIES_SECTION_APPEARANCE,
            &ctx.collapsed_sections,
            move || {
                let author = style.author.clone().unwrap_or_default();
                Column::new()
                    .width(Length::Fill)
                    .push(color_row(
                        ctx,
                        item,
                        NoteColorSlot::Fill,
                        ids::PROPERTIES_NOTE_FILL,
                        style.fill,
                    ))
                    .push(color_row(
                        ctx,
                        item,
                        NoteColorSlot::Border,
                        ids::PROPERTIES_NOTE_BORDER_COLOR,
                        style.border_color,
                    ))
                    .push(color_row(
                        ctx,
                        item,
                        NoteColorSlot::Text,
                        ids::PROPERTIES_NOTE_TEXT_COLOR,
                        style.text_color,
                    ))
                    .push(edit_box(
                        Label::from(t!(i18n, ids::PROPERTIES_NOTE_AUTHOR)),
                        item,
                        PlacedField::NoteAuthor,
                        author,
                        &ctx.placed,
                        look,
                    ))
            },
        )
        .boxed(),
    )
}
