//! #3032: where a DRC run reads the parts' 3D bodies from is an input of the
//! run. `check_drc` and `query_part_heights` take `libraries=<.snxlib files>`
//! and find a body in a library the session never opened; without it they
//! read the session's open libraries, as before.

use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_drc_dsl::fixture::BaseRule;
use signex_library::adapter::LibraryAdapter;
use signex_library::adapters::local_git::LocalGitAdapter;
use signex_library::{Footprint, FootprintFile};
use signex_types::part::FootprintSourceRef;
use signex_types::pcb::PcbBoard;
use signex_types::project::ProjectRules;

use super::check_drc_tests::{
    BOARD, check, dsl, open_board, report, rules_and_items, set_rules, write_board,
};
use crate::app::Signex;
use crate::app::command::project_name_tests::project_app;
use crate::library::NewLibraryDefaults;

const TALL: &str = "rule tall on component require height <= 5mm then error";

/// A library at `dir/L.snxlib` whose one footprint has a 9 mm body; its file
/// and the footprint's source.
fn tall_library(dir: &Path) -> (PathBuf, FootprintSourceRef) {
    let file = dir.join("L.snxlib");
    crate::library::commands::create_library_file(&file, &NewLibraryDefaults::default())
        .expect("library");
    let mut footprint = Footprint::empty("TALL");
    footprint.body_3d.height_mm = 9.0;
    let uuid = footprint.uuid;
    std::fs::create_dir_all(dir.join("footprints")).unwrap();
    std::fs::write(
        dir.join("footprints").join(format!("{uuid}.snxfpt")),
        FootprintFile::from_footprint(footprint)
            .to_toml_string()
            .unwrap(),
    )
    .unwrap();
    let library = LocalGitAdapter::open_to_read(&file)
        .expect("opens")
        .manifest()
        .library
        .library_id;
    let source = FootprintSourceRef {
        library,
        footprint: uuid,
        version: "1.0.0".into(),
    };
    (file, source)
}

/// A board of two 2 mm parts, U1 from `source`.
fn board_with_a_part_of(source: FootprintSourceRef) -> PcbBoard {
    let mut board = BaseRule::Courtyard.board(false);
    for footprint in &mut board.footprints {
        footprint.component.height_mm = 2.0;
    }
    board.footprints[0].library_ref = Some(source);
    board
}

/// An app with a board of two 2 mm parts, U1 from `source`, under `TALL`,
/// and no library open.
fn app_with_board(dir: &tempfile::TempDir, source: FootprintSourceRef) -> (Signex, PathBuf) {
    let mut app = project_app(dir);
    let path = dir.path().join(BOARD);
    write_board(&path, board_with_a_part_of(source));
    app.document_state.projects[0].data.pcb_file = Some(BOARD.into());
    set_rules(
        &mut app,
        ProjectRules {
            drc: dsl(TALL),
            ..ProjectRules::default()
        },
    );
    (app, path)
}

#[test]
fn check_drc_reads_a_body_from_a_library_it_is_given_that_is_not_open() {
    let libraries = tempfile::tempdir().unwrap();
    let (file, source) = tall_library(libraries.path());
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir, source);
    assert!(app.library.open_libraries.is_empty());

    let given = format!("libraries={}", file.display());
    let found = report(&mut app, &path, &[given.as_str()]);
    let rules: Vec<String> = rules_and_items(&found).into_iter().map(|r| r.0).collect();
    assert_eq!(
        rules,
        ["user::tall"],
        "the 9 mm body breaks the 5 mm limit: {found}"
    );
}

#[test]
fn check_drc_without_the_operand_reads_only_the_open_libraries() {
    let libraries = tempfile::tempdir().unwrap();
    let (_, source) = tall_library(libraries.path());
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir, source);

    let found = report(&mut app, &path, &[]);
    assert!(
        rules_and_items(&found).is_empty(),
        "no library is open, so the stored 2 mm height is used: {found}"
    );
}

#[test]
fn query_part_heights_reads_a_body_from_a_library_it_is_given() {
    use crate::app::command::{CommandArgs, CommandOutcome};
    use crate::keymap::AppCommandId;

    let libraries = tempfile::tempdir().unwrap();
    let (file, source) = tall_library(libraries.path());
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir, source);
    open_board(&mut app, &path);

    let id = AppCommandId::new("query_part_heights").expect("a catalog id");
    let doc = format!("document={}", path.display());
    let given = format!("libraries={}", file.display());
    let args = CommandArgs::parse_operands(&id, &[doc.as_str(), given.as_str()]).expect("operands");
    let CommandOutcome::Answered(answer) = app.run_operands_settled(&id, &args).0 else {
        panic!("query_part_heights did not answer");
    };
    let u1 = answer["parts"]
        .as_array()
        .and_then(|parts| parts.iter().find(|p| p["designator"] == "U1"))
        .cloned()
        .unwrap_or(Value::Null);
    assert_eq!(u1["height_mm"], 9.0, "{answer}");
    assert_eq!(answer["unread"], serde_json::json!([]), "{answer}");
}

/// The roots `check_drc` of `path` would read given `libraries=<file>`.
fn roots_for(
    app: &Signex,
    path: &Path,
    file: &Path,
) -> Result<crate::app::handlers::pcb_drc_bodies::DrcLibraries, String> {
    use crate::app::command::CommandArgs;
    use crate::keymap::AppCommandId;
    use signex_i18n::RenderTranslatable;

    let id = AppCommandId::new("check_drc").expect("a catalog id");
    let doc = format!("document={}", path.display());
    let given = format!("libraries={}", file.display());
    let args = CommandArgs::parse_operands(&id, &[doc.as_str(), given.as_str()]).expect("operands");
    let project = app.document_state.projects.first().map(|p| p.dir());
    app.drc_library_roots(&args, project, path)
        .map_err(|reason| reason.render_en_us())
}

#[test]
fn an_agent_may_not_name_a_library_outside_the_project() {
    use crate::app::command::CommandOutcome;
    use signex_i18n::RenderTranslatable;

    let libraries = tempfile::tempdir().unwrap();
    let (file, source) = tall_library(libraries.path());
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir, source);
    app.agent.serving = true;

    let given = format!("libraries={}", file.display());
    let CommandOutcome::Disabled { reason } = check(&mut app, &path, &[given.as_str()]) else {
        panic!("an outside library was not refused");
    };
    let said = reason.render_en_us();
    assert!(said.contains(&file.display().to_string()), "{said}");
    assert!(said.contains("outside the project folder"), "{said}");
}

#[test]
fn an_agent_may_name_a_library_inside_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let inside = dir.path().join("libs");
    std::fs::create_dir_all(&inside).unwrap();
    let (file, source) = tall_library(&inside);
    let (mut app, path) = app_with_board(&dir, source);
    app.agent.serving = true;

    let roots = roots_for(&app, &path, &file).expect("accepted");
    assert_eq!(roots.len(), 1);
}

#[cfg(unix)]
#[test]
fn a_link_inside_the_project_that_leads_out_counts_as_outside() {
    let libraries = tempfile::tempdir().unwrap();
    let (file, source) = tall_library(libraries.path());
    let dir = tempfile::tempdir().unwrap();
    let link = dir.path().join("link.snxlib");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    let (mut app, path) = app_with_board(&dir, source);
    app.agent.serving = true;

    let why = roots_for(&app, &path, &link).expect_err("refused");
    assert!(why.contains("outside the project folder"), "{why}");
}

#[test]
fn a_person_in_the_gui_may_name_a_library_anywhere() {
    let libraries = tempfile::tempdir().unwrap();
    let (file, source) = tall_library(libraries.path());
    let dir = tempfile::tempdir().unwrap();
    let (app, path) = app_with_board(&dir, source);
    assert!(!app.agent.serving && app.headless_answers().is_none());

    let roots = roots_for(&app, &path, &file).expect("the GUI is not confined");
    assert_eq!(roots.len(), 1);
}

/// A library inside `inside` whose footprint attaches a STEP model that only
/// `step/<hash>.step` beside the library holds, and that file a link to a
/// model in `outside`. The library's file and the footprint's source.
#[cfg(unix)]
pub(crate) fn library_with_a_linked_out_model(
    inside: &Path,
    outside: &Path,
) -> (PathBuf, FootprintSourceRef) {
    use signex_library::{StepAttachment, step_model_hash};

    const TRIANGLE: &str = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('t'),'2;1');\nENDSEC;\nDATA;\n#1 = CARTESIAN_POINT('',(0.,0.,0.));\n#2 = CARTESIAN_POINT('',(1.,0.,0.));\n#3 = CARTESIAN_POINT('',(0.,1.,0.));\n#10 = VERTEX_POINT('',#1);\n#11 = VERTEX_POINT('',#2);\n#12 = VERTEX_POINT('',#3);\n#20 = POLY_LOOP('',(#10,#11,#12));\n#21 = FACE_OUTER_BOUND('',#20,.T.);\n#30 = ADVANCED_FACE('',(#21),#999,.T.);\nENDSEC;\nEND-ISO-10303-21;\n";
    let hash = step_model_hash(TRIANGLE.as_bytes());
    let mut footprint = Footprint::empty("LINKED");
    footprint.step_attachment = Some(StepAttachment {
        content_hash: hash.clone(),
        filename: "m.step".into(),
        offset_xyz: [0.0; 3],
        rotation_xyz: [0.0; 3],
    });
    let uuid = footprint.uuid;
    let file = inside.join("L.snxlib");
    crate::library::commands::create_library_file(&file, &NewLibraryDefaults::default())
        .expect("library");
    std::fs::create_dir_all(inside.join("footprints")).unwrap();
    std::fs::write(
        inside.join("footprints").join(format!("{uuid}.snxfpt")),
        FootprintFile::from_footprint(footprint)
            .to_toml_string()
            .unwrap(),
    )
    .unwrap();
    std::fs::create_dir_all(inside.join("step")).unwrap();
    let target = outside.join("m.step");
    std::fs::write(&target, TRIANGLE).unwrap();
    std::os::unix::fs::symlink(&target, inside.join("step").join(format!("{hash}.step"))).unwrap();
    let library = LocalGitAdapter::open_to_read(&file)
        .expect("opens")
        .manifest()
        .library
        .library_id;
    let source = FootprintSourceRef {
        library,
        footprint: uuid,
        version: "1.0.0".into(),
    };
    (file, source)
}

#[cfg(unix)]
#[test]
fn a_confined_run_does_not_read_a_model_a_library_links_out_of_the_project() {
    let outside = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let inside = dir.path().join("libs");
    std::fs::create_dir_all(&inside).unwrap();
    let (file, source) = library_with_a_linked_out_model(&inside, outside.path());
    let (mut app, path) = app_with_board(&dir, source.clone());

    // The GUI reads it.
    let gui = roots_for(&app, &path, &file).expect("the GUI is not confined");
    let read = gui.read(std::slice::from_ref(&source));
    assert!(read.failures.is_empty(), "{:?}", read.failures);
    assert_eq!(read.models.len(), 1);

    // An agent's run does not: the model is skipped with a reason.
    app.agent.serving = true;
    let agent = roots_for(&app, &path, &file).expect("the library is inside the project");
    let read = agent.read(std::slice::from_ref(&source));
    assert!(read.models.is_empty(), "{:?}", read.models);
    assert!(
        read.failures[0].1.contains("it is not read"),
        "{:?}",
        read.failures
    );
}

#[test]
fn a_root_that_does_not_resolve_is_refused_to_a_confined_run() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir, tall_library(tempfile::tempdir().unwrap().path()).1);
    app.agent.serving = true;

    let gone = dir.path().join("gone.snxlib");
    let why = roots_for(&app, &path, &gone).expect_err("refused");
    assert!(why.contains("not a readable file"), "{why}");
}

#[test]
fn the_headless_cli_may_not_name_a_library_outside_the_project() {
    let libraries = tempfile::tempdir().unwrap();
    let (file, source) = tall_library(libraries.path());
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir, source);
    app.configure_headless(Default::default());
    assert!(app.headless_answers().is_some());

    let why = roots_for(&app, &path, &file).expect_err("refused");
    assert!(why.contains("outside the project folder"), "{why}");
}

/// #3571 changed this: an agent's run reaches only the libraries of its
/// document's project, so an open library outside the project is refused to
/// it like any other file outside the folder ("a library outside it, open or
/// not, is refused", DECISIONS 2026-12-05). The window still reads it, as it
/// did. (Was `an_agent_may_name_the_file_of_an_open_library_outside_the_project`,
/// which accepted it for an agent.)
#[test]
fn an_open_library_outside_the_project_is_read_in_the_window_and_refused_to_an_agent() {
    let libraries = tempfile::tempdir().unwrap();
    let (file, source) = tall_library(libraries.path());
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(&dir, source.clone());
    open_library(&mut app, file.clone(), &source);

    let roots = roots_for(&app, &path, &file).expect("an open library is accepted");
    assert_eq!(roots.len(), 1);

    app.agent.serving = true;
    let why = roots_for(&app, &path, &file).expect_err("refused to an agent");
    assert!(why.contains("outside the project folder"), "{why}");
}

/// #3736 (app-handlers-3-2): the check job behind requirements checks,
/// notebook generation and output-job Validate keeps a confined run's open
/// libraries to their own folders, as `check_drc` does.
#[cfg(unix)]
#[test]
fn a_confined_check_job_does_not_read_a_model_an_open_library_links_out_of_its_folder() {
    let outside = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let inside = dir.path().join("libs");
    std::fs::create_dir_all(&inside).unwrap();
    let (file, source) = library_with_a_linked_out_model(&inside, outside.path());
    let (mut app, path) = app_with_board(&dir, source.clone());
    open_library(&mut app, file, &source);

    // A person's run reads the linked model.
    let gui = app.drc_check_job(&path, app.document_state.projects.first())()
        .expect("the board is checked");
    assert!(!unread(&gui.warnings), "{:?}", gui.warnings);

    // A headless run does not: the model is skipped with a reason.
    app.configure_headless(Default::default());
    let headless = app.drc_check_job(&path, app.document_state.projects.first())()
        .expect("the board is checked");
    assert!(unread(&headless.warnings), "{:?}", headless.warnings);
}

/// #3886: the check job of a loose board (in no project) keeps a headless
/// run's open libraries to their own folders too, as a project's board.
#[cfg(unix)]
#[test]
fn a_headless_check_job_of_a_loose_board_does_not_read_a_model_an_open_library_links_out_of_its_folder()
 {
    let outside = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let inside = dir.path().join("libs");
    std::fs::create_dir_all(&inside).unwrap();
    let (file, source) = library_with_a_linked_out_model(&inside, outside.path());
    let (mut app, _task) = Signex::new();
    let path = dir.path().join(BOARD);
    write_board(&path, board_with_a_part_of(source.clone()));
    app.document_state.machine_rules.drc = dsl(TALL);
    open_library(&mut app, file, &source);
    assert!(app.document_state.projects.is_empty(), "a loose board");

    // A person's run reads the linked model.
    let gui = app.drc_check_job(&path, None)().expect("the board is checked");
    assert!(!unread(&gui.warnings), "{:?}", gui.warnings);

    // A headless run does not: the model is skipped with a reason.
    app.configure_headless(Default::default());
    let headless = app.drc_check_job(&path, None)().expect("the board is checked");
    assert!(unread(&headless.warnings), "{:?}", headless.warnings);
}

/// Whether a DRC run's `warnings` say a part's model was not read.
#[cfg(unix)]
fn unread(warnings: &[String]) -> bool {
    warnings.iter().any(|w| w.contains("it is not read"))
}

/// `file`, the library of `source`, opened in the session.
pub(crate) fn open_library(app: &mut Signex, file: PathBuf, source: &FootprintSourceRef) {
    use std::collections::HashMap;

    use crate::library::state::{LibraryDisplaySettings, OpenLibrary};

    app.library.open_libraries.push(OpenLibrary {
        root: file,
        display_name: "L".into(),
        library_id: source.library,
        tables: HashMap::new(),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        pricing: HashMap::new(),
        alternate_supply: Default::default(),
        own_edit_stamp: None,
        display: LibraryDisplaySettings::default(),
        provenance: Default::default(),
    });
}
