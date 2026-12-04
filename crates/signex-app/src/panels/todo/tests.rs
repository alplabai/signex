//! #3505, mockup row 225 — the To-Do panel's face in Graphite Light and
//! Dark: the groups, rows, links and foot; a link whose object is gone;
//! the empty card; the no-project card; the edit box; what a press sends.

use std::sync::Arc;

use signex_i18n::ids;
use signex_types::theme::{ThemeId, theme_tokens};

use super::view;
use crate::app::todo_panel::{TodoLink, TodoMsg, TodoRow, TodoStatus, TodoView};
use crate::layout_probe::{find, lay_out_inputs, lay_out_texts, messages_on_click};
use crate::panels::{PanelContext, PanelMsg};

const SIZE: iced::Size = iced::Size::new(300.0, 560.0);

fn task(id: u64, text: &str, done: bool, link: Option<TodoLink>) -> TodoRow {
    TodoRow {
        id,
        text: text.into(),
        done,
        link,
        hovered: false,
        editing: None,
    }
}

fn link(object: &str, document: &str, on_board: bool, is_gone: bool) -> Option<TodoLink> {
    Some(TodoLink {
        object: Some(object.into()),
        document: document.into(),
        on_board,
        is_gone,
    })
}

/// The mockup's left dock: three open tasks (R4 on its sheet, C6 on the
/// board, a gone net) and two done.
fn listed() -> TodoView {
    let r4 = link("R4", "power_in", false, false);
    let c6 = link("C6", "board", true, false);
    let vin = link("VIN", "power_in", false, true);
    let l1 = link("L1", "dcdc", false, false);
    TodoView {
        status: TodoStatus::Ready,
        can_link: true,
        open: vec![
            task(1, "Check the FB divider", false, r4),
            task(2, "Move C6 closer to U1", false, c6),
            task(3, "Rename VIN", false, vin),
        ],
        done: vec![
            task(4, "Annotate the mcu sheet", true, None),
            task(5, "Pick the inductor", true, l1),
        ],
        ..TodoView::default()
    }
}

fn ctx_with(theme: ThemeId, todo: TodoView) -> PanelContext {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.tokens = theme_tokens(theme);
    ctx.todo = Arc::new(todo);
    ctx
}

fn texts_of(ctx: &PanelContext) -> Vec<String> {
    lay_out_texts(view(ctx), SIZE)
        .into_iter()
        .map(|laid| laid.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn says(ctx: &PanelContext, id: signex_i18n::MessageId) -> String {
    ctx.i18n.message_plain(id, &[])
}

#[test]
fn the_groups_rows_links_and_foot_show_in_light_and_dark() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let ctx = ctx_with(theme, listed());
        let texts = texts_of(&ctx);
        for want in [
            "Check the FB divider",
            "R4 · power_in",
            "C6 · board",
            "VIN · no longer in the design",
            "Annotate the mcu sheet",
            "L1 · dcdc",
            "3 open · 2 done",
        ] {
            assert!(
                texts.iter().any(|t| t == want),
                "{theme:?}: {want} in {texts:?}"
            );
        }
        for id in [
            ids::PANELS_TODO_GROUP_OPEN,
            ids::PANELS_TODO_GROUP_DONE,
            ids::PANELS_TODO_FOOT_SAVED,
        ] {
            let want = says(&ctx, id);
            assert!(texts.contains(&want), "{theme:?}: {want} in {texts:?}");
        }
        // The rows sit inside the 300 px dock, the done group under the open.
        let laid: Vec<_> = lay_out_texts(view(&ctx), SIZE)
            .into_iter()
            .map(|mut laid| {
                laid.text = laid.text.replace(['\u{2068}', '\u{2069}'], "");
                laid
            })
            .collect();
        let open = find(&laid, "Check the FB divider").bounds;
        let done = find(&laid, "Annotate the mcu sheet").bounds;
        assert!(done.y > open.y, "{theme:?}: Done below Open");
        assert!(
            open.x + open.width <= SIZE.width,
            "{theme:?}: inside the dock"
        );
        let inputs = lay_out_inputs(view(&ctx), SIZE);
        let placeholder = says(&ctx, ids::PANELS_TODO_ADD);
        assert!(
            inputs.iter().any(|i| i.text == placeholder),
            "{theme:?}: the add field shows its placeholder"
        );
    }
}

#[test]
fn a_folded_group_keeps_its_heading_and_hides_its_rows() {
    let mut todo = listed();
    todo.done_folded = true;
    let ctx = ctx_with(ThemeId::GraphiteLight, todo);
    let texts = texts_of(&ctx);
    assert!(texts.contains(&says(&ctx, ids::PANELS_TODO_GROUP_DONE)));
    assert!(!texts.iter().any(|t| t == "Annotate the mcu sheet"));
    assert!(texts.iter().any(|t| t == "Check the FB divider"));
}

#[test]
fn with_no_task_the_panel_shows_the_empty_card_and_no_foot() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let ctx = ctx_with(
            theme,
            TodoView {
                status: TodoStatus::Ready,
                ..TodoView::default()
            },
        );
        let texts = texts_of(&ctx);
        for id in [ids::PANELS_TODO_EMPTY_TITLE, ids::PANELS_TODO_EMPTY_BODY] {
            let want = says(&ctx, id);
            assert!(texts.contains(&want), "{theme:?}: {want} in {texts:?}");
        }
        assert!(!texts.contains(&says(&ctx, ids::PANELS_TODO_FOOT_SAVED)));
        let planned = says(&ctx, signex_i18n::menu_ids::MENU_PLANNED_TOOLTIP);
        assert!(!texts.contains(&planned), "{theme:?}: no planned pill");
    }
}

#[test]
fn with_no_project_the_panel_says_to_open_one() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let ctx = ctx_with(theme, TodoView::default());
        let texts = texts_of(&ctx);
        for id in [
            ids::PANELS_TODO_NO_PROJECT_TITLE,
            ids::PANELS_TODO_NO_PROJECT_BODY,
        ] {
            let want = says(&ctx, id);
            assert!(texts.contains(&want), "{theme:?}: {want} in {texts:?}");
        }
        let inputs = lay_out_inputs(view(&ctx), SIZE);
        assert!(
            inputs.is_empty(),
            "{theme:?}: no add field without a project"
        );
    }
}

#[test]
fn an_edited_task_shows_its_box_and_the_key_hint() {
    let mut todo = listed();
    todo.open[0].editing = Some("Check the FB divider for 3.3 V".into());
    let ctx = ctx_with(ThemeId::GraphiteDark, todo);
    let texts = texts_of(&ctx);
    assert!(texts.contains(&says(&ctx, ids::PANELS_TODO_EDIT_HINT)));
    assert!(!texts.iter().any(|t| t == "Check the FB divider"));
    let inputs = lay_out_inputs(view(&ctx), SIZE);
    let typed = "Check the FB divider for 3.3 V";
    assert!(inputs.iter().any(|i| i.text == typed));
}

#[test]
fn a_press_on_the_text_edits_it_and_on_a_live_link_goes_there() {
    let ctx = ctx_with(ThemeId::GraphiteLight, listed());
    let one = 1;
    let sent = messages_on_click(view(&ctx), SIZE, "Check the FB divider");
    assert!(
        matches!(presses(&sent).as_slice(), [TodoMsg::EditStarted(id)] if *id == one),
        "{sent:?}"
    );
    // The catalog isolates each argument (U+2068 … U+2069) in the text it lays out.
    let sent = messages_on_click(
        view(&ctx),
        SIZE,
        "\u{2068}R4\u{2069} · \u{2068}power_in\u{2069}",
    );
    assert!(
        matches!(presses(&sent).as_slice(), [TodoMsg::TargetClicked(id)] if *id == one),
        "{sent:?}"
    );
    let sent = messages_on_click(
        view(&ctx),
        SIZE,
        "\u{2068}VIN\u{2069} · no longer in the design",
    );
    assert!(
        presses(&sent).is_empty(),
        "a gone link goes nowhere: {sent:?}"
    );
}

/// The panel messages a click sent, leaving out the row hover the pointer's
/// arrival sends first.
fn presses(sent: &[PanelMsg]) -> Vec<&TodoMsg> {
    sent.iter()
        .filter_map(|m| match m {
            PanelMsg::Todo(TodoMsg::RowEntered(_) | TodoMsg::RowExited(_)) => None,
            PanelMsg::Todo(todo) => Some(todo),
            _ => None,
        })
        .collect()
}
