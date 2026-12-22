//! #3578: an agent's close of a sheet holding the person's typed timing
//! source, pending or refused, in the main window's Properties or a
//! window's, is refused at the channel's gate and in the close route
//! itself (T5); the draft and the tab stay.

use std::path::Path;

use serde_json::json;
use uuid::Uuid;

use super::{app_at_work, ask, line, path};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;
use crate::panels::TimingSource;

const TYPED: &str = r#"{ "signal": [ { "name": "cs", "wave": "10.1" } ] }"#;

/// A draft of `TYPED` on `sheet`; `refused` when the sheet refused it.
pub(super) fn draft_on(sheet: &Path, refused: bool) -> TimingSource {
    let mut draft = TimingSource::new(sheet, Uuid::from_u128(0x3578_0001), "{}");
    draft.content = iced::widget::text_editor::Content::with_text(TYPED);
    draft.typed();
    draft.refused = refused;
    draft
}

fn holds_typed(app: &Signex, sheet: &Path) -> bool {
    let docs = &app.document_view;
    std::iter::once(&docs.panel_ctx)
        .chain(docs.window_panel_ctx.values())
        .flat_map(|ctx| ctx.annotation.timing.drafts())
        .any(|draft| draft.sheet.as_path() == sheet && draft.text() == TYPED)
}

fn has_tab(app: &Signex, sheet: &Path) -> bool {
    (app.document_state.tabs.iter()).any(|tab| tab.path.as_path() == sheet)
}

/// `close_active_document` on `sheet` through the close route, run for an
/// agent past the request gate.
pub(super) fn close_route(app: &mut Signex, sheet: &Path) -> CommandOutcome {
    let command = AppCommandId::new("close_active_document").expect("a catalog id");
    let operand = format!("document={}", sheet.display());
    let args = CommandArgs::parse_operands(&command, &[operand.as_str()]).expect("operands");
    app.agent.serving = true;
    let (outcome, _task) = app.run_operands(&command, &args);
    app.agent.serving = false;
    outcome
}

fn assert_refused_naming_the_draft(outcome: CommandOutcome) {
    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("the close was not refused: {outcome:?}");
    };
    let reason = signex_i18n::RenderTranslatable::render_en_us(&reason);
    assert!(reason.contains("timing source draft"), "{reason}");
}

/// The gate: a refused draft on the background sheet `a`.
#[test]
fn an_agent_close_of_a_sheet_with_a_refused_timing_draft_is_refused_at_the_gate() {
    let mut app = app_at_work();
    let a = path("a.snxsch");
    let timing = &mut app.document_view.panel_ctx.annotation.timing;
    timing.owed.push(draft_on(&a, true));
    let args = json!({"document": a.display().to_string()});
    let request = line(&app, "close_active_document", args);
    let reply = ask(&mut app, request);
    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("timing source draft"), "{reply}");
    assert!(has_tab(&app, &a), "the tab stays");
    assert!(holds_typed(&app, &a), "the draft stays");
}

/// The close route: a refused draft in the main window's Properties.
#[test]
fn the_close_route_refuses_an_agent_close_of_a_sheet_with_a_refused_timing_draft() {
    let mut app = app_at_work();
    let a = path("a.snxsch");
    let timing = &mut app.document_view.panel_ctx.annotation.timing;
    timing.owed.push(draft_on(&a, true));
    assert_refused_naming_the_draft(close_route(&mut app, &a));
    assert!(has_tab(&app, &a), "the tab stays");
    assert!(holds_typed(&app, &a), "the draft stays");
}

/// The close route: #3578's steps, a pending draft typed in the Properties
/// of the window `a` is undocked into.
#[test]
fn the_close_route_refuses_an_agent_close_of_a_sheet_with_a_window_timing_draft() {
    let mut app = app_at_work();
    let a = path("a.snxsch");
    let window = iced::window::Id::unique();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.annotation.timing.source = Some(draft_on(&a, false));
    app.document_view.window_panel_ctx.insert(window, ctx);
    let kind = crate::app::state::WindowKind::UndockedTab {
        path: a.clone(),
        title: "a".into(),
    };
    app.ui_state.windows.insert(window, kind);
    assert_refused_naming_the_draft(close_route(&mut app, &a));
    assert!(has_tab(&app, &a), "the tab stays");
    assert!(holds_typed(&app, &a), "the draft stays");
}
