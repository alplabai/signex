//! The reference picker's card (mockup rows 195 and 196): the query, the
//! count, the parts with value, footprint and sheet, then the pins and
//! nets, and the keys. The editor draws it at the cursor, under the line
//! being typed (#3100, Q32).

use iced::widget::{Column, column, container};
use iced::{Element, Length, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::{text, text_input};

use super::{Look, SP, TS};
use crate::app::notebook_references::views::picker_list;
use crate::app::notebook_tab::NotebookMsg;
use crate::app::notebook_tab::picker::{PICKER_INPUT_ID, Picker};
use crate::styles::tokens::resolve;

/// The card's width, in body-text ems.
pub(super) const CARD_EMS: f32 = 26.0;
/// The editor lines the card takes below the cursor, at most: the room the
/// editor keeps under the cursor while the picker is open.
pub(super) const CARD_LINES: usize = 22;

/// The picker's card.
pub(super) fn card<'a>(look: Look<'a>, picker: &'a Picker) -> Element<'a, NotebookMsg> {
    let id = look.id;
    let r = resolve(look.tokens);
    let placeholder = look.t(ids::NOTEBOOK_TAB_PICKER_PLACEHOLDER);
    let input = text_input(placeholder, picker.query.as_str())
        .id(iced::widget::Id::new(PICKER_INPUT_ID))
        .on_input(move |query| NotebookMsg::PickerQueryChanged {
            project_id: id,
            query,
        })
        .on_submit(NotebookMsg::PickerChosen {
            project_id: id,
            row: None,
        })
        .size(TS.body)
        .padding([SP.xs, SP.s]);
    let count = t!(
        look.i18n,
        ids::NOTEBOOK_TAB_PICKER_COUNT,
        "shown" => picker.entries.len(),
        "count" => picker.matches
    );
    let entries =
        picker_list(&picker.entries, picker.row, look.i18n, look.tokens).map(move |entry| {
            NotebookMsg::PickerEntryPicked {
                project_id: id,
                reference: entry.reference,
            }
        });
    let call = picker
        .chosen(None)
        .map(|reference| reference.to_markup())
        .unwrap_or_default();
    let list: Column<Element<'a, NotebookMsg>> = column![
        input.boxed(),
        text(count).size(TS.caption).color(r.ink3).boxed(),
        entries.boxed(),
        text(t!(look.i18n, ids::NOTEBOOK_TAB_PICKER_HINT, "call" => call.as_str()))
            .size(TS.caption)
            .color(r.ink3)
            .boxed(),
    ]
    .spacing(SP.xs);
    container(list)
        .padding(SP.s)
        .width(Length::Fixed(TS.body * CARD_EMS))
        .style(crate::styles::card(look.tokens))
        .boxed()
}
