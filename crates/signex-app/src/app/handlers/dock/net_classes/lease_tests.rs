//! #3076: a net-class pick lands on a sheet's timeline and changes the
//! project's class table, so a lease on either holds it: the pick, its undo
//! and an edit of the table are refused and nothing moves.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable;
use signex_types::net_class::NetClass;

use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::document_lease::tests::{hold, holder_host};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::{TabInfo, TabKind};
use crate::extension::EditKind;
use crate::keymap::AppCommandId;
use crate::panels::NetClassMsg;

type Book = std::sync::Arc<std::sync::Mutex<crate::app::document_lease::tests::LeaseBook>>;

/// One sheet open and active in a project with the class `Power`; the holder
/// installed, holding nothing yet. The sheet's and the project's paths.
fn app_with_sheet() -> (Signex, Book, PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("signex-lease-pick-{}", uuid::Uuid::now_v7()));
    let app = app_workspace(&dir.to_string_lossy(), &["a_root.snxsch"]);
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    app.document_state.projects[0].data.net_classes = vec![NetClass::named("Power")];
    let project_id = app.document_state.projects[0].id;
    app.document_state.active_project = Some(project_id);
    let path = dir.join("a_root.snxsch");
    let sheet = signex_types::schematic::SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    open_with(&mut app.document_state, &path, sheet);
    app.document_state.tabs.push(TabInfo {
        title: "a_root.snxsch".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_state.active_path = Some(path.clone());
    let project = app.document_state.projects[0].path.clone();
    (app, book, path, project)
}

fn pick(app: &mut Signex, net: &str) {
    let project = app.document_state.projects[0].id;
    app.handle_net_class_message(&NetClassMsg::AssignNet {
        project,
        net: net.to_string(),
        class: Some("Power".to_string()),
    });
}

fn nets(app: &Signex) -> Vec<String> {
    app.document_state.projects[0].data.net_classes[0]
        .nets
        .clone()
}

fn asked(book: &Book, path: &std::path::Path) -> Vec<EditKind> {
    let book = book.lock().expect("the book");
    (book.asked.iter())
        .filter(|(asked, _)| asked == path)
        .map(|(_, kind)| *kind)
        .collect()
}

#[test]
fn the_undo_of_a_pick_on_a_held_sheet_is_refused() {
    let (mut app, book, sheet, _project) = app_with_sheet();
    pick(&mut app, "GND");
    assert_eq!(nets(&app), ["GND"]);
    hold(&book, &sheet);

    assert!(!app.step_net_class_pick(true), "the pick step is refused");
    app.handle_undo_requested();
    assert_eq!(nets(&app), ["GND"], "the pick stays");
    assert!(asked(&book, &sheet).contains(&EditKind::Undo));
}

#[test]
fn a_held_project_file_refuses_a_pick_its_undo_and_a_table_edit() {
    let (mut app, book, sheet, project) = app_with_sheet();
    pick(&mut app, "GND");
    let revision = app.document_state.engines[&sheet].revision();
    hold(&book, &project);

    app.handle_undo_requested();
    assert_eq!(nets(&app), ["GND"], "the pick's undo is refused");
    assert_eq!(
        app.document_state.engines[&sheet].revision(),
        revision,
        "and no older step of the sheet runs in its place"
    );
    pick(&mut app, "VCC");
    assert_eq!(nets(&app), ["GND"], "a new pick is refused");
    app.handle_net_class_message(&NetClassMsg::Add);
    assert_eq!(app.document_state.projects[0].data.net_classes.len(), 1);
    app.handle_net_class_message(&NetClassMsg::Undo);
    assert_eq!(nets(&app), ["GND"], "the panel's Undo is refused");
    let kinds = asked(&book, &project);
    assert!(kinds.contains(&EditKind::Edit) && kinds.contains(&EditKind::Undo));

    book.lock().expect("the book").held.clear();
    app.handle_undo_requested();
    assert!(nets(&app).is_empty(), "released: the undo lands");
}

/// The `assign_net_class` command answers a held project file with the
/// extension's reason, not "already in that class".
#[test]
fn the_assign_command_on_a_held_project_file_answers_the_reason() {
    use crate::app::document_lease::tests::HELD_REASON;
    use crate::app::handlers::menu::export::tests::sheet_with_net;
    let (mut app, book, sheet, project) = app_with_sheet();
    open_with(
        &mut app.document_state,
        &sheet,
        sheet_with_net("R1", "SIG", &[]),
    );
    hold(&book, &project);
    let refused = assign(&mut app, &sheet, "SIG", Some("Power"));
    assert!(
        refused.as_ref().is_err_and(|why| why.contains(HELD_REASON)),
        "{refused:?}"
    );
    assert!(nets(&app).is_empty(), "nothing assigned");

    book.lock().expect("the book").held.clear();
    assert_eq!(assign(&mut app, &sheet, "SIG", Some("Power")), Ok(()));
    assert_eq!(nets(&app), ["SIG"]);
}

/// `assign_net_class` from its operands on the sheet at `sheet`; `Err` with
/// the reason it is refused for.
fn assign(app: &mut Signex, sheet: &Path, net: &str, class: Option<&str>) -> Result<(), String> {
    let command = AppCommandId::new("assign_net_class").expect("a catalog id");
    let mut operands = vec![
        format!("document={}", sheet.display()),
        format!("net_name={net}"),
    ];
    operands.extend(class.map(|class| format!("class={class}")));
    let texts: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &texts).expect("operands parse");
    match app.run_operands_settled(&command, &args).0 {
        CommandOutcome::Ran => Ok(()),
        CommandOutcome::Disabled { reason } => Err(reason.render_en_us()),
        other => panic!("neither ran nor refused: {other:?}"),
    }
}

/// The class, then the net, then the leases, then a pick that changes
/// nothing: the first that bars the command is what it answers.
#[test]
fn the_assign_command_names_its_refusals_in_order() {
    use crate::app::document_lease::tests::HELD_REASON;
    use crate::app::handlers::menu::export::tests::sheet_with_net;
    let (mut app, book, sheet, _project) = app_with_sheet();
    let wired = sheet_with_net("R1", "SIG", &[]);
    open_with(&mut app.document_state, &sheet, wired);
    assert_eq!(assign(&mut app, &sheet, "SIG", Some("Power")), Ok(()));
    let steps = app.document_state.sheet_has_step(&sheet, true);
    assert!(steps, "the pick is on the sheet's timeline");
    hold(&book, &sheet);

    let why = |app: &mut Signex, net: &str, class: Option<&str>| {
        assign(app, &sheet, net, class).expect_err("refused")
    };
    assert_eq!(
        why(&mut app, "NOPE", Some("Fast")),
        "the project has no net class \"Fast\""
    );
    assert_eq!(
        why(&mut app, "NOPE", Some("Power")),
        "\"NOPE\" is not a net of the project netlist"
    );
    assert!(why(&mut app, "SIG", Some("Power")).contains(HELD_REASON));

    book.lock().expect("the book").held.clear();
    assert_eq!(
        why(&mut app, "SIG", Some("Power")),
        "\"SIG\" is already in that class"
    );
    assert_eq!(nets(&app), ["SIG"], "no refusal changed the table");
    assert_eq!(assign(&mut app, &sheet, "SIG", None), Ok(()));
    assert_eq!(why(&mut app, "SIG", None), "\"SIG\" already has no class");
    app.document_state.projects[0].data.net_classes.clear();
    assert_eq!(why(&mut app, "SIG", None), "the project has no net classes");
}
