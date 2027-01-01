//! #3489: a rail refusal whose reason follows a full sheet path keeps the
//! reason in Messages. Each project lives in a folder whose path is over 100
//! bytes, so the reason lands past the 160-byte cut of a log record.

use std::path::Path;

use signex_types::schematic::Symbol;

use super::{CLOSED_PORT, PORT, power_port, project, read_sheet, rename};
use crate::app::Signex;
use crate::app::rail_rename::{RailProblem, RailRename};
use crate::test_scope::OwnLines;

/// A temp folder whose sheet paths are over 100 bytes, and the Messages
/// lines this thread logs from now on.
fn long_dir() -> (tempfile::TempDir, OwnLines) {
    let caught = OwnLines::begin();
    let dir = tempfile::Builder::new()
        .prefix(&"rail-rename-3489-".repeat(6))
        .tempdir()
        .expect("tempdir");
    let sheet = dir.path().join("child.snxsch");
    assert!(sheet.as_os_str().len() > 100, "{}", sheet.display());
    (dir, caught)
}

/// The rail refusal for the typed name `new`, among the lines `caught`
/// holds, ends with `why`, after the sheet path in `dir`. Fluent's isolation
/// marks are taken out. The refusal is logged on this thread, in `update`.
fn assert_refused_because(caught: &OwnLines, dir: &Path, new: &str, why: &str) {
    let head = format!("was not renamed to {new} on any sheet: ");
    let line = (caught.messages().into_iter())
        .map(|message| message.replace(['\u{2068}', '\u{2069}'], ""))
        .find(|text| text.contains(&head))
        .expect("the refusal is in Messages");
    let folder = dir.file_name().expect("a folder").to_string_lossy();
    assert!(line.contains(folder.as_ref()), "names the sheet: {line}");
    assert!(line.ends_with(why), "keeps the reason: {line}");
}

#[test]
fn an_unreadable_sheet_says_why_after_a_long_path() {
    let (dir, caught) = long_dir();
    let (mut app, _top, child) = project(&dir, power_port(CLOSED_PORT, "+3V3"));
    std::fs::write(&child, "not a sheet").expect("break the child");

    rename(&mut app, "+3V3_UNREADABLE");

    assert_refused_because(
        &caught,
        dir.path(),
        "+3V3_UNREADABLE",
        "child.snxsch could not be read, so it may hold a port of this rail.",
    );
}

/// The second project lists and roots only the child sheet, as the font
/// Replace's shared-sheet test does, so `top` keeps one owner.
#[test]
fn a_sheet_shared_with_another_project_says_why_after_a_long_path() {
    let (dir, caught) = long_dir();
    let (mut app, top, _child) = project(&dir, power_port(CLOSED_PORT, "+3V3"));
    let mut second = app.document_state.projects[0].clone();
    second.id = app.document_state.mint_project_id();
    second.path = dir.path().join("Other3489.snxprj");
    second.data.name = "Other 3489".to_string();
    let mut page = second.data.sheets[0].clone();
    page.filename = "child.snxsch".to_string();
    second.data.sheets = vec![page];
    second.data.schematic_root = Some("child.snxsch".to_string());
    let first = app.document_state.projects[0].id;
    app.document_state.projects.push(second);
    assert_eq!(
        app.document_state.document_project(&top).map(|p| p.id),
        Some(first),
        "top has one owner"
    );

    rename(&mut app, "+3V3_SHARED");

    assert_refused_because(
        &caught,
        dir.path(),
        "+3V3_SHARED",
        "child.snxsch is also part of another open project, whose rail would split.",
    );
}

#[test]
fn a_sheet_being_saved_says_why_after_a_long_path() {
    let (dir, caught) = long_dir();
    let (mut app, _top, child) = project(&dir, power_port(CLOSED_PORT, "+3V3"));
    let _saving = app.document_state.document_saves.begin_work(child);

    rename(&mut app, "+3V3_BUSY");

    assert_refused_because(
        &caught,
        dir.path(),
        "+3V3_BUSY",
        "child.snxsch is being saved or moved.",
    );
}

/// The child is held by an engine whose sheet a newer Signex wrote.
#[test]
fn a_read_only_sheet_says_why_after_a_long_path() {
    let (dir, caught) = long_dir();
    let (mut app, _top, child) = project(&dir, power_port(CLOSED_PORT, "+3V3"));
    let mut newer = read_sheet(&child);
    newer.unknown.newer_minor_source = Some("snxsch/1.99".into());
    let engine = signex_engine::Engine::new_with_path(newer, Some(child.clone())).expect("engine");
    app.document_state.insert_engine(child, engine);

    rename(&mut app, "+3V3_READ_ONLY");

    assert_refused_because(
        &caught,
        dir.path(),
        "+3V3_READ_ONLY",
        "child.snxsch opens read-only.",
    );
}

/// A sheet of the rail that could not be loaded: every member the rename
/// writes is held by an engine or has the copy the read took, and loading a
/// copy cannot fail, so no flow reaches it. The refusal is said directly.
#[test]
fn a_sheet_not_loaded_says_why_after_a_long_path() {
    let (dir, caught) = long_dir();
    let child = dir.path().join("child.snxsch");
    let (app, _task) = Signex::new();
    let rename = RailRename::new(
        dir.path().join("top.snxsch"),
        PORT,
        "+3V3".into(),
        "+3V3_NOT_LOADED".into(),
    );

    app.refuse_rail(&rename, &RailProblem::NotLoaded(child));

    assert_refused_because(
        &caught,
        dir.path(),
        "+3V3_NOT_LOADED",
        "child.snxsch could not be loaded.",
    );
}

#[test]
fn a_locked_port_says_why_after_a_long_path() {
    let (dir, caught) = long_dir();
    let locked = Symbol {
        locked: true,
        ..power_port(CLOSED_PORT, "+3V3")
    };
    let (mut app, _top, _child) = project(&dir, locked);

    rename(&mut app, "+3V3_LOCKED");

    assert_refused_because(
        &caught,
        dir.path(),
        "+3V3_LOCKED",
        "child.snxsch refused the change; a locked port holds the rail, or the sheet could not be edited.",
    );
}
