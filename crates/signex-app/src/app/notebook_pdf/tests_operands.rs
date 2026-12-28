//! `export_notebook_pdf` from its operands, as the CLI and an agent run it:
//! the PDF is written where `path` says (the default file otherwise), the
//! answer names what it holds, and a stale reference under `stale=fail`,
//! a bad operand or a document of no project is refused.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable as _;
use signex_notebook::export::{BookmarkCounts, ExportSummary, PaperSize, TitleBlock, sha256_hex};
use signex_notebook::{PACKAGE_IMPORT, PageInfo};
use signex_types::format::SnxSchematic;
use signex_types::schematic::{SchematicSheet, Symbol};

use super::CellsNote;
use super::dialog::answer_json;
use super::operands::{export_options, notebook_file};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::{app_workspace, bind_projects};
use crate::keymap::AppCommandId;

const R7_AND_U1: &str = "= Power\nSee #component(\"R7\") and #component(\"U1\").\n";

fn notebook_with(dir: &tempfile::TempDir, body: &str) {
    let folder = dir.path().join("notebook");
    std::fs::create_dir_all(&folder).expect("notebook folder");
    let text = format!("{PACKAGE_IMPORT}\n#show: report.with(doc: \"DN-7\", rev: \"A\")\n{body}");
    std::fs::write(folder.join("design.snxnbk"), text).expect("notebook");
}

fn app_with_notebook(dir: &tempfile::TempDir) -> Signex {
    notebook_with(dir, R7_AND_U1);
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    bind_projects(&mut app);
    app
}

/// A project whose one sheet, on disk and not open, holds U1 alone (with no
/// pins), and whose notebook says `body`.
fn project_with_u1(dir: &tempfile::TempDir, body: &str) -> Signex {
    let mut sheet = SchematicSheet::default();
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "Device:U".into(),
        reference: "U1".into(),
        value: "MCU".into(),
        unit: 1,
        ..Symbol::default()
    });
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(dir.path().join("top.snxsch"), text).expect("write sheet");
    notebook_with(dir, body);
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["top.snxsch"]);
    bind_projects(&mut app);
    app
}

fn project_path(app: &Signex) -> PathBuf {
    app.document_state.projects[0].path.clone()
}

fn args(extra: &[&str], project: &Path) -> CommandArgs {
    let id = AppCommandId::new("export_notebook_pdf").expect("a catalog id");
    let document = format!("document={}", project.display());
    let mut operands = vec![document.as_str()];
    operands.extend_from_slice(extra);
    CommandArgs::parse_operands(&id, &operands).expect("operands parse")
}

fn run(app: &mut Signex, extra: &[&str]) -> CommandOutcome {
    let id = AppCommandId::new("export_notebook_pdf").expect("a catalog id");
    let project = project_path(app);
    app.run_operands_settled(&id, &args(extra, &project)).0
}

fn answer(outcome: CommandOutcome) -> serde_json::Value {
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

#[test]
fn the_pdf_is_written_to_path_and_the_answer_says_what_it_holds() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_notebook(&dir);
    let out = dir.path().join("out.pdf");
    let path = format!("path={}", out.display());
    let value = answer(run(&mut app, &[path.as_str(), "bookmarks=false"]));
    let bytes = std::fs::read(&out).expect("written");
    assert_eq!(value["path"], out.display().to_string());
    assert_eq!(value["notebook"], "notebook/design.snxnbk");
    assert_eq!(value["sha256"], sha256_hex(&bytes));
    assert_eq!(value["bytes"], bytes.len());
    assert_eq!(value["pages"], 1);
    assert_eq!(value["paper"]["name"], "a4");
    assert_eq!(value["variant"], "Base");
    assert_eq!(value["bookmarks"]["sections"], 0, "bookmarks=false");
    assert_eq!(value["title"]["doc"], "DN-7");
    assert_eq!(value["references"], 2);
}

#[test]
fn with_no_path_the_default_file_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_notebook(&dir);
    let value = answer(run(&mut app, &[]));
    let expected = dir
        .path()
        .join("Project Outputs")
        .join("notebook")
        .join("ProjectA-DN-7-revA.pdf");
    assert_eq!(value["path"], expected.display().to_string());
    assert!(expected.exists());
    // The default file is there now: it is replaced only when asked.
    let refused = refusal(run(&mut app, &[]));
    assert_eq!(refused, exists_text(&expected));
    let again = answer(run(&mut app, &["overwrite=true"]));
    assert_eq!(again["sha256"], value["sha256"], "two exports, one file");
}

/// What a command is told when its default file is there already.
fn exists_text(file: &Path) -> String {
    format!(
        "{} exists; pass overwrite=true to replace it",
        file.display()
    )
}

/// A headless run whose default file is a link to a file outside the project
/// is told that it is not written there, never that the file exists, with
/// `overwrite=true` or without; the file behind the link is kept.
#[cfg(unix)]
#[test]
fn a_default_file_linked_out_is_refused_as_outside_before_it_is_looked_at() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let kept = elsewhere.path().join("kept.pdf");
    std::fs::write(&kept, b"mine").unwrap();
    let mut app = app_with_notebook(&dir);
    app.configure_headless(Default::default());
    let folder = dir.path().join("Project Outputs").join("notebook");
    std::fs::create_dir_all(&folder).unwrap();
    let default = folder.join("ProjectA-DN-7-revA.pdf");
    std::os::unix::fs::symlink(&kept, &default).unwrap();

    let outside = format!(
        "{} is outside the project or behind a link, so it is not written",
        default.display()
    );
    assert_eq!(refusal(run(&mut app, &[])), outside);
    assert_eq!(refusal(run(&mut app, &["overwrite=true"])), outside);
    assert_eq!(std::fs::read(&kept).unwrap(), b"mine");
}

/// The stale check reads the named project's design from disk, though
/// nothing of it is open or in view and no panel has read it.
#[test]
fn a_stale_reference_refuses_the_export_under_stale_fail() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_with_u1(&dir, R7_AND_U1);
    // Binding the project scanned its notebooks; the export must not need it.
    app.ui_state.annotations.scan = None;
    let out = dir.path().join("out.pdf");
    let path = format!("path={}", out.display());
    let reason = refusal(run(&mut app, &[path.as_str(), "stale=fail"]));
    assert!(reason.contains("R7"), "{reason}");
    assert!(!out.exists(), "nothing written");
    let value = answer(run(&mut app, &[path.as_str()]));
    assert_eq!(value["stale"][0]["name"], "R7", "Warn exports and lists it");
    assert!(out.exists());
}

/// #3021: Generate counts the stale references as the PDF export lists
/// them, over the same design read from disk.
#[test]
fn generate_counts_the_stale_references_export_pdf_lists() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_with_u1(&dir, R7_AND_U1);
    let out = dir.path().join("out.pdf");
    let path = format!("path={}", out.display());
    let exported = answer(run(&mut app, &[path.as_str()]));
    let listed = exported["stale"].as_array().expect("a list").len();
    assert_eq!(listed, 1, "R7: {exported}");
    let id = AppCommandId::new("generate_design_notebook").expect("a catalog id");
    let document = format!("document={}", project_path(&app).display());
    let args = CommandArgs::parse_operands(&id, &[document.as_str()]).expect("operands");
    let generated = answer(app.run_operands_settled(&id, &args).0);
    assert_eq!(generated["stale_references"], listed, "{generated}");
}

#[test]
fn a_removed_pin_is_stale() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_with_u1(&dir, "= Power\nThe reset #pin(\"U1\", \"7\").\n");
    let out = dir.path().join("out.pdf");
    let path = format!("path={}", out.display());
    let reason = refusal(run(&mut app, &[path.as_str(), "stale=fail"]));
    assert!(reason.contains("U1.7"), "{reason}");
}

/// Under Fail a project whose design cannot be read (no sheet) is not
/// passed unchecked.
#[test]
fn stale_fail_refuses_a_design_it_cannot_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_notebook(&dir);
    let out = dir.path().join("out.pdf");
    let path = format!("path={}", out.display());
    let reason = refusal(run(&mut app, &[path.as_str(), "stale=fail"]));
    assert!(reason.contains("could not be read whole"), "{reason}");
    assert!(!out.exists());
}

#[test]
fn an_export_path_must_be_a_new_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_notebook(&dir);
    let at = |name: &str| format!("path={}", dir.path().join(name).display());
    let not_pdf = refusal(run(&mut app, &[at("out.txt").as_str()]));
    assert!(not_pdf.contains(".pdf"), "{not_pdf}");
    let snx = refusal(run(&mut app, &[at("top.snxsch").as_str()]));
    assert!(snx.contains("Signex document"), "{snx}");
    let notebook = refusal(run(&mut app, &[at("notebook/design.snxnbk").as_str()]));
    assert!(notebook.contains("Signex document"), "{notebook}");
    std::fs::write(dir.path().join("taken.pdf"), "mine").unwrap();
    let taken = refusal(run(&mut app, &[at("taken.pdf").as_str()]));
    assert!(taken.contains("overwrite=true"), "{taken}");
    let kept = std::fs::read(dir.path().join("taken.pdf")).unwrap();
    assert_eq!(kept, b"mine");
    let replaced = answer(run(&mut app, &[at("taken.pdf").as_str(), "overwrite=true"]));
    assert!(replaced["bytes"].as_u64().unwrap_or(0) > 4);
}

/// #2470: the one export rule keeps an export out of a `.git` folder, in
/// any case, whatever `overwrite` says.
#[test]
fn an_export_path_inside_a_git_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_notebook(&dir);
    for folder in [".git", ".Git"] {
        let target = dir.path().join(folder).join("out.pdf");
        let path = format!("path={}", target.display());
        let reason = refusal(run(&mut app, &[path.as_str(), "overwrite=true"]));
        assert!(reason.contains(".git folder"), "{reason}");
        assert!(!target.exists());
    }
}

#[test]
fn a_bad_operand_is_refused_with_what_it_takes() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_notebook(&dir);
    for (operand, expect) in [
        ("pages=x", "`pages`"),
        ("paper=tabloid", "`paper`"),
        ("stale=ignore", "`stale`"),
        ("annotations=memo", "`annotations`"),
    ] {
        let reason = refusal(run(&mut app, &[operand]));
        assert!(reason.contains(expect), "{operand}: {reason}");
    }
}

#[test]
fn a_missing_notebook_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let reason = refusal(run(&mut app, &[]));
    assert!(reason.contains("notebook/design.snxnbk"), "{reason}");
}

#[test]
fn a_notebook_is_named_inside_its_folder_with_or_without_extension() {
    assert_eq!(
        notebook_file("generated/design-report"),
        "generated/design-report.snxnbk"
    );
    assert_eq!(notebook_file("notebook/design.snxnbk"), "design.snxnbk");
    assert_eq!(notebook_file(" chapters/power.typ "), "chapters/power.typ");
}

#[test]
fn the_operands_set_the_export_settings() {
    // Absolute on every platform: `document=` refuses a relative path.
    let project = std::env::temp_dir().join("ProjectA.snxprj");
    let parsed = export_options(&args(
        &[
            "pages=2-3",
            "paper=letter",
            "variant=Lite",
            "annotations=issue,decision",
            "title_block=false",
            "python_source=true",
        ],
        &project,
    ))
    .expect("settings");
    assert_eq!(
        parsed.pages,
        signex_notebook::export::PageSelection::Range { first: 2, last: 3 }
    );
    assert_eq!(parsed.paper, signex_notebook::export::Paper::Letter);
    assert_eq!(parsed.variant, "Lite");
    assert_eq!(parsed.annotations.len(), 2);
    assert!(!parsed.title_block && parsed.print_block_source);
    let none = export_options(&args(&["annotations=none"], &project)).expect("settings");
    assert!(none.annotations.is_empty());
}

/// #3522, Q-N6: `block_source` is the operand of Print block source;
/// `python_source`, its old name, is still read, and the new name wins.
#[test]
fn block_source_is_read_and_python_source_is_its_old_name() {
    let project = std::env::temp_dir().join("ProjectA.snxprj");
    let read = |operands: &[&str]| {
        export_options(&args(operands, &project))
            .expect("settings")
            .print_block_source
    };
    assert!(read(&["block_source=true"]));
    assert!(read(&["python_source=true"]));
    assert!(!read(&["python_source=true", "block_source=false"]));
    assert!(!read(&[]), "off unless asked for");
}

/// #3080 review: an agent's export writes its default file only inside the
/// project. With `Project Outputs` linked out of the project the export is
/// refused and nothing lands outside, and so is the one a person's command
/// asks for (#2326). The command names the project's sheet, as an agent does.
#[cfg(unix)]
#[test]
fn an_agents_default_export_is_not_written_through_a_link_out() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_with_u1(&dir, R7_AND_U1);
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("Project Outputs")).unwrap();
    let id = AppCommandId::new("export_notebook_pdf").expect("a catalog id");
    let sheet = dir.path().join("top.snxsch");
    app.agent.serving = true;
    let reason = refusal(app.run_operands_settled(&id, &args(&[], &sheet)).0);
    assert!(reason.contains("so it is not written"), "{reason}");
    app.agent.serving = false;
    let reason = refusal(app.run_operands_settled(&id, &args(&[], &sheet)).0);
    assert!(reason.contains("lies outside the project"), "{reason}");
    let left: Vec<_> = std::fs::read_dir(outside.path()).unwrap().collect();
    assert!(left.is_empty(), "the outside folder stays empty");
}

/// #3080: an agent's export reads the design's sheets only inside the
/// project. With a page linked out the design is not read whole, so
/// `stale=fail` refuses the export; a person's export reads the page and
/// refuses it for the stale R7 instead. The command names the project's
/// sheet, as an agent does.
#[cfg(unix)]
#[test]
fn an_agents_stale_check_does_not_read_a_page_linked_out() {
    let dir = tempfile::tempdir().unwrap();
    // Writes the sheet and the notebook; the app below lists the page too.
    let _one_page = project_with_u1(&dir, R7_AND_U1);
    let outside = tempfile::tempdir().unwrap();
    let page = SnxSchematic::new(SchematicSheet::default())
        .write_string()
        .expect("encode");
    std::fs::write(outside.path().join("child.snxsch"), page).unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("child.snxsch"),
        dir.path().join("child.snxsch"),
    )
    .unwrap();
    let mut app = app_workspace(
        &dir.path().to_string_lossy(),
        &["top.snxsch", "child.snxsch"],
    );
    let id = AppCommandId::new("export_notebook_pdf").expect("a catalog id");
    let sheet = dir.path().join("top.snxsch");
    let out = dir.path().join("out.pdf");
    let path = format!("path={}", out.display());
    let operands = [path.as_str(), "stale=fail"];
    let person = refusal(app.run_operands_settled(&id, &args(&operands, &sheet)).0);
    assert!(person.contains("R7"), "{person}");
    app.agent.serving = true;
    let agent = refusal(app.run_operands_settled(&id, &args(&operands, &sheet)).0);
    assert!(agent.contains("could not be read whole"), "{agent}");
    assert!(!out.exists(), "nothing written");
}

/// The project closed while the PDF was made: its folder is released, so the
/// command is refused and nothing is written there.
#[test]
fn a_project_closed_while_the_pdf_is_made_takes_no_command_export() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_notebook(&dir);
    let out = dir.path().join("out.pdf");
    let id = AppCommandId::new("export_notebook_pdf").expect("a catalog id");
    let path = format!("path={}", out.display());
    let args = args(&[path.as_str()], &project_path(&app));
    let (ticket, making) = match app.run_operands(&id, &args) {
        (CommandOutcome::Deferred { ticket }, task) => (ticket, task),
        (outcome, _) => panic!("not deferred: {outcome:?}"),
    };

    let closing = app.close_active_project();
    settle(&mut app, closing);
    assert!(app.document_state.projects.is_empty(), "closed");
    let why = refusal(app.settle_deferred(ticket, making).0);

    assert!(why.contains("is not bound for writing"), "{why}");
    assert!(!out.exists(), "nothing written");
}

/// #3080: the export reads the project's cell results only from a regular
/// file: a FIFO at `.signex/notebook-cells.json` (whose read would wait for
/// a writer for good, so `signex-cli notebook export-pdf` would never exit)
/// is not read, and the export answers. The run is on a thread of its own,
/// so a read that hangs fails the test. Pins existing behaviour.
#[allow(
    clippy::disallowed_methods,
    reason = "the test makes a FIFO with mkfifo"
)]
#[cfg(unix)]
#[test]
fn an_agents_export_does_not_read_a_fifo_cell_cache() {
    let (sent, received) = std::sync::mpsc::channel();
    // ast-grep-ignore: no-raw-spawn (test only: the export runs apart, so a hang fails the test)
    std::thread::spawn(move || {
        let dir = tempfile::tempdir().unwrap();
        let mut app = project_with_u1(&dir, R7_AND_U1);
        let cache = dir.path().join(signex_notebook::cell::CELL_CACHE_PATH);
        std::fs::create_dir_all(cache.parent().expect("a folder")).unwrap();
        let made = std::process::Command::new("mkfifo")
            .arg(&cache)
            .status()
            .expect("mkfifo runs");
        assert!(made.success());
        let id = AppCommandId::new("export_notebook_pdf").expect("a catalog id");
        let sheet = dir.path().join("top.snxsch");
        app.agent.serving = true;
        let outcome = app.run_operands_settled(&id, &args(&[], &sheet)).0;
        let _gone = sent.send(format!("{outcome:?}"));
    });
    // Under the 120 s the command driver waits, so a hang is caught here.
    let outcome = received
        .recv_timeout(std::time::Duration::from_secs(90))
        .expect("the export answers, not hangs");
    assert!(outcome.starts_with("Answered"), "{outcome}");
}

/// #4205: the answer names results that were not saved and a record that
/// could not be read, and has neither field when there is nothing to say.
#[test]
fn the_answer_says_when_the_cell_results_were_not_saved_or_not_read() {
    let paper = PaperSize::of(&PageInfo {
        number: 1,
        width_pt: 595.28,
        height_pt: 841.89,
    });
    let summary = ExportSummary {
        pages: 1,
        page_count: 1,
        first_page: 1,
        last_page: 1,
        paper,
        bytes: 1,
        references: 0,
        stale: Vec::new(),
        variant: "Base".into(),
        bookmarks: BookmarkCounts::default(),
        sha256: String::new(),
        title: TitleBlock::default(),
        warnings: Vec::new(),
        broken_timing_blocks: Vec::new(),
    };
    let answer = |saved: Option<bool>, unread: Option<&str>| {
        let unread = unread.map(str::to_string);
        let note = CellsNote { saved, unread };
        let (dir, pdf) = (Path::new("p"), Path::new("p/a.pdf"));
        answer_json(dir, "design.snxnbk", pdf, &summary, &note)
    };

    let not_saved = answer(Some(false), Some("it is damaged"));
    assert_eq!(not_saved["cell_results_saved"], false);
    assert_eq!(not_saved["cell_results_unread"], "it is damaged");
    for saved in [None, Some(true)] {
        let plain = answer(saved, None);
        assert_eq!(plain.get("cell_results_saved"), None);
        assert_eq!(plain.get("cell_results_unread"), None);
    }
}
