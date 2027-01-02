//! #2232 — `new_pcb_document profile=..` and `new_schematic_sheet profile=..`
//! run headless: the document is made with the named profile, no dialog.

use std::path::{Path, PathBuf};

use signex_types::designator::DesignatorStandard;
use signex_types::project::{
    ProjectData, ProjectDefaults, ProjectSetup, SetupProfile, SheetDefaults, SheetEntry,
    save_user_profile,
};

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::state::ProjectId;
use crate::app::state::document_kinds::names_of_other_kinds;
use crate::app::state::scope::CaseFold;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

struct Fixture {
    app: Signex,
    dir: std::path::PathBuf,
    _tmp: tempfile::TempDir,
}

fn fixture(defaults: ProjectDefaults) -> Fixture {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().to_path_buf();
    let (mut app, _boot) = Signex::new();
    app.document_state.setup_profiles.clear();
    let data = ProjectData {
        document_id: None,
        description: None,
        name: "demo".to_string(),
        dir: dir.to_string_lossy().into_owned(),
        schematic_root: Some("demo.snxsch".to_string()),
        pcb_file: None,
        sheets: vec![SheetEntry {
            name: "demo.snxsch".to_string(),
            filename: "demo.snxsch".to_string(),
            symbols_count: 0,
            wires_count: 0,
            labels_count: 0,
            unknown: Default::default(),
        }],
        variant_definitions: Vec::new(),
        active_variant: None,
        variant_settings: Default::default(),
        libraries: Vec::new(),
        enable_git: false,
        net_classes: Vec::new(),
        rules: None,
        annotation: None,
        schematic_defaults: Default::default(),
        project_defaults: defaults,
        agent_journal: Default::default(),
        schematic_design: Default::default(),
        fab_outputs: None,
        router_tool_diameter: None,
        bom_alternates: Vec::new(),
        layout: None,
        lib_symbols: Default::default(),
        extensions: Default::default(),
        requirements: Default::default(),
        parameters: Default::default(),
        unknown: Default::default(),
    };
    let path = dir.join("demo.snxprj");
    signex_types::project::write_project(&path, &data).expect("write project");
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(crate::app::LoadedProject {
        id,
        path,
        data,
        pending_libraries: Default::default(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(id);
    Fixture {
        app,
        dir,
        _tmp: tmp,
    }
}

fn run(app: &mut Signex, command: &str, operands: &[&str]) -> CommandOutcome {
    let id = AppCommandId::new(command).expect("a command id");
    let args = if operands.is_empty() {
        CommandArgs::none()
    } else {
        CommandArgs::parse_operands(&id, operands).expect("operands parse")
    };
    let (outcome, task) = app.run_headless_command_in_test(&id, args);
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task chain settled");
    outcome
}

fn board_copper(app: &Signex, path: &Path) -> Option<(usize, f64)> {
    let board = app.document_state.first_tab_board_engine(path)?.board();
    let copper = board
        .layers
        .iter()
        .filter(|l| l.layer_type == "copper")
        .count();
    Some((copper, board.setup.as_ref()?.clearance))
}

/// #2470: a headless New PCB answers with the board it made.
pub(super) fn assert_answers_board(outcome: &CommandOutcome, path: &Path) {
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("New PCB answers with its board: {outcome:?}");
    };
    assert_eq!(answer["kind"], "pcb", "{answer}");
    assert_eq!(
        answer["path"].as_str().map(Path::new),
        Some(path),
        "{answer}"
    );
    let id = answer["id"].as_str().expect("the board's id");
    assert!(id.parse::<uuid::Uuid>().is_ok(), "{answer}");
}

#[test]
fn headless_new_pcb_with_a_built_in_profile_makes_its_board_without_a_dialog() {
    let mut f = fixture(ProjectDefaults::default());
    let outcome = run(&mut f.app, "new_pcb_document", &["profile=hdi"]);
    assert_answers_board(&outcome, &f.dir.join("demo.snxpcb"));
    assert!(f.app.ui_state.document_setup.is_none(), "no dialog");
    let hdi = SetupProfile::Hdi.pcb(8);
    assert_eq!(
        board_copper(&f.app, &f.dir.join("demo.snxpcb")),
        Some((8, hdi.clearance_mm))
    );
    assert!(!f.dir.join("demo.snxpcb").exists(), "opened unsaved");
}

#[test]
fn headless_new_pcb_with_the_project_profile_takes_the_stored_rules() {
    let advanced = ProjectSetup::from_profile(SetupProfile::Advanced).defaults();
    let mut f = fixture(advanced);
    let outcome = run(&mut f.app, "new_pcb_document", &["profile=project"]);
    assert_answers_board(&outcome, &f.dir.join("demo.snxpcb"));
    assert_eq!(
        board_copper(&f.app, &f.dir.join("demo.snxpcb")),
        Some((6, 0.1))
    );
}

#[test]
fn headless_new_pcb_without_a_profile_takes_the_project_setup_as_before() {
    let advanced = ProjectSetup::from_profile(SetupProfile::Advanced).defaults();
    let mut f = fixture(advanced);
    let outcome = run(&mut f.app, "new_pcb_document", &[]);
    assert_answers_board(&outcome, &f.dir.join("demo.snxpcb"));
    assert!(f.app.ui_state.document_setup.is_none(), "no dialog");
    assert_eq!(
        board_copper(&f.app, &f.dir.join("demo.snxpcb")),
        Some((6, 0.1))
    );
}

#[test]
fn headless_new_pcb_with_an_unknown_profile_is_refused() {
    let mut f = fixture(ProjectDefaults::default());
    let outcome = run(&mut f.app, "new_pcb_document", &["profile=nope"]);
    assert!(
        matches!(&outcome, CommandOutcome::Disabled { reason } if signex_i18n::RenderTranslatable::render_en_us(reason).contains("nope")),
        "{outcome:?}"
    );
    assert!(f.app.document_state.tabs.is_empty());
    assert!(f.app.ui_state.document_setup.is_none());
}

#[test]
fn headless_new_schematic_with_a_saved_profile_writes_its_sheet() {
    let mut f = fixture(ProjectDefaults::default());
    save_user_profile(
        &mut f.app.document_state.setup_profiles,
        "Big sheets",
        SetupProfile::Standard.pcb(8),
        SheetDefaults {
            paper_size: "A2".into(),
            show_title_block: false,
        },
        DesignatorStandard::Din40719_2,
    );
    let outcome = run(
        &mut f.app,
        "new_schematic_sheet",
        &["profile=Big sheets", "name=Power"],
    );
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    let text = std::fs::read_to_string(f.dir.join("Power.snxsch")).expect("the sheet");
    let sheet = signex_types::format::SnxSchematic::parse(&text)
        .expect("a sheet")
        .sheet;
    assert_eq!(sheet.paper_size, "A2");
    assert!(!sheet.frame.show_title_block);
    let project = &f.app.document_state.projects[0];
    assert_eq!(
        project.data.designator_standard(),
        Some(DesignatorStandard::Din40719_2)
    );
    assert!(
        project
            .data
            .sheets
            .iter()
            .any(|s| s.filename == "Power.snxsch")
    );
    // No operands: the project's setup and the first free `Sheet<n>`.
    let outcome = run(&mut f.app, "new_schematic_sheet", &[]);
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert!(f.dir.join("Sheet1.snxsch").exists());
}

/// A new sheet given another kind's name, by the command and by the file
/// dialog: refused with the kind named, nothing written and nothing listed.
/// An extension no kind claims is part of the name, as before.
#[test]
fn a_new_sheet_is_not_given_another_kinds_name() {
    let mut f = fixture(ProjectDefaults::default());
    let project = f.app.document_state.projects[0].id;
    let listed = |app: &Signex| {
        let sheets = &app.document_state.projects[0].data.sheets;
        let names = sheets.iter().map(|sheet| sheet.filename.clone());
        names.collect::<Vec<_>>()
    };
    let files = |dir: &Path| {
        let entries = std::fs::read_dir(dir).expect("the folder");
        let mut names: Vec<_> = entries.map(|e| e.expect("an entry").file_name()).collect();
        names.sort();
        names
    };
    let before = (listed(&f.app), files(&f.dir));
    for (name, noun) in names_of_other_kinds("Power") {
        let outcome = run(
            &mut f.app,
            "new_schematic_sheet",
            &[&format!("name={name}")],
        );
        let by_command = match &outcome {
            CommandOutcome::Disabled { reason } => {
                signex_i18n::RenderTranslatable::render_en_us(reason)
            }
            other => panic!("{name}: {other:?}"),
        };

        let picked = Some(f.dir.join(&name));
        let task = f.app.handle_add_new_schematic_picked(project, picked, None);
        crate::app::path_ops::settle_task(&mut f.app, task);
        let card = f.app.document_view.error_notice.take();
        let by_dialog = card.expect("a card says why").detail_line_en_us();

        for why in [by_command, by_dialog] {
            assert!(why.contains(&name) && why.contains(noun), "{name}: {why}");
        }
        assert_eq!((listed(&f.app), files(&f.dir)), before, "{name}");
    }
    let outcome = run(&mut f.app, "new_schematic_sheet", &["name=Power.v2"]);
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert!(f.dir.join("Power.v2.snxsch").exists());
}

#[test]
fn the_gui_command_opens_the_dialog_instead() {
    let mut f = fixture(ProjectDefaults::default());
    let _ = f
        .app
        .update(Message::from(super::DocumentSetupMsg::OpenRequested {
            kind: super::SetupKind::Sheet,
            project: None,
        }));
    let state = f.app.ui_state.document_setup.as_ref().expect("the dialog");
    assert_eq!(state.kind, super::SetupKind::Sheet);
    assert_eq!(state.project_name, "demo");
}

#[test]
fn the_default_sheet_name_skips_a_file_already_on_disk() {
    let mut f = fixture(ProjectDefaults::default());
    std::fs::write(f.dir.join("Sheet1.snxsch"), b"keep").expect("a stray file");
    let outcome = run(&mut f.app, "new_schematic_sheet", &[]);
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    assert_eq!(
        std::fs::read(f.dir.join("Sheet1.snxsch")).expect("read"),
        b"keep"
    );
    assert!(f.dir.join("Sheet2.snxsch").exists());
}

#[test]
fn a_missing_profile_is_said_once_per_session() {
    let mut stored = ProjectSetup::from_profile(SetupProfile::Advanced).defaults();
    stored.profile = Some("user-gone-2232".into());
    let mut f = fixture(stored);
    let needle = "names a setup profile that was removed or is not among your saved profiles";
    // The open is handled in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    for _ in 0..2 {
        let _ = f
            .app
            .update(Message::from(super::DocumentSetupMsg::OpenRequested {
                kind: super::SetupKind::Pcb,
                project: None,
            }));
        let _ = f
            .app
            .update(Message::from(super::DocumentSetupMsg::CancelRequested));
    }
    assert_eq!(caught.count(needle), 1);
}

#[test]
fn the_dialog_closes_when_its_project_closes() {
    let mut f = fixture(ProjectDefaults::default());
    let _ = f
        .app
        .update(Message::from(super::DocumentSetupMsg::OpenRequested {
            kind: super::SetupKind::Sheet,
            project: None,
        }));
    assert!(f.app.ui_state.document_setup.is_some());
    f.app.document_state.projects.clear();
    f.app.document_state.active_project = None;
    let _ = f.app.update(Message::noop());
    assert!(f.app.ui_state.document_setup.is_none());
}

/// #1283: Add New from a sheet template of the project takes its frame; a
/// template that is not there makes no sheet, and `scope` alone is refused.
#[test]
fn headless_new_schematic_from_a_sheet_template_takes_its_frame() {
    use signex_types::reuse::ReuseKind;
    let mut f = fixture(ProjectDefaults::default());
    let mut frame = signex_types::schematic::SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        version: 1,
        paper_size: "A1".to_string(),
        ..Default::default()
    };
    frame
        .title_block
        .insert("title".to_string(), "Power stage".to_string());
    let text = signex_types::format::SnxSchematic::new(frame)
        .write_string()
        .expect("encodes");
    let file = ReuseKind::SheetTemplate.entry_path(&f.dir, "A1 power");
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("folder");
    std::fs::write(&file, text).expect("the template");

    let outcome = run(
        &mut f.app,
        "new_schematic_sheet",
        &["name=Power", "template=A1 power"],
    );
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    let text = std::fs::read_to_string(f.dir.join("Power.snxsch")).expect("the sheet");
    let sheet = signex_types::format::SnxSchematic::parse(&text)
        .expect("a sheet")
        .sheet;
    assert_eq!(sheet.paper_size, "A1");
    assert_eq!(sheet.title_block["title"], "Power stage");

    let _ = run(
        &mut f.app,
        "new_schematic_sheet",
        &["name=Gone", "template=missing"],
    );
    assert!(!f.dir.join("Gone.snxsch").exists(), "no sheet is made");

    let outcome = run(
        &mut f.app,
        "new_schematic_sheet",
        &["name=Scoped", "scope=library"],
    );
    assert!(
        matches!(&outcome, CommandOutcome::Disabled { reason } if signex_i18n::RenderTranslatable::render_en_us(reason).contains("name the template")),
        "{outcome:?}"
    );
}

/// #3756: `template=` finds the sheet template whatever the case of its
/// extension, `power.SNXSCH` for `power`, as `list_templates` lists it.
#[test]
fn headless_new_schematic_finds_a_template_in_any_extension_case() {
    use signex_types::reuse::ReuseKind;
    let mut f = fixture(ProjectDefaults::default());
    let frame = signex_types::schematic::SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        version: 1,
        paper_size: "A1".to_string(),
        ..Default::default()
    };
    let text = signex_types::format::SnxSchematic::new(frame)
        .write_string()
        .expect("encodes");
    let folder = ReuseKind::SheetTemplate.folder(&f.dir);
    std::fs::create_dir_all(&folder).expect("folder");
    std::fs::write(folder.join("power.SNXSCH"), text).expect("the template");

    let outcome = run(
        &mut f.app,
        "new_schematic_sheet",
        &["name=Power", "template=power"],
    );
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
    let text = std::fs::read_to_string(f.dir.join("Power.snxsch")).expect("the sheet");
    let sheet = signex_types::format::SnxSchematic::parse(&text)
        .expect("a sheet")
        .sheet;
    assert_eq!(sheet.paper_size, "A1");
}

/// #2470: `document` names the project the board joins and `name` its file;
/// nothing is written, the board and the project stay unsaved.
#[test]
fn headless_new_pcb_names_its_project_and_its_board_file() {
    let mut f = fixture(ProjectDefaults::default());
    f.app.document_state.active_project = None;
    let project = f.dir.join("demo.snxprj");
    let document = format!("document={}", project.display());
    let outcome = run(&mut f.app, "new_pcb_document", &[&document, "name=Main"]);
    let board = f.dir.join("Main.snxpcb");
    assert_answers_board(&outcome, &board);
    assert!(!board.exists(), "opened unsaved");
    let loaded = &f.app.document_state.projects[0];
    assert_eq!(loaded.data.pcb_file.as_deref(), Some("Main.snxpcb"));
    assert!(f.app.document_state.is_document_dirty(&project));
}

#[test]
fn headless_new_pcb_keeps_the_board_the_project_names() {
    let mut f = fixture(ProjectDefaults::default());
    f.app.document_state.projects[0].data.pcb_file = Some("demo.snxpcb".into());
    let outcome = run(&mut f.app, "new_pcb_document", &["name=Other"]);
    assert!(
        matches!(&outcome, CommandOutcome::Disabled { reason } if signex_i18n::RenderTranslatable::render_en_us(reason).contains("already names the board")),
        "{outcome:?}"
    );
    assert!(f.app.document_state.tabs.is_empty());
    // The name it names is the board it makes.
    let outcome = run(&mut f.app, "new_pcb_document", &["name=demo.snxpcb"]);
    assert_answers_board(&outcome, &f.dir.join("demo.snxpcb"));
}

/// A second project in the folder of `f`, both on a volume whose case rule
/// is `fold`.
fn add_twin(f: &mut Fixture, fold: CaseFold) -> ProjectId {
    let twin = f.app.document_state.mint_project_id();
    let path = f.dir.join("twin.snxprj");
    let data = f.app.document_state.projects[0].data.clone();
    signex_types::project::write_project(&path, &data).expect("write project");
    f.app
        .document_state
        .projects
        .push(crate::app::LoadedProject {
            id: twin,
            path,
            data,
            pending_libraries: Default::default(),
            case_fold: fold,
            case_probed: true,
            case_decided: true,
        });
    let first = &mut f.app.document_state.projects[0];
    (first.case_fold, first.case_probed, first.case_decided) = (fold, true, true);
    twin
}

/// [`add_twin`], and the new board `Main.snxpcb` of the first project: open,
/// unsaved, no file on disk yet.
fn twin_beside_an_unsaved_board(f: &mut Fixture, fold: CaseFold) -> (ProjectId, PathBuf) {
    let twin = add_twin(f, fold);
    let demo = format!("document={}", f.dir.join("demo.snxprj").display());
    let board = f.dir.join("Main.snxpcb");
    let outcome = run(&mut f.app, "new_pcb_document", &[&demo, "name=Main"]);
    assert_answers_board(&outcome, &board);
    (twin, board)
}

/// The twin project asks for `main.snxpcb`.
fn ask_twin_for_main(f: &mut Fixture) -> CommandOutcome {
    let twin = format!("document={}", f.dir.join("twin.snxprj").display());
    run(&mut f.app, "new_pcb_document", &[&twin, "name=main"])
}

fn assert_only_main_is_held(app: &Signex, board: &Path) {
    let docs = &app.document_state;
    assert_eq!(docs.held_pcb_paths(), [board.to_path_buf()]);
    assert!(docs.is_document_dirty(board), "its edits are still unsaved");
    assert_eq!(docs.projects[1].data.pcb_file, None, "the twin names none");
}

/// #1149: a new board has no file yet, so only the open documents can say
/// that another spelling of its name is taken.
#[test]
fn new_pcb_under_another_case_of_an_unsaved_board_is_refused() {
    let mut f = fixture(ProjectDefaults::default());
    let (_, board) = twin_beside_an_unsaved_board(&mut f, CaseFold::FOLD);

    let outcome = ask_twin_for_main(&mut f);

    assert!(
        matches!(&outcome, CommandOutcome::Disabled { reason } if signex_i18n::RenderTranslatable::render_en_us(reason).contains("Main.snxpcb is already open")),
        "{outcome:?}"
    );
    assert_only_main_is_held(&f.app, &board);
}

#[test]
fn new_pcb_under_another_case_of_a_closed_unsaved_board_is_refused() {
    let mut f = fixture(ProjectDefaults::default());
    let (_, board) = twin_beside_an_unsaved_board(&mut f, CaseFold::FOLD);
    let _closed = f.app.close_tab_parking_dirty(0);
    assert!(f.app.document_state.tabs.is_empty());

    let outcome = ask_twin_for_main(&mut f);

    assert!(
        matches!(outcome, CommandOutcome::Disabled { .. }),
        "{outcome:?}"
    );
    assert_only_main_is_held(&f.app, &board);
}

/// Both requests pass their first check before either board is made; the
/// second one to land meets the first.
#[test]
fn two_new_pcb_requests_for_one_file_make_one_board() {
    let mut f = fixture(ProjectDefaults::default());
    let twin = add_twin(&mut f, CaseFold::FOLD);
    let demo = f.app.document_state.projects[0].id;

    let asked = [(demo, "Main.snxpcb"), (twin, "main.snxpcb")].map(|(project, name)| {
        let path = f.dir.join(name);
        f.app
            .request_new_pcb_at(Some(project), Some(path), None, None)
    });
    crate::task_driver::TaskDriver::new()
        .settle(&mut f.app, iced::Task::batch(asked))
        .expect("the task chain settled");

    assert_eq!(f.app.document_state.held_pcb_paths().len(), 1);
    assert!(f.app.document_view.error_notice.is_some(), "one is refused");
}

/// The dialog refuses before it opens, as for the board's own spelling.
#[test]
fn the_new_pcb_dialog_does_not_open_for_another_case_of_an_open_board() {
    let mut f = fixture(ProjectDefaults::default());
    let (twin, _) = twin_beside_an_unsaved_board(&mut f, CaseFold::FOLD);
    f.app.document_state.projects[1].data.pcb_file = Some("main.snxpcb".into());

    let _refused = f
        .app
        .update(Message::from(super::DocumentSetupMsg::OpenRequested {
            kind: super::SetupKind::Pcb,
            project: Some(twin),
        }));

    assert!(f.app.ui_state.document_setup.is_none(), "no dialog");
    assert!(f.app.document_view.error_notice.is_some(), "and says why");
}

/// On a volume that keeps case the two names are two boards.
#[test]
fn new_pcb_under_another_case_is_another_board_on_a_volume_that_keeps_case() {
    let mut f = fixture(ProjectDefaults::default());
    let (_, upper) = twin_beside_an_unsaved_board(&mut f, CaseFold::PRESERVE);
    let lower = f.dir.join("main.snxpcb");

    let outcome = ask_twin_for_main(&mut f);

    assert_answers_board(&outcome, &lower);
    assert_eq!(f.app.document_state.held_pcb_paths(), [upper, lower]);
}

/// #4064: a failure the path check finds late, after the command ran, is the
/// answer, for that request only: a file already at the board's path.
#[test]
fn a_late_new_pcb_failure_answers_with_its_reason() {
    let mut f = fixture(ProjectDefaults::default());
    std::fs::write(f.dir.join("demo.snxpcb"), "in the way").expect("a file in the way");

    let outcome = run(&mut f.app, "new_pcb_document", &[]);

    let CommandOutcome::Disabled { reason } = &outcome else {
        panic!("refused: {outcome:?}");
    };
    let reason = signex_i18n::RenderTranslatable::render_en_us(reason);
    assert!(reason.contains("made no document: "), "{reason}");
    assert!(
        reason.contains("A file named demo.snxpcb is already in the project folder"),
        "{reason}"
    );
    assert!(!reason.contains("gave no reason"), "{reason}");
    assert!(!f.app.document_state.command_refusal.is_armed());
    assert!(f.app.document_state.tabs.is_empty(), "no board opened");

    // The next request for a free path is answered, with no old reason.
    std::fs::remove_file(f.dir.join("demo.snxpcb")).expect("clear the way");
    let outcome = run(&mut f.app, "new_pcb_document", &[]);
    assert_answers_board(&outcome, &f.dir.join("demo.snxpcb"));
}

#[test]
fn headless_new_pcb_refuses_a_name_that_is_not_a_file_name() {
    let mut f = fixture(ProjectDefaults::default());
    let outcome = run(&mut f.app, "new_pcb_document", &["name=../away"]);
    assert!(
        matches!(&outcome, CommandOutcome::Disabled { reason } if signex_i18n::RenderTranslatable::render_en_us(reason).contains("not a usable board file name")),
        "{outcome:?}"
    );
    assert!(f.app.document_state.tabs.is_empty());
}

/// The menu's New PCB (its setup dialog, Create) and the operand form make
/// the same board at the same path.
#[test]
fn the_dialogs_create_and_the_operand_form_make_the_same_board() {
    let advanced = || ProjectSetup::from_profile(SetupProfile::Advanced).defaults();
    let mut gui = fixture(advanced());
    let _ = gui
        .app
        .update(Message::from(super::DocumentSetupMsg::OpenRequested {
            kind: super::SetupKind::Pcb,
            project: None,
        }));
    let task = gui
        .app
        .update(Message::from(super::DocumentSetupMsg::SubmitRequested));
    crate::task_driver::TaskDriver::new()
        .settle(&mut gui.app, task)
        .expect("the task chain settled");
    let mut cli = fixture(advanced());
    let outcome = run(&mut cli.app, "new_pcb_document", &[]);
    assert_answers_board(&outcome, &cli.dir.join("demo.snxpcb"));
    let made = board_copper(&gui.app, &gui.dir.join("demo.snxpcb"));
    assert!(made.is_some(), "the dialog made the board");
    assert_eq!(made, board_copper(&cli.app, &cli.dir.join("demo.snxpcb")));
}

/// Mockup row 216: Add New ▸ Schematic from template lists the project's
/// sheet templates off the update thread, and the picked card is the
/// template the new sheet takes; the plain New Schematic takes none.
#[test]
fn schematic_from_template_lists_the_project_templates_and_takes_the_pick() {
    use crate::app::design_reuse::TemplatePickerMsg;
    let mut f = fixture(ProjectDefaults::default());
    let frame = signex_types::reuse::ReuseKind::SheetTemplate.entry_path(&f.dir, "Frame");
    std::fs::create_dir_all(frame.parent().expect("folder")).expect("folder");
    std::fs::write(&frame, "").expect("template file");
    let project = f.app.project_in_view().expect("project");
    let task = f.app.open_sheet_template_setup(project);
    crate::task_driver::TaskDriver::new()
        .settle(&mut f.app, task)
        .expect("the listing landed");
    let state = f.app.ui_state.document_setup.as_ref().expect("dialog open");
    assert!(state.picks_a_template());
    let picker = state.templates.as_ref().expect("the template cards");
    assert!(picker.is_listed());
    let groups = picker.groups("Blank sheet");
    let here = groups
        .iter()
        .find(|g| g.kind == crate::app::design_reuse::TemplateGroupKind::Project)
        .expect("the This project group");
    assert_eq!(here.cards.len(), 1);
    assert_eq!(here.cards[0].file.as_deref(), Some(frame.as_path()));
    assert_eq!(state.sheet_choice().template, None, "blank until picked");
    let _ = f
        .app
        .update(Message::from(super::DocumentSetupMsg::Template(
            TemplatePickerMsg::Picked(Some(frame.clone())),
        )));
    let state = f.app.ui_state.document_setup.as_ref().expect("dialog open");
    assert_eq!(state.sheet_choice().template, Some(frame));

    let _ = f
        .app
        .update(Message::from(super::DocumentSetupMsg::CancelRequested));
    let _ = f
        .app
        .update(Message::from(super::DocumentSetupMsg::OpenRequested {
            kind: super::SetupKind::Sheet,
            project: None,
        }));
    let state = f.app.ui_state.document_setup.as_ref().expect("dialog open");
    assert!(!state.picks_a_template());
    assert_eq!(state.sheet_choice().template, None);
}

/// #3456, mockup row 216: Create in New Schematic from template makes the
/// sheet from the picked template, its parts numbered on from the project's
/// designators, and opens it unsaved: no file is written, the project lists
/// the sheet and both are unsaved.
#[test]
fn a_sheet_from_a_template_opens_unsaved_numbered_on_from_the_project() {
    use crate::app::design_reuse::TemplatePickerMsg;
    use signex_types::schematic::{SchematicSheet, Symbol};
    let mut f = fixture(ProjectDefaults::default());
    let encode = |reference: &str| {
        let sheet = SchematicSheet {
            uuid: uuid::Uuid::now_v7(),
            version: 1,
            paper_size: "A3".to_string(),
            symbols: vec![Symbol {
                uuid: uuid::Uuid::now_v7(),
                reference: reference.to_string(),
                unit: 1,
                ..Default::default()
            }],
            ..Default::default()
        };
        signex_types::format::SnxSchematic::new(sheet)
            .write_string()
            .expect("encodes")
    };
    std::fs::write(f.dir.join("demo.snxsch"), encode("R3")).expect("the project's sheet");
    let template = signex_types::reuse::ReuseKind::SheetTemplate.entry_path(&f.dir, "Divider");
    std::fs::create_dir_all(template.parent().expect("folder")).expect("folder");
    std::fs::write(&template, encode("R1")).expect("the template");

    let project = f.app.project_in_view().expect("project");
    let task = f.app.open_sheet_template_setup(project);
    crate::task_driver::TaskDriver::new()
        .settle(&mut f.app, task)
        .expect("the listing landed");
    let _ = f
        .app
        .update(Message::from(super::DocumentSetupMsg::Template(
            TemplatePickerMsg::Picked(Some(template.clone())),
        )));
    let task = f
        .app
        .update(Message::from(super::DocumentSetupMsg::SubmitRequested));
    crate::task_driver::TaskDriver::new()
        .settle(&mut f.app, task)
        .expect("the sheet was made");

    let path = f.dir.join("Sheet1.snxsch");
    assert!(!path.exists(), "nothing is written until the user saves");
    let docs = &f.app.document_state;
    let engine = docs.engines.get(&path).expect("the sheet is open");
    let sheet = engine.document();
    assert_eq!(sheet.paper_size, "A3", "the template's frame");
    assert_eq!(sheet.symbols[0].reference, "R4", "numbered on from R3");
    assert!(docs.is_document_dirty(&path), "the sheet is unsaved");
    let loaded = docs.project_by_id(project).expect("project");
    assert!(
        loaded
            .data
            .sheets
            .iter()
            .any(|s| s.filename == "Sheet1.snxsch"),
        "the project lists it"
    );
    assert!(
        docs.is_document_dirty(&loaded.path),
        "the project is unsaved"
    );
}

/// #3456 review: a child sheet placed twice keeps a designator per placement
/// (R1 at one, R5 at the other); the template's part numbers on from the
/// highest of them, never reusing R5.
#[test]
fn a_sheet_from_a_template_numbers_on_from_every_placement() {
    use crate::app::design_reuse::TemplatePickerMsg;
    use signex_types::schematic::{SchematicSheet, Symbol, SymbolInstance};
    let mut f = fixture(ProjectDefaults::default());
    let encode = |reference: &str, placements: &[&str]| {
        let instances = placements
            .iter()
            .map(|placed| SymbolInstance {
                project: "demo".to_string(),
                path: format!("/{}", uuid::Uuid::now_v7()),
                reference: (*placed).to_string(),
                unit: 1,
            })
            .collect();
        let sheet = SchematicSheet {
            uuid: uuid::Uuid::now_v7(),
            version: 1,
            paper_size: "A3".to_string(),
            symbols: vec![Symbol {
                uuid: uuid::Uuid::now_v7(),
                reference: reference.to_string(),
                unit: 1,
                instances,
                ..Default::default()
            }],
            ..Default::default()
        };
        signex_types::format::SnxSchematic::new(sheet)
            .write_string()
            .expect("encodes")
    };
    std::fs::write(f.dir.join("demo.snxsch"), encode("R1", &["R1", "R5"]))
        .expect("the project's sheet");
    let template = signex_types::reuse::ReuseKind::SheetTemplate.entry_path(&f.dir, "Divider");
    std::fs::create_dir_all(template.parent().expect("folder")).expect("folder");
    std::fs::write(&template, encode("R1", &[])).expect("the template");

    let project = f.app.project_in_view().expect("project");
    let task = f.app.open_sheet_template_setup(project);
    crate::task_driver::TaskDriver::new()
        .settle(&mut f.app, task)
        .expect("the listing landed");
    let _ = f
        .app
        .update(Message::from(super::DocumentSetupMsg::Template(
            TemplatePickerMsg::Picked(Some(template.clone())),
        )));
    let task = f
        .app
        .update(Message::from(super::DocumentSetupMsg::SubmitRequested));
    crate::task_driver::TaskDriver::new()
        .settle(&mut f.app, task)
        .expect("the sheet was made");

    let path = f.dir.join("Sheet1.snxsch");
    let engine = f.app.document_state.engines.get(&path).expect("open");
    assert_eq!(
        engine.document().symbols[0].reference,
        "R6",
        "numbered on from R5, the second placement's designator"
    );
}
