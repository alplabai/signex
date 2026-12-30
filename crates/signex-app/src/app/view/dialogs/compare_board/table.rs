//! The Compare Board with Schematic table (mockup row 162): the column headings, then
//! per kind a sunken group row and its rows (kind glyph, Object, Schematic,
//! Board, Jump, Action), then the notes. The Action cell is a three-way
//! choice in one selected style; a choice the row does not allow is greyed
//! with the reason as its tooltip, and a caption names what the chosen
//! direction does.

use iced::Widget as _;
use iced::font::{Style as FontStyle, Weight};
use iced::widget::text::{Ellipsis, Wrapping};
use iced::widget::{Column, Row, Space, container, row, scrollable, tooltip as tip};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Shadow, Theme, Vector};
use signex_engine::pcb::eco::{
    CompareAction, CompareKind, CompareObject, CompareReport, CompareRow, CompareValue, Direction,
    TakeBlock, Unavailable,
};
use signex_i18n::{I18n, Localized, MessageId, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::segmented::SegmentedMetrics;
use signex_widgets::{FitRow, Label, MeasuredWidth, button, text, tooltip};

use super::{Glyph, SP, TS, cb, direction_id, glyph};
use crate::app::compare_board::{CompareBoardState, JumpSide};
use crate::app::{CompareBoardMsg, Message};
use crate::styles::{ti, tokens};

/// Column widths (mockup row 162: 30 / 150 / 190 / 190 px at the 12 px body);
/// Jump hugs its two links (134 px), leaving Action, which takes the rest,
/// room for the three-way choice and its caption.
const KIND_W: f32 = TS.body * 30.0 / 12.0;
const OBJECT_W: f32 = TS.body * 150.0 / 12.0;
const SIDE_W: f32 = TS.body * 190.0 / 12.0;
const JUMP_W: f32 = TS.body * 134.0 / 12.0;
/// Row and heading height (26 px at the 12 px body).
const ROW_H: f32 = TS.body * 26.0 / 12.0;
/// Cell padding (8 px at the 12 px body).
const CELL_PAD: f32 = TS.body * 8.0 / 12.0;
/// The kind glyph (13 px) and the jump and direction glyphs (11 px).
const KIND_GLYPH: f32 = TS.body * 13.0 / 12.0;
const SMALL_GLYPH: f32 = TS.body * 11.0 / 12.0;

fn mono() -> Font {
    super::super::graphite::mono()
}

fn group_id(kind: CompareKind) -> MessageId {
    match kind {
        CompareKind::MissingOnBoard => ids::COMPARE_BOARD_GROUP_MISSING,
        CompareKind::ExtraOnBoard => ids::COMPARE_BOARD_GROUP_EXTRA,
        CompareKind::NetDifference => ids::COMPARE_BOARD_GROUP_NETS,
        CompareKind::FootprintMismatch => ids::COMPARE_BOARD_GROUP_FOOTPRINTS,
        CompareKind::ValueChange => ids::COMPARE_BOARD_GROUP_VALUES,
    }
}

fn kind_glyph(kind: CompareKind) -> Glyph {
    match kind {
        CompareKind::MissingOnBoard | CompareKind::ExtraOnBoard => Glyph::Schematic,
        CompareKind::NetDifference => Glyph::Route,
        CompareKind::FootprintMismatch => Glyph::Board,
        CompareKind::ValueChange => Glyph::Edit,
    }
}

fn action_id(action: CompareAction) -> MessageId {
    use CompareAction as A;
    match action {
        A::AddToBoard => ids::COMPARE_BOARD_ACTION_ADD_TO_BOARD,
        A::LinkFootprint => ids::COMPARE_BOARD_ACTION_LINK_FOOTPRINT,
        A::RemoveFromBoard => ids::COMPARE_BOARD_ACTION_REMOVE_FROM_BOARD,
        A::AddNet => ids::COMPARE_BOARD_ACTION_ADD_NET,
        A::RemoveNet => ids::COMPARE_BOARD_ACTION_REMOVE_NET,
        A::RenameNet => ids::COMPARE_BOARD_ACTION_RENAME_NET,
        A::MovePin => ids::COMPARE_BOARD_ACTION_MOVE_PIN,
        A::ConnectPin => ids::COMPARE_BOARD_ACTION_CONNECT_PIN,
        A::DisconnectPin => ids::COMPARE_BOARD_ACTION_DISCONNECT_PIN,
        A::SwapFootprint => ids::COMPARE_BOARD_ACTION_SWAP_FOOTPRINT,
        A::TakeBoardFootprint => ids::COMPARE_BOARD_ACTION_TAKE_FOOTPRINT,
        A::SetValue => ids::COMPARE_BOARD_ACTION_SET_VALUE,
        A::TakeBoardValue => ids::COMPARE_BOARD_ACTION_TAKE_VALUE,
        A::SetDesignator => ids::COMPARE_BOARD_ACTION_SET_DESIGNATOR,
        A::TakeBoardDesignator => ids::COMPARE_BOARD_ACTION_TAKE_DESIGNATOR,
        A::AddToSchematic => ids::COMPARE_BOARD_ACTION_ADD_TO_SCHEMATIC,
        A::RemoveFromSchematic => ids::COMPARE_BOARD_ACTION_REMOVE_FROM_SCHEMATIC,
    }
}

/// Why a take cannot be made (#2691), for the greyed Update schematic.
fn take_block_text(i18n: &I18n, why: &TakeBlock) -> Localized {
    use TakeBlock as B;
    match why {
        B::BoardNotAnnotated => t!(i18n, ids::COMPARE_BOARD_TAKE_BOARD_NOT_ANNOTATED),
        B::DuplicateDesignator(designator) => t!(
            i18n,
            ids::COMPARE_BOARD_TAKE_DUPLICATE_DESIGNATOR,
            "designator" => designator.clone()
        ),
        B::NoRootSheet => t!(i18n, ids::COMPARE_BOARD_TAKE_NO_ROOT_SHEET),
        B::SharedSheet => t!(i18n, ids::COMPARE_BOARD_TAKE_SHARED_SHEET),
        B::PartNotRead => t!(i18n, ids::COMPARE_BOARD_TAKE_PART_NOT_READ),
        B::Locked => t!(i18n, ids::COMPARE_BOARD_TAKE_LOCKED),
        B::PinNotFound => t!(i18n, ids::COMPARE_BOARD_TAKE_PIN_NOT_FOUND),
        B::SeveralPins => t!(i18n, ids::COMPARE_BOARD_TAKE_SEVERAL_PINS),
        B::PadsOnSeveralNets => t!(i18n, ids::COMPARE_BOARD_TAKE_PADS_ON_SEVERAL_NETS),
        B::PinHidden => t!(i18n, ids::COMPARE_BOARD_TAKE_PIN_HIDDEN),
        B::PinWired => t!(i18n, ids::COMPARE_BOARD_TAKE_PIN_WIRED),
        B::NetNotOnSheet(net) => {
            t!(i18n, ids::COMPARE_BOARD_TAKE_NET_NOT_ON_SHEET, "net" => net.clone())
        }
    }
}

/// Why a direction cannot be chosen, in full, for its tooltip.
fn unavailable_text(i18n: &I18n, why: &Unavailable) -> Localized {
    match why {
        Unavailable::NoBoardChange => t!(i18n, ids::COMPARE_BOARD_UNAVAILABLE_NO_BOARD_CHANGE),
        Unavailable::Board(block) => super::super::update_pcb::texts::blocked(i18n, block),
        Unavailable::AssignFootprints => t!(i18n, ids::COMPARE_BOARD_ASSIGN_FOOTPRINTS_TIP),
        Unavailable::NoSchematicChange => {
            t!(i18n, ids::COMPARE_BOARD_UNAVAILABLE_NO_SCHEMATIC_CHANGE)
        }
        // A link or net-table row has no Update schematic segment
        // (`CompareRow::offers`); its reason still reads in full (#3509).
        Unavailable::LinkOnBoard => t!(i18n, ids::COMPARE_BOARD_UNAVAILABLE_LINK_ON_BOARD),
        Unavailable::NetLabels => t!(i18n, ids::COMPARE_BOARD_UNAVAILABLE_NET_LABELS),
        Unavailable::NoTake => t!(i18n, ids::COMPARE_BOARD_UNAVAILABLE_NO_TAKE),
        Unavailable::RemovalNotOptedIn => t!(i18n, ids::COMPARE_BOARD_UNAVAILABLE_NOT_OPTED_IN),
        Unavailable::Schematic(block) => super::super::back_annotate::block_text(i18n, block),
        Unavailable::Take(block) => take_block_text(i18n, block),
    }
}

/// A row line: at least [`ROW_H`] tall (a folded Action cell makes it
/// taller), a hairline under it, an optional fill.
fn line_box<'a>(
    content: Row<Element<'a, Message>>,
    fill: Option<Color>,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let rule = tokens::resolve(tokens).line_soft;
    let strut = Space::new().height(Length::Fixed(ROW_H));
    container(row![strut, content.align_y(Alignment::Center)].align_y(Alignment::Center))
        .width(Length::Fill)
        .style(move |_: &Theme| {
            let mut border = Border {
                color: rule,
                ..Border::default()
            };
            border.bottom = iced::border::Side::default().width(1.0);
            container::Style {
                background: fill.map(Background::Color),
                border,
                ..container::Style::default()
            }
        })
        .boxed()
}

/// One cell `width` wide, padded like mockup row 162's `td`.
fn cell<'a>(content: Element<'a, Message>, width: Length) -> Element<'a, Message> {
    container(content)
        .padding(crate::kit::inset::horizontal(CELL_PAD))
        .width(width)
        .clip(true)
        .boxed()
}

/// The headings, fixed above the scrolling rows, then the rows.
pub(super) fn view<'a>(
    state: &CompareBoardState,
    report: &CompareReport,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = tokens::resolve(tokens);
    let head = |id| -> Element<'a, Message> {
        text(t!(i18n, id))
            .size(TS.body)
            .color(r.ink3)
            .font(Font {
                weight: Weight::Medium,
                ..signex_widgets::ui_font::regular()
            })
            .wrapping(Wrapping::None)
            .boxed()
    };
    let headings = Row::new()
        .push(cell(Space::new().boxed(), Length::Fixed(KIND_W)))
        .push(cell(
            head(ids::COMPARE_BOARD_COLUMN_OBJECT),
            Length::Fixed(OBJECT_W),
        ))
        .push(cell(
            head(ids::COMPARE_BOARD_COLUMN_SCHEMATIC),
            Length::Fixed(SIDE_W),
        ))
        .push(cell(
            head(ids::COMPARE_BOARD_COLUMN_BOARD),
            Length::Fixed(SIDE_W),
        ))
        .push(cell(
            head(ids::COMPARE_BOARD_COLUMN_JUMP),
            Length::Fixed(JUMP_W),
        ))
        .push(cell(head(ids::COMPARE_BOARD_COLUMN_ACTION), Length::Fill));
    let headings = line_box(headings, Some(ti(tokens.toolbar_bg)), tokens);
    let mut body = Column::new();
    let mut any = false;
    for kind in CompareKind::ALL {
        if state.filter().is_some_and(|k| k != kind) {
            continue;
        }
        let rows: Vec<&CompareRow> = report.rows.iter().filter(|r| r.kind == kind).collect();
        if rows.is_empty() {
            continue;
        }
        any = true;
        body = body.push(group_row(
            t!(i18n, group_id(kind)),
            Some(rows.len()),
            tokens,
        ));
        for row in rows {
            body = body.push(row_view(report, row, state.directions_live(), i18n, tokens));
            if let Some(line) = super::staged::line(report, row, KIND_W + CELL_PAD, i18n, tokens) {
                body = body.push(line);
            }
        }
    }
    if !any {
        body = body.push(
            container(
                text(t!(i18n, ids::COMPARE_BOARD_FILTERED_EMPTY))
                    .size(TS.body)
                    .color(r.ink4),
            )
            .padding([SP.m, SP.l])
            .boxed(),
        );
    }
    body = push_notes(body, report, i18n, tokens);
    Column::new()
        .push(headings)
        .push(
            scrollable(body)
                .height(Length::Fill)
                .direction(crate::styles::thin_vertical())
                .style(crate::styles::scrollbar_style(tokens))
                .boxed(),
        )
        .height(Length::Fill)
        .boxed()
}

/// A sunken group row: its caption in capitals, then its count in mono.
fn group_row<'a>(
    caption: Localized,
    count: Option<usize>,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = tokens::resolve(tokens);
    let mut line = Row::new()
        .push(cell(Space::new().boxed(), Length::Fixed(KIND_W)))
        .push(
            text(caption)
                .size(TS.section)
                .color(r.ink3)
                .font(Font {
                    weight: Weight::Medium,
                    ..signex_widgets::ui_font::regular()
                })
                .wrapping(Wrapping::None)
                .boxed(),
        )
        .spacing(SP.s)
        .align_y(Alignment::Center);
    if let Some(count) = count {
        line = line.push(
            text(UserText::new(count.to_string()))
                .size(TS.section)
                .color(r.ink3)
                .font(mono())
                .boxed(),
        );
    }
    line_box(line, Some(r.sunken), tokens)
}

/// The notes of both lists under a NOTES group row; none, nothing.
fn push_notes<'a>(
    mut body: Column<Element<'a, Message>>,
    report: &CompareReport,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Column<Element<'a, Message>> {
    let notes: Vec<Localized> = report
        .eco_notes()
        .iter()
        .map(|note| super::super::update_pcb::texts::note(i18n, note))
        .chain(
            report
                .back_notes()
                .iter()
                .map(|note| super::super::back_annotate::note_text(i18n, note)),
        )
        .collect();
    if notes.is_empty() {
        return body;
    }
    body = body.push(group_row(
        t!(i18n, ids::COMPARE_BOARD_GROUP_NOTES),
        None,
        tokens,
    ));
    let ink = tokens::resolve(tokens).ink3;
    for note in notes {
        body = body.push(
            container(text(note).size(TS.caption).color(ink))
                .padding([SP.xs, KIND_W + CELL_PAD])
                .width(Length::Fill)
                .boxed(),
        );
    }
    body
}

/// What a side holds, as its cell text.
fn value_text(i18n: &I18n, value: &CompareValue) -> Label<'static> {
    match value {
        CompareValue::Text(s) => Label::from(UserText::new(s.clone())),
        CompareValue::Part { value, footprint } => Label::from(t!(
            i18n,
            ids::COMPARE_BOARD_PART,
            "value" => value.clone(),
            "footprint" => footprint.clone()
        )),
        CompareValue::NoNet => Label::from(t!(i18n, ids::COMPARE_BOARD_NO_NET)),
        CompareValue::Unlinked => Label::from(t!(i18n, ids::COMPARE_BOARD_NOT_LINKED)),
    }
}

/// A side's cell: its value in mono (the board's, which differs, in the
/// warning ink and bold), or the absence, or the missing link (#3059), in
/// italic.
fn side_cell<'a>(
    value: Option<&CompareValue>,
    absent: MessageId,
    differs: bool,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = tokens::resolve(tokens);
    let missing = |words: Label<'static>| {
        text(words).size(TS.dense).color(r.ink4).font(Font {
            style: FontStyle::Italic,
            ..signex_widgets::ui_font::regular()
        })
    };
    let content = match value {
        None => missing(Label::from(t!(i18n, absent))),
        Some(value @ CompareValue::Unlinked) => missing(value_text(i18n, value)),
        Some(value) if differs => text(value_text(i18n, value))
            .size(TS.dense)
            .color(ti(tokens.warning))
            .font(Font {
                weight: Weight::Semibold,
                ..mono()
            }),
        Some(value) => text(value_text(i18n, value))
            .size(TS.dense)
            .color(ti(tokens.text))
            .font(mono()),
    };
    cell(
        content.wrapping(Wrapping::None).boxed(),
        Length::Fixed(SIDE_W),
    )
}

fn object_text(i18n: &I18n, object: &CompareObject) -> Label<'static> {
    match object {
        CompareObject::Designator(s) | CompareObject::Net(s) => {
            Label::from(UserText::new(s.clone()))
        }
        CompareObject::Pin { reference, pad } => Label::from(t!(
            i18n,
            ids::COMPARE_BOARD_PIN,
            "part" => reference.clone(),
            "pin" => pad.clone()
        )),
    }
}

/// One difference.
fn row_view<'a>(
    report: &CompareReport,
    row: &CompareRow,
    live: bool,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = tokens::resolve(tokens);
    let object = text(object_text(i18n, &row.object))
        .size(TS.dense)
        .color(ti(tokens.text))
        .font(Font {
            weight: Weight::Bold,
            ..mono()
        })
        .wrapping(Wrapping::None);
    let line = Row::new()
        .push(cell(
            glyph(kind_glyph(row.kind), KIND_GLYPH, r.ink4),
            Length::Fixed(KIND_W),
        ))
        .push(cell(object.boxed(), Length::Fixed(OBJECT_W)))
        .push(side_cell(
            row.schematic.as_ref(),
            ids::COMPARE_BOARD_NOT_IN_SCHEMATIC,
            false,
            i18n,
            tokens,
        ))
        .push(side_cell(
            row.board.as_ref(),
            ids::COMPARE_BOARD_NOT_ON_BOARD,
            true,
            i18n,
            tokens,
        ))
        .push(cell(jump_links(row, i18n, tokens), Length::Fixed(JUMP_W)))
        .push(cell(
            action_cell(report, row, live, i18n, tokens),
            Length::Fill,
        ));
    line_box(line, None, tokens)
}

/// The jump links of the sides that hold the object.
fn jump_links<'a>(row: &CompareRow, i18n: &I18n, tokens: &ThemeTokens) -> Element<'a, Message> {
    let ink = tokens::resolve(tokens).accent_text;
    let link = |side: JumpSide, which: Glyph, id: MessageId| -> Element<'a, Message> {
        button(
            row![
                glyph(which, SMALL_GLYPH, ink),
                text(t!(i18n, id)).size(TS.caption).color(ink)
            ]
            .spacing(SP.xs)
            .align_y(Alignment::Center),
        )
        .padding(iced::Padding::ZERO)
        .on_press(cb(CompareBoardMsg::JumpRequested {
            side,
            target: row.jump.clone(),
        }))
        .style(super::super::graphite_annotate::bare_button_style)
        .boxed()
    };
    let mut links = Row::new().spacing(SP.m).align_y(Alignment::Center);
    if row.schematic.is_some() {
        links = links.push(link(
            JumpSide::Schematic,
            Glyph::Schematic,
            ids::COMPARE_BOARD_JUMP_SCHEMATIC,
        ));
    }
    if row.board.is_some() {
        links = links.push(link(
            JumpSide::Board,
            Glyph::Board,
            ids::COMPARE_BOARD_JUMP_BOARD,
        ));
    }
    links.boxed()
}

/// The three-way choice, a removal row's "Remove from schematic" tick
/// (#3509), then the caption naming what the chosen direction does.
fn action_cell<'a>(
    report: &CompareReport,
    row: &CompareRow,
    live: bool,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = tokens::resolve(tokens);
    let caption = if report.waits(row) {
        t!(i18n, ids::COMPARE_BOARD_ACTION_WAITS)
    } else {
        match row.action(row.direction) {
            Some(action) => t!(i18n, action_id(action)),
            None => t!(i18n, ids::COMPARE_BOARD_ACTION_SKIP),
        }
    };
    // The tick leads the caption, so both take their own line together when
    // the cell cannot hold them beside the control.
    let mut caption = action_caption(caption, r.ink4);
    if let Some(tick) = super::staged::opt_in(row, live, i18n, tokens) {
        caption = row![tick, caption]
            .spacing(SP.m)
            .align_y(Alignment::Center)
            .boxed();
    }
    action_line(
        direction_control(row, live, i18n, tokens),
        caption,
        SegmentedMetrics::from_text_size(TS.caption).track_height,
    )
}

/// The caption beside the direction control: one line, cut with an ellipsis
/// where even its own line is narrower than it (mockup row 162).
fn action_caption<'a>(label: impl Into<Label<'a>>, ink: Color) -> Element<'a, Message> {
    text(label)
        .size(TS.caption)
        .color(ink)
        .wrapping(Wrapping::None)
        .ellipsis(Ellipsis::End)
        .boxed()
}

/// The control, then its caption centred on the `track` height; a caption
/// the cell cannot hold beside the control takes its own line.
fn action_line<'a>(
    control: Element<'a, Message>,
    caption: Element<'a, Message>,
    track: f32,
) -> Element<'a, Message> {
    let caption = container(caption)
        .height(Length::Fixed(track))
        .align_y(iced::alignment::Vertical::Center)
        .boxed();
    container(FitRow::new(vec![control, caption]).spacing(SP.m))
        .padding([(ROW_H - track).max(0.0) / 2.0, 0.0])
        .boxed()
}

/// Update PCB / Update schematic / Skip on a sunken track, the chosen one
/// raised, every choice in the same selected style (decided 2026-11-19).
/// A kind that cannot be taken into the schematic has no Update schematic
/// segment, only blank room of its width (#3240). Greyed and inert unless
/// `live` (#2749).
fn direction_control<'a>(
    row: &CompareRow,
    live: bool,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = tokens::resolve(tokens);
    let m = SegmentedMetrics::from_text_size(TS.caption);
    let mut segments = Row::new().spacing(m.gap);
    for direction in Direction::ALL.into_iter().filter(|d| row.offers(*d)) {
        let is_on = row.direction == direction;
        let why = row.unavailable(direction);
        // Update schematic on a footprint mismatch opens Assign Footprints
        // (#2653): live, though never a chosen direction.
        let opens_assign = direction == Direction::UpdateSchematic
            && matches!(why, Some(Unavailable::AssignFootprints));
        let can_pick = live && why.is_none();
        let can_press = can_pick || (live && opens_assign);
        let ink = match (is_on && live, can_press) {
            (true, _) => ti(tokens.text),
            (false, true) => r.ink3,
            (false, false) => Color {
                a: crate::styles::DISABLED_OPACITY,
                ..r.ink4
            },
        };
        let face = segment_face(direction, is_on, ink, i18n);
        let (fill, shadow) = (r.raised, r.shadow);
        let segment = button(face)
            .padding(crate::kit::inset::horizontal(m.segment_pad_h))
            .height(Length::Fixed(m.segment_height))
            .on_press_maybe(can_press.then(|| {
                if opens_assign {
                    cb(CompareBoardMsg::AssignFootprintsRequested(row.id()))
                } else {
                    cb(CompareBoardMsg::RowDirectionPicked {
                        row: row.id(),
                        direction,
                    })
                }
            }))
            .style(move |_: &Theme, _| signex_widgets::button::Style {
                background: is_on.then_some(Background::Color(fill)),
                text_color: ink,
                border: Border {
                    radius: m.segment_radius.into(),
                    ..Border::default()
                },
                shadow: if is_on {
                    Shadow {
                        color: shadow,
                        offset: Vector::new(0.0, m.shadow_offset),
                        blur_radius: m.shadow_blur,
                    }
                } else {
                    Shadow::default()
                },
                ..signex_widgets::button::Style::default()
            });
        let segment: Element<'a, Message> = match why {
            Some(why) => tooltip(
                segment,
                hint(unavailable_text(i18n, &why), tokens),
                tip::Position::Top,
            )
            .boxed(),
            None => segment.boxed(),
        };
        segments = segments.push(segment);
    }
    let track = r.sunken;
    let control = container(segments)
        .padding(m.track_pad)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(track)),
            border: Border {
                radius: m.track_radius.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    // Blank room as wide as each segment the row does not offer, so the
    // captions of every row start at one x (mockup row 162 draws one
    // control width). The measured segment is never drawn or hit.
    let line = Row::new().push(control.boxed()).spacing(m.gap);
    Direction::ALL
        .into_iter()
        .filter(|d| !row.offers(*d))
        .fold(line, |line, missing| {
            let measure = container(segment_face(missing, false, Color::TRANSPARENT, i18n))
                .padding(crate::kit::inset::horizontal(m.segment_pad_h))
                .height(Length::Fixed(m.segment_height))
                .boxed();
            let room: Element<'a, Message> =
                MeasuredWidth::new(Space::new().boxed(), measure).into();
            line.push(room)
        })
        .boxed()
}

/// A segment's face: the direction's arrow (none for Skip) and its label,
/// semibold when chosen.
fn segment_face<'a>(
    direction: Direction,
    is_on: bool,
    ink: Color,
    i18n: &I18n,
) -> Row<Element<'a, Message>> {
    let mut face = Row::new().spacing(SP.xs).align_y(Alignment::Center);
    match direction {
        Direction::UpdatePcb => face = face.push(glyph(Glyph::ArrowRight, SMALL_GLYPH, ink)),
        Direction::UpdateSchematic => {
            face = face.push(glyph(Glyph::ArrowLeft, SMALL_GLYPH, ink));
        }
        Direction::Skip => {}
    }
    let mut label = text(t!(i18n, direction_id(direction)))
        .size(TS.caption)
        .color(ink)
        .wrapping(Wrapping::None);
    if is_on {
        label = label.font(Font {
            weight: Weight::Semibold,
            ..signex_widgets::ui_font::regular()
        });
    }
    face.push(label.boxed())
}

/// A small hover hint in the Graphite tooltip chrome.
pub(super) fn hint<'a>(label: Localized, tokens: &ThemeTokens) -> Element<'a, Message> {
    let r = tokens::resolve(tokens);
    container(text(label).size(TS.caption).color(ti(tokens.text)))
        .padding([SP.xs, SP.s])
        .style(signex_widgets::active_bar_dropdown::tooltip_style(
            r.raised,
            r.line_strong,
        ))
        .boxed()
}

#[cfg(test)]
mod tests {
    use iced::widget::{Space, container, row};
    use iced::{Color, Element, Length, Size, Widget as _};
    use signex_engine::pcb::eco::Unavailable;
    use signex_i18n::{I18n, UserText};
    use signex_widgets::text;

    use super::{TS, action_caption, action_line, unavailable_text};
    use crate::app::Message;
    use crate::layout_probe::{draw_pixels, find, lay_out_texts};

    /// Mockup row 162: the Action caption stays beside the control while
    /// it fits, and takes its own line, inside the cell, when it does not.
    #[test]
    fn an_action_caption_too_long_for_the_cell_takes_its_own_line() {
        const LABEL: &str = "Take board designator";
        const TRACK: f32 = 20.0;
        let caption_at = |room: f32| {
            let control: Element<'_, Message> = Space::new()
                .width(Length::Fixed(260.0))
                .height(Length::Fixed(TRACK))
                .boxed();
            let caption = text(UserText::new(LABEL)).size(TS.caption).boxed();
            let line = action_line(control, caption, TRACK);
            find(&lay_out_texts(line, Size::new(room, 200.0)), LABEL).bounds
        };
        assert!(caption_at(600.0).y < TRACK, "fits beside the control");
        let folded = caption_at(300.0);
        assert!(folded.y >= TRACK, "own line: {folded:?}");
        assert!(folded.x + folded.width <= 300.0, "inside: {folded:?}");
    }

    /// Mockup row 162: a caption wider than even its own line ends in an
    /// ellipsis inside the cell instead of running past its edge.
    #[test]
    fn an_action_caption_wider_than_its_line_is_cut_inside_it() {
        const LABEL: &str = "Take board designator";
        const ROOM: f32 = 60.0;
        let window = Size::new(4.0 * ROOM, 60.0);
        let caption = container(action_caption(UserText::new(LABEL), Color::WHITE))
            .width(Length::Fixed(ROOM));
        let line: Element<'_, Message> = row![caption, Space::new().width(Length::Fill)].boxed();
        let pixels = draw_pixels(line, window);
        let room = ROOM as usize;
        assert!(inked(&pixels, window, 0..room) > 0, "the caption is drawn");
        assert_eq!(
            inked(&pixels, window, room + 1..window.width as usize),
            0,
            "drawn past its line"
        );
    }

    /// Pixels in the columns `xs` lighter than the black backdrop.
    fn inked(pixels: &[u8], window: Size, xs: std::ops::Range<usize>) -> usize {
        let width = window.width as usize;
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(i, px)| xs.contains(&(i % width)) && px[..3].iter().any(|c| *c > 64))
            .count()
    }

    #[test]
    fn a_footprint_mismatch_tooltip_names_assign_footprints() {
        let text =
            unavailable_text(I18n::en_us_ref(), &Unavailable::AssignFootprints).into_string();
        assert!(text.contains("Assign Footprints"), "{text}");
        // No issue number in the text the user reads.
        assert!(!text.contains('#'), "{text}");
    }
}
