//! #2326: a client's edit of a sheet that takes none, or of a locked part, is
//! refused on every route with the sheet and its history as they were, and
//! its line in the edit journal says refused, never ran. The person's own
//! refusals are in `handlers/editing_commands/selection_run_order_tests.rs`.

use signex_engine::Engine;
use signex_types::schematic::SchematicSheet;

use super::*;
use crate::app::agent::journal::tests_support::sink_read;
use crate::app::agent::journal::{EditEntry, Journal, Report};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};

/// The routes of a client that names the sheet and what to edit.
const CLIENT_ROUTES: &[Route] = &[Route::Socket, Route::EditList, Route::CommandLine];

/// The lines of the project's edit journal.
pub(super) fn edit_lines(f: &Fixture) -> Vec<EditEntry> {
    let folder = f.dir.path().join(".signex");
    let report: Report<EditEntry> =
        sink_read(&folder.join(Journal::Edits.file_name())).expect("the edit journal reads");
    report.entries
}

/// The sheet in view replaced by itself with `change`, as if opened so.
fn reopen_with(f: &mut Fixture, change: impl FnOnce(&mut SchematicSheet)) {
    let path = f.dir.path().join(SHEET);
    let mut sheet = f.app.document_state.engines[&path].document().clone();
    change(&mut sheet);
    let engine = Engine::new(sheet).expect("engine");
    f.app.document_state.engines.insert(path, engine);
}

fn read_only(f: &mut Fixture) {
    reopen_with(f, |sheet| {
        sheet.unknown.newer_minor_source = Some("snxsch/9.9".into());
    });
}

fn held(f: &mut Fixture) {
    let (host, book) = holder_host();
    f.app.install_extensions(host);
    hold(&book, &f.dir.path().join(SHEET));
}

fn part_locked(f: &mut Fixture) {
    reopen_with(f, |sheet| {
        let part = sheet.symbols.iter_mut().find(|s| s.uuid == PART.uuid);
        part.expect("the part").locked = true;
    });
}

/// Every case by every route is refused naming `expected` once `bar` stands
/// in its way; nothing changes and the journal has one refused line.
fn assert_refused(cases: &[Case], routes: &[Route], bar: fn(&mut Fixture), expected: &str) {
    for case in cases {
        for route in routes.iter().copied() {
            let what = format!("{} by {route:?}", case.id);
            let mut f = person_at_the_sheet();
            bar(&mut f);
            let before = written(&f);

            let reason = ask(&mut f, route, case).expect_err(&what);

            assert!(reason.contains(expected), "{what}: {reason}");
            assert_eq!(written(&f), before, "{what}");
            assert_eq!(history(&f), (false, false), "{what}");
            let lines = edit_lines(&f);
            assert_eq!(lines.len(), 1, "{what}: {lines:?}");
            assert_eq!(lines[0].outcome, "refused", "{what}");
            assert!(lines[0].reason.is_some(), "{what}: no reason");
            assert_eq!(lines[0].group, None, "{what}: an undo group");
            assert_eq!(
                lines[0].revision_after, lines[0].revision_before,
                "{what}: the revision moved"
            );
        }
    }
}

#[test]
fn a_read_only_sheet_refuses_an_arrangement_by_every_client_route() {
    assert_refused(&arranged(), CLIENT_ROUTES, read_only, "read-only");
}

#[test]
fn a_read_only_sheet_refuses_a_tool_edit_by_every_client_route() {
    assert_refused(&tool_edits(), CLIENT_ROUTES, read_only, "read-only");
}

#[test]
fn a_read_only_sheet_refuses_a_placement_in_a_list_and_on_the_command_line() {
    let routes = &[Route::EditList, Route::CommandLine];
    assert_refused(&placements(), routes, read_only, "read-only");
}

#[test]
fn a_held_sheet_refuses_an_arrangement_by_every_client_route() {
    assert_refused(&arranged(), CLIENT_ROUTES, held, HELD_REASON);
}

#[test]
fn a_held_sheet_refuses_a_tool_edit_by_every_client_route() {
    assert_refused(&tool_edits(), CLIENT_ROUTES, held, HELD_REASON);
}

#[test]
fn a_held_sheet_refuses_a_placement_in_a_list_and_on_the_command_line() {
    let routes = &[Route::EditList, Route::CommandLine];
    assert_refused(&placements(), routes, held, HELD_REASON);
}

/// The turns alone: an alignment passes over a locked part and the drawing
/// order moves it (`selection_operand_tests/arranged.rs`).
#[test]
fn a_locked_part_refuses_a_turn_by_every_client_route() {
    let turns: Vec<Case> = (arranged().into_iter())
        .filter(|case| {
            ["rotate_", "mirror_", "flip_selected_"]
                .iter()
                .any(|turn| case.id.starts_with(turn))
        })
        .collect();
    assert_eq!(turns.len(), 8, "the turn commands");
    assert_refused(&turns, CLIENT_ROUTES, part_locked, "locked");
}
