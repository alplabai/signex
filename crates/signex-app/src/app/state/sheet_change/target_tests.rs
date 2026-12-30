//! The core half of a run from operands on its own (#2704): what
//! `admit_edit` answers, and what a run on a named sheet puts back. The
//! projected behaviour is pinned by `command/placement_refusal_tests.rs` and
//! `command/edit_target_tests.rs`.

use std::path::{Path, PathBuf};

use signex_engine::{Command, DocumentPatch, Engine};
use signex_i18n::RenderTranslatable;

use super::EditRefusal;
use crate::app::Signex;
use crate::app::command::CommandOutcome;
use crate::app::command::queries::tests::{app_with, path, sheet};
use crate::app::core::event::{ChangeCause, CoreEvent, NoticeLevel};
use crate::keymap::AppCommandId;

fn place_junction_on(app: &mut Signex, file: &str) -> CommandOutcome {
    let command = AppCommandId::new("place_junction").expect("a valid id");
    let document = format!("document={}", path(file).display());
    let args = crate::app::command::CommandArgs::parse_operands(
        &command,
        &[document.as_str(), "at=50.8,50.8"],
    )
    .expect("operands parse");
    app.run_operands_settled(&command, &args).0
}

fn set_paper(app: &mut Signex) -> bool {
    let command = Command::SetPaperSize {
        paper_size: "A3".to_string(),
    };
    app.apply_engine_command(command, true, true)
}

/// `a` active and `b` open behind it.
fn two_sheets() -> Signex {
    let app = app_with(&[("b.snxsch", 101), ("a.snxsch", 100)]);
    assert_eq!(app.document_state.active_path, Some(path("a.snxsch")));
    app
}

fn make_read_only(app: &mut Signex, file: &str, id: u128) {
    let mut doc = sheet(id);
    doc.unknown.newer_minor_source = Some("snxsch/9.9".into());
    let engine = Engine::new(doc).expect("engine");
    app.document_state.engines.insert(path(file), engine);
}

/// Ask the core about the sheet edits go to, as `run_on_target` does.
fn admit(app: &mut Signex) -> Result<PathBuf, EditRefusal> {
    let sheet = app.document_state.edit_path().map(Path::to_path_buf);
    app.document_state.admit_edit(sheet)
}

#[test]
fn an_edit_is_admitted_on_the_active_sheet_and_on_the_target_when_one_is_set() {
    let mut app = two_sheets();
    let admitted = admit(&mut app).expect("the active sheet");
    assert_eq!(admitted, path("a.snxsch"));

    app.document_state.agent_edits.target = Some(path("b.snxsch"));
    let admitted = admit(&mut app).expect("the target");
    assert_eq!(admitted, path("b.snxsch"));
}

/// The core asks about the sheet it is given and picks none by itself.
#[test]
fn an_edit_is_admitted_on_the_sheet_named_and_never_on_one_the_core_picks() {
    let mut app = two_sheets();
    let named = app.document_state.admit_edit(Some(path("b.snxsch")));
    assert_eq!(named.expect("b is open"), path("b.snxsch"));
    assert!(app.document_state.admit_edit(None).is_err(), "a is in view");
}

/// The active tails and the history step act on the sheet they are given: `a`
/// is in view, and only `b` changes.
#[test]
fn the_active_tails_and_a_history_step_act_on_the_sheet_named() {
    let mut app = two_sheets();
    let (a, b) = (path("a.snxsch"), path("b.snxsch"));
    let docs = &mut app.document_state;
    let paper = |size: &str| Command::SetPaperSize {
        paper_size: size.to_string(),
    };
    let engine = docs.engines.get_mut(&b).expect("b is open");
    let edited = engine.execute(paper("A3")).expect("the edit runs");
    let patch = edited.patch_pair.expect("a changed paper").document;

    assert!(docs.note_active_edit(Some(&b)));
    assert!(docs.is_document_dirty(&b) && !docs.is_document_dirty(&a));

    let edit = docs.settle_active_sheet(Some(&b), patch, ChangeCause::Edit);
    assert_eq!(changed_sheets(&edit.events), [&b]);

    let step = (docs.step_active_history(&b, true)).expect("b has an engine");
    assert!(step.stepped);
    assert_eq!(changed_sheets(&step.events), [&b]);
    assert!(!docs.is_document_dirty(&b), "back at its save point");
    assert!(
        docs.step_active_history(&path("closed.snxsch"), true)
            .is_none()
    );
}

/// With no sheet named the core picks none, though `a` is in view; the ERC
/// epoch still moves.
#[test]
fn an_edit_noted_on_no_sheet_marks_none_and_moves_the_erc_epoch() {
    let mut app = two_sheets();
    let docs = &mut app.document_state;
    let epoch = docs.sheet_edit_epoch;
    assert!(!docs.note_active_edit(None));
    assert!(!docs.is_document_dirty(&path("a.snxsch")));
    assert_ne!(docs.sheet_edit_epoch, epoch);
}

/// The sheets the `DocumentChanged` events name, in order.
fn changed_sheets(events: &[CoreEvent]) -> Vec<&PathBuf> {
    (events.iter())
        .filter_map(|event| match event {
            CoreEvent::DocumentChanged(changed) => Some(&changed.path),
            CoreEvent::Notice(_) => None,
        })
        .collect()
}

/// No active document, and an edit path with no engine behind it, are the
/// same answer, and neither raises a Messages line.
#[test]
fn an_edit_with_no_engine_behind_it_is_refused_without_a_notice() {
    let (mut empty, _task) = Signex::new();
    let mut unloaded = two_sheets();
    unloaded.document_state.agent_edits.target = Some(path("gone.snxsch"));
    for app in [&mut empty, &mut unloaded] {
        let refusal = admit(app).expect_err("no engine");
        assert_eq!(refusal.reason, "no schematic is open");
        assert!(refusal.notice.is_none(), "{:?}", refusal.notice);
    }
}

/// The target decides, not the active sheet; the notice comes once per
/// opened engine and the reason every time.
#[test]
fn a_read_only_target_is_refused_with_one_notice() {
    let mut app = two_sheets();
    make_read_only(&mut app, "b.snxsch", 101);
    assert!(admit(&mut app).is_ok(), "a is writable");

    app.document_state.agent_edits.target = Some(path("b.snxsch"));
    let first = admit(&mut app).expect_err("read-only");
    assert!(first.reason.contains("b.snxsch"), "{}", first.reason);
    let notice = first.notice.expect("the first refusal raises the line");
    assert_eq!(notice.level, NoticeLevel::Warning);

    let second = admit(&mut app).expect_err("read-only");
    assert_eq!(second.reason, first.reason);
    assert!(second.notice.is_none(), "{:?}", second.notice);
}

/// The previous target comes back on every way out of a run on a named sheet:
/// a change, nothing done, the edit's own refusal, and a refusal before the
/// edit (read-only). With no target before the run and with an edit list's.
#[test]
fn the_previous_target_comes_back_on_every_way_out() {
    for previous in [None, Some(path("a.snxsch"))] {
        let mut app = two_sheets();
        app.document_state.agent_edits.target = previous.clone();
        let b = path("b.snxsch");

        assert!(app.on_edit_target(&b, set_paper), "changed");
        assert_eq!(app.document_state.agent_edits.target, previous, "changed");

        app.on_edit_target(&b, |app| {
            assert_eq!(app.document_state.edit_path(), Some(b.as_path()));
        });
        assert_eq!(app.document_state.agent_edits.target, previous, "idle");

        let refused: Result<(), String> = app.on_edit_target(&b, |_| Err("no".to_string()));
        assert!(refused.is_err());
        assert_eq!(app.document_state.agent_edits.target, previous, "refused");

        make_read_only(&mut app, "b.snxsch", 101);
        // The read-only refusal comes from inside the run on the target; an
        // earlier one would not have set it.
        let CommandOutcome::Disabled { reason } = place_junction_on(&mut app, "b.snxsch") else {
            panic!("a read-only sheet is refused");
        };
        let reason = reason.render_en_us();
        assert!(reason.contains("read-only"), "{reason}");
        assert_eq!(app.document_state.agent_edits.target, previous, "read-only");
    }
}

/// On its own the run owns the repaint: a patch left over from before is
/// dropped, and its own is settled on the named sheet once.
#[test]
fn a_run_of_its_own_settles_only_what_it_owes() {
    let mut app = two_sheets();
    let b = path("b.snxsch");
    app.document_state.agent_edits.owed = DocumentPatch::FULL;
    let turn = app.document_state.begin_edit_target(&b);
    assert_eq!(app.document_state.agent_edits.owed, DocumentPatch::NONE);
    app.document_state.agent_edits.owed = DocumentPatch::NET_COLORS;

    let events = app.document_state.finish_edit_target(turn);

    assert!(
        matches!(events.as_slice(), [CoreEvent::DocumentChanged(changed)]
            if changed.path == b
                && changed.patch == DocumentPatch::NET_COLORS
                && changed.cause == ChangeCause::Edit),
        "{events:?}"
    );
    assert_eq!(app.document_state.agent_edits.owed, DocumentPatch::NONE);
}

/// Inside an edit list the list owns the repaint: what it owed stays owed,
/// the run's patch joins it, and the run settles nothing itself.
#[test]
fn a_run_inside_an_edit_list_leaves_the_repaint_to_the_list() {
    let mut app = two_sheets();
    app.document_state.agent_edits.target = Some(path("a.snxsch"));
    app.document_state.agent_edits.owed = DocumentPatch::NET_COLORS;

    let turn = app.document_state.begin_edit_target(&path("b.snxsch"));
    app.document_state.agent_edits.owed |= DocumentPatch::PAPER;
    let events = app.document_state.finish_edit_target(turn);

    assert!(events.is_empty(), "{events:?}");
    assert_eq!(
        app.document_state.agent_edits.owed,
        DocumentPatch::NET_COLORS | DocumentPatch::PAPER
    );
}
