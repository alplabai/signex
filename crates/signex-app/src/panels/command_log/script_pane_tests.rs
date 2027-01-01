//! #2692 in the laid-out panel: Ctrl+click picks several rows, two or more
//! picked rows show their script with Copy as script, a result line sits
//! under its command, and the document filter shows once a row names a
//! document.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use iced::{Event, Size, keyboard, mouse};
use serde_json::json;

use super::{CommandLogMsg, LogOutcome, LogRow, LogSource, PanelContext, PanelMsg, view};
use crate::command::catalog::built_in_rows;
use crate::layout_probe::{LaidOutText, lay_out_texts, messages_for_events};

const WIDE: Size = Size::new(1400.0, 400.0);

fn agent_row(command: &str, args: serde_json::Value) -> LogRow {
    LogRow {
        seq: 0,
        at: chrono::Local::now(),
        source: LogSource::of_agent(Some("bot".to_string()), None),
        command: command.to_string(),
        label: command.to_string(),
        operands: args.as_object().cloned().unwrap_or_default(),
        outcome: LogOutcome::Ok(None),
        took: Duration::ZERO,
        document: None,
        project: None,
        undoable: true,
        view_only: false,
        undone_at: None,
        result_line: None,
    }
}

/// A panel context whose log holds `rows`, oldest first; returns their
/// numbers.
fn context_with(rows: Vec<LogRow>) -> (PanelContext, Vec<u64>) {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    let state = Arc::make_mut(&mut ctx.command_log);
    let seqs = rows
        .into_iter()
        .map(|row| state.log.record(row).expect("logging"))
        .collect();
    (ctx, seqs)
}

fn texts(ctx: &PanelContext, window: Size) -> Vec<LaidOutText> {
    lay_out_texts(view(ctx), window)
        .into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            ..t
        })
        .collect()
}

fn has(texts: &[LaidOutText], label: &str) -> bool {
    texts.iter().any(|t| t.text == label)
}

/// The row messages a click on the text `label` sends with `held` down.
fn click(ctx: &PanelContext, label: &str, held: keyboard::Modifiers) -> Vec<CommandLogMsg> {
    let at = crate::layout_probe::find(&texts(ctx, WIDE), label)
        .bounds
        .center();
    let events = [
        Event::Keyboard(keyboard::Event::ModifiersChanged(held)),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ];
    messages_for_events(view(ctx), WIDE, at, &events)
        .into_iter()
        .filter_map(|m| match m {
            PanelMsg::CommandLog(m) => Some(m),
            _ => None,
        })
        .collect()
}

/// A plain click picks one row; a Ctrl+click adds it to the picked rows.
#[test]
fn a_ctrl_click_on_a_row_adds_it_to_the_picked_rows() {
    let (ctx, seqs) = context_with(vec![
        agent_row("rotate", json!({})),
        agent_row("place_junction", json!({"at": [1, 2]})),
    ]);
    let plain = click(&ctx, "rotate", keyboard::Modifiers::empty());
    assert_eq!(plain, [CommandLogMsg::RowSelected(seqs[0])]);
    let held = click(&ctx, "rotate", keyboard::Modifiers::COMMAND);
    assert_eq!(held, [CommandLogMsg::RowToggled(seqs[0])]);
}

/// The first Ctrl+click keeps the row already picked; another takes a row
/// back out; a plain click leaves one row picked.
#[test]
fn ctrl_clicks_build_the_picked_rows_and_a_plain_click_ends_them() {
    let mut state = super::CommandLogState::default();
    state.pick_row(1);
    state.toggle_row(3);
    assert_eq!(state.picked.iter().copied().collect::<Vec<_>>(), [1, 3]);
    assert_eq!(state.selected, Some(3));
    state.toggle_row(2);
    state.toggle_row(3);
    assert_eq!(state.picked.iter().copied().collect::<Vec<_>>(), [1, 2]);
    assert_eq!(state.selected, Some(2));
    state.pick_row(5);
    assert!(state.picked.is_empty());
    assert_eq!(state.selected, Some(5));
}

/// Two picked rows show their script, oldest first, and Copy as script in
/// place of one row's Replay; the row a script can't repeat is named.
#[test]
fn two_picked_rows_show_their_script_and_copy_as_script() {
    let (mut ctx, seqs) = context_with(vec![
        agent_row("place_junction", json!({"at": [1, 2]})),
        LogRow {
            outcome: LogOutcome::Failed("refused".to_string()),
            ..agent_row("undo", json!({}))
        },
        agent_row("color_net", json!({"at": [5, 0], "color": "#336699"})),
    ]);
    let single = texts(&ctx, WIDE);
    assert!(has(&single, "Replay"), "one row shows its detail");
    assert!(!has(&single, "Copy as script"));

    let state = Arc::make_mut(&mut ctx.command_log);
    state.picked.extend(seqs.iter().copied());
    let shown = state.clone().with_picked_script(built_in_rows());
    ctx.command_log = Arc::new(shown);
    let laid = texts(&ctx, WIDE);
    assert!(has(&laid, "3 commands selected"), "{laid:#?}");
    assert!(has(&laid, "Copy as script"));
    assert!(!has(&laid, "Replay"), "the script pane replaces the detail");
    let script = laid
        .iter()
        .find(|t| t.text.contains("\"id\":\"place_junction\""))
        .expect("the script is shown");
    let (placed, colored) = (
        script.text.find("place_junction"),
        script.text.find("color_net"),
    );
    assert!(placed < colored && colored.is_some(), "{}", script.text);
    assert!(!script.text.contains("\"undo\""), "{}", script.text);
    assert_eq!(script.text.lines().count(), 2, "{}", script.text);
    assert!(has(&laid, "Left out (1)"));
    assert!(has(&laid, "undo: it failed and changed nothing"));
}

/// A result line is printed under its command, in the Command column.
#[test]
fn a_result_line_sits_under_its_command() {
    let (ctx, _) = context_with(vec![
        LogRow {
            result_line: Some("designator=U1  at=10,20".to_string()),
            ..agent_row("place_component", json!({"at": "10,20"}))
        },
        agent_row("rotate", json!({})),
    ]);
    let laid = texts(&ctx, WIDE);
    let id = crate::layout_probe::find(&laid, "place_component").bounds;
    let said = crate::layout_probe::find(&laid, "designator=U1  at=10,20").bounds;
    assert!(said.y >= id.y + id.height - 0.5, "{said:?} under {id:?}");
    assert!(
        said.x <= id.x + 0.5,
        "it starts under the label, not past it: {said:?} vs {id:?}"
    );
}

/// The document filter shows once a row names a document, so a log with
/// none keeps the filter row it had.
#[test]
fn the_document_filter_shows_once_a_row_names_a_document() {
    let (ctx, _) = context_with(vec![agent_row("rotate", json!({}))]);
    assert!(!has(&texts(&ctx, WIDE), "Document"));
    let (ctx, _) = context_with(vec![LogRow {
        document: Some(PathBuf::from("/p/a.snxsch")),
        ..agent_row("rotate", json!({}))
    }]);
    assert!(has(&texts(&ctx, WIDE), "Document"));
}

/// A document filter that is on shows even when no row names a document
/// any more, offering its document, so it can always be turned off.
#[test]
fn a_document_filter_that_is_on_always_shows() {
    let (mut ctx, _) = context_with(vec![agent_row("rotate", json!({}))]);
    let state = Arc::make_mut(&mut ctx.command_log);
    state.log.filters.document = Some(PathBuf::from("/p/a.snxsch"));
    assert_eq!(state.log.documents(), [PathBuf::from("/p/a.snxsch")]);
    let laid = texts(&ctx, WIDE);
    assert!(has(&laid, "Document"), "{laid:#?}");
}

/// Clear empties the log and turns the document filter off with it.
#[test]
fn clear_turns_the_document_filter_off() {
    let (mut app, _boot) = crate::app::Signex::new();
    app.ui_state.command_log.log.record(LogRow {
        document: Some(PathBuf::from("/p/a.snxsch")),
        ..agent_row("rotate", json!({}))
    });
    let picked = Some(PathBuf::from("/p/a.snxsch"));
    let _ = app.handle_command_log_message(CommandLogMsg::DocumentFilterPicked(picked.clone()));
    assert_eq!(app.ui_state.command_log.log.filters.document, picked);
    let _ = app.handle_command_log_message(CommandLogMsg::Cleared);
    assert_eq!(app.ui_state.command_log.log.filters.document, None);
    assert!(app.ui_state.command_log.log.documents().is_empty());
}

/// The view filters the log once: the picked rows come out of the rows it
/// already lists, oldest first, and a picked row the filters hide stays out.
#[test]
fn the_picked_rows_come_from_the_listed_rows() {
    let mut state = super::CommandLogState::default();
    for command in ["rotate", "place_junction", "rotate"] {
        state.log.record(agent_row(command, json!({})));
    }
    state.pick_row(1);
    state.toggle_row(3);
    state.toggle_row(2);
    state.log.filters.query = "rot".into();
    let visible = state.log.visible();
    let picked = state.picked_among(&visible);
    assert_eq!(picked.iter().map(|r| r.seq).collect::<Vec<_>>(), [1, 3]);
    assert!(
        picked
            .iter()
            .all(|p| visible.iter().any(|v| std::ptr::eq(*p, *v)))
    );
}
