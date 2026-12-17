//! The timeline in the notebook's margin lane (mockup row 199, decided as
//! drawn): the target's tabs (net, part, pin), the chart of its readings
//! against the limit and the computed value, the list newest first with
//! revision, board, conditions and operator, and the counts with export
//! CSV. Opened from a reference card, a notebook badge or Properties ▸
//! Design notes, which the Notebook tab routes here.

use iced::widget::{Column, Row, canvas, column, container, pick_list, row};
use iced::{Alignment, Element, Length, Padding, Widget as _};
use signex_i18n::{I18n, UserText, ids, t};
use signex_notebook::measurement::{Timeline, TimelineEntry, Verdict, quantity_text};
use signex_notebook::si;
use signex_notebook::{IsoDate, Reference};
use signex_types::theme::ThemeTokens;
use signex_widgets::dropdown_style::GraphiteDropdown as _;
use signex_widgets::{button, text};

use super::chart::{ChartInk, TimelineChart, layout, limit_line};
use super::{GAP, PAD, TS, target_label};
use crate::kit::surface;
use crate::styles::{DialogButtonKind, dialog_button, ghost_button, ti, tokens::resolve};

/// The gap in the header between the title and the quantity pick.
const HEADING_GAP: f32 = GAP * 1.5;
/// The gap between a pair that sits side by side (a count and its export, a
/// row's text and its value).
const PAIR_GAP: f32 = GAP * 2.0;
/// The gap between the chart's captions.
const CAPTION_GAP: f32 = GAP * 3.0;
/// The gap between the lines of an entry.
const LINE_GAP: f32 = GAP / 2.0;

/// The chart's height with its dates, from the type scale.
pub(crate) const CHART_HEIGHT: f32 = TS.body * 116.0 / 12.0;

/// What the timeline shows and where it is drawn.
pub(crate) struct TimelineView<'a> {
    pub(crate) timeline: &'a Timeline,
    /// The tabs: the net, part and pin the timeline was opened for.
    pub(crate) targets: &'a [Reference],
    /// Every quantity measured on the target; with more than one the
    /// header offers them in a pick list (#3390).
    pub(crate) quantities: &'a [String],
    pub(crate) tokens: &'a ThemeTokens,
    pub(crate) i18n: &'a I18n,
}

/// What the timeline's controls publish.
pub(crate) struct TimelineActions<M> {
    /// A tab was picked.
    pub(crate) target_picked: fn(Reference) -> M,
    /// A quantity was picked in the header.
    pub(crate) quantity_picked: fn(String) -> M,
    /// A reading was clicked: its file and line, to show its source.
    pub(crate) reading_clicked: fn(String, u32) -> M,
    /// Export CSV was pressed.
    pub(crate) export_pressed: M,
}

/// The timeline panel.
pub(crate) fn timeline_panel<'a, M: Clone + 'a>(
    view: TimelineView<'a>,
    actions: TimelineActions<M>,
) -> Element<'a, M> {
    let TimelineView {
        timeline,
        targets,
        quantities,
        tokens,
        i18n,
    } = view;
    let r = resolve(tokens);
    let ink = ti(tokens.text);
    let several = quantities.len() > 1;
    let mut title = vec![timeline.reference.name()];
    if !several && !timeline.quantity.is_empty() {
        title.push(timeline.quantity.clone());
    }
    let mut heading = row![
        text(t!(i18n, ids::NOTEBOOK_TIMELINE_TITLE))
            .size(TS.body)
            .color(ink),
        text(UserText::new(title.join(" · ")))
            .size(TS.body)
            .color(r.ink3),
    ]
    .spacing(HEADING_GAP)
    .align_y(Alignment::Center);
    if several {
        heading = heading.push(quantity_pick(
            timeline,
            quantities,
            i18n,
            actions.quantity_picked,
        ));
    }
    let tabs = Row::with_children(targets.iter().map(|target| {
        let active = target == &timeline.reference;
        let kind = if active {
            DialogButtonKind::Primary
        } else {
            DialogButtonKind::Secondary
        };
        let picked = (actions.target_picked)(target.clone());
        dialog_button(target_label(i18n, target), kind, Some(picked), tokens)
    }))
    .spacing(GAP);
    let mut body = Column::<Element<'a, M>>::new()
        .push(heading.boxed())
        .push(tabs.boxed())
        .spacing(PAD);
    body = body.push(chart_block(timeline, tokens, i18n));
    if timeline.entries.is_empty() {
        let name = timeline.reference.name();
        body = body.push(
            text(t!(i18n, ids::NOTEBOOK_TIMELINE_EMPTY, "name" => name))
                .size(TS.caption)
                .color(r.ink3)
                .boxed(),
        );
    }
    for entry in &timeline.entries {
        body = body.push(entry_row(
            entry,
            timeline,
            tokens,
            i18n,
            actions.reading_clicked,
        ));
    }
    let summary = t!(
        i18n, ids::NOTEBOOK_TIMELINE_SUMMARY,
        "readings" => timeline.readings,
        "fails" => timeline.fails,
        "stale" => timeline.stale
    );
    let export = button(
        text(t!(i18n, ids::NOTEBOOK_TIMELINE_EXPORT))
            .size(TS.caption)
            .color(r.accent_text),
    )
    .padding(Padding::ZERO)
    .style(ghost_button(tokens))
    .on_press(actions.export_pressed);
    body = body.push(
        row![text(summary).size(TS.caption).color(r.ink3), export]
            .spacing(PAIR_GAP)
            .align_y(Alignment::Center)
            .boxed(),
    );
    let fill = r.raised;
    let line = r.line_soft;
    container(body)
        .padding(PAD)
        .width(Length::Fill)
        .style(surface::framed(Some(fill), line, 0.0))
        .boxed()
}

/// The header's pick list of the target's quantities, on the one shown.
fn quantity_pick<'a, M: Clone + 'a>(
    timeline: &'a Timeline,
    quantities: &'a [String],
    i18n: &'a I18n,
    picked: fn(String) -> M,
) -> Element<'a, M> {
    let label = move |quantity: &String| {
        if quantity.is_empty() {
            t!(i18n, ids::NOTEBOOK_TIMELINE_QUANTITY_UNNAMED).into_string()
        } else {
            quantity.clone()
        }
    };
    pick_list(Some(timeline.quantity.clone()), quantities.to_vec(), label)
        .on_select(picked)
        .graphite()
        .text_size(TS.caption)
        .ellipsis(iced::widget::text::Ellipsis::End)
        .boxed()
}

/// The chart with its limit caption above it; the computed value is
/// labelled on its line inside the chart (2026-12-17 ruling). Nothing
/// while no dated reading has a value.
fn chart_block<'a, M: Clone + 'a>(
    timeline: &'a Timeline,
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
) -> Element<'a, M> {
    let Some(chart) = timeline_chart(timeline, tokens, i18n) else {
        return Column::<Element<'a, M>>::new().boxed();
    };
    let mut captions = Row::new().spacing(CAPTION_GAP);
    if let Some(limit) = timeline.limit {
        let value = quantity_text(&si::number(limit_line(limit), 3), &timeline.unit);
        captions = captions.push(
            text(t!(i18n, ids::NOTEBOOK_TIMELINE_LIMIT, "value" => value))
                .size(TS.caption)
                .color(ti(tokens.error)),
        );
    }
    column![
        captions,
        canvas(chart)
            .width(Length::Fill)
            .height(Length::Fixed(CHART_HEIGHT)),
    ]
    .spacing(GAP)
    .boxed()
}

/// The chart of `timeline` as drawn: its layout, inks, dates and the
/// computed line's label; `None` while no dated reading has a value.
pub(crate) fn timeline_chart(
    timeline: &Timeline,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Option<TimelineChart> {
    let r = resolve(tokens);
    let laid = layout(timeline)?;
    let ink = ChartInk {
        line: r.ink3,
        point: ti(tokens.accent),
        fail: ti(tokens.error),
        stale: ti(tokens.warning),
        limit: ti(tokens.error),
        computed: r.info,
        axis: r.ink3,
        grid: r.line_strong,
        label: r.ink3,
    };
    let dates = laid
        .dates
        .iter()
        .map(|(x, date)| (*x, date_text(i18n, *date)))
        .collect();
    let computed_label = timeline.computed.map(|computed| {
        let value = si::number(computed, 3);
        t!(i18n, ids::NOTEBOOK_TIMELINE_COMPUTED, "value" => value).into_string()
    });
    Some(TimelineChart {
        layout: laid,
        ink,
        dates,
        computed_label,
    })
}

/// A date on the time axis: `Oct 2`.
pub(crate) fn date_text(i18n: &I18n, date: IsoDate) -> String {
    t!(
        i18n, ids::NOTEBOOK_TIMELINE_DATE,
        "month" => u32::from(date.month()),
        "day" => u32::from(date.day())
    )
    .into_string()
}

/// One reading: id, revision and board; conditions and operator; a fail
/// or stale note; the value. A click shows its source.
fn entry_row<'a, M: Clone + 'a>(
    entry: &'a TimelineEntry,
    timeline: &'a Timeline,
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
    clicked: fn(String, u32) -> M,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let mut head = Vec::new();
    if let Some(id) = &entry.id {
        head.push(id.to_string());
        if entry.in_block {
            head.push(t!(i18n, ids::NOTEBOOK_TIMELINE_ROW, "row" => entry.row).into_string());
        }
    }
    if !entry.rev.is_empty() {
        head.push(t!(i18n, ids::NOTEBOOK_TIMELINE_REV, "rev" => entry.rev.as_str()).into_string());
    }
    if !entry.board.is_empty() {
        let board = entry.board.as_str();
        head.push(t!(i18n, ids::NOTEBOOK_TIMELINE_BOARD, "board" => board).into_string());
    }
    let mut lines = Column::new().spacing(LINE_GAP).width(Length::Fill).push(
        text(UserText::new(head.join(" · ")))
            .size(TS.caption)
            .color(ti(tokens.text)),
    );
    let detail: Vec<&str> = [entry.conditions.as_str(), entry.operator.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    if !detail.is_empty() {
        lines = lines.push(
            text(UserText::new(detail.join(" · ")))
                .size(TS.caption)
                .color(r.ink3),
        );
    }
    let (note, note_ink) = match (entry.verdict, entry.changes.first()) {
        (Some(Verdict::Fail), _) => {
            let limit = timeline
                .limit
                .map(|l| quantity_text(&si::number(limit_line(l), 3), &timeline.unit))
                .unwrap_or_default();
            let note = t!(i18n, ids::NOTEBOOK_TIMELINE_FAIL, "limit" => limit);
            (Some(note), ti(tokens.error))
        }
        (_, Some(change)) => {
            let note = t!(
                i18n, ids::NOTEBOOK_TIMELINE_STALE,
                "part" => change.part.as_str(),
                "was" => change.was.as_str()
            );
            (Some(note), ti(tokens.warning))
        }
        _ => (None, r.ink3),
    };
    if let Some(note) = note {
        lines = lines.push(text(note).size(TS.caption).color(note_ink));
    }
    let value_ink = match (entry.verdict, entry.is_stale()) {
        (Some(Verdict::Fail), _) => ti(tokens.error),
        (_, true) => ti(tokens.warning),
        _ => ti(tokens.text),
    };
    let value = quantity_text(&entry.value_text, &entry.unit);
    let content = row![
        lines,
        text(UserText::new(value)).size(TS.caption).color(value_ink),
    ]
    .spacing(PAIR_GAP)
    .align_y(Alignment::Start);
    button(content)
        .padding(GAP)
        .width(Length::Fill)
        .style(ghost_button(tokens))
        .on_press(clicked(entry.file.clone(), entry.line))
        .boxed()
}
