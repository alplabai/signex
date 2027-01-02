//! Two counts of the write classes (ADR-0008 D10), kept apart:
//! - **declared**: the rows that name a class, from reading the command's
//!   code;
//! - **confirmed**: the declared ones a run has shown to hold, listed in
//!   `testdata/write_footprint_confirmed.txt`.
//!
//! A command gets onto the list by a run of [`RUNS`] and no other way: the
//! check must see it change a document, all its changes covered, with no work
//! left for later, and no file written on the side. What the named document
//! would save must differ too, since a mark alone moves its revision. So a
//! run must name a document, and today an open sheet. A row that declares no
//! class counts as the whole project and is on neither count.
//!
//! What a run does not see, so "confirmed" does not say it: work that starts
//! after the run ended (a later message, a worker), a message it left ready
//! at once (`Task::done`, see `write_check.rs`), and a file written outside
//! the temporary folder of the run.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use signex_commands::catalog::all_metadata;
use signex_engine::{Engine, EngineError};
use signex_types::schematic::{
    Label, LabelType, Point, SchDrawing, SchTimingDiagram, SchematicSheet,
};
use uuid::Uuid;

use super::write_check::RunWrites;
use super::write_check_tests::{
    NAMED, UNDECLARED, app_running, app_with_a, changes_a, changes_a_and_b,
    changes_a_and_leaves_a_task, changes_nothing, request_on, run, writes_a_closed_file,
};
use super::{CommandArgs, CommandRequest};
use crate::app::Signex;
use crate::app::command::operand_handlers::OperandHandler;
use crate::app::command::{Ran, document_operands};
use crate::keymap::AppCommandId;

const CONFIRMED: &str = include_str!("testdata/write_footprint_confirmed.txt");

/// A run to confirm the class of the command it requests: an app over the
/// folder given, and the request. Each should change what the command can
/// change, other documents of the project being open beside it.
type ConfirmingRun = fn(&Path) -> (Signex, CommandRequest);

/// At most one run per command whose row declares a class. Most have none yet:
/// their class is declared and not confirmed.
const RUNS: &[ConfirmingRun] = &[binds_a_timing_lane];

/// `bind_timing_lane` on the sheet `a`: its lane 0, bound to no net, bound to
/// the net CLK of the sheet.
fn binds_a_timing_lane(dir: &Path) -> (Signex, CommandRequest) {
    let id = Uuid::from_u128(0x2326_0001);
    let source = r#"{ signal: [{ name: "clk", wave: "p..." }] }"#;
    let at = Point::new(100.0, 100.0);
    let diagram = SchTimingDiagram::new(id, at, source.to_string(), [0.0, 0.0]);
    let a = SchematicSheet {
        labels: vec![Label::new("CLK", Point::new(0.0, 0.0), LabelType::Net)],
        drawings: vec![SchDrawing::TimingDiagram(diagram)],
        ..Default::default()
    };
    let app = app_with_a(dir, a);
    let document = format!("document={}", dir.join("a.snxsch").display());
    let diagram = format!("id={id}");
    let operands = [document.as_str(), &diagram, "lane=0", "net=CLK"];
    let command = AppCommandId::new("bind_timing_lane").expect("a catalog id");
    let args = (app.parse_operands(&command, &operands)).expect("operands parse");
    (app, CommandRequest::new(command, args))
}

/// The command `confirming` runs, and whether that run confirms its class.
fn confirmed_by(confirming: impl FnOnce(&Path) -> (Signex, CommandRequest)) -> (String, bool) {
    let dir = tempfile::tempdir().expect("temp dir");
    let (mut app, request) = confirming(dir.path());
    let id = request.command.as_str().to_string();
    let is_declared =
        (app.command_metadata(&request.command)).is_some_and(|row| row.write_footprint.is_some());
    let named = (document_operands::named(&app, &request.args).ok()).and_then(|entry| entry.path);
    let state = |app: &Signex| {
        let content = encoded(app, named.as_deref()).expect("a sheet that encodes");
        (content, files(dir.path()).expect("a readable folder"))
    };
    let (content_before, files_before) = state(&app);
    let (_, wrote) = run(&mut app, request);
    let (content, files) = state(&app);
    let has_changed = content_before.is_some() && content.is_some() && content != content_before;
    // The check does not see a file written straight to disk.
    let wrote_a_file = files != files_before;
    let holds = is_declared && wrote == RunWrites::Inside && has_changed && !wrote_a_file;
    (id, holds)
}

/// What the open sheet at `document` would save; `None` when the request
/// names none or another kind of document.
fn encoded(app: &Signex, document: Option<&Path>) -> Result<Option<String>, EngineError> {
    (document.and_then(|path| app.document_state.engines.get(path)))
        .map(Engine::serialize)
        .transpose()
}

/// Every file under `dir`, with its bytes.
fn files(dir: &Path) -> io::Result<BTreeMap<PathBuf, Vec<u8>>> {
    let mut found = BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                folders.push(path);
            } else {
                let bytes = std::fs::read(&path)?;
                found.insert(path, bytes);
            }
        }
    }
    Ok(found)
}

fn listed() -> BTreeSet<String> {
    (CONFIRMED.lines())
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// The list is what the runs confirm today: a run that stops confirming its
/// class, and an id added by hand, fail here. `UPDATE_GOLDEN=1` writes it.
#[test]
fn the_list_of_confirmed_classes_is_what_the_runs_confirm() {
    let confirmed: BTreeSet<String> = (RUNS.iter().copied())
        .map(confirmed_by)
        .filter_map(|(id, holds)| holds.then_some(id))
        .collect();
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/app/command/request/testdata/write_footprint_confirmed.txt"
        );
        let head = CONFIRMED.lines().filter(|line| line.starts_with('#'));
        let ids = confirmed.iter().map(String::as_str);
        let text: String = head.chain(ids).map(|line| format!("{line}\n")).collect();
        std::fs::write(path, text).expect("write the list");
        return;
    }
    assert_eq!(listed(), confirmed);
}

/// The two counts of today. A confirmed class is a declared one; the other
/// way round does not hold.
#[test]
fn the_declared_and_the_confirmed_classes_are_counted_apart() {
    let declared: BTreeSet<String> = all_metadata()
        .filter(|row| row.write_footprint.is_some())
        .map(|row| row.id.to_string())
        .collect();
    let confirmed = listed();
    let undeclared: Vec<&String> = confirmed.difference(&declared).collect();
    assert!(
        undeclared.is_empty(),
        "confirmed, but their rows declare no class: {undeclared:?}"
    );
    let rows = all_metadata().count();
    println!(
        "write classes: {} of {rows} declared, {} of them confirmed by a run",
        declared.len(),
        confirmed.len()
    );
}

/// Changes what the sheet `a` would save, and marks it as any edit does.
fn edits_a(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = Path::new(&app.document_state.projects[0].data.dir).join("a.snxsch");
    let engine = (app.document_state.engines.get_mut(&path)).expect("an open sheet");
    let mut sheet = engine.document().clone();
    sheet.paper_size = "A3".into();
    engine.set_document(sheet);
    changes_a(app, args)
}

fn edits_a_and_changes_b(app: &mut Signex, args: &CommandArgs) -> Ran {
    let _ = edits_a(app, args);
    changes_a_and_b(app, args)
}

fn edits_a_and_leaves_a_task(app: &mut Signex, args: &CommandArgs) -> Ran {
    let _ = edits_a(app, args);
    changes_a_and_leaves_a_task(app, args)
}

fn edits_a_and_writes_a_closed_file(app: &mut Signex, args: &CommandArgs) -> Ran {
    let _ = edits_a(app, args);
    writes_a_closed_file(app, args)
}

/// Only a run that was seen to change documents inside its class, the
/// content of the named one among them, and did nothing the check is blind
/// to, confirms the class. `changes_a` only marks the sheet.
#[test]
fn only_a_seen_change_inside_the_class_confirms_it() {
    let cases: [(OperandHandler, bool); 7] = [
        (edits_a, true),
        (changes_a, false),
        (changes_nothing, false),
        (edits_a_and_changes_b, false),
        (edits_a_and_leaves_a_task, false),
        (writes_a_closed_file, false),
        (edits_a_and_writes_a_closed_file, false),
    ];
    for (at, (handler, expected)) in cases.into_iter().enumerate() {
        let (_, holds) = confirmed_by(|dir| {
            let app = app_running(dir, &NAMED, handler);
            let request = request_on(&app, &NAMED, &dir.join("a.snxsch"));
            (app, request)
        });
        assert_eq!(holds, expected, "case {at}");
    }
}

/// An undeclared row counts as the whole project and is never verified, even
/// by a run that stayed inside it.
#[test]
fn a_row_that_declares_no_class_is_never_confirmed() {
    let (id, holds) = confirmed_by(|dir| {
        let app = app_running(dir, &UNDECLARED, edits_a);
        let request = request_on(&app, &UNDECLARED, &dir.join("a.snxsch"));
        (app, request)
    });
    assert_eq!((id.as_str(), holds), (UNDECLARED.id, false));
}
