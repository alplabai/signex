//! #1283 — snippets and templates through the app: the headless path the CLI
//! and an agent take (save, list, place, a template for a new project), and
//! the GUI path (Save as Snippet on the selection, Place Snippet's dialog).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind, Symbol, Wire};
use uuid::Uuid;

use super::{ListAnswer, listing_answer};
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue, translator};
use crate::app::handlers::document_files::new_project::{
    NewProjectLayout, NewProjectPlan, RuleSeed, write_new_project_files_with,
};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, PlacementExtrasMsg, Signex};
use crate::keymap::AppCommandId;
use signex_types::reuse::{ReuseEntry, ReuseKind, ReuseListing, ReuseScope};

const PART: Uuid = Uuid::from_u128(0x51);
const WIRE: Uuid = Uuid::from_u128(0x52);

fn sheet() -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        symbols: vec![Symbol {
            uuid: PART,
            lib_id: "Device:R".to_string(),
            reference: "R7".to_string(),
            position: Point::new(25.4, 25.4),
            ..Default::default()
        }],
        wires: vec![Wire {
            uuid: WIRE,
            start: Point::new(25.4, 25.4),
            end: Point::new(38.1, 25.4),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A project in `dir` with `main.snxsch` open in it.
fn app_in(dir: &Path) -> Signex {
    let mut app = app_workspace(&dir.to_string_lossy(), &["main.snxsch"]);
    app.ui_state.first_run_tour_open = false;
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 2.54;
    add_sheet_with(&mut app, &dir.join("main.snxsch"), sheet());
    app
}

/// `command` with `operands`, as a headless run gives it, settled.
fn run(app: &mut Signex, command: &str, operands: &[String]) -> CommandOutcome {
    let id = AppCommandId::new(command).expect("a catalog id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = if refs.is_empty() {
        CommandArgs::none()
    } else {
        CommandArgs::parse_operands(&id, &refs).expect("operands")
    };
    let (outcome, task) = app.run_headless_command_in_test(&id, args);
    settle(app, task);
    outcome
}

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn parts_on_sheet(app: &Signex) -> usize {
    app.document_state
        .active_engine()
        .expect("engine")
        .document()
        .symbols
        .len()
}

fn ids() -> String {
    format!("ids={PART},{WIRE}")
}

#[test]
fn a_snippet_is_saved_listed_and_placed_as_one_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let file = dir.path().join("snippets").join("divider.snxsch");

    let saved = answered(run(
        &mut app,
        "save_snippet",
        &["name=divider".into(), ids()],
    ));
    assert_eq!(saved["name"], "divider");
    assert_eq!(saved["scope"], "project");
    assert_eq!(saved["items"], 2);
    assert_eq!(saved["file"], json!(file));
    let text = std::fs::read_to_string(&file).expect("the snippet file");
    let stored = signex_types::format::SnxSchematic::parse(&text)
        .expect("a sheet")
        .sheet;
    assert_eq!(stored.symbols.len(), 1);
    assert_eq!(stored.wires.len(), 1);

    let listed = answered(run(&mut app, "list_snippets", &[]));
    let snippets = listed["snippets"].as_array().expect("a list");
    assert!(
        snippets
            .iter()
            .any(|s| s["name"] == "divider" && s["scope"] == "project"),
        "{listed}"
    );
    assert_eq!(listed["folders"]["project"], json!(dir.path()));

    let placed = answered(run(
        &mut app,
        "place_snippet",
        &["name=divider".into(), "at=50.8,50.8".into()],
    ));
    assert_eq!(placed["placed"], 2);
    assert_eq!(placed["scope"], "project");
    assert_eq!(parts_on_sheet(&app), 2);
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(parts_on_sheet(&app), 1, "one undo step takes it away");
}

#[test]
fn a_snippet_of_a_taken_name_is_replaced_only_with_overwrite() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let file = dir.path().join("snippets").join("pair.snxsch");
    answered(run(&mut app, "save_snippet", &["name=pair".into(), ids()]));
    let first = std::fs::read(&file).expect("first write");

    let why = refusal(run(
        &mut app,
        "save_snippet",
        &["name=pair".into(), format!("ids={WIRE}")],
    ));
    assert!(why.contains("overwrite=true"), "{why}");
    assert_eq!(
        std::fs::read(&file).expect("kept"),
        first,
        "the file is kept"
    );

    let again = answered(run(
        &mut app,
        "save_snippet",
        &[
            "name=pair".into(),
            format!("ids={WIRE}"),
            "overwrite=true".into(),
        ],
    ));
    assert_eq!(again["items"], 1);
    assert_ne!(std::fs::read(&file).expect("replaced"), first);
}

/// Snippet `ldo` saved in `app`'s project and renamed on disk to
/// `snippets/ldo.SNXSCH`; that path.
fn upper_case_ldo(app: &mut Signex, dir: &Path) -> PathBuf {
    answered(run(app, "save_snippet", &["name=ldo".into(), ids()]));
    let folder = dir.join("snippets");
    let real = folder.join("ldo.SNXSCH");
    std::fs::rename(folder.join("ldo.snxsch"), &real).expect("renamed");
    real
}

/// The files of `dir`'s snippet folder, by name.
fn snippet_files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.join("snippets"))
        .expect("listed")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

/// #3756: with `ldo.SNXSCH` there, saving snippet `ldo` works on that file
/// (refused without `overwrite`, replaced with it) and never makes a second
/// file `ldo.snxsch`.
#[test]
fn a_snippet_save_finds_the_file_in_any_extension_case() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let real = upper_case_ldo(&mut app, dir.path());
    let first = std::fs::read(&real).expect("first write");

    let why = refusal(run(
        &mut app,
        "save_snippet",
        &["name=ldo".into(), format!("ids={WIRE}")],
    ));
    assert!(why.contains("overwrite=true"), "{why}");
    assert_eq!(snippet_files(dir.path()), ["ldo.SNXSCH"]);
    assert_eq!(std::fs::read(&real).expect("kept"), first);

    answered(run(
        &mut app,
        "save_snippet",
        &[
            "name=ldo".into(),
            format!("ids={WIRE}"),
            "overwrite=true".into(),
        ],
    ));
    assert_eq!(snippet_files(dir.path()), ["ldo.SNXSCH"]);
    assert_ne!(std::fs::read(&real).expect("replaced"), first);
}

/// #3756: an overwrite of `ldo.SNXSCH` names that file, the one written, in
/// the answer and in Messages, never the `ldo.snxsch` asked for.
#[test]
fn a_snippet_overwrite_names_the_file_it_wrote() {
    // Before the save: an Info line logged with no logger installed is lost.
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let real = upper_case_ldo(&mut app, dir.path());

    let saved = answered(run(
        &mut app,
        "save_snippet",
        &[
            "name=ldo".into(),
            format!("ids={WIRE}"),
            "overwrite=true".into(),
        ],
    ));
    assert_eq!(saved["file"], json!(real));
    assert!(crate::diagnostics::said_whole(&real, ": 1 objects"));
    assert_eq!(snippet_files(dir.path()), ["ldo.SNXSCH"]);
}

/// #3756: `place_snippet name=ldo` places the snippet in
/// `snippets/ldo.SNXSCH`, read through its real file.
#[test]
fn a_snippet_with_an_upper_case_extension_is_placed_by_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    upper_case_ldo(&mut app, dir.path());

    let placed = answered(run(
        &mut app,
        "place_snippet",
        &["name=ldo".into(), "at=50.8,50.8".into()],
    ));
    assert_eq!(placed["placed"], 2);
    assert_eq!(parts_on_sheet(&app), 2);
    assert_eq!(snippet_files(dir.path()), ["ldo.SNXSCH"]);
}

/// #3780: with `snippets/ldo.SNXSCH` open in a tab with edits not saved,
/// `place_snippet name=ldo` places the tab's content, not the file on disk:
/// the read plan and the placement look the open sheet up by the file the
/// listing found, not by the entry path `ldo.snxsch`.
#[test]
fn a_snippet_open_in_a_tab_is_placed_from_the_tab_not_the_disk() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let real = upper_case_ldo(&mut app, dir.path());
    let on_disk = std::fs::read(&real).expect("on disk");
    let mut edited = sheet();
    edited.wires.push(Wire {
        uuid: Uuid::from_u128(0x53),
        start: Point::new(38.1, 25.4),
        end: Point::new(38.1, 38.1),
        ..Default::default()
    });
    add_sheet_with(&mut app, &real, edited);
    add_sheet_with(&mut app, &dir.path().join("main.snxsch"), sheet());

    let placed = answered(run(
        &mut app,
        "place_snippet",
        &["name=ldo".into(), "at=50.8,50.8".into()],
    ));
    assert_eq!(
        placed["placed"], 3,
        "the tab's three objects, not the file's two"
    );
    assert_eq!(placed["file"], json!(real));
    assert_eq!(std::fs::read(&real).expect("kept"), on_disk);
    assert_eq!(snippet_files(dir.path()), ["ldo.SNXSCH"]);
}

/// #3756: a snippet file made outside the app after the last listing is
/// still found by name: the command lists the folders again first, so the
/// listing it looks the name up in is never stale.
#[test]
fn a_snippet_made_outside_since_the_last_listing_is_placed_by_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    answered(run(&mut app, "save_snippet", &["name=ldo".into(), ids()]));
    let folder = dir.path().join("snippets");
    let kept = dir.path().join("ldo.kept");
    std::fs::rename(folder.join("ldo.snxsch"), &kept).expect("moved out");
    let listed = answered(run(&mut app, "list_snippets", &[]));
    let snippets = listed["snippets"].as_array().expect("a list");
    assert!(
        !snippets
            .iter()
            .any(|s| s["name"] == "ldo" && s["scope"] == "project"),
        "{listed}"
    );
    let real = folder.join("ldo.SNXSCH");
    std::fs::rename(&kept, &real).expect("made outside the app");

    let placed = answered(run(
        &mut app,
        "place_snippet",
        &["name=ldo".into(), "at=50.8,50.8".into()],
    ));
    assert_eq!(placed["placed"], 2);
    assert_eq!(placed["file"], json!(real));
    assert_eq!(parts_on_sheet(&app), 2);
}

/// Snippet `R7` (the name Save as Snippet gives the part and the wire)
/// saved in `app`'s project and renamed on disk to `snippets/R7.SNXSCH`;
/// that path.
fn upper_case_r7(app: &mut Signex, dir: &Path) -> PathBuf {
    answered(run(app, "save_snippet", &["name=R7".into(), ids()]));
    let folder = dir.join("snippets");
    let real = folder.join("R7.SNXSCH");
    std::fs::rename(folder.join("R7.snxsch"), &real).expect("renamed");
    real
}

/// Save as Snippet on the part and the wire, as the menu runs it, settled.
fn save_selection_from_menu(app: &mut Signex) {
    app.interaction_state.active_canvas_mut().selected = vec![
        SelectedItem::new(PART, SelectedKind::Symbol),
        SelectedItem::new(WIRE, SelectedKind::Wire),
    ];
    let task = app.update(Message::Edit(EditMsg::Extras(
        PlacementExtrasMsg::SnippetSaveRequested,
    )));
    settle(app, task);
}

/// #3756: with `R7.SNXSCH` there, Save as Snippet on R7 is refused as a
/// taken name, as it is for `R7.snxsch`, and makes no second file. The
/// Snippets panel was never shown, so the Model holds no listing: the save
/// lists the folders first.
#[test]
fn save_as_snippet_finds_the_file_in_any_extension_case_with_no_listing_shown() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let real = upper_case_r7(&mut app, dir.path());
    let first = std::fs::read(&real).expect("first write");
    assert!(app.ui_state.snippets.listing.is_none());

    save_selection_from_menu(&mut app);
    assert_eq!(snippet_files(dir.path()), ["R7.SNXSCH"]);
    assert_eq!(std::fs::read(&real).expect("kept"), first);
    assert!(crate::diagnostics::said_whole(&real, "overwrite=true"));
}

/// #3756: a Snippets panel listing read before `R7.SNXSCH` was made outside
/// the app does not decide Save as Snippet's file: the save lists the
/// folders again first, and makes no second file.
#[test]
fn save_as_snippet_lists_again_over_a_stale_panel_listing() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let real = upper_case_r7(&mut app, dir.path());
    let first = std::fs::read(&real).expect("first write");
    let stale = crate::app::snippets_panel::SnippetListing::default();
    app.ui_state.snippets.listing = Some(std::sync::Arc::new(stale));

    save_selection_from_menu(&mut app);
    assert_eq!(snippet_files(dir.path()), ["R7.SNXSCH"]);
    assert_eq!(std::fs::read(&real).expect("kept"), first);
    assert!(crate::diagnostics::said_whole(&real, "overwrite=true"));
}

/// #3778: the person's save over `ldo.SNXSCH` (Save as Snippet's operands
/// with `overwrite`) lists the folders first, so it answers nothing before
/// the name is looked up; run again on the listing it answers with the file
/// it writes, and Messages names that file, never the `ldo.snxsch` asked for.
#[test]
fn a_snippet_save_from_the_view_names_the_file_it_wrote() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let real = upper_case_ldo(&mut app, dir.path());
    let operands = vec![
        ("name", OperandValue::Text("ldo".to_string())),
        ("ids", OperandValue::Targets(vec![WIRE])),
        ("overwrite", OperandValue::Bool(true)),
    ];

    let main = dir.path().join("main.snxsch");
    let (outcome, task) = translator::run(&mut app, "save_snippet", &main, operands);
    assert!(
        matches!(outcome, CommandOutcome::Deferred { .. }),
        "{outcome:?}"
    );
    settle(&mut app, task);
    assert!(crate::diagnostics::said_whole(&real, ": 1 objects"));
    assert_eq!(snippet_files(dir.path()), ["ldo.SNXSCH"]);

    let listing = ReuseListing {
        entries: vec![ReuseEntry {
            name: "ldo".to_string(),
            kind: ReuseKind::Snippet,
            scope: ReuseScope::Project,
            file: real.clone(),
        }],
        ..ReuseListing::default()
    };
    let previous = app
        .document_state
        .swap_reuse_listing(Some(std::sync::Arc::new(listing)));
    let id = AppCommandId::new("save_snippet").expect("a catalog id");
    let ids = format!("ids={WIRE}");
    let args = CommandArgs::parse_operands(&id, &["name=ldo", ids.as_str(), "overwrite=true"])
        .expect("operands");
    let (outcome, task) = translator::rerun(&mut app, &id, &args);
    app.document_state.swap_reuse_listing(previous);
    assert_eq!(answered(outcome)["file"], json!(real));
    settle(&mut app, task);
    assert_eq!(snippet_files(dir.path()), ["ldo.SNXSCH"]);
}

const OTHER_PART: Uuid = Uuid::from_u128(0x61);
const OTHER_WIRE: Uuid = Uuid::from_u128(0x62);

/// `app` with a second project in `other`, listing `b.snxsch`, open but not
/// in view (the sheet of `app_in` is back in view); that sheet's path.
fn other_project_not_in_view(app: &mut Signex, dir: &Path, other: &Path) -> PathBuf {
    let mut project = app_workspace(&other.to_string_lossy(), &["b.snxsch"])
        .document_state
        .projects
        .remove(0);
    project.id = app.document_state.mint_project_id();
    project.path = other.join("ProjectB.snxprj");
    project.data.name = "ProjectB".to_string();
    app.document_state.projects.push(project);
    let mut b = sheet();
    b.symbols[0].uuid = OTHER_PART;
    b.wires[0].uuid = OTHER_WIRE;
    let sheet_b = other.join("b.snxsch");
    add_sheet_with(app, &sheet_b, b);
    add_sheet_with(app, &dir.join("main.snxsch"), sheet());
    sheet_b
}

/// #3756: `save_snippet document=..` on a sheet of a project not in view
/// finds that project's `ldo.SNXSCH`: the listing reads the folder the
/// command names, not only the ones in view.
#[test]
fn a_snippet_save_on_a_project_not_in_view_finds_the_file_in_any_extension_case() {
    let dir = tempfile::tempdir().expect("tempdir");
    let other = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let sheet_b = other_project_not_in_view(&mut app, dir.path(), other.path());
    let document = format!("document={}", sheet_b.display());
    let ids = format!("ids={OTHER_PART},{OTHER_WIRE}");
    answered(run(
        &mut app,
        "save_snippet",
        &["name=ldo".into(), document.clone(), ids.clone()],
    ));
    let folder = other.path().join("snippets");
    let real = folder.join("ldo.SNXSCH");
    std::fs::rename(folder.join("ldo.snxsch"), &real).expect("renamed");

    let why = refusal(run(
        &mut app,
        "save_snippet",
        &["name=ldo".into(), document.clone(), ids.clone()],
    ));
    assert!(why.contains("overwrite=true"), "{why}");
    assert_eq!(snippet_files(other.path()), ["ldo.SNXSCH"]);

    let saved = answered(run(
        &mut app,
        "save_snippet",
        &["name=ldo".into(), document, ids, "overwrite=true".into()],
    ));
    assert_eq!(saved["file"], json!(real));
    assert_eq!(snippet_files(other.path()), ["ldo.SNXSCH"]);
}

/// #3756: `place_snippet document=..` on a sheet of a project not in view
/// places that project's `ldo.SNXSCH` on that sheet: the listing reads the
/// folder the command names, not only the ones in view.
#[test]
fn a_snippet_place_on_a_project_not_in_view_finds_the_file_in_any_extension_case() {
    let dir = tempfile::tempdir().expect("tempdir");
    let other = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let sheet_b = other_project_not_in_view(&mut app, dir.path(), other.path());
    let document = format!("document={}", sheet_b.display());
    let ids = format!("ids={OTHER_PART},{OTHER_WIRE}");
    answered(run(
        &mut app,
        "save_snippet",
        &["name=ldo".into(), document.clone(), ids],
    ));
    let folder = other.path().join("snippets");
    let real = folder.join("ldo.SNXSCH");
    std::fs::rename(folder.join("ldo.snxsch"), &real).expect("renamed");

    let placed = answered(run(
        &mut app,
        "place_snippet",
        &["name=ldo".into(), document, "at=50.8,50.8".into()],
    ));
    assert_eq!(placed["placed"], 2);
    assert_eq!(placed["file"], json!(real));
    let on_b = app.document_state.engines.get(&sheet_b).expect("sheet b");
    assert_eq!(on_b.document().symbols.len(), 2);
    assert_eq!(snippet_files(other.path()), ["ldo.SNXSCH"]);
}

/// `app_in` with a loose sheet open behind `main.snxsch`, which holds the
/// same objects; the paths of `main` and of the loose sheet.
fn app_with_a_loose_sheet_behind(dir: &Path) -> (Signex, PathBuf, PathBuf) {
    let mut app = app_in(dir);
    let main = dir.join("main.snxsch");
    let loose = dir.join("elsewhere").join("loose.snxsch");
    add_sheet_with(&mut app, &loose, sheet());
    assert!(app.open_or_focus_sheet_path(main.clone()), "main in view");
    (app, main, loose)
}

/// `command` asked for on the sheet in view without a `document`, and
/// `meanwhile` done before the listing it waits for lands.
fn run_with(
    app: &mut Signex,
    command: &str,
    operands: &[&str],
    meanwhile: impl FnOnce(&mut Signex),
) -> CommandOutcome {
    let id = AppCommandId::new(command).expect("a catalog id");
    let args = CommandArgs::parse_operands(&id, operands).expect("operands");
    let (CommandOutcome::Deferred { ticket }, task) = app.run_operands(&id, &args) else {
        panic!("{command} waits for the listing");
    };
    meanwhile(app);
    app.settle_deferred(ticket, task).0
}

/// A snippet command that names no `document` belongs to the sheet it was
/// asked for on, also when another sheet is in view once the folders are
/// listed (#2326).
#[test]
fn a_snippet_command_stays_on_its_sheet_when_the_view_changes_during_the_listing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, main, loose) = app_with_a_loose_sheet_behind(dir.path());
    let show_loose = |app: &mut Signex| {
        assert!(app.open_or_focus_sheet_path(loose.clone()), "loose in view");
    };

    let ids = ids();
    let saved = run_with(&mut app, "save_snippet", &["name=ldo", &ids], show_loose);
    assert_eq!(answered(saved)["document"], json!(main));

    assert!(app.open_or_focus_sheet_path(main.clone()), "main in view");
    let operands = ["name=ldo", "at=50.8,50.8"];
    let placed = run_with(&mut app, "place_snippet", &operands, show_loose);
    assert_eq!(answered(placed)["placed"], 2);
    let parts = |sheet: &Path| app.document_state.engines[sheet].document().symbols.len();
    assert_eq!((parts(&main), parts(&loose)), (2, 1));
    assert_eq!(app.document_state.active_path, Some(loose.clone()));
}

/// The sheet closed while the folders were listed: refused, and the sheet
/// that came in view is not touched.
#[test]
fn a_snippet_command_whose_sheet_closed_during_the_listing_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (command, operand) in [
        ("place_snippet", "at=50.8,50.8".to_string()),
        ("save_snippet", ids()),
    ] {
        let (mut app, main, loose) = app_with_a_loose_sheet_behind(dir.path());
        let revision = app.document_state.engines[&loose].revision();
        let outcome = run_with(&mut app, command, &["name=ldo", &operand], |app| {
            close_sheet(app, &main);
        });

        let why = refusal(outcome);
        assert!(why.contains("is no longer open"), "{command}: {why}");
        let engine = &app.document_state.engines[&loose];
        assert_eq!(engine.revision(), revision, "{command}: the other sheet");
        assert!(!dir.path().join("snippets").exists(), "{command}: no file");
    }
}

/// Close every tab of the unchanged sheet at `path`.
fn close_sheet(app: &mut Signex, path: &Path) {
    while let Some(index) = (app.document_state.tabs.iter()).position(|tab| tab.path == path) {
        let _closed = app.close_tab_now(index);
    }
    assert!(!app.document_state.engines.contains_key(path), "closed");
}

#[test]
fn snippet_commands_refuse_what_they_cannot_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let why = refusal(run(&mut app, "save_snippet", &["name=../up".into(), ids()]));
    assert!(why.contains("cannot name a snippet"), "{why}");
    let why = refusal(run(
        &mut app,
        "save_snippet",
        &["name=x".into(), "scope=team".into(), ids()],
    ));
    assert!(why.contains("`project` or `library`"), "{why}");
    let why = refusal(run(
        &mut app,
        "place_snippet",
        &["name=missing".into(), "at=50.8,50.8".into()],
    ));
    assert!(why.contains("no snippet named missing"), "{why}");
    assert_eq!(parts_on_sheet(&app), 1, "nothing was placed");
    let why = refusal(run(&mut app, "list_templates", &["kind=board".into()]));
    assert!(why.contains("`sheet` or `project`"), "{why}");
}

/// The GUI's Save as Snippet: the selection, named after its designators,
/// saved through the operand handler.
#[test]
fn save_as_snippet_saves_the_selection_named_after_its_parts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    app.interaction_state.active_canvas_mut().selected = vec![
        SelectedItem::new(PART, SelectedKind::Symbol),
        SelectedItem::new(WIRE, SelectedKind::Wire),
    ];
    let task = app.update(Message::Edit(EditMsg::Extras(
        PlacementExtrasMsg::SnippetSaveRequested,
    )));
    settle(&mut app, task);
    assert!(translator::ran("save_snippet"));
    assert!(dir.path().join("snippets").join("R7.snxsch").is_file());
}

#[test]
fn save_as_snippet_with_nothing_selected_writes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let task = app.update(Message::Edit(EditMsg::Extras(
        PlacementExtrasMsg::SnippetSaveRequested,
    )));
    settle(&mut app, task);
    assert!(!dir.path().join("snippets").exists());
}

/// The menu, key and palette rows reach the slice's own messages.
#[test]
fn the_gui_rows_open_the_snippet_dialog_and_save_the_selection() {
    let bridged = |id: &str| {
        let command = AppCommandId::new(id).expect("an id");
        crate::app::command::bridge::core_to_message(&command, &CommandArgs::none())
    };
    assert!(matches!(
        bridged("place_snippet"),
        Some(Message::Edit(EditMsg::Extras(
            PlacementExtrasMsg::SnippetRequested
        )))
    ));
    assert!(matches!(
        bridged("save_snippet"),
        Some(Message::Edit(EditMsg::Extras(
            PlacementExtrasMsg::SnippetSaveRequested
        )))
    ));
}

#[test]
fn a_template_listing_names_each_kind_and_scope() {
    let entry = |name: &str, kind, scope| ReuseEntry {
        name: name.into(),
        kind,
        scope,
        file: PathBuf::from(name),
    };
    let listing = ReuseListing {
        entries: vec![
            entry("A4", ReuseKind::SheetTemplate, ReuseScope::Project),
            entry("power", ReuseKind::ProjectTemplate, ReuseScope::Library),
        ],
        unreadable: vec!["x: denied".into()],
    };
    let folders = [(ReuseScope::Library, PathBuf::from("lib"))];
    let answer = listing_answer(ListAnswer::Templates, &listing, &folders);
    assert_eq!(
        answer,
        json!({
            "templates": [
                {"name": "A4", "kind": "sheet", "scope": "project", "file": "A4"},
                {"name": "power", "kind": "project", "scope": "library", "file": "power"},
            ],
            "unreadable": ["x: denied"],
            "folders": {"project": null, "library": "lib"},
        })
    );
    let snippets = listing_answer(ListAnswer::Snippets, &listing, &folders);
    assert_eq!(snippets["snippets"], json!([]));
}

#[test]
fn list_templates_reads_the_projects_sheet_templates() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let folder = ReuseKind::SheetTemplate.folder(dir.path());
    std::fs::create_dir_all(&folder).expect("folder");
    std::fs::write(folder.join("A4 frame.snxsch"), "").expect("template");
    let listed = answered(run(&mut app, "list_templates", &["kind=sheet".into()]));
    let templates = listed["templates"].as_array().expect("a list");
    assert!(
        templates
            .iter()
            .any(|t| t["name"] == "A4 frame" && t["kind"] == "sheet" && t["scope"] == "project"),
        "{listed}"
    );
    assert!(templates.iter().all(|t| t["kind"] == "sheet"));
}

/// A project template: its settings and its first sheet's frame go to the
/// new project; a template that cannot be read makes nothing.
#[test]
fn a_new_project_from_a_template_takes_its_settings_and_frame() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let template = tmp.path().join("power");
    std::fs::create_dir_all(&template).expect("template folder");
    let file = template.join("power.snxprj");
    let mut data = signex_types::project::parse_project_bytes(
        &file,
        b"",
        signex_types::project::files_on_disk(&file),
    )
    .expect("blank");
    data.parameters
        .insert("company".to_string(), "Alp Lab".to_string());
    data.schematic_root = Some("power.snxsch".to_string());
    signex_types::project::write_project(&file, &data).expect("template project");
    let mut frame = SchematicSheet {
        uuid: Uuid::now_v7(),
        version: 1,
        paper_size: "A2".to_string(),
        ..Default::default()
    };
    frame
        .title_block
        .insert("title".to_string(), "Power stage".to_string());
    let text = signex_types::format::SnxSchematic::new(frame)
        .write_string()
        .expect("encodes");
    std::fs::write(template.join("power.snxsch"), text).expect("template sheet");

    let seed = RuleSeed {
        dir: Some(tmp.path().join("no-library-yet")),
        ..RuleSeed::default()
    };
    let plan = NewProjectPlan {
        layout: NewProjectLayout::NamedFolder,
        setup: None,
        template: Some(template.clone()),
        extension_data: Default::default(),
    };
    let written = write_new_project_files_with(&tmp.path().join("Demo.snxprj"), &seed, &plan)
        .expect("the project is made");
    let made = signex_types::project::parse_project(&written).expect("reads");
    assert_eq!(made.parameters["company"], "Alp Lab");
    let sheet_file = written.with_extension("snxsch");
    let text = std::fs::read_to_string(&sheet_file).expect("the first sheet");
    let sheet = signex_types::format::SnxSchematic::parse(&text)
        .expect("a sheet")
        .sheet;
    assert_eq!(sheet.paper_size, "A2");
    assert_eq!(sheet.title_block["title"], "Power stage");

    let missing = NewProjectPlan {
        template: Some(tmp.path().join("none")),
        ..plan
    };
    let other = tmp.path().join("Other.snxprj");
    assert!(write_new_project_files_with(&other, &seed, &missing).is_err());
    assert!(!tmp.path().join("Other").exists(), "nothing is made");
}

/// #3489: a snippet that could not be written keeps its reason in Messages
/// after a long file path.
#[test]
fn a_snippet_not_written_says_why_after_a_long_path() {
    let (mut app, _task) = Signex::new();
    let file = crate::diagnostics::long_test_dir().join("Divider.snxsnip");
    let saved = super::SavedSnippet {
        name: "Divider".to_string(),
        scope: ReuseScope::Project,
        file: file.clone(),
        items: 2,
        document: PathBuf::from("/w/top.snxsch"),
    };

    let _task = app.snippet_written(saved, Err("disk full zq3489".to_string()), None);

    assert!(crate::diagnostics::said_whole(&file, ": disk full zq3489"));
}

/// #3456, mockup row 216: a project template brings its sheets and its
/// board. The sheet it starts at becomes the new project's first sheet with
/// its circuit, the others are copied under their names with new ids, the
/// board is named after the project; a listed sheet that is missing makes
/// nothing.
#[test]
fn a_new_project_from_a_template_takes_its_sheets_and_board() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let template = tmp.path().join("buck");
    std::fs::create_dir_all(&template).expect("template folder");
    let file = template.join("buck.snxprj");
    let mut data =
        signex_types::project::parse_project_bytes(&file, b"", |_| false).expect("blank");
    data.schematic_root = Some("power.snxsch".to_string());
    data.sheets = ["power.snxsch", "feedback.snxsch"]
        .into_iter()
        .map(|name| serde_json::from_value(json!({"name": name, "filename": name})).expect("entry"))
        .collect();
    data.pcb_file = Some("buck.snxpcb".to_string());
    signex_types::project::write_project(&file, &data).expect("template project");
    let feedback_id = Uuid::now_v7();
    let write_sheet = |name: &str, id: Uuid, wires: Vec<Wire>| {
        let sheet = SchematicSheet {
            uuid: id,
            version: 1,
            paper_size: "A3".to_string(),
            wires,
            ..Default::default()
        };
        let text = signex_types::format::SnxSchematic::new(sheet)
            .write_string()
            .expect("encodes");
        std::fs::write(template.join(name), text).expect("template sheet");
    };
    let wire = Wire {
        uuid: WIRE,
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 0.0),
        ..Default::default()
    };
    write_sheet("power.snxsch", Uuid::now_v7(), vec![wire]);
    write_sheet("feedback.snxsch", feedback_id, Vec::new());
    std::fs::write(template.join("buck.snxpcb"), b"board bytes").expect("board");

    let seed = RuleSeed {
        dir: Some(tmp.path().join("no-library-yet")),
        ..RuleSeed::default()
    };
    let plan = NewProjectPlan {
        layout: NewProjectLayout::NamedFolder,
        setup: None,
        template: Some(template.clone()),
        extension_data: Default::default(),
    };
    let written = write_new_project_files_with(&tmp.path().join("Demo.snxprj"), &seed, &plan)
        .expect("the project is made");
    let dir = written.parent().expect("a folder");
    let read = |path: &Path| {
        let text = std::fs::read_to_string(path).expect("a sheet");
        signex_types::format::SnxSchematic::parse(&text)
            .expect("parses")
            .sheet
    };
    assert_eq!(
        read(&dir.join("Demo.snxsch")).wires.len(),
        1,
        "the circuit came"
    );
    let feedback = read(&dir.join("feedback.snxsch"));
    assert_ne!(feedback.uuid, feedback_id, "a copy gets its own id");
    assert_eq!(
        std::fs::read(dir.join("Demo.snxpcb")).expect("the board"),
        b"board bytes"
    );
    let made = signex_types::project::parse_project(&written).expect("reads");
    assert_eq!(made.pcb_file.as_deref(), Some("Demo.snxpcb"));
    assert!(made.sheets.iter().any(|s| s.filename == "feedback.snxsch"));

    std::fs::remove_file(template.join("feedback.snxsch")).expect("removed");
    let other = tmp.path().join("Other.snxprj");
    assert!(write_new_project_files_with(&other, &seed, &plan).is_err());
    assert!(!tmp.path().join("Other").exists(), "nothing is made");
}

/// #3519: a project named after one of the template's other sheets, in any
/// case, is refused with the reason, not a bare "already exists"; nothing
/// is made.
#[test]
fn a_project_named_after_a_template_sheet_is_refused_with_the_reason() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let template = tmp.path().join("buck");
    std::fs::create_dir_all(&template).expect("template folder");
    let file = template.join("buck.snxprj");
    let mut data =
        signex_types::project::parse_project_bytes(&file, b"", |_| false).expect("blank");
    data.schematic_root = Some("power.snxsch".to_string());
    data.sheets = ["power.snxsch", "feedback.snxsch"]
        .into_iter()
        .map(|name| serde_json::from_value(json!({"name": name, "filename": name})).expect("entry"))
        .collect();
    signex_types::project::write_project(&file, &data).expect("template project");
    for name in ["power.snxsch", "feedback.snxsch"] {
        let text = signex_types::format::SnxSchematic::new(sheet())
            .write_string()
            .expect("encodes");
        std::fs::write(template.join(name), text).expect("template sheet");
    }
    let seed = RuleSeed {
        dir: Some(tmp.path().join("no-library-yet")),
        ..RuleSeed::default()
    };
    let plan = NewProjectPlan {
        layout: NewProjectLayout::NamedFolder,
        setup: None,
        template: Some(template.clone()),
        extension_data: Default::default(),
    };
    for name in ["feedback", "Feedback"] {
        let chosen = tmp.path().join(format!("{name}.snxprj"));
        let refused = write_new_project_files_with(&chosen, &seed, &plan)
            .expect_err("the sheet names clash")
            .to_string();
        assert!(refused.contains("`feedback.snxsch`"), "{name}: {refused}");
        assert!(refused.contains("another name"), "{name}: {refused}");
        assert!(!tmp.path().join(name).exists(), "{name}: nothing is made");
        // The reason is the catalog's message (#3575 item 16).
        let said = en_us(
            signex_i18n::ids::SETUP_TEMPLATE_SHEET_NAMED_AS_ROOT,
            &[("sheet", "feedback.snxsch"), ("project", name)],
        );
        assert!(refused.contains(&said), "{name}: {refused}");
    }
}

/// `id` with `args` in the catalog's en-US words.
fn en_us(id: signex_i18n::MessageId, args: &[(&str, &str)]) -> String {
    let args: Vec<(&str, signex_i18n::Arg)> = args
        .iter()
        .map(|(key, value)| (*key, signex_i18n::Arg::from(*value)))
        .collect();
    signex_i18n::I18n::en_us().message_plain(id, &args)
}

/// #3575 item 16: a template's refusals are catalog messages, in the
/// words they had: a listed name outside the folder and a missing folder.
#[test]
fn a_templates_refusals_are_catalog_messages() {
    let folder = Path::new("tpl");
    let outside = super::store::inside(folder, "../x.snxsch").expect_err("outside");
    let said = en_us(
        signex_i18n::ids::SETUP_TEMPLATE_NOT_INSIDE,
        &[("folder", "tpl"), ("name", "../x.snxsch")],
    );
    assert_eq!(outside, said);
    assert_eq!(
        outside,
        "tpl: `../x.snxsch` is not a file inside the template"
    );

    let tmp = tempfile::tempdir().expect("tempdir");
    let gone = tmp.path().join("gone");
    let missing = super::read_project_template(&gone).expect_err("no folder");
    let shown = gone.display().to_string();
    let said = en_us(
        signex_i18n::ids::SETUP_TEMPLATE_NO_PROJECT,
        &[("path", shown.as_str())],
    );
    assert_eq!(missing, said);
    assert_eq!(missing, format!("there is no project template at {shown}"));
}

/// #3580: a New Project from a template into an empty folder the user made
/// that fails after a sheet in a subfolder is written leaves no subfolder
/// behind, so the retry in that folder is not refused as "not empty".
#[test]
fn a_failed_template_project_in_the_users_empty_folder_leaves_no_subfolder() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let template = tmp.path().join("buck");
    std::fs::create_dir_all(template.join("sheets").join("power")).expect("template folders");
    let file = template.join("buck.snxprj");
    let mut data =
        signex_types::project::parse_project_bytes(&file, b"", |_| false).expect("blank");
    data.schematic_root = Some("power.snxsch".to_string());
    // The subfolder sheet listed twice: the second copy finds the first
    // and the creation fails partway.
    let nested = "sheets/power/Power.snxsch";
    data.sheets = ["power.snxsch", nested, nested]
        .into_iter()
        .map(|name| serde_json::from_value(json!({"name": name, "filename": name})).expect("entry"))
        .collect();
    signex_types::project::write_project(&file, &data).expect("template project");
    for name in ["power.snxsch", nested] {
        let text = signex_types::format::SnxSchematic::new(sheet())
            .write_string()
            .expect("encodes");
        std::fs::write(template.join(name), text).expect("template sheet");
    }
    let folder = tmp.path().join("Demo");
    std::fs::create_dir(&folder).expect("the user's empty folder");
    let seed = RuleSeed {
        dir: Some(tmp.path().join("no-library-yet")),
        ..RuleSeed::default()
    };
    let mut plan = NewProjectPlan {
        layout: NewProjectLayout::NamedFolder,
        setup: None,
        template: Some(template.clone()),
        extension_data: Default::default(),
    };
    let chosen = tmp.path().join("Demo.snxprj");

    let failed = write_new_project_files_with(&chosen, &seed, &plan);

    assert!(failed.is_err(), "the second copy is refused");
    assert!(folder.is_dir(), "the user's folder stays");
    let left: Vec<_> = std::fs::read_dir(&folder)
        .expect("reads")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    assert!(left.is_empty(), "nothing is left behind: {left:?}");
    plan.template = None;
    let written = write_new_project_files_with(&chosen, &seed, &plan).expect("the retry");
    assert_eq!(written, folder.join("Demo.snxprj"));
}

/// #3581: with Create folder off, an empty subfolder the user made earlier
/// survives a failed New Project from a template whose sheet went into it;
/// only the folder the creation made below it is taken back.
#[test]
fn a_failed_template_project_keeps_the_users_empty_subfolder() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let template = tmp.path().join("buck");
    std::fs::create_dir_all(template.join("sheets").join("power")).expect("template folders");
    let file = template.join("buck.snxprj");
    let mut data =
        signex_types::project::parse_project_bytes(&file, b"", |_| false).expect("blank");
    data.schematic_root = Some("power.snxsch".to_string());
    // The subfolder sheet listed twice: the second copy finds the first
    // and the creation fails partway.
    let nested = "sheets/power/Power.snxsch";
    data.sheets = ["power.snxsch", nested, nested]
        .into_iter()
        .map(|name| serde_json::from_value(json!({"name": name, "filename": name})).expect("entry"))
        .collect();
    signex_types::project::write_project(&file, &data).expect("template project");
    for name in ["power.snxsch", nested] {
        let text = signex_types::format::SnxSchematic::new(sheet())
            .write_string()
            .expect("encodes");
        std::fs::write(template.join(name), text).expect("template sheet");
    }
    let folder = tmp.path().join("Demo");
    let theirs = folder.join("sheets");
    std::fs::create_dir_all(&theirs).expect("the user's empty subfolder");
    let seed = RuleSeed {
        dir: Some(tmp.path().join("no-library-yet")),
        ..RuleSeed::default()
    };
    let plan = NewProjectPlan {
        layout: NewProjectLayout::InPlace,
        setup: None,
        template: Some(template.clone()),
        extension_data: Default::default(),
    };
    let chosen = folder.join("Demo.snxprj");

    let failed = write_new_project_files_with(&chosen, &seed, &plan);

    assert!(failed.is_err(), "the second copy is refused");
    let left: Vec<_> = std::fs::read_dir(&folder)
        .expect("reads")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    assert_eq!(
        left,
        [std::ffi::OsString::from("sheets")],
        "only the user's subfolder is left"
    );
    assert!(theirs.is_dir(), "the user's empty subfolder stays");
    let inside = std::fs::read_dir(&theirs).expect("reads").count();
    assert_eq!(inside, 0, "the folder the creation made in it is gone");
}
