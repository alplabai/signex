//! The Device Sheet Symbol picker (#3511, mockup row 230): a search field,
//! one group per open library ("Library · name · n"), a card per device
//! sheet with its name, port count and path in the library, the picked card
//! outlined, and Cancel / Place; a double click places. A pure view over
//! `DeviceSheetPicker`; state and handlers: `app/device_sheet/`.

use iced::widget::{Column, Space, column, container, mouse_area, row, svg};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{I18n, UserText, ids, t};
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::text;

use crate::app::device_sheet::{DeviceSheet, DeviceSheetMsg, DeviceSheetPicker};
use crate::app::{Message, Signex};
use crate::kit::dialog_footer::FooterKind;
use crate::kit::empty_state::{EmptyState, empty_state};
use crate::kit::modal::{ModalKeys, ModalSize, ModalSpec, modal};
use crate::kit::search_field::search_field;
use crate::kit::surface;
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale, field, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// The picker's width, as the mockup draws it.
const WIDTH: f32 = 310.0;
/// A card's icon tile (58 × 42 px at the 12 px body) and its glyph.
const TILE_W: f32 = TS.body * 58.0 / 12.0;
const TILE_H: f32 = TS.body * 42.0 / 12.0;
const GLYPH: f32 = TS.body * 24.0 / 12.0;

fn ds(msg: DeviceSheetMsg) -> Message {
    Message::from(msg)
}

impl Signex {
    pub(in crate::app::view) fn view_device_sheet_picker(&self) -> Element<'_, Message> {
        view_device_sheet_picker(self)
    }

    /// The picker's Esc (Cancel) and Enter (Place, once a card is picked),
    /// from its own spec. `None` while it is closed.
    pub(crate) fn device_sheet_picker_keys(&self) -> Option<ModalKeys<Message>> {
        device_sheet_picker_keys(self)
    }

    fn device_sheet_spec(&self, picker: &DeviceSheetPicker) -> ModalSpec<'_, Message> {
        device_sheet_spec(self, picker)
    }
}

fn view_device_sheet_picker(app: &Signex) -> Element<'_, Message> {
    let Some(picker) = app.ui_state.device_sheet.picker.as_ref() else {
        return container(Space::new()).boxed();
    };
    let ctx = &app.document_view.panel_ctx;
    let i18n = app.ui_state.i18n.as_ref();
    let body = picker_body(picker, i18n, &ctx.tokens, ctx.theme_id);
    modal(&ctx.tokens, app.device_sheet_spec(picker), body, None)
}

fn device_sheet_picker_keys(app: &Signex) -> Option<ModalKeys<Message>> {
    let picker = app.ui_state.device_sheet.picker.as_ref()?;
    Some(app.device_sheet_spec(picker).keys())
}

fn device_sheet_spec<'app>(
    app: &'app Signex,
    picker: &DeviceSheetPicker,
) -> ModalSpec<'app, Message> {
    let i18n = app.ui_state.i18n.as_ref();
    let cancel = ds(DeviceSheetMsg::CancelRequested);
    let place = picker
        .picked_sheet()
        .is_some()
        .then(|| ds(DeviceSheetMsg::PlaceRequested));
    let spec = ModalSpec::new(
        "device-sheet-picker",
        t!(i18n, ids::SHEET_SYNC_DEVICE_TITLE).into(),
        ModalSize::Small,
        cancel.clone(),
    )
    .sized(WIDTH, None)
    .hint(t!(i18n, ids::SHEET_SYNC_DEVICE_FOOTER).into())
    .action(
        FooterKind::Cancel,
        t!(i18n, ids::SHEET_SYNC_DEVICE_CANCEL).into(),
        Some(cancel),
    )
    .action(
        FooterKind::Primary,
        t!(i18n, ids::SHEET_SYNC_DEVICE_PLACE).into(),
        place.clone(),
    );
    match place {
        Some(place) => spec.on_enter(place),
        None => spec,
    }
}

/// The search field, then the groups, or what stands in for them.
fn picker_body<'a>(
    picker: &'a DeviceSheetPicker,
    i18n: &I18n,
    tokens: &ThemeTokens,
    tid: ThemeId,
) -> Element<'a, Message> {
    let search = search_field(
        tokens,
        t!(i18n, ids::SHEET_SYNC_DEVICE_SEARCH),
        picker.query.as_str(),
        |query| ds(DeviceSheetMsg::SearchEdited(query)),
        None,
    );
    let mut body = Column::new().spacing(SP.s).push(search);
    let groups = picker.groups();
    let empty = if !picker.is_listed() {
        Some(ids::SHEET_SYNC_DEVICE_READING)
    } else if picker.total() == 0 {
        Some(ids::SHEET_SYNC_DEVICE_NONE)
    } else if groups.is_empty() {
        Some(ids::SHEET_SYNC_DEVICE_NO_MATCH)
    } else {
        None
    };
    if let Some(id) = empty {
        let spec = EmptyState {
            title: t!(i18n, id).into(),
            hint: None,
            actions: Vec::new(),
        };
        return body.push(empty_state(tokens, spec)).boxed();
    }
    for group in groups {
        let caption = t!(
            i18n,
            ids::SHEET_SYNC_DEVICE_GROUP,
            "library" => group.library,
            "count" => group.cards.len()
        );
        body = body.push(
            text(caption)
                .size(TS.caption)
                .color(resolve(tokens).ink3)
                .boxed(),
        );
        for (index, sheet) in group.cards {
            let picked = picker.picked == Some(index);
            body = body.push(card(index, sheet, picked, i18n, tokens, tid));
        }
    }
    body.boxed()
}

/// One device sheet's card: the book tile, its name, then its port count
/// and path. A click picks it; a double click places it.
fn card<'a>(
    index: usize,
    sheet: &'a DeviceSheet,
    picked: bool,
    i18n: &I18n,
    tokens: &ThemeTokens,
    tid: ThemeId,
) -> Element<'a, Message> {
    let r = resolve(tokens);
    let caption = t!(
        i18n,
        ids::SHEET_SYNC_DEVICE_CARD,
        "ports" => sheet.ports,
        "path" => sheet.path.as_str()
    );
    let tile = container(
        svg(crate::icons::icon_start_book(tid))
            .width(GLYPH)
            .height(GLYPH),
    )
    .center_x(TILE_W)
    .center_y(TILE_H)
    .style(surface::tile(r.sunken, r.line_soft));
    let words = column![
        text(UserText::new(sheet.name.as_str()))
            .size(TS.body)
            .color(ti(tokens.text))
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End),
        text(caption)
            .size(TS.caption)
            .color(r.ink3)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End),
    ]
    .spacing(SP.xs)
    .width(Length::Fill);
    // The picked card takes the accent edge (mockup `.ds-card.sel`).
    let body = container(row![tile, words].spacing(SP.m).align_y(Alignment::Center))
        .padding(SP.s)
        .width(Length::Fill)
        .style(field(tokens, picked));
    mouse_area(body)
        .on_press(ds(DeviceSheetMsg::CardPicked(index)))
        .on_double_click(ds(DeviceSheetMsg::CardDoubleClicked(index)))
        .interaction(iced::mouse::Interaction::Pointer)
        .boxed()
}
