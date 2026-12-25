//! #1299: an Export Job run through `Signex::update` (the palette row and its
//! picker) and through the headless path a CLI and an agent take: the same
//! files, nothing written on a refusal, and two runs give the same bytes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable;
use signex_types::output_job::{JobOutput, OutputJob, OutputKind};

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with, sheet_with_net};
use crate::app::output_job::file::write_output_job;
use crate::app::{Message, Signex};
use crate::io_ports::HeadlessAnswers;
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;

/// A project `ProjectA` in `dir` with its one sheet open: R1 on the global
/// net NET_A. The native ports are installed and the project's folder is
/// bound, as a project open leaves them, so a person's run writes through
/// the `ArtifactSink` (IO grant series S3).
pub(super) fn project_app(dir: &Path) -> Signex {
    project_app_with(dir, crate::configure::native::native_ports())
}

/// [`project_app`] with `ports` installed in place of the native set.
pub(super) fn project_app_with(dir: &Path, ports: crate::configure::PortSet) -> Signex {
    let mut app = unbound_project_app_with(dir, ports);
    let project = app.document_state.projects[0].id;
    let bind = app.bind_project_root(project, dir);
    settle(&mut app, bind);
    app
}

/// [`project_app`] with the native ports installed and no root bound.
pub(super) fn unbound_project_app(dir: &Path) -> Signex {
    unbound_project_app_with(dir, crate::configure::native::native_ports())
}

/// [`unbound_project_app`] with `ports` installed.
fn unbound_project_app_with(dir: &Path, ports: crate::configure::PortSet) -> Signex {
    let mut app = app_workspace(&dir.to_string_lossy(), &["main.snxsch"]);
    app.ui_state.first_run_tour_open = false;
    app.configure_ports(ports)
        .expect("the set has every required port");
    let sheet = dir.join("main.snxsch");
    open_with(
        &mut app.document_state,
        &sheet,
        sheet_with_net("R1", "NET_A", &[]),
    );
    app.document_state.active_path = Some(sheet);
    app
}

/// A PDF, PNG pages at 40 dpi, a BOM and a netlist into `out`.
fn job() -> OutputJob {
    let mut pages = JobOutput::new("Pages", OutputKind::SchematicPng);
    pages.dpi = Some(40);
    OutputJob {
        outputs: vec![
            JobOutput::new("PDF", OutputKind::SchematicPdf),
            pages,
            JobOutput::new("BOM", OutputKind::Bom),
            JobOutput::new("Netlist", OutputKind::Netlist),
        ],
        ..OutputJob::default()
    }
}

fn write_job(path: &Path, job: &OutputJob) -> PathBuf {
    write_output_job(path, job).expect("the job file");
    path.to_path_buf()
}

pub(super) fn headless(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).unwrap();
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    let (outcome, task) = app.run_headless_command_in_test(&command, args);
    settle(app, task);
    outcome
}

pub(super) fn refusal(outcome: &CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// Answer the next file or folder picker with `path`.
pub(super) fn answer_picker(app: &mut Signex, path: &Path) {
    let answers = HeadlessAnswers::default();
    answers.set("path", path.to_string_lossy().into_owned());
    app.configure_headless(answers);
}

pub(super) fn files_in(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(folder)
        .expect("the folder was made")
        .map(|entry| {
            let entry = entry.expect("an entry");
            let name = entry.file_name().to_string_lossy().into_owned();
            (name, std::fs::read(entry.path()).expect("read"))
        })
        .collect()
}

fn assert_full_set(files: &BTreeMap<String, Vec<u8>>) {
    let names: Vec<&str> = files.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "ProjectA-1.png",
            "ProjectA-bom.csv",
            "ProjectA.NET",
            "ProjectA.pdf"
        ]
    );
    assert!(files["ProjectA.pdf"].starts_with(b"%PDF"));
    assert!(files["ProjectA-1.png"].starts_with(b"\x89PNG\r\n\x1a\n"));
    let bom = String::from_utf8_lossy(&files["ProjectA-bom.csv"]);
    assert!(bom.contains("R1"), "{bom}");
    let netlist = String::from_utf8_lossy(&files["ProjectA.NET"]);
    assert!(netlist.starts_with("[\r\nR1\r\n"), "{netlist:?}");
}

/// The palette row (no operands) opens the picker; the picked job writes
/// every enabled output into its folder.
#[test]
fn the_palette_row_runs_the_picked_job() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(&dir.path().join("fab.snxout"), &job());
    answer_picker(&mut app, &job);
    let task = app.update(Message::Menu(MenuMessage::command("run_output_job")));
    settle(&mut app, task);
    assert_full_set(&files_in(&dir.path().join("out")));
    assert!(app.document_view.error_notice.is_none());
}

/// The CLI and an agent name the job and get the files written as JSON, the
/// same files the palette row writes; a second run writes the same bytes.
#[test]
fn a_headless_run_answers_with_what_it_wrote_and_repeats_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(&dir.path().join("fab.snxout"), &job());
    let operand = format!("path={}", job.display());
    let CommandOutcome::Answered(answer) = headless(&mut app, "run_output_job", &[&operand]) else {
        panic!("not answered");
    };
    assert_eq!(answer["variant"], "Base");
    assert_eq!(answer["job"], job.display().to_string());
    assert_eq!(
        answer["folder"],
        dir.path().join("out").display().to_string()
    );
    let outputs: Vec<(String, usize)> = answer["outputs"]
        .as_array()
        .expect("outputs")
        .iter()
        .map(|o| {
            let files = o["files"].as_array().map_or(0, Vec::len);
            (o["name"].as_str().unwrap_or_default().to_string(), files)
        })
        .collect();
    assert_eq!(
        outputs,
        [
            ("PDF".to_string(), 1),
            ("Pages".to_string(), 1),
            ("BOM".to_string(), 1),
            ("Netlist".to_string(), 1)
        ]
    );
    let first = files_in(&dir.path().join("out"));
    assert_full_set(&first);

    let again = headless(&mut app, "run_output_job", &[&operand]);
    assert!(matches!(again, CommandOutcome::Answered(_)), "{again:?}");
    assert_eq!(files_in(&dir.path().join("out")), first, "the same bytes");
}

#[test]
fn a_run_of_one_output_writes_only_that_output() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let job = write_job(&dir.path().join("fab.snxout"), &job());
    let operand = format!("path={}", job.display());
    let outcome = headless(&mut app, "run_output_job", &[&operand, "name=Netlist"]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    let names: Vec<String> = files_in(&dir.path().join("out")).into_keys().collect();
    assert_eq!(names, ["ProjectA.NET"]);

    let unknown = headless(&mut app, "run_output_job", &[&operand, "name=Gerber"]);
    assert!(refusal(&unknown).contains("no output named"), "{unknown:?}");
}

/// The job names its variant; the answer spells it as the project does, and
/// a variant the project does not have writes nothing.
#[test]
fn the_job_names_its_variant() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    app.document_state.projects[0]
        .data
        .variant_definitions
        .push("Lite".into());
    let mut named = job();
    named.variant = Some("lite".into());
    let job_path = write_job(&dir.path().join("fab.snxout"), &named);
    let operand = format!("path={}", job_path.display());
    let CommandOutcome::Answered(answer) = headless(&mut app, "run_output_job", &[&operand]) else {
        panic!("not answered");
    };
    assert_eq!(answer["variant"], "Lite");

    let other = tempfile::tempdir().unwrap();
    let mut app = project_app(other.path());
    named.variant = Some("Pro".into());
    let job_path = write_job(&other.path().join("fab.snxout"), &named);
    let operand = format!("path={}", job_path.display());
    let refused = headless(&mut app, "run_output_job", &[&operand]);
    assert!(
        refusal(&refused).contains("no variant named"),
        "{refused:?}"
    );
    assert!(!other.path().join("out").exists(), "nothing written");
}

/// A job outside an open project, a file that is not a job, a folder that
/// climbs out of the project and a job with nothing enabled write nothing.
#[test]
fn a_run_that_cannot_run_writes_nothing_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());

    let elsewhere = tempfile::tempdir().unwrap();
    let outside = write_job(&elsewhere.path().join("fab.snxout"), &job());
    let refused = headless(
        &mut app,
        "run_output_job",
        &[&format!("path={}", outside.display())],
    );
    assert!(
        refusal(&refused).contains("not in the folder of an open project"),
        "{refused:?}"
    );

    let not_a_job = dir.path().join("main.snxsch");
    let refused = headless(
        &mut app,
        "run_output_job",
        &[&format!("path={}", not_a_job.display())],
    );
    assert!(
        refusal(&refused).contains("not an Export Job"),
        "{refused:?}"
    );

    let climbing = dir.path().join("climb.snxout");
    std::fs::write(
        &climbing,
        "format = \"snxout/1\"\nfolder = \"../escape\"\n\n[[outputs]]\nname = \"PDF\"\nkind = \"schematic_pdf\"\n",
    )
    .unwrap();
    let refused = headless(
        &mut app,
        "run_output_job",
        &[&format!("path={}", climbing.display())],
    );
    assert!(refusal(&refused).contains("../escape"), "{refused:?}");

    let empty = write_job(&dir.path().join("empty.snxout"), &OutputJob::default());
    let refused = headless(
        &mut app,
        "run_output_job",
        &[&format!("path={}", empty.display())],
    );
    assert!(
        refusal(&refused).contains("no enabled output"),
        "{refused:?}"
    );

    assert!(!dir.path().join("out").exists(), "nothing written");
    assert!(!dir.path().parent().unwrap().join("escape").exists());
}

/// A netlist with a hole in it is never written by a run, and neither is
/// anything else of that run.
#[test]
fn an_incomplete_netlist_stops_the_whole_run() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["main.snxsch"]);
    let sheet = dir.path().join("main.snxsch");
    open_with(
        &mut app.document_state,
        &sheet,
        sheet_with_net("R1", "NET_A", &["missing.snxsch"]),
    );
    app.document_state.active_path = Some(sheet);
    let job = write_job(&dir.path().join("fab.snxout"), &job());
    let refused = headless(
        &mut app,
        "run_output_job",
        &[&format!("path={}", job.display())],
    );
    assert!(refusal(&refused).contains("incomplete"), "{refused:?}");
    assert!(!dir.path().join("out").exists(), "nothing written");
}

/// A job the person picks outside any open project shows the notice card.
#[test]
fn a_picked_job_that_cannot_run_shows_the_notice() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let elsewhere = tempfile::tempdir().unwrap();
    let outside = write_job(&elsewhere.path().join("fab.snxout"), &job());
    answer_picker(&mut app, &outside);
    let task = app.update(Message::Menu(MenuMessage::command("run_output_job")));
    settle(&mut app, task);
    let notice = app.document_view.error_notice.as_ref().expect("a notice");
    let text = notice.detail.render_en_us();
    assert!(text.contains("wrote nothing"), "{text}");
    assert!(!elsewhere.path().join("out").exists());
}

/// The row runs behind the open-project gate: with no project it is refused
/// and nothing is picked.
#[test]
fn the_row_needs_an_open_project() {
    let command = AppCommandId::new("run_output_job").unwrap();
    let (mut app, _boot) = Signex::new();
    let (outcome, _) = app.dispatch_command_reporting(&command, CommandArgs::none(), None);
    assert!(
        matches!(outcome, CommandOutcome::Disabled { .. }),
        "{outcome:?}"
    );
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let (outcome, _) = app.dispatch_command_reporting(&command, CommandArgs::none(), None);
    assert_eq!(outcome, CommandOutcome::Ran);
}

/// An Export Job's PDF prints the date of the run by the host clock
/// (`IoPorts::clock`), read when the run builds its pages: two days give two
/// PDFs, and the first day again gives the first PDF.
#[test]
fn the_job_pdf_prints_the_date_of_the_host_clock() {
    use crate::app::handlers::menu::export::tests::exit_fixtures::fixture_noon;
    use crate::io_ports::Clock;
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let pdf_only = OutputJob {
        outputs: vec![JobOutput::new("PDF", OutputKind::SchematicPdf)],
        ..OutputJob::default()
    };
    let job = write_job(&dir.path().join("fab.snxout"), &pdf_only);
    let operand = format!("path={}", job.display());
    let mut pdf_on = |day| {
        app.ui_state.io.clock = Clock::Fixed(fixture_noon(day));
        let ran = headless(&mut app, "run_output_job", &[&operand]);
        assert!(matches!(ran, CommandOutcome::Answered(_)), "{ran:?}");
        files_in(&dir.path().join("out"))
            .remove("ProjectA.pdf")
            .expect("the PDF")
    };
    let first = pdf_on((2026, 11, 27));
    let next = pdf_on((2026, 11, 28));
    assert_ne!(first, next, "another day prints another date");
    assert_eq!(pdf_on((2026, 11, 27)), first, "the same day, the same PDF");
}

/// A title-block field typed without Enter on the active sheet.
fn type_a_draft(app: &mut Signex, text: &str) {
    use crate::dock::DockMessage;
    use crate::panels::{PanelMsg, TitleBlockField};
    let _ = app.update(Message::Dock(DockMessage::Panel(
        PanelMsg::TitleBlockTyping(TitleBlockField::DrawnBy, text.to_string()),
    )));
    assert!(!app.document_view.drafts.is_empty(), "the draft is pending");
}

/// `run_output_job` and `export_sheet_png` commit the project's pending
/// drafts before they draw, as `export_schematic_pdf` does: the files show
/// what the canvas shows (#3247).
#[test]
fn a_command_run_or_png_export_commits_the_pending_drafts_first() {
    use crate::app::{TabInfo, TabKind};
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    app.document_state.tabs.push(TabInfo {
        title: "main".to_string(),
        path: dir.path().join("main.snxsch"),
        project_id: Some(app.document_state.projects[0].id),
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    let job = write_job(&dir.path().join("fab.snxout"), &job());
    type_a_draft(&mut app, "X");
    let operand = format!("path={}", job.display());
    let ran = headless(&mut app, "run_output_job", &[&operand]);
    assert!(matches!(ran, CommandOutcome::Answered(_)), "{ran:?}");
    assert!(app.document_view.drafts.is_empty(), "the run committed it");

    type_a_draft(&mut app, "Y");
    let sheet = format!("document={}", dir.path().join("main.snxsch").display());
    let path = format!("path={}", dir.path().join("png").display());
    let ran = headless(&mut app, "export_sheet_png", &[&sheet, &path]);
    assert!(matches!(ran, CommandOutcome::Answered(_)), "{ran:?}");
    assert!(
        app.document_view.drafts.is_empty(),
        "the export committed it"
    );
}

/// #4244: a run's warning, such as the note for a footprint with an old
/// mirrored stock land, is kept whole in Messages past the 160-byte cap,
/// under the code a plain warning line has.
#[test]
fn a_run_warning_is_kept_whole_in_messages() {
    let _ = crate::diagnostics::init_logging();
    let note = signex_output::fab::FabNote::StaleStockLand {
        designator: "Q1".into(),
        land: "SOT-23",
    };
    let warning = signex_output::fab::note_message(&note)
        .to_translatable()
        .render_en_us();
    assert!(warning.len() > 160, "{warning}");
    let report = super::JobReport {
        folder: "out".into(),
        warnings: vec![warning.clone()],
        ..Default::default()
    };
    let before = crate::diagnostics::newest_entry_id();
    super::run::log_report("Export Job", &report);
    let logged = crate::diagnostics::entries_since(before).entries;
    let whole = format!("Export Job: {warning}");
    let line = logged
        .iter()
        .find(|e| e.message == whole)
        .unwrap_or_else(|| panic!("the whole line {whole:?} in {logged:?}"));
    assert_eq!(line.level, crate::diagnostics::DiagnosticLevel::Warning);
    let probe = "output_job: a plain warning line for its code";
    let since = crate::diagnostics::newest_entry_id();
    crate::diagnostics::log_warning(probe);
    let plain = crate::diagnostics::entries_since(since).entries;
    let plain = plain
        .iter()
        .find(|e| e.message == probe)
        .unwrap_or_else(|| panic!("the plain warning: {plain:?}"));
    assert_eq!(line.code, plain.code);
}
