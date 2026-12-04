//! The To-Do panel (#3505, mockup row 225): the add field with its link
//! button, the Open and Done groups with their counts, a row per task (its
//! checkbox, its text, which a press opens for editing, its link and, on
//! hover, Delete), and the foot with the counts and where the list is kept.
//! With no task it shows the dashed empty card; with no project, the card
//! that says to open one. A pure view over [`TodoView`], which
//! `app/todo_panel/` builds in `update`.

use iced::widget::tooltip::Position;
use iced::widget::{Column, Space, column, container, mouse_area, row};
use iced::{Alignment, Element, Length, Padding, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_widgets::{button, checkbox, text};

use super::{PanelContext, PanelMsg};
use crate::app::todo_panel::{
    TODO_EDIT_INPUT_ID, TodoGroup, TodoLink, TodoMsg, TodoRow, TodoStatus, TodoView,
};
use crate::kit::entry_field::{EntryField, entry_field};
use crate::kit::{list_row::list_row, pane_scroll::pane_scroll, tooltip::tooltip};
use crate::styles::tokens::resolve;
use crate::styles::{ChromeMetrics, Spacing, TypeScale, ghost_button, ti, tinted_glyph};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
const METRICS: ChromeMetrics = ChromeMetrics::DEFAULT;
/// The mockup's 8 px side padding and 6 px gap in a row at the 12 px body.
const PAD: f32 = TS.body * 8.0 / 12.0;
const GAP: f32 = TS.body * 6.0 / 12.0;
/// [`PAD`] on the left and right only.
const SIDE_PAD: Padding = Padding {
    left: PAD,
    right: PAD,
    ..Padding::ZERO
};

/// The empty card's glyph: the planned To-Do card's check.
const CHECK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="2.5" y="2.5" width="11" height="11" rx="2.5" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M5.2 8.2l1.9 1.9 3.7-4" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const PLUS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M8 3v10M3 8h10" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>"#;
const FLAG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M4 14V2.5M4 3h7.5l-1.6 2.6 1.6 2.6H4" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const TRASH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const SHEET: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M4 2h5.5L12 4.5V14H4z M9.5 2v2.5H12" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/></svg>"#;
const CHIP: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect x="4.5" y="4.5" width="7" height="7" rx="1" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M6.5 2.5v2M9.5 2.5v2M6.5 11.5v2M9.5 11.5v2M2.5 6.5h2M2.5 9.5h2M11.5 6.5h2M11.5 9.5h2" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/></svg>"#;
const WARN: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M8 2.5l6 10.5H2z" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/><path d="M8 6.5v3M8 11.2v.1" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>"#;
const CHEVRON_OPEN: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M4.5 6.5L8 10l3.5-3.5" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const CHEVRON_FOLDED: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M6.5 4.5L10 8l-3.5 3.5" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;

fn msg(message: TodoMsg) -> PanelMsg {
    PanelMsg::Todo(message)
}

/// The panel.
pub(crate) fn view(ctx: &PanelContext) -> Element<'_, PanelMsg> {
    let view = &*ctx.todo;
    let tokens = &ctx.tokens;
    let card = |title, body| {
        container(super::empty_state::dashed_card(tokens, CHECK, title, body))
            .padding(Padding {
                top: PAD,
                ..Padding::ZERO
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed()
    };
    let body: Element<'_, PanelMsg> = match view.status {
        TodoStatus::NoProject => {
            return card(
                t!(ctx.i18n, ids::PANELS_TODO_NO_PROJECT_TITLE),
                t!(ctx.i18n, ids::PANELS_TODO_NO_PROJECT_BODY),
            );
        }
        TodoStatus::Unreadable => container(
            text(t!(ctx.i18n, ids::PANELS_TODO_UNREADABLE))
                .size(TS.body)
                .color(resolve(tokens).ink3),
        )
        .padding(PAD)
        .boxed(),
        TodoStatus::Ready if view.is_empty() => card(
            t!(ctx.i18n, ids::PANELS_TODO_EMPTY_TITLE),
            t!(ctx.i18n, ids::PANELS_TODO_EMPTY_BODY),
        ),
        TodoStatus::Ready => pane_scroll(tokens, list(ctx, view).boxed())
            .height(Length::Fill)
            .boxed(),
    };
    let mut panel = Column::new()
        .push(add_bar(ctx, view))
        .push(body)
        .width(Length::Fill)
        .height(Length::Fill);
    if view.status == TodoStatus::Ready && !view.is_empty() {
        panel = panel.push(foot(ctx, view));
    }
    panel.boxed()
}

/// The new task's field and the button that adds it linked to the
/// selection.
fn add_bar<'a>(ctx: &'a PanelContext, view: &'a TodoView) -> Element<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let typed = !view.draft.trim().is_empty() && view.status == TodoStatus::Ready;
    let field = entry_field(
        EntryField {
            glyph: Some(PLUS),
            placeholder: t!(ctx.i18n, ids::PANELS_TODO_ADD),
            value: &view.draft,
            on_input: Box::new(|text| msg(TodoMsg::DraftChanged(text))),
            on_submit: typed.then(|| msg(TodoMsg::AddSubmitted)),
            id: None,
            focused: false,
        },
        tokens,
    );
    let ink = if view.can_link && typed {
        ti(tokens.text)
    } else {
        resolve(tokens).ink4
    };
    let link = button(tinted_glyph(crate::icons::static_glyph(FLAG), TS.body, ink))
        .padding(SP.xs)
        .style(ghost_button(tokens))
        .on_press_maybe((view.can_link && typed).then(|| msg(TodoMsg::AddLinkedPressed)));
    let hint = if view.can_link {
        t!(ctx.i18n, ids::PANELS_TODO_LINK)
    } else {
        t!(ctx.i18n, ids::PANELS_TODO_LINK_NONE)
    };
    container(
        row![field, tooltip(link.boxed(), hint, tokens, Position::Left)]
            .spacing(SP.xs)
            .align_y(Alignment::Center),
    )
    .padding(PAD)
    .boxed()
}

/// The Open group, then the Done group, each with its heading.
fn list<'a>(ctx: &'a PanelContext, view: &'a TodoView) -> Column<Element<'a, PanelMsg>> {
    let mut list = Column::new().width(Length::Fill);
    let groups = [
        (TodoGroup::Open, &view.open, view.open_folded),
        (TodoGroup::Done, &view.done, view.done_folded),
    ];
    for (group, rows, folded) in groups {
        if rows.is_empty() {
            continue;
        }
        list = list.push(group_header(ctx, group, rows.len(), folded));
        if folded {
            continue;
        }
        for task in rows {
            list = list.push(task_row(ctx, task));
        }
        list = list.push(Space::new().height(SP.xs).boxed());
    }
    list
}

/// A group's heading: its chevron, name and count; a press folds it.
fn group_header<'a>(
    ctx: &'a PanelContext,
    group: TodoGroup,
    count: usize,
    folded: bool,
) -> Element<'a, PanelMsg> {
    let r = resolve(&ctx.tokens);
    let name = match group {
        TodoGroup::Open => t!(ctx.i18n, ids::PANELS_TODO_GROUP_OPEN),
        TodoGroup::Done => t!(ctx.i18n, ids::PANELS_TODO_GROUP_DONE),
    };
    let chevron = if folded { CHEVRON_FOLDED } else { CHEVRON_OPEN };
    let label = row![
        tinted_glyph(crate::icons::static_glyph(chevron), TS.body, r.ink3),
        text(name)
            .size(TS.body)
            .color(ti(ctx.tokens.text))
            .width(Length::Fill),
        text(UserText::new(count.to_string()))
            .size(TS.caption)
            .color(r.ink3),
    ]
    .spacing(GAP)
    .align_y(Alignment::Center);
    button(label)
        .padding(SIDE_PAD)
        .width(Length::Fill)
        .height(METRICS.row)
        .style(ghost_button(&ctx.tokens))
        .on_press(msg(TodoMsg::GroupToggled(group)))
        .boxed()
}

/// One task: its checkbox, its text (or the box it is edited in) and link,
/// and Delete while the pointer is over it.
fn task_row<'a>(ctx: &'a PanelContext, task: &'a TodoRow) -> Element<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let r = resolve(tokens);
    let id = task.id;
    let check = checkbox(task.done)
        .size(TS.body)
        .style(super::form_look::checkbox_style)
        .on_toggle(move |done| msg(TodoMsg::DoneToggled { id, done }));
    let mut words = Column::new().spacing(SP.xs).width(Length::Fill);
    words = match &task.editing {
        Some(draft) => words
            .push(entry_field(
                EntryField {
                    glyph: None,
                    placeholder: t!(ctx.i18n, ids::PANELS_TODO_ADD),
                    value: draft,
                    on_input: Box::new(|text| msg(TodoMsg::EditChanged(text))),
                    on_submit: Some(msg(TodoMsg::EditSubmitted)),
                    id: Some(TODO_EDIT_INPUT_ID.clone()),
                    focused: true,
                },
                tokens,
            ))
            .push(
                text(t!(ctx.i18n, ids::PANELS_TODO_EDIT_HINT))
                    .size(TS.caption)
                    .color(r.ink3)
                    .boxed(),
            ),
        None => {
            let ink = if task.done { r.ink4 } else { ti(tokens.text) };
            words.push(
                button(
                    text(UserText::new(task.text.as_str()))
                        .size(TS.body)
                        .color(ink),
                )
                .padding(Padding::ZERO)
                .width(Length::Fill)
                .style(ghost_button(tokens))
                .on_press(msg(TodoMsg::EditStarted(id)))
                .boxed(),
            )
        }
    };
    if let Some(link) = &task.link {
        words = words.push(link_line(ctx, id, link));
    }
    let delete: Element<'a, PanelMsg> = if task.hovered && task.editing.is_none() {
        let face = button(tinted_glyph(
            crate::icons::static_glyph(TRASH),
            TS.body,
            r.ink3,
        ))
        .padding(SP.xs)
        .style(ghost_button(tokens))
        .on_press(msg(TodoMsg::Deleted(id)));
        tooltip(
            face.boxed(),
            t!(ctx.i18n, ids::PANELS_TODO_DELETE),
            tokens,
            Position::Left,
        )
    } else {
        Space::new().width(TS.body + 2.0 * SP.xs).boxed()
    };
    let body = container(
        row![check, words, delete]
            .spacing(GAP)
            .align_y(Alignment::Start),
    )
    .padding([SP.xs, PAD])
    .width(Length::Fill);
    mouse_area(list_row(body, task.hovered, tokens))
        .on_enter(msg(TodoMsg::RowEntered(id)))
        .on_exit(msg(TodoMsg::RowExited(id)))
        .boxed()
}

/// A task's link: the object and its sheet or board in the accent ink, a
/// press goes there; amber with a warning glyph once the object is gone.
fn link_line<'a>(ctx: &'a PanelContext, id: u64, link: &TodoLink) -> Element<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let object = link
        .object
        .clone()
        .unwrap_or_else(|| t!(ctx.i18n, ids::PANELS_TODO_TARGET_UNNAMED).into_string());
    let (glyph, ink, words, hint) = if link.is_gone {
        (
            WARN,
            ti(tokens.warning),
            t!(ctx.i18n, ids::PANELS_TODO_TARGET_GONE, "object" => object.as_str()),
            t!(ctx.i18n, ids::PANELS_TODO_TARGET_GONE_TIP),
        )
    } else {
        let hint = if link.on_board {
            ids::PANELS_TODO_TARGET_BOARD_TIP
        } else {
            ids::PANELS_TODO_TARGET_SHEET_TIP
        };
        (
            if link.on_board { CHIP } else { SHEET },
            resolve(tokens).accent_text,
            t!(
                ctx.i18n,
                ids::PANELS_TODO_TARGET,
                "object" => object.as_str(),
                "document" => link.document.as_str()
            ),
            t!(ctx.i18n, hint, "object" => object.as_str()),
        )
    };
    let face = row![
        tinted_glyph(crate::icons::static_glyph(glyph), TS.caption, ink),
        text(words).size(TS.caption).color(ink),
    ]
    .spacing(SP.xs)
    .align_y(Alignment::Center);
    let face = button(face)
        .padding(Padding::ZERO)
        .style(ghost_button(tokens))
        .on_press_maybe((!link.is_gone).then(|| msg(TodoMsg::TargetClicked(id))));
    tooltip(face.boxed(), hint, tokens, Position::Bottom)
}

/// The foot: the open and done counts, and where the list is kept.
fn foot<'a>(ctx: &'a PanelContext, view: &'a TodoView) -> Element<'a, PanelMsg> {
    let r = resolve(&ctx.tokens);
    let rule = container(Space::new())
        .width(Length::Fill)
        .height(1.0)
        .style(crate::styles::chrome_separator(&ctx.tokens));
    let counts = t!(
        ctx.i18n,
        ids::PANELS_TODO_FOOT,
        "open" => view.open.len(),
        "done" => view.done.len()
    );
    let words = row![
        text(counts)
            .size(TS.caption)
            .color(r.ink3)
            .width(Length::Fill),
        text(t!(ctx.i18n, ids::PANELS_TODO_FOOT_SAVED))
            .size(TS.caption)
            .color(r.ink3),
    ]
    .align_y(Alignment::Center);
    let foot = container(words)
        .padding(SIDE_PAD)
        .center_y(METRICS.status)
        .width(Length::Fill);
    column![rule, foot].width(Length::Fill).boxed()
}

#[cfg(test)]
mod tests;
