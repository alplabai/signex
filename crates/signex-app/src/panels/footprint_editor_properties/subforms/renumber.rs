//! Properties while the Renumber Pads tool runs (mockup row 220): Click to
//! renumber (Start, Step, Prefix and Suffix, the next number and progress)
//! or Re-enumerate (order, start corner, BGA row letters, the Before -> After
//! list and its warnings). Selected states are neutral; nothing here uses
//! the accent for a selection (#3245).

use iced::widget::{Column, Row, container};
use iced::{Element, Length, Theme, Widget as _};
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::super::super::{
    FootprintEditorPanelContext, FpSubformMsg, PanelMsg, RenumberPanel, form_look,
};
use super::super::body::{banner, mini_head, object_header};
use super::helpers::{
    SP, Segment, TS, caption, check, field_row, form, input, note, pair, segmented, value_box,
};
use crate::library::editor::footprint::{
    EnumerateOrder, PinsNote, RenumberMode, RenumberMsg, StartCorner,
};
use crate::styles::PillTone;
use crate::styles::tokens::resolve;

/// The most Before -> After rows the list writes out.
const MAX_ROWS: usize = 8;

fn msg(msg: RenumberMsg) -> PanelMsg {
    PanelMsg::FpSubform(FpSubformMsg::Renumber(msg))
}

pub(in crate::panels::footprint_editor_properties) fn view<'a>(
    fp: &'a FootprintEditorPanelContext,
    panel: &'a RenumberPanel,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Element<'a, PanelMsg> {
    let name = fp.footprint_name.as_str();
    let status = match panel.mode {
        RenumberMode::Click => t!(
            i18n,
            ids::EDITORS_RENUMBER_STATUS_CLICK,
            "name" => name,
            "done" => panel.done_count,
            "total" => panel.pad_count
        ),
        RenumberMode::Reenumerate => t!(
            i18n,
            ids::EDITORS_RENUMBER_STATUS_REENUMERATE,
            "name" => name,
            "count" => panel.selected_count
        ),
    };
    let mut parts = vec![
        object_header(
            t!(i18n, ids::EDITORS_RENUMBER_TITLE),
            Some(status.into()),
            tokens,
        ),
        mode_row(panel, i18n),
    ];
    match panel.mode {
        RenumberMode::Click => click_rows(&mut parts, panel, tokens, i18n),
        RenumberMode::Reenumerate => reenumerate_rows(&mut parts, panel, tokens, i18n),
    }
    form(parts)
}

fn mode_row<'a>(panel: &RenumberPanel, i18n: &I18n) -> Element<'a, PanelMsg> {
    let option = |mode, label| Segment {
        label: t!(i18n, label),
        active: panel.mode == mode,
        msg: Some(msg(RenumberMsg::ModeChosen(mode))),
    };
    container(segmented(vec![
        option(RenumberMode::Click, ids::EDITORS_RENUMBER_MODE_CLICK),
        option(
            RenumberMode::Reenumerate,
            ids::EDITORS_RENUMBER_MODE_REENUMERATE,
        ),
    ]))
    .padding([SP.xs, SP.m])
    .width(Length::Fill)
    .boxed()
}

/// Start / Step, with a note for whichever the tool cannot read.
fn start_step_rows<'a>(
    parts: &mut Vec<Element<'a, PanelMsg>>,
    panel: &'a RenumberPanel,
    tokens: &ThemeTokens,
    i18n: &I18n,
) {
    parts.push(field_row(
        t!(i18n, ids::EDITORS_RENUMBER_START_STEP),
        pair(
            input(
                t!(i18n, ids::EDITORS_RENUMBER_NUMBER_PLACEHOLDER),
                panel.start.clone(),
                |text| msg(RenumberMsg::StartEdited(text)),
            ),
            input(
                t!(i18n, ids::EDITORS_RENUMBER_NUMBER_PLACEHOLDER),
                panel.step.clone(),
                |text| msg(RenumberMsg::StepEdited(text)),
            ),
        ),
        tokens,
    ));
    parts.push(note(t!(i18n, ids::EDITORS_RENUMBER_START_HINT), tokens));
    if !panel.is_start_valid {
        parts.push(note(t!(i18n, ids::EDITORS_RENUMBER_START_INVALID), tokens));
    }
    if !panel.is_step_valid {
        parts.push(note(t!(i18n, ids::EDITORS_RENUMBER_STEP_INVALID), tokens));
    }
}

fn click_rows<'a>(
    parts: &mut Vec<Element<'a, PanelMsg>>,
    panel: &'a RenumberPanel,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) {
    parts.push(mini_head(
        &t!(i18n, ids::EDITORS_RENUMBER_NUMBERS),
        tokens,
        i18n,
    ));
    start_step_rows(parts, panel, tokens, i18n);
    parts.push(field_row(
        t!(i18n, ids::EDITORS_RENUMBER_PREFIX_SUFFIX),
        pair(
            input(
                t!(i18n, ids::EDITORS_RENUMBER_AFFIX_PLACEHOLDER),
                panel.prefix.clone(),
                |text| msg(RenumberMsg::PrefixEdited(text)),
            ),
            input(
                t!(i18n, ids::EDITORS_RENUMBER_AFFIX_PLACEHOLDER),
                panel.suffix.clone(),
                |text| msg(RenumberMsg::SuffixEdited(text)),
            ),
        ),
        tokens,
    ));
    parts.push(mini_head(
        &t!(i18n, ids::EDITORS_RENUMBER_PROGRESS),
        tokens,
        i18n,
    ));
    let next = panel.next.clone().unwrap_or_else(|| "-".to_string());
    parts.push(field_row(
        t!(i18n, ids::EDITORS_RENUMBER_NEXT),
        value_box(UserText::new(next.clone())),
        tokens,
    ));
    parts.push(note(
        t!(
            i18n,
            ids::EDITORS_RENUMBER_TICKED,
            "done" => panel.done_count,
            "total" => panel.pad_count
        ),
        tokens,
    ));
    if panel.next_is_taken {
        parts.push(banner(
            t!(
                i18n,
                ids::EDITORS_RENUMBER_NEXT_TAKEN,
                "number" => next.as_str()
            ),
            PillTone::Warn,
            tokens,
        ));
    }
    for hint in [
        ids::EDITORS_RENUMBER_CLICK_HINT,
        ids::EDITORS_RENUMBER_UNDO_HINT,
        ids::EDITORS_RENUMBER_ESC_HINT,
    ] {
        parts.push(note(t!(i18n, hint), tokens));
    }
    parts.push(buttons(vec![
        (
            t!(i18n, ids::EDITORS_RENUMBER_UNDO_LAST),
            (panel.done_count > 0).then(|| msg(RenumberMsg::LastClickUndone)),
        ),
        (
            t!(i18n, ids::EDITORS_RENUMBER_FINISH),
            Some(msg(RenumberMsg::Finished)),
        ),
    ]));
}

/// A segmented pair of choices, each a message of `pick`.
fn choice_pair<'a, V: Copy + PartialEq>(
    current: V,
    options: [(V, Localized); 2],
    pick: impl Fn(V) -> RenumberMsg,
) -> Element<'a, PanelMsg> {
    segmented(
        options
            .into_iter()
            .map(|(value, label)| Segment {
                label,
                active: current == value,
                msg: Some(msg(pick(value))),
            })
            .collect(),
    )
}

/// Choices one per line on the segmented frame, each with its full label
/// wrapping inside the field column, so a long label is never cut off.
fn choice_stack<'a, V: Copy + PartialEq>(
    current: V,
    options: Vec<(V, Localized)>,
    pick: impl Fn(V) -> RenumberMsg,
) -> Element<'a, PanelMsg> {
    let mut stack = Column::<Element<'a, PanelMsg>>::new().spacing(SP.xs);
    for (value, label) in options {
        let active = current == value;
        stack = stack.push(
            button(text(label).size(TS.caption).width(Length::Fill))
                .padding([SP.xs, SP.s])
                .width(Length::Fill)
                .on_press(msg(pick(value)))
                .style(move |theme: &Theme, status: button::Status| {
                    let hovered = matches!(status, button::Status::Hovered);
                    form_look::segment_cell(theme, active, hovered && !active)
                })
                .boxed(),
        );
    }
    container(stack)
        .padding(SP.xs)
        .width(Length::Fill)
        .style(form_look::segmented_frame)
        .boxed()
}

fn reenumerate_rows<'a>(
    parts: &mut Vec<Element<'a, PanelMsg>>,
    panel: &'a RenumberPanel,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) {
    parts.push(mini_head(
        &t!(i18n, ids::EDITORS_RENUMBER_ORDER),
        tokens,
        i18n,
    ));
    parts.push(field_row(
        t!(i18n, ids::EDITORS_RENUMBER_DIRECTION),
        choice_stack(
            panel.order,
            vec![
                (
                    EnumerateOrder::RowByRow,
                    t!(i18n, ids::EDITORS_RENUMBER_ORDER_ROW),
                ),
                (
                    EnumerateOrder::ColumnByColumn,
                    t!(i18n, ids::EDITORS_RENUMBER_ORDER_COLUMN),
                ),
                (
                    EnumerateOrder::CounterClockwise,
                    t!(i18n, ids::EDITORS_RENUMBER_ORDER_CCW),
                ),
                (
                    EnumerateOrder::DownThenUp,
                    t!(i18n, ids::EDITORS_RENUMBER_ORDER_DIP),
                ),
            ],
            RenumberMsg::OrderPicked,
        ),
        tokens,
    ));
    let corner = Column::<Element<'a, PanelMsg>>::new()
        .spacing(SP.xs)
        .push(choice_pair(
            panel.corner,
            [
                (
                    StartCorner::TopLeft,
                    t!(i18n, ids::EDITORS_RENUMBER_CORNER_TOP_LEFT),
                ),
                (
                    StartCorner::TopRight,
                    t!(i18n, ids::EDITORS_RENUMBER_CORNER_TOP_RIGHT),
                ),
            ],
            RenumberMsg::CornerPicked,
        ))
        .push(choice_pair(
            panel.corner,
            [
                (
                    StartCorner::BottomLeft,
                    t!(i18n, ids::EDITORS_RENUMBER_CORNER_BOTTOM_LEFT),
                ),
                (
                    StartCorner::BottomRight,
                    t!(i18n, ids::EDITORS_RENUMBER_CORNER_BOTTOM_RIGHT),
                ),
            ],
            RenumberMsg::CornerPicked,
        ));
    parts.push(field_row(
        t!(i18n, ids::EDITORS_RENUMBER_CORNER),
        corner.boxed(),
        tokens,
    ));
    start_step_rows(parts, panel, tokens, i18n);
    parts.push(
        container(check(
            t!(i18n, ids::EDITORS_RENUMBER_BGA_ROWS),
            panel.bga_rows,
            |on| msg(RenumberMsg::BgaRowsToggled(on)),
            tokens,
        ))
        .padding([SP.xs, SP.m])
        .boxed(),
    );
    if panel.bga_rows {
        parts.push(
            container(check(
                t!(i18n, ids::EDITORS_RENUMBER_SKIP_LETTERS),
                panel.skip_letters,
                |on| msg(RenumberMsg::SkipLettersToggled(on)),
                tokens,
            ))
            .padding([SP.xs, SP.m])
            .boxed(),
        );
    }
    parts.push(mini_head(
        &t!(i18n, ids::EDITORS_RENUMBER_BEFORE_AFTER),
        tokens,
        i18n,
    ));
    if panel.selected_count == 0 {
        parts.push(note(t!(i18n, ids::EDITORS_RENUMBER_SELECT_PADS), tokens));
    } else {
        parts.push(change_table(panel, tokens, i18n));
        if let Some(pins) = panel.pins_note {
            parts.push(note(pins_note_text(pins, i18n), tokens));
        }
        parts.extend(change_notes(panel, tokens, i18n));
    }
    parts.push(note(t!(i18n, ids::EDITORS_RENUMBER_ONE_UNDO_STEP), tokens));
    parts.push(buttons(vec![
        (
            t!(i18n, ids::EDITORS_RENUMBER_CANCEL),
            Some(msg(RenumberMsg::Cancelled)),
        ),
        (
            t!(i18n, ids::EDITORS_RENUMBER_APPLY),
            panel.preview.is_valid.then(|| msg(RenumberMsg::Applied)),
        ),
    ]));
}

/// Before, After and Mapped pin of the pads that change, as the mockup's list.
fn change_table<'a>(
    panel: &'a RenumberPanel,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, PanelMsg> {
    let ink = resolve(tokens).ink4;
    let cell = |content: Element<'a, PanelMsg>, portion: u16| {
        container(content)
            .width(Length::FillPortion(portion))
            .boxed()
    };
    let head = |id| cell(text(t!(i18n, id)).size(TS.caption).color(ink).boxed(), 1);
    let mut table = Column::<Element<'a, PanelMsg>>::new().spacing(SP.xs).push(
        Row::<Element<'a, PanelMsg>>::new()
            .push(head(ids::EDITORS_RENUMBER_COLUMN_BEFORE))
            .push(head(ids::EDITORS_RENUMBER_COLUMN_AFTER))
            .push(cell(
                text(t!(i18n, ids::EDITORS_RENUMBER_COLUMN_PIN))
                    .size(TS.caption)
                    .color(ink)
                    .boxed(),
                2,
            ))
            .boxed(),
    );
    for row in panel.preview.rows.iter().take(MAX_ROWS) {
        let pin = row.mapped_pin.clone().unwrap_or_else(|| "-".to_string());
        table = table.push(
            Row::<Element<'a, PanelMsg>>::new()
                .push(cell(
                    text(UserText::new(row.before.clone()))
                        .size(TS.caption)
                        .boxed(),
                    1,
                ))
                .push(cell(
                    text(UserText::new(row.after.clone()))
                        .size(TS.caption)
                        .boxed(),
                    1,
                ))
                .push(cell(text(UserText::new(pin)).size(TS.caption).boxed(), 2))
                .boxed(),
        );
    }
    let more = panel.preview.rows.len().saturating_sub(MAX_ROWS);
    if more > 0 {
        table = table.push(caption(
            t!(i18n, ids::EDITORS_RENUMBER_MORE, "count" => more),
            tokens,
        ));
    }
    container(table)
        .padding([SP.xs, SP.m])
        .width(Length::Fill)
        .boxed()
}

/// The line under the list that says why the Mapped pin column is empty.
fn pins_note_text(pins: PinsNote, i18n: &I18n) -> Localized {
    match pins {
        PinsNote::NoPart => t!(i18n, ids::EDITORS_RENUMBER_PINS_NO_PART),
        PinsNote::Ambiguous(count) => {
            t!(i18n, ids::EDITORS_RENUMBER_PINS_AMBIGUOUS, "count" => count)
        }
        PinsNote::ReadFailed => t!(i18n, ids::EDITORS_RENUMBER_PINS_READ_FAILED),
    }
}

/// What stays, what is left out, how many pins follow, and the duplicates.
fn change_notes<'a>(
    panel: &'a RenumberPanel,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Vec<Element<'a, PanelMsg>> {
    let preview = &panel.preview;
    let mut out = Vec::new();
    let mut kept = Vec::new();
    if preview.kept > 0 {
        kept.push(t!(i18n, ids::EDITORS_RENUMBER_KEEP_NOTE, "count" => preview.kept).into_string());
    }
    if let Some(first) = panel.left_out_numbers.first() {
        kept.push(
            t!(i18n, ids::EDITORS_RENUMBER_LEFT_OUT, "number" => first.as_str()).into_string(),
        );
    }
    if !kept.is_empty() {
        // The two catalog lines joined by a middle dot.
        out.push(note(UserText::new(kept.join(" \u{b7} ")), tokens));
    }
    if !preview.rows.is_empty() {
        out.push(banner(
            t!(
                i18n,
                ids::EDITORS_ROLE_PATTERN_SUPPRESSED_CHANGES,
                "count" => preview.rows.len()
            ),
            PillTone::Warn,
            tokens,
        ));
    }
    if !preview.duplicates.is_empty() {
        out.push(banner(
            t!(
                i18n,
                ids::EDITORS_RENUMBER_DUPLICATES,
                "numbers" => numbers_list(&preview.duplicates, i18n).as_str()
            ),
            PillTone::Err,
            tokens,
        ));
    }
    out
}

/// "1, 2, 3 and 4".
fn numbers_list(numbers: &[String], i18n: &I18n) -> String {
    match numbers {
        [] => String::new(),
        [only] => only.clone(),
        [head @ .., last] => t!(
            i18n,
            ids::EDITORS_RENUMBER_LIST_AND,
            "head" => head.join(", ").as_str(),
            "last" => last.as_str()
        )
        .into_string(),
    }
}

/// A row of small buttons; one with no message is drawn disabled.
fn buttons<'a>(items: Vec<(Localized, Option<PanelMsg>)>) -> Element<'a, PanelMsg> {
    let mut row = Row::<Element<'a, PanelMsg>>::new().spacing(SP.s);
    for (label, press) in items {
        row = row.push(
            button(text(label).size(TS.caption))
                .padding([SP.xs, SP.m])
                .on_press_maybe(press)
                .style(form_look::ghost_button)
                .boxed(),
        );
    }
    container(row)
        .padding([SP.m, SP.m])
        .width(Length::Fill)
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicates_read_as_one_sentence_list() {
        let en = I18n::en_us_ref();
        let list = |numbers: &[&str]| {
            let owned: Vec<String> = numbers.iter().map(|n| n.to_string()).collect();
            // The catalog wraps each placeable in isolation marks.
            numbers_list(&owned, en).replace(['\u{2068}', '\u{2069}'], "")
        };
        assert_eq!(list(&[]), "");
        assert_eq!(list(&["2"]), "2");
        assert_eq!(list(&["1", "2", "3", "4"]), "1, 2, 3 and 4");
    }
}
