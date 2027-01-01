//! #3578, #3579 review nits: Discard draft drops only the drafts the card
//! listed, the card never replaces a notice waiting on a choice, a refused
//! draft is said once per action, and the card names a sheet by its path
//! in the project.

use std::path::{Path, PathBuf};

use iced::widget::text_editor::Content;
use signex_types::schematic::{Point, SchDrawing, SchTimingDiagram, SchematicSheet};
use uuid::Uuid;

use super::tests_draft::{STORED, TYPED, diagram_id, send, sheet_with_diagram, type_source};
use super::tests_draft_agent::{empty_sheet, project_with, select};
use super::tests_draft_close::{refuse_the_draft_on, settle};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::state::{ErrorNotice, NoticeAction};
use crate::app::{Message, OverlayMsg, Signex, TabContextAction, UiMsg};
use crate::panels::TimingSource;
use crate::tab_bar::TabMessage;

const LATER: &str = r#"{ "signal": [ { "name": "later", "wave": "0.1." } ] }"#;

fn second_id() -> Uuid {
    Uuid::from_u128(0x3579_0002)
}

fn has_tab(app: &Signex, sheet: &Path) -> bool {
    (app.document_state.tabs.iter()).any(|tab| tab.path.as_path() == sheet)
}

/// N1: a draft of another diagram on the same sheet, typed after the card
/// opened, is not one the card listed: Discard draft leaves it, and the
/// close writes it.
#[test]
fn discard_draft_keeps_a_draft_typed_after_the_card_opened() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let path = dir.path().join("main.snxsch");
    let mut sheet = sheet_with_diagram();
    sheet
        .drawings
        .push(SchDrawing::TimingDiagram(SchTimingDiagram::new(
            second_id(),
            Point::new(101.6, 40.64),
            STORED.to_string(),
            [40.0, 10.0],
        )));
    add_sheet_with(&mut app, &path, sheet);
    select(&mut app, diagram_id());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    add_sheet_with(&mut app, &dir.path().join("other.snxsch"), empty_sheet());
    send(&mut app, Message::Ui(UiMsg::Noop));
    let task = app.handle_tab_context_action(TabContextAction::CloseAll);
    settle(&mut app, task);
    assert!(app.document_view.error_notice.is_some(), "it asks");
    // A window's Properties gets a draft of the second diagram meanwhile.
    let mut later = TimingSource::new(&path, second_id(), STORED);
    later.content = Content::with_text(LATER);
    later.typed();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.annotation.timing.owed.clear();
    ctx.annotation.timing.source = Some(later);
    let window = iced::window::Id::unique();
    app.document_view.window_panel_ctx.insert(window, ctx);
    send(
        &mut app,
        Message::Overlay(OverlayMsg::TimingDraftDiscardChosen),
    );
    let engine = app.document_state.engines.get(&path).expect("parked dirty");
    let second = (engine.document().timing_diagrams())
        .find(|d| d.uuid == second_id())
        .expect("the second diagram");
    assert_eq!(second.source, LATER, "the later draft was written");
}

/// N2: the card does not replace a File Changed on Disk card waiting on
/// its choice; the close waits, and nothing is lost.
#[test]
fn the_card_never_replaces_a_notice_waiting_on_a_choice() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = super::tests_draft::app_with_diagram(dir.path());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    let other = dir.path().join("elsewhere.snxsch");
    let mut pending = ErrorNotice::new(
        signex_i18n::ids::NOTICE_DISK_CHANGED_TITLE,
        signex_i18n::ids::NOTICE_DISK_CHANGED_TITLE,
    );
    pending.action = Some(NoticeAction::DiskChanged {
        path: other,
        drift: crate::persist::DiskDrift::Changed,
    });
    app.document_view.error_notice = Some(pending);
    let window_id = app.ui_state.main_window_id.expect("main window");
    let msg = TabMessage::CloseClicked(app.document_state.active_tab);
    send(&mut app, Message::Tab { window_id, msg });
    let notice = app.document_view.error_notice.as_ref().expect("a card");
    let kept = matches!(notice.action, Some(NoticeAction::DiskChanged { .. }));
    assert!(kept, "the pending choice is still the one shown");
    assert!(has_tab(&app, &path), "the close waits");
    assert!(
        app.timing_draft_sheets().contains(&path),
        "the draft is kept"
    );
}

/// A project whose one sheet's diagram is named `name`, typed in and
/// refused.
fn refused_in_named_diagram(dir: &Path, name: &str) -> (Signex, PathBuf) {
    // A plain warning reaches Messages through the logger: install it, or
    // only the worded lines would be counted.
    let _ = crate::diagnostics::init_logging();
    let mut sheet = sheet_with_diagram();
    if let Some(SchDrawing::TimingDiagram(diagram)) = sheet.drawings.first_mut() {
        diagram.name = name.to_string();
    }
    let (mut app, paths) = project_with(dir, vec![("main.snxsch", sheet)]);
    let path = paths[0].clone();
    select(&mut app, diagram_id());
    type_source(&mut app, TYPED);
    refuse_the_draft_on(&mut app, &path);
    // The refusal above was its own action.
    send(&mut app, Message::Ui(UiMsg::Noop));
    (app, path)
}

/// Lines in `caught` that name the diagram `name`.
fn lines_naming(caught: &crate::test_scope::OwnLines, name: &str) -> usize {
    (caught.lines().iter())
        .filter(|entry| {
            entry
                .message
                .replace(['\u{2068}', '\u{2069}'], "")
                .contains(name)
        })
        .count()
}

/// N3: Close Project says a refusal once, not once per commit it runs.
#[test]
fn close_project_says_a_refused_draft_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let name = format!("n3-close-{}", Uuid::now_v7());
    let (mut app, _path) = refused_in_named_diagram(dir.path(), &name);
    // The close is a direct call, so the refusal is said on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    drop(app.close_active_project());
    assert_eq!(lines_naming(&caught, &name), 1, "one line for the draft");
}

/// N3: a headless end says each refused draft once.
#[test]
fn a_headless_end_says_a_refused_draft_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let name = format!("n3-end-{}", Uuid::now_v7());
    let (mut app, _path) = refused_in_named_diagram(dir.path(), &name);
    // The session end and its messages are handled on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    let end = app.end_headless_session();
    settle(&mut app, end);
    assert_eq!(lines_naming(&caught, &name), 1, "one line for the draft");
}

/// N7: two sheets of one name in two folders read apart on the card.
#[test]
fn the_card_names_each_sheet_by_its_path_in_the_project() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = Path::new("a").join("main.snxsch");
    let b = Path::new("b").join("main.snxsch");
    let (a_text, b_text) = (a.display().to_string(), b.display().to_string());
    let sheets: Vec<(&str, SchematicSheet)> = vec![
        (a_text.as_str(), sheet_with_diagram()),
        (b_text.as_str(), sheet_with_diagram()),
    ];
    let (mut app, paths) = project_with(dir.path(), sheets);
    let window_id = app.ui_state.main_window_id.expect("main window");
    for (index, path) in paths.iter().enumerate() {
        let msg = TabMessage::Select(index);
        send(&mut app, Message::Tab { window_id, msg });
        select(&mut app, diagram_id());
        type_source(&mut app, TYPED);
        refuse_the_draft_on(&mut app, path);
    }
    let task = app.handle_tab_context_action(TabContextAction::CloseAll);
    settle(&mut app, task);
    let notice = app.document_view.error_notice.as_ref();
    let detail = notice.expect("it asks").detail_line_en_us();
    let detail = detail.replace(['\u{2068}', '\u{2069}'], "");
    assert!(detail.contains(&a_text), "{detail}");
    assert!(detail.contains(&b_text), "{detail}");
}
