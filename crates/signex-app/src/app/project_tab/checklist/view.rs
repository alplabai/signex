//! The Design Checklist tab's view (mockup row 206). Pure: the project and
//! the tab's state in, widgets out. Started, it is the bar (`bar`), the
//! progress per stage, then the items grouped by stage, with the selected
//! item's pane at the right (`detail`). Empty, it offers the templates
//! (`empty`); unreadable, it says so and offers nothing.

use iced::widget::{Column, Row, Space, column, container, mouse_area, row};
use iced::{Alignment, Color, Element, Length, Widget as _};
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_types::check::CheckReport;
use signex_types::project::{
    ChecklistItem, ChecklistLink, ChecklistStage, DesignChecklist, ItemState, LinkResult,
    ProjectData, StateCounts,
};
use signex_types::theme::ThemeTokens;
use signex_widgets::{FitRow, text};

use super::super::look::{ButtonKind, Glyph, pill, text_button, text_button_inked, ui_font};
use super::super::table::{SP, TS, note, page_scroller, problem};
use super::columns::{
    CARD_MIN, Columns, OWNER_W, STATE_W, UPDATED_W, cards_per_line, columns, table_width,
};
use super::words::{
    link_words, notice_words, problem_words, result_words, stage_words, state_words,
};
use super::{ChecklistMsg, ChecklistTabState, message};
use crate::app::Message;
use crate::app::core::checks::checklist_runs::{ChecklistRun, ChecklistRuns};
use crate::app::state::queries::project_reads::LinkChoice;
use crate::app::state::{LoadedProject, ProjectId};
use crate::kit::{surface, tab_faces};
use crate::styles::tokens::{muted_text, resolve};
use crate::styles::{HAIRLINE, PillTone, Radii, ti};

/// Height of a progress bar (6 px).
const BAR_H: f32 = TS.body / 2.0;
/// Width of a stage heading's bar (120 px).
const GROUP_BAR_W: f32 = TS.body * 10.0;

/// What every part of the view reads.
pub(super) struct Ctx<'s> {
    pub(super) project_id: ProjectId,
    pub(super) data: &'s ProjectData,
    pub(super) state: Option<&'s ChecklistTabState>,
    /// A run of the linked checks is under way.
    pub(super) running: bool,
    last_run: Option<&'s ChecklistRun>,
    pub(super) report: Option<&'s CheckReport>,
    /// Who Mine is: the user's name, empty until it is known.
    pub(super) me: &'s str,
    /// The link picker's rows, while it is open.
    pub(super) choices: &'s [LinkChoice],
    pub(super) i18n: &'s I18n,
    pub(super) tokens: &'s ThemeTokens,
}

impl<'s> Ctx<'s> {
    pub(super) fn send(&self, msg: ChecklistMsg) -> Message {
        message(self.project_id, msg)
    }

    /// What item `item`'s link says now; `None` without a link.
    pub(super) fn result_of(&self, item: &ChecklistItem) -> Option<LinkResult> {
        item.link
            .as_ref()
            .map(|link| link.result(self.data, self.report))
    }

    /// Why item `item`'s link is incomplete: the last run's gaps about it,
    /// in order, as written (#3937); none for any other result.
    pub(super) fn gaps_of(&self, item: &ChecklistItem) -> Vec<&'s str> {
        match (&item.link, self.report) {
            (Some(link), Some(report)) if self.result_of(item) == Some(LinkResult::Incomplete) => {
                link.gaps(report)
            }
            _ => Vec::new(),
        }
    }

    /// The first of [`Self::gaps_of`].
    pub(super) fn gap_of(&self, item: &ChecklistItem) -> Option<&'s str> {
        self.gaps_of(item).into_iter().next()
    }

    /// How many of the last run's cautions the row counts for item `item`'s
    /// link: none unless it passes or is incomplete.
    pub(super) fn cautions_of(&self, item: &ChecklistItem) -> usize {
        match (item.link.as_ref(), self.report, self.result_of(item)) {
            (Some(link), Some(report), Some(result)) => link.warning_count(result, report),
            _ => 0,
        }
    }
}

/// What [`view`] shows beside the project and the tab's state.
pub(super) struct Seen<'s> {
    pub(super) runs: &'s ChecklistRuns,
    pub(super) me: &'s str,
    pub(super) choices: &'s [LinkChoice],
    pub(super) i18n: &'s I18n,
    pub(super) tokens: &'s ThemeTokens,
    /// The tab body's width, which the table fits (#3939).
    pub(super) width: f32,
}

pub(super) fn view<'a>(
    project: &LoadedProject,
    state: Option<&ChecklistTabState>,
    seen: &Seen,
) -> Element<'a, Message> {
    let ctx = Ctx {
        project_id: project.id,
        data: &project.data,
        state,
        running: seen.runs.is_running(project.id),
        last_run: seen.runs.last(project.id),
        report: seen.runs.report(project.id),
        me: seen.me,
        choices: seen.choices,
        i18n: seen.i18n,
        tokens: seen.tokens,
    };
    match project.data.design_checklist() {
        Err(_) => padded(
            problem(t!(seen.i18n, ids::CHECKLIST_UNREADABLE), seen.tokens),
            seen.tokens,
        ),
        Ok(None) => padded(super::empty::empty(&ctx), seen.tokens),
        Ok(Some(checklist)) => started(&ctx, &checklist, seen.width),
    }
}

/// `content` padded and scrolling like a Project tab page.
pub(super) fn padded<'a>(
    content: Element<'a, Message>,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let inner = container(content)
        .width(Length::Fill)
        .padding(tab_faces::tab_page_pad());
    page_scroller(inner.boxed(), tokens)
}

/// What the last action that was not an edit came to, when it said so.
pub(super) fn notice_line<'a>(ctx: &Ctx) -> Option<Element<'a, Message>> {
    let notice = ctx.state?.notice.as_ref()?;
    let (words, failed) = notice_words(notice, ctx.i18n);
    Some(if failed {
        problem(words, ctx.tokens)
    } else {
        note(words, ctx.tokens)
    })
}

/// A started checklist: the list column, and the selected item's pane. The
/// table fits the list's share of the tab body `width` (#3939).
fn started<'a>(ctx: &Ctx, checklist: &DesignChecklist, width: f32) -> Element<'a, Message> {
    let selected = ctx
        .state
        .and_then(|state| state.selected.as_deref())
        .and_then(|id| checklist.item(id));
    let table_w = table_width(width, selected.map(|_| super::detail::PANE_W));
    let mut list: Column<Element<'a, Message>> = Column::new()
        .spacing(SP.l)
        .push(super::bar::bar(ctx, checklist))
        .push(stage_cards(ctx, checklist, cards_per_line(table_w)));
    if let Some(reason) = run_failed(ctx) {
        list = list.push(problem(reason, ctx.tokens));
    }
    if let Some(line) = notice_line(ctx) {
        list = list.push(line);
    }
    if selected.is_none()
        && let Some(refused) = ctx.state.and_then(|state| state.problem.as_ref())
    {
        list = list.push(problem(problem_words(refused, ctx.i18n), ctx.tokens));
    }
    list = list.push(table(ctx, checklist, columns(table_w)));
    let list = padded(list.boxed(), ctx.tokens);
    match selected {
        Some(item) => row![list, super::detail::pane(ctx, item)]
            .height(Length::Fill)
            .boxed(),
        None => list,
    }
}

/// Why the last run did not finish, when it did not.
fn run_failed(ctx: &Ctx) -> Option<Localized> {
    let reason = ctx.last_run?.report.as_ref().err()?;
    Some(t!(ctx.i18n, ids::CHECKLIST_RUN_FAILED, "reason" => reason.as_str()))
}

/// One card per stage and the release total: closed of all, the bar, and
/// the counts. Sharing the width, at most `per_line` to a line; short of
/// [`CARD_MIN`] each, they fold onto more lines (`FitRow`, #3939).
fn stage_cards<'a>(
    ctx: &Ctx,
    checklist: &DesignChecklist,
    per_line: usize,
) -> Element<'a, Message> {
    let mut cards: Vec<Element<'a, Message>> = ChecklistStage::ALL
        .into_iter()
        .map(|stage| {
            let counts = checklist.counts(Some(stage));
            stage_card(ctx, t!(ctx.i18n, stage_words(stage)), counts)
        })
        .collect();
    let release = t!(ctx.i18n, ids::CHECKLIST_STAGE_RELEASE);
    cards.push(stage_card(ctx, release, checklist.counts(None)));
    FitRow::new(cards)
        .spacing(SP.m)
        .fill(true)
        .cell_floor(CARD_MIN)
        .max_columns(per_line)
        .into()
}

fn stage_card<'a>(ctx: &Ctx, name: Localized, counts: StateCounts) -> Element<'a, Message> {
    let (i18n, tokens) = (ctx.i18n, ctx.tokens);
    let progress = t!(
        i18n,
        ids::CHECKLIST_STAGE_PROGRESS,
        "closed" => counts.closed(),
        "total" => counts.total()
    );
    let detail = t!(
        i18n,
        ids::CHECKLIST_STAGE_COUNTS,
        "done" => counts.done,
        "waived" => counts.waived,
        "open" => counts.open
    );
    let head = row![
        text(name)
            .size(TS.body)
            .font(ui_font(iced::font::Weight::Semibold))
            .color(ti(tokens.text)),
        Space::new().width(Length::Fill),
        text(progress)
            .size(TS.caption)
            .color(ti(tokens.text_secondary)),
    ]
    .align_y(Alignment::Center);
    let body = column![head, progress_bar(counts, tokens), note(detail, tokens)].spacing(SP.s);
    let (fill, line) = (ti(tokens.panel_bg), ti(tokens.border));
    container(body)
        .width(Length::FillPortion(1))
        .padding([SP.m, SP.l])
        .style(surface::framed(Some(fill), line, Radii::GRAPHITE.card))
        .boxed()
}

/// Done solid, waived light, open the track: a waived item counts as closed
/// and stays visible.
fn progress_bar<'a>(counts: StateCounts, tokens: &ThemeTokens) -> Element<'a, Message> {
    let r = resolve(tokens);
    let parts = [
        (counts.done, ti(tokens.success)),
        (counts.waived, r.ok_soft),
        (counts.open, r.sunken),
    ];
    let mut line: Row<Element<'a, Message>> = Row::new().width(Length::Fill);
    if counts.total() == 0 {
        line = line.push(segment(1, r.sunken));
    }
    for (count, color) in parts.into_iter().filter(|(count, _)| *count > 0) {
        line = line.push(segment(count, color));
    }
    container(line)
        .width(Length::Fill)
        .height(Length::Fixed(BAR_H))
        .boxed()
}

fn segment<'a>(count: usize, color: Color) -> Element<'a, Message> {
    let portion = u16::try_from(count).unwrap_or(u16::MAX);
    container(Space::new().width(Length::Fill).height(Length::Fill))
        .width(Length::FillPortion(portion))
        .height(Length::Fill)
        .style(surface::fill(Some(color)))
        .boxed()
}

/// Does `item` pass the filter chip and the filter text?
pub(super) fn shown(ctx: &Ctx, item: &ChecklistItem) -> bool {
    let Some(state) = ctx.state else {
        return true;
    };
    if !state.filter.shows(item, ctx.me) {
        return false;
    }
    let needle = state.search.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    let link = item.link.as_ref().map(ChecklistLink::to_text);
    [Some(&item.title), item.owner.as_ref(), link.as_ref()]
        .into_iter()
        .flatten()
        .any(|hay| hay.to_lowercase().contains(&needle))
}

/// A column heading.
fn heading<'a>(words: Localized, tokens: &ThemeTokens) -> Element<'a, Message> {
    text(words)
        .size(TS.caption)
        .color(resolve(tokens).ink3)
        .boxed()
}

/// The items grouped by stage under a heading row, in the columns `cols`
/// keeps; a stage with no item shown is left out.
fn table<'a>(ctx: &Ctx, checklist: &DesignChecklist, cols: Columns) -> Element<'a, Message> {
    let (i18n, tokens) = (ctx.i18n, ctx.tokens);
    let head = cells(
        cols,
        heading(t!(i18n, ids::CHECKLIST_COLUMN_STATE), tokens),
        heading(t!(i18n, ids::CHECKLIST_COLUMN_ITEM), tokens),
        heading(t!(i18n, ids::CHECKLIST_COLUMN_OWNER), tokens),
        heading(t!(i18n, ids::CHECKLIST_COLUMN_LINK), tokens),
        heading(t!(i18n, ids::CHECKLIST_COLUMN_UPDATED), tokens),
    );
    let mut rows: Column<Element<'a, Message>> = Column::new().push(head);
    let mut any = false;
    for stage in ChecklistStage::ALL {
        let items: Vec<&ChecklistItem> = checklist
            .items
            .iter()
            .filter(|item| item.stage == stage && shown(ctx, item))
            .collect();
        if items.is_empty() {
            continue;
        }
        any = true;
        rows = rows.push(group_head(ctx, stage, checklist.counts(Some(stage))));
        for item in items {
            rows = rows.push(item_row(ctx, item, cols));
        }
    }
    if !any {
        let none = container(note(t!(i18n, ids::CHECKLIST_NO_MATCH), tokens)).padding([SP.m, SP.l]);
        rows = rows.push(none.boxed());
    }
    let line = ti(tokens.border);
    container(rows)
        .width(Length::Fill)
        .style(surface::framed(None, line, Radii::GRAPHITE.card))
        .boxed()
}

/// One row's cells at the column widths: Owner and Updated only while
/// `cols` keeps them.
fn cells<'a>(
    cols: Columns,
    state: Element<'a, Message>,
    item: Element<'a, Message>,
    owner: Element<'a, Message>,
    link: Element<'a, Message>,
    updated: Element<'a, Message>,
) -> Element<'a, Message> {
    let mut line: Row<Element<'a, Message>> = Row::new()
        .push(container(state).width(Length::Fixed(STATE_W)).boxed())
        .push(container(item).width(Length::Fill).boxed());
    if cols.owner {
        line = line.push(container(owner).width(Length::Fixed(OWNER_W)).boxed());
    }
    line = line.push(container(link).width(Length::Fixed(cols.link)).boxed());
    if cols.updated {
        line = line.push(container(updated).width(Length::Fixed(UPDATED_W)).boxed());
    }
    line.spacing(SP.m)
        .align_y(Alignment::Center)
        .padding([SP.s, SP.l])
        .boxed()
}

/// A stage's heading row: its name, the bar and closed of all.
fn group_head<'a>(ctx: &Ctx, stage: ChecklistStage, counts: StateCounts) -> Element<'a, Message> {
    let tokens = ctx.tokens;
    let progress = t!(
        ctx.i18n,
        ids::CHECKLIST_STAGE_PROGRESS,
        "closed" => counts.closed(),
        "total" => counts.total()
    );
    let line = row![
        text(t!(ctx.i18n, stage_words(stage)))
            .size(TS.body)
            .font(ui_font(iced::font::Weight::Semibold))
            .color(ti(tokens.text)),
        container(progress_bar(counts, tokens)).width(Length::Fixed(GROUP_BAR_W)),
        text(progress)
            .size(TS.caption)
            .color(ti(tokens.text_secondary)),
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center);
    let fill = resolve(tokens).sunken;
    container(line)
        .width(Length::Fill)
        .padding([SP.s, SP.l])
        .style(surface::fill(Some(fill)))
        .boxed()
}

/// The tone of an item state's pill.
pub(super) fn state_tone(state: ItemState) -> PillTone {
    match state {
        ItemState::Open => PillTone::Neutral,
        ItemState::Done => PillTone::Ok,
        ItemState::Waived => PillTone::Info,
    }
}

/// The tone of a link result's pill.
pub(super) fn result_tone(result: LinkResult) -> PillTone {
    match result {
        LinkResult::Passes => PillTone::Ok,
        LinkResult::Fails(_) => PillTone::Err,
        LinkResult::Incomplete | LinkResult::NotRun | LinkResult::NoCheck => PillTone::Neutral,
    }
}

/// The link's words and what it says: a linked check that passes on an open
/// item says so and offers Mark done, which the owner presses; any other
/// result (an incomplete one too) is a pill. A design object's words
/// cross-probe when clicked. On the selected row the words take the
/// `selected` inks, so they read on either look's fill (#3245). In a
/// narrowed column (`wraps`) the parts take more lines (#3939).
fn link_cell<'a>(
    ctx: &Ctx,
    item: &ChecklistItem,
    is_selected: bool,
    wraps: bool,
) -> Element<'a, Message> {
    let (i18n, tokens) = (ctx.i18n, ctx.tokens);
    let r = resolve(tokens);
    let (link_ink, quiet_ink) = if is_selected {
        (Some(r.selected_ink), r.selected_ink_muted)
    } else {
        (None, ti(tokens.text_secondary))
    };
    let words = link_words(item.link.as_ref(), i18n);
    let words = match &item.link {
        Some(ChecklistLink::Object { .. }) => {
            let probe = ctx.send(ChecklistMsg::LinkOpenPressed {
                item: item.id.clone(),
            });
            text_button_inked(
                None,
                words,
                Some(probe),
                ButtonKind::Ghost,
                tokens,
                link_ink,
            )
        }
        _ => text(words).size(TS.body).color(quiet_ink).boxed(),
    };
    let mut link: Row<Element<'a, Message>> = Row::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(words);
    match ctx.result_of(item) {
        Some(LinkResult::Passes) if item.state == ItemState::Open => {
            let done = ChecklistMsg::StatePicked {
                item: item.id.clone(),
                state: ItemState::Done,
            };
            link = link
                .push(pill(
                    t!(i18n, ids::CHECKLIST_CHECK_PASSES),
                    PillTone::Ok,
                    Some(Glyph::Check),
                    tokens,
                ))
                .push(text_button(
                    None,
                    t!(i18n, ids::CHECKLIST_MARK_DONE),
                    Some(ctx.send(done)),
                    ButtonKind::Small,
                    tokens,
                ));
        }
        Some(result) => {
            if let Some(words) = result_words(result, i18n) {
                link = link.push(pill(words, result_tone(result), None, tokens));
            }
        }
        None => {}
    }
    if wraps {
        link.wrap().vertical_spacing(SP.xs).boxed()
    } else {
        link.boxed()
    }
}

/// The notes of `item`'s link under its title (#3937), in the row's `muted`
/// ink: why an incomplete check did not pass, on one line cut at the
/// column's edge like the tables' cells (the link card in the item pane
/// shows it whole), then how many warnings of the last run are about it.
fn link_notes<'a>(ctx: &Ctx, item: &ChecklistItem, muted: Color) -> Vec<Element<'a, Message>> {
    let i18n = ctx.i18n;
    let mut notes = Vec::new();
    if let Some(reason) = ctx.gap_of(item) {
        let words = t!(i18n, ids::CHECKLIST_INCOMPLETE_BECAUSE, "reason" => reason);
        let cut = text(words)
            .size(TS.caption)
            .color(muted)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End);
        notes.push(cut.boxed());
    }
    let count = ctx.cautions_of(item);
    if count > 0 {
        let words = t!(i18n, ids::CHECKLIST_CHECK_WARNINGS, "count" => count);
        notes.push(text(words).size(TS.caption).color(muted).boxed());
    }
    notes
}

/// One item: its state, title (and why it was waived, then its link's
/// notes), owner, link with the link's result, and the day of its last
/// edit, in the columns `cols` keeps. A click selects it.
fn item_row<'a>(ctx: &Ctx, item: &ChecklistItem, cols: Columns) -> Element<'a, Message> {
    let (i18n, tokens) = (ctx.i18n, ctx.tokens);
    let state = pill(
        t!(i18n, state_words(item.state)),
        state_tone(item.state),
        None,
        tokens,
    );
    let is_selected = ctx
        .state
        .and_then(|state| state.selected.as_deref())
        .is_some_and(|id| id == item.id);
    // The selected row is a selected row (#3245): the `selected` fill, its
    // ink on the title and its muted ink on the secondary text.
    let r = resolve(tokens);
    let (ink, secondary, muted) = if is_selected {
        (r.selected_ink, r.selected_ink_muted, r.selected_ink_muted)
    } else {
        (
            ti(tokens.text),
            ti(tokens.text_secondary),
            muted_text(tokens),
        )
    };
    let mut title: Column<Element<'a, Message>> = Column::new().spacing(SP.xs).push(
        text(UserText::new(item.title.clone()))
            .size(TS.body)
            .color(ink)
            .boxed(),
    );
    if let Some(reason) = item
        .reason
        .as_deref()
        .filter(|_| item.state == ItemState::Waived)
    {
        let words = t!(i18n, ids::CHECKLIST_WAIVED_BECAUSE, "reason" => reason);
        title = title.push(note(words, tokens));
    }
    for line in link_notes(ctx, item, muted) {
        title = title.push(line);
    }
    let owner = text(UserText::new(item.owner.clone().unwrap_or_default()))
        .size(TS.body)
        .color(secondary)
        .boxed();
    let updated = text(UserText::new(item.updated.clone().unwrap_or_default()))
        .size(TS.caption)
        .color(muted)
        .boxed();
    let link = link_cell(ctx, item, is_selected, cols.is_link_narrow());
    let line = cells(cols, state, title.boxed(), owner, link, updated);
    let (fill, rule) = (r.selected, r.line_soft);
    let framed = container(line)
        .width(Length::Fill)
        .style(tab_faces::rule_above(
            is_selected.then_some(fill),
            HAIRLINE,
            rule,
        ));
    mouse_area(framed)
        .on_press(ctx.send(ChecklistMsg::ItemSelected(item.id.clone())))
        .boxed()
}
