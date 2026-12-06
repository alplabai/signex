//! The edits as the table draws them: the MPN and Supplier cells with their
//! pencil and their edit field, the selection bar, and the row menu laid
//! over the tab. Pure: it reads the tab's state and every press is an
//! [`EditEvent`].

use iced::alignment::Horizontal;
use iced::widget::text::Wrapping;
use iced::widget::{Row, Space, Stack, container, mouse_area, opaque};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_output::bom::studio::StudioLine;
use signex_widgets::active_bar_dropdown::{DropdownEntry, DropdownItem};
use signex_widgets::{button, text};

use super::apply::is_keyed;
use super::msg::EditEvent;
use super::state::EditField;
use super::update::CELL_ID;
use crate::app::Message;
use crate::app::bom_tab::msg::TabEvent;
use crate::app::bom_tab::sourcing::SourcingEvent;
use crate::app::bom_tab::view::Studio;
use crate::kit::button as kit_button;
use crate::kit::{SearchLook, TableCell, TableRow, inset, search_field_in, surface};
use crate::styles::tokens::resolve;
use crate::styles::{PillTone, Spacing, TypeScale, pill, ti, tinted_glyph};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// Width of the row menu's card.
const MENU_WIDTH: f32 = 224.0;

const PENCIL: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24"><path d="M4 20h4l10-10-4-4L4 16v4z" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/></svg>"#;

impl<'a> Studio<'a> {
    fn edit_msg(&self, event: EditEvent) -> Message {
        self.send(TabEvent::Edit(event))
    }
}

/// Which of the row menu's entries are live for `line`; `has_place` says the
/// line's first part sits on a sheet the tab knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct MenuLive {
    pub add_mpn: bool,
    pub show_approved: bool,
    pub find_alternates: bool,
    pub cross_probe: bool,
    pub copy_mpn: bool,
}

pub(super) fn menu_live(line: &StudioLine, has_place: bool) -> MenuLive {
    MenuLive {
        add_mpn: is_keyed(&line.id),
        show_approved: line.alternates > 0,
        find_alternates: is_keyed(&line.id),
        cross_probe: has_place,
        copy_mpn: line.mpn.is_some(),
    }
}

/// A row of the table with the pointer hooks of its pencil and its right
/// press, which opens the row menu.
pub(in crate::app::bom_tab) fn decorate_row<'a>(
    s: &Studio<'a>,
    row: TableRow<'a, Message>,
    line: &str,
) -> TableRow<'a, Message> {
    let opens = s.edit_msg(EditEvent::MenuOpened(line.to_string()));
    row.on_enter(s.edit_msg(EditEvent::Hovered(Some(line.to_string()))))
        .on_exit(s.edit_msg(EditEvent::Hovered(None)))
        .wrap_with(move |row| mouse_area(row).on_right_press(opens).boxed())
}

/// Whether the pencil of `line` shows: on the hovered line and the selected
/// one.
fn shows_pencil(s: &Studio<'_>, line: &StudioLine) -> bool {
    s.tab.edit.hovered.as_deref() == Some(line.id.as_str())
        || s.tab.selected_line().is_some_and(|sel| sel.id == line.id)
}

fn pencil<'a>(s: &Studio<'a>, line: &StudioLine, field: EditField) -> Element<'a, Message> {
    let ink = resolve(s.tokens).ink3;
    let face = tinted_glyph(crate::icons::static_glyph(PENCIL), TS.body, ink);
    button(face)
        .padding(iced::Padding::ZERO)
        .style(kit_button::bare)
        .on_press(s.edit_msg(EditEvent::Started {
            line: line.id.clone(),
            field,
        }))
        .boxed()
}

/// The edit field of the cell being typed in: the placeholder says what to
/// type, Enter commits and Esc cancels.
fn edit_field<'a>(s: &Studio<'a>, text_now: &str, field: EditField) -> Element<'a, Message> {
    let id = s.project_id;
    let look = SearchLook {
        id: Some(CELL_ID),
        glyph: Some(crate::icons::static_glyph(PENCIL)),
        width: Length::Fill,
        ..SearchLook::KIT
    };
    let placeholder = match field {
        EditField::Mpn => ids::BOM_STUDIO_TYPE_MPN,
        EditField::Supplier => ids::BOM_STUDIO_TYPE_SUPPLIER,
    };
    let typed = move |text: String| {
        Message::from(crate::app::bom_tab::msg::BomStudioMsg::Tab {
            project_id: id,
            event: TabEvent::Edit(EditEvent::Typed(text)),
        })
    };
    search_field_in(
        s.tokens,
        &look,
        s.words(placeholder),
        text_now.to_string(),
        true,
        typed,
        Some(s.edit_msg(EditEvent::Committed)),
    )
}

/// The cell `content` of `line` with its pencil after it, or the edit field
/// while the cell is being typed in.
fn editable<'a>(
    s: &Studio<'a>,
    line: &StudioLine,
    field: EditField,
    content: Element<'a, Message>,
) -> TableCell<'a, Message> {
    if let Some(cell) = &s.tab.edit.cell
        && cell.line == line.id
        && cell.field == field
    {
        return TableCell::Element(edit_field(s, &cell.text, field));
    }
    let mut at = Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(content);
    if shows_pencil(s, line) {
        at = at.push(Space::new().width(Length::Fill).boxed());
        at = at.push(pencil(s, line, field));
    }
    TableCell::Element(at.width(Length::Fill).boxed())
}

/// The MPN, "Add MPN" when the line has none, and "+N" after it when the
/// line lists approved alternates.
pub(in crate::app::bom_tab) fn mpn_cell<'a>(
    s: &Studio<'a>,
    line: &StudioLine,
) -> TableCell<'a, Message> {
    let r = resolve(s.tokens);
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let mpn: Element<'a, Message> = match &line.mpn {
        Some(mpn) => text(UserText::new(mpn.clone()))
            .size(TS.body)
            .font(mono)
            .wrapping(Wrapping::None)
            .boxed(),
        None => button(
            text(s.words(ids::BOM_STUDIO_ADD_MPN_CELL))
                .size(TS.body)
                .color(r.ink4)
                .wrapping(Wrapping::None),
        )
        .padding(iced::Padding::ZERO)
        .style(kit_button::bare)
        .on_press(s.edit_msg(EditEvent::Started {
            line: line.id.clone(),
            field: EditField::Mpn,
        }))
        .boxed(),
    };
    let mut shown = Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(mpn);
    if line.alternates > 0 {
        shown = shown.push(
            container(
                text(UserText::new(format!("+{}", line.alternates)))
                    .size(TS.caption)
                    .wrapping(Wrapping::None),
            )
            .padding(inset::horizontal(SP.s))
            .style(pill(s.tokens, PillTone::Neutral))
            .boxed(),
        );
    }
    editable(s, line, EditField::Mpn, shown.boxed())
}

/// The Supplier cell: the supplier the line is priced from or the part's
/// `Supplier` parameter, "—" when it has none.
pub(in crate::app::bom_tab) fn supplier_cell<'a>(
    s: &Studio<'a>,
    line: &StudioLine,
) -> TableCell<'a, Message> {
    let shown: Element<'a, Message> = match &line.supplier {
        Some(name) => text(UserText::new(name.clone()))
            .size(TS.body)
            .wrapping(Wrapping::None)
            .boxed(),
        None => text(s.words(ids::BOM_STUDIO_NONE))
            .size(TS.body)
            .color(resolve(s.tokens).ink4)
            .boxed(),
    };
    editable(s, line, EditField::Supplier, shown)
}

/// "N lines selected · Find alternates · Pick cheapest in stock · Clear" over
/// the table: the one selection bar of the tab, with the edits' and the pick
/// rules' actions; nothing while no line is ticked.
pub(in crate::app::bom_tab) fn selection_bar<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let ticked = s.tab.checked.len();
    if ticked == 0 {
        return Space::new().boxed();
    }
    let semibold = iced::Font {
        weight: iced::font::Weight::Semibold,
        ..signex_widgets::ui_font::regular()
    };
    let count = t!(s.i18n, ids::BOM_STUDIO_SELECTED_COUNT, "count" => ticked);
    let line = Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(text(count).size(TS.body).font(semibold).boxed())
        .push(Space::new().width(Length::Fill).boxed())
        .push(s.button(
            s.words(ids::BOM_STUDIO_FIND_ALTERNATES).into(),
            kit_button::primary(s.tokens),
            Some(s.edit_msg(EditEvent::FindRequested(None))),
        ))
        .push(s.button(
            s.words(ids::BOM_STUDIO_SRC_PICK_CHEAPEST).into(),
            kit_button::small(s.tokens),
            Some(s.send(TabEvent::Sourcing(SourcingEvent::CheapestPickRequested))),
        ))
        .push(s.button(
            s.words(ids::BOM_STUDIO_CLEAR).into(),
            kit_button::small(s.tokens),
            Some(s.edit_msg(EditEvent::SelectionCleared)),
        ));
    container(line)
        .width(Length::Fill)
        .padding([SP.s, SP.m])
        .style(surface::fill(Some(ti(s.tokens.toolbar_bg))))
        .boxed()
}

/// The entries of the row menu of `line`, live or greyed.
pub(super) fn menu_entries(s: &Studio<'_>, line: &StudioLine) -> Vec<DropdownEntry<Message>> {
    let has_place = line.designators.first().is_some_and(|designator| {
        s.tab
            .built
            .as_ref()
            .is_some_and(|built| built.places.contains_key(designator))
    });
    let live = menu_live(line, has_place);
    let row = |id, on: bool, event: EditEvent| {
        let label = s.words(id).into_string();
        let item = if on {
            DropdownItem::new(&label, s.edit_msg(event))
        } else {
            DropdownItem::passive(&label).disabled(true)
        };
        DropdownEntry::Item(item)
    };
    let line_id = line.id.clone();
    vec![
        row(
            ids::BOM_STUDIO_CTX_ADD_MPN,
            live.add_mpn,
            EditEvent::AddRequested(line_id.clone()),
        ),
        row(
            ids::BOM_STUDIO_CTX_SHOW_APPROVED,
            live.show_approved,
            EditEvent::ApprovedShown(line_id.clone()),
        ),
        row(
            ids::BOM_STUDIO_FIND_ALTERNATES,
            live.find_alternates,
            EditEvent::FindRequested(Some(line_id.clone())),
        ),
        DropdownEntry::Separator,
        row(
            ids::BOM_STUDIO_CROSS_PROBE,
            live.cross_probe,
            EditEvent::CrossProbeRequested(line_id.clone()),
        ),
        row(
            ids::BOM_STUDIO_CTX_COPY_MPN,
            live.copy_mpn,
            EditEvent::MpnCopied(line_id),
        ),
    ]
}

/// A click-outside layer that sends `close` on a press of either button.
fn scrim<'a>(close: Message) -> Element<'a, Message> {
    mouse_area(crate::app::view::menu_scrim_fill())
        .on_press(close.clone())
        .on_right_press(close)
        .boxed()
}

/// `body` with the row menu and the Add MPN card over it, when open. The
/// menu opens at the pointer; `origin` is where the tab's body starts in the
/// window.
pub(in crate::app::bom_tab) fn layers<'a>(
    s: &Studio<'a>,
    origin: (f32, f32),
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    let edit = &s.tab.edit;
    let menu = edit.menu.as_ref().and_then(|menu| {
        let line = s.tab.model()?.lines.iter().find(|l| l.id == menu.line)?;
        Some((menu.at, menu_entries(s, line)))
    });
    let card = edit.add.as_ref().map(|add| super::card::add_card(s, add));
    if menu.is_none() && card.is_none() {
        return body;
    }
    let mut stack = Stack::new()
        .width(Length::Fill)
        .height(Length::Fill)
        .push(body);
    if let Some((at, entries)) = menu {
        let panel = signex_widgets::active_bar_dropdown::view(entries, s.tokens, Some(MENU_WIDTH));
        let anchor = (at.0 - origin.0, at.1 - origin.1);
        stack = stack
            .push(scrim(s.edit_msg(EditEvent::MenuClosed)))
            .push(crate::app::view::AnchoredMenu::new(opaque(panel).boxed(), anchor).boxed());
    }
    if let Some(card) = card {
        stack = stack.push(scrim(s.edit_msg(EditEvent::AddCancelled))).push(
            container(opaque(card))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Horizontal::Center)
                .padding(inset::vertical(SP.xl))
                .boxed(),
        );
    }
    stack.boxed()
}
