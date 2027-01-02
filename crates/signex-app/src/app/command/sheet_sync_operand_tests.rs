//! #1276 — Create Sheet Symbol From Sheet and Synchronize Sheet Entries and
//! Ports from operands: one undo step each, the file read before the edit
//! runs, the `place_sheet_symbol` checks (a loop at any depth included).

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable;

use serde_json::{Value, json};
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet};
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::agent::Origin;
use crate::app::handlers::canvas::placement_tests::grid;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::sheet_hierarchy::{SheetHierarchy, SheetNode, SheetNodeKind};
use crate::keymap::AppCommandId;

/// A grid-snapping app with an empty sheet active as `main.snxsch` in `dir`.
fn app_in(dir: &Path) -> Signex {
    with_main(Signex::new().0, dir)
}

/// `app` snapping to the grid, with an empty sheet active as `main.snxsch`
/// in `dir`.
fn with_main(mut app: Signex, dir: &Path) -> Signex {
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 1.27;
    add_sheet_with(
        &mut app,
        &dir.join("main.snxsch"),
        SchematicSheet::default(),
    );
    app
}

fn pt(p: Point) -> String {
    format!("{},{}", p.x, p.y)
}

fn run(app: &mut Signex, id: &str, operands: &[String]) -> CommandOutcome {
    let id = AppCommandId::new(id).expect("a catalog id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&id, &refs).expect("operands");
    app.run_operands_settled(&id, &args).0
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

fn doc(app: &Signex) -> &SchematicSheet {
    app.document_state
        .active_engine()
        .expect("engine")
        .document()
}

fn undo(app: &mut Signex) {
    let undo = AppCommandId::new("undo").expect("id");
    let _ = app.dispatch_command_reporting(&undo, CommandArgs::none(), None);
}

/// Write the sheet `file` in `dir` with hierarchical labels `names`.
fn write_sheet(dir: &Path, file: &str, names: &[&str]) -> PathBuf {
    let path = dir.join(file);
    let labels = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            Label::new(
                *name,
                Point::new(20.0, 20.0 + 5.08 * i as f64),
                LabelType::Hierarchical,
            )
        })
        .collect();
    let sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        labels,
        ..Default::default()
    };
    signex_engine::Engine::new_with_path(sheet, Some(path.clone()))
        .expect("engine")
        .save()
        .expect("write sheet");
    path
}

fn create(app: &mut Signex, path: &Path, extra: &[String]) -> CommandOutcome {
    let mut operands = vec![format!("path={}", path.display())];
    operands.extend_from_slice(extra);
    run(app, "create_sheet_symbol_from_sheet", &operands)
}

#[test]
fn a_symbol_from_a_sheet_file_has_every_port_and_is_one_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let charger = write_sheet(dir.path(), "charger.snxsch", &["SDA", "SCL"]);
    let mut app = app_in(dir.path());
    let at = grid(20.0, 60.0);
    let answer = answered(create(&mut app, &charger, &[format!("at={}", pt(at))]));
    assert_eq!(answer["name"], "charger");
    assert_eq!(answer["file"], "charger.snxsch");
    assert_eq!(answer["at"], json!([at.x, at.y]));
    assert_eq!(answer["entries"], json!(["SCL", "SDA"]));
    let placed = &doc(&app).child_sheets[0];
    assert_eq!(placed.uuid.to_string(), answer["id"]);
    assert_eq!(placed.pins.len(), 2);
    undo(&mut app);
    assert!(doc(&app).child_sheets.is_empty(), "one undo step");
}

#[test]
fn a_file_already_placed_or_missing_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let charger = write_sheet(dir.path(), "charger.snxsch", &["SDA"]);
    let mut app = app_in(dir.path());
    answered(create(&mut app, &charger, &[]));
    let again = refusal(create(&mut app, &charger, &[]));
    assert!(
        again.contains("already refers to charger.snxsch"),
        "{again}"
    );
    // A file that is not there has no ports to make entries for.
    refusal(create(&mut app, &dir.path().join("nope.snxsch"), &[]));
    assert_eq!(doc(&app).child_sheets.len(), 1);
}

fn node(dir: &Path, file: &str, children: Vec<SheetNode>) -> SheetNode {
    SheetNode {
        name: file.into(),
        filename: file.into(),
        placed_as: Some(Uuid::now_v7()),
        path: dir.join(file),
        kind: SheetNodeKind::Present,
        detail: None,
        children,
    }
}

/// Write the sheet `file` in `dir` with one sheet symbol placing `places`.
fn write_parent(dir: &Path, file: &str, places: &str) -> PathBuf {
    let path = dir.join(file);
    let symbol = signex_types::schematic::ChildSheet {
        uuid: Uuid::now_v7(),
        name: places.trim_end_matches(".snxsch").to_string(),
        filename: places.to_string(),
        position: Point::new(0.0, 0.0),
        size: (30.0, 30.0),
        stroke_width: 0.0,
        fill: signex_types::schematic::FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    };
    let sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        child_sheets: vec![symbol],
        ..Default::default()
    };
    signex_engine::Engine::new_with_path(sheet, Some(path.clone()))
        .expect("engine")
        .save()
        .expect("write sheet");
    path
}

/// main (A, edited) is open; b places c and c places main, both closed and in
/// no hierarchy a window holds: a symbol for b would close A→B→C→A. The GUI
/// refuses it the same way (`sheet_sync::tests::a_loop_through_two_closed_sheets_is_refused`).
#[test]
fn a_loop_two_levels_down_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let d = dir.path();
    let b = write_parent(d, "b.snxsch", "c.snxsch");
    write_parent(d, "c.snxsch", "main.snxsch");
    let mut app = app_in(d);
    let reason = refusal(create(&mut app, &b, &[]));
    assert!(reason.contains("places this sheet below it"), "{reason}");
    let merged = refusal(create(&mut app, &b, &["allow_merge=true".to_string()]));
    assert!(merged.contains("places this sheet below it"), "{merged}");
    assert!(doc(&app).child_sheets.is_empty());
}

/// top places mid, mid places main (the edited sheet): top is main's
/// grandparent, two levels up.
#[test]
fn a_grandparent_is_refused_as_a_loop() {
    let dir = tempfile::tempdir().expect("tempdir");
    let d = dir.path();
    let top = write_sheet(d, "top.snxsch", &["VIN"]);
    let mut app = app_in(d);
    let mid = node(d, "mid.snxsch", vec![node(d, "main.snxsch", Vec::new())]);
    app.document_view.panel_ctx.navigator.hierarchy = Some(SheetHierarchy {
        root: Some(node(d, "top.snxsch", vec![mid])),
        ..Default::default()
    });
    let reason = refusal(create(&mut app, &top, &[]));
    assert!(reason.contains("is an ancestor of this sheet"), "{reason}");
    assert!(doc(&app).child_sheets.is_empty());
}

/// `Charger` from grid (20, 20) to (40, 40), referring to `charger.snxsch`.
fn charger_symbol(app: &mut Signex) -> Value {
    answered(run(
        app,
        "place_sheet_symbol",
        &[
            format!("start={}", pt(grid(20.0, 20.0))),
            format!("end={}", pt(grid(40.0, 40.0))),
            "name=Charger".into(),
            "file=charger.snxsch".into(),
        ],
    ))
}

fn sync(app: &mut Signex, symbol: &str, direction: &str) -> CommandOutcome {
    run(
        app,
        "sync_sheet_entries",
        &[format!("symbol={symbol}"), format!("direction={direction}")],
    )
}

fn entry_names(app: &Signex) -> Vec<String> {
    let mut names: Vec<String> = doc(app).child_sheets[0]
        .pins
        .iter()
        .map(|p| p.name.clone())
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn to_symbol_by_name_or_id_adds_the_ports_and_answers_the_changes() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_sheet(dir.path(), "charger.snxsch", &["SDA", "SCL"]);
    let mut app = app_in(dir.path());
    let placed = charger_symbol(&mut app);
    let first = answered(sync(&mut app, "Charger", "to_symbol"));
    assert_eq!(first["direction"], "to_symbol");
    assert_eq!(first["added"], json!(["SCL", "SDA"]));
    assert_eq!(first["removed"], json!([]));
    assert_eq!(first["renamed"], json!([]));
    assert_eq!(entry_names(&app), ["SCL", "SDA"]);
    // The sides agree now: nothing to change, nothing changed.
    let id = placed["id"].as_str().expect("id").to_string();
    let second = answered(sync(&mut app, &id, "to_symbol"));
    assert_eq!(second["added"], json!([]));
    undo(&mut app);
    assert!(entry_names(&app).is_empty(), "one undo step");
}

#[test]
fn to_sheet_changes_the_closed_child_in_memory_only() {
    let dir = tempfile::tempdir().expect("tempdir");
    let child = write_sheet(dir.path(), "charger.snxsch", &[]);
    let on_disk = std::fs::read_to_string(&child).expect("child file");
    let mut app = app_in(dir.path());
    charger_symbol(&mut app);
    answered(run(
        &mut app,
        "place_sheet_entry",
        &[
            "sheet=Charger".into(),
            format!("at={}", pt(grid(20.0, 24.0))),
            "name=VIN".into(),
        ],
    ));
    let answer = answered(sync(&mut app, "Charger", "to_sheet"));
    assert_eq!(answer["added"], json!(["VIN"]));
    let engine = app
        .document_state
        .engines
        .get(&child)
        .expect("the closed child is held in memory");
    let ports: Vec<String> = signex_engine::exposed_sheet_ports(engine.document())
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(ports, ["VIN"]);
    assert_eq!(
        std::fs::read_to_string(&child).expect("child file"),
        on_disk,
        "nothing is written until Save"
    );
}

/// The ports of the open child at `path`.
fn child_ports(app: &Signex, path: &Path) -> Vec<String> {
    signex_engine::exposed_sheet_ports(app.document_state.engines[path].document())
        .into_iter()
        .map(|port| port.name)
        .collect()
}

/// `to_sheet` on a sheet named by `document` while another is in view: the
/// child changes as one undo step of its own, and neither sheet of the call
/// changes. Without a difference nothing changes and the answer says so.
#[test]
fn to_sheet_from_a_named_sheet_is_one_step_of_the_child_alone() {
    let dir = tempfile::tempdir().expect("tempdir");
    let child = write_sheet(dir.path(), "charger.snxsch", &["VIN"]);
    let mut app = app_in(dir.path());
    charger_symbol(&mut app);
    let main = dir.path().join("main.snxsch");
    let front = dir.path().join("front.snxsch");
    add_sheet_with(&mut app, &front, SchematicSheet::default());
    let before = app.document_state.engines[&main].revision();
    let operands = [
        "symbol=Charger".to_string(),
        "direction=to_sheet".to_string(),
        format!("document={}", main.display()),
    ];

    let first = answered(run(&mut app, "sync_sheet_entries", &operands));

    assert_eq!(first["direction"], "to_sheet");
    assert_eq!(first["removed"], json!(["VIN"]), "{first}");
    assert!(child_ports(&app, &child).is_empty());
    assert!(app.document_state.engines[&child].can_undo());
    assert_eq!(app.document_state.engines[&main].revision(), before);
    let in_view = &app.document_state.active_path;
    assert_eq!(in_view.as_deref(), Some(front.as_path()));
    assert!(!app.document_state.engines[&front].can_undo());

    let revision = app.document_state.engines[&child].revision();
    let second = answered(run(&mut app, "sync_sheet_entries", &operands));
    assert_eq!(second["removed"], json!([]), "{second}");
    assert_eq!(app.document_state.engines[&child].revision(), revision);
}

/// A request that is a step of its own (`agent.serving`): the child joins
/// that step, so its change carries the group and the label of the request.
#[test]
fn to_sheet_run_as_one_step_joins_the_child_to_the_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let child = write_sheet(dir.path(), "charger.snxsch", &["VIN"]);
    // A command client names the documents of an open project only.
    let project = app_workspace(&dir.path().to_string_lossy(), &["main.snxsch"]);
    let mut app = with_main(project, dir.path());
    charger_symbol(&mut app);
    let main = dir.path().join("main.snxsch");
    let before = app.document_state.engines[&main].revision();
    let operands = [
        "symbol=Charger".to_string(),
        "direction=to_sheet".to_string(),
        format!("document={}", main.display()),
    ];

    app.agent.serving = true;
    let ran = app.with_origin(Origin::agent(None), |app| {
        run(app, "sync_sheet_entries", &operands)
    });
    app.agent.serving = false;

    assert_eq!(answered(ran)["removed"], json!(["VIN"]));
    assert!(child_ports(&app, &child).is_empty());
    assert_eq!(app.document_state.engines[&main].revision(), before);
    let group = (app.document_state.engines[&child].next_undo_group())
        .expect("the child's step carries the group of the request");
    let edits = &app.document_state.agent_edits;
    assert_eq!(
        edits.labels.get(&group).map(String::as_str),
        Some("Command client: sync_sheet_entries on main.snxsch")
    );
    assert!(edits.joined.is_empty(), "the step let go of the child");
}

/// The symbol `Charger` on `main.snxsch` in `dir`, referring to
/// `parts/charger.snxsch`, a sheet with the port `VIN`. The child's path.
fn charger_in_parts(app: &mut Signex, dir: &Path) -> PathBuf {
    let parts = dir.join("parts");
    std::fs::create_dir_all(&parts).expect("the folder");
    let child = write_sheet(&parts, "charger.snxsch", &["VIN"]);
    let operands = [
        format!("start={}", pt(grid(20.0, 20.0))),
        format!("end={}", pt(grid(40.0, 40.0))),
        "name=Charger".to_string(),
        "file=parts/charger.snxsch".to_string(),
    ];
    answered(run(app, "place_sheet_symbol", &operands));
    child
}

#[test]
fn a_child_in_a_folder_of_the_project_syncs_in_both_directions() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_in(dir.path());
    let child = charger_in_parts(&mut app, dir.path());

    let to_symbol = answered(sync(&mut app, "Charger", "to_symbol"));
    assert_eq!(to_symbol["added"], json!(["VIN"]), "{to_symbol}");
    assert_eq!(entry_names(&app), ["VIN"]);

    let entry = [
        "sheet=Charger".to_string(),
        format!("at={}", pt(grid(40.0, 30.0))),
        "name=EN".to_string(),
    ];
    answered(run(&mut app, "place_sheet_entry", &entry));
    let to_sheet = answered(sync(&mut app, "Charger", "to_sheet"));
    assert_eq!(to_sheet["added"], json!(["EN"]), "{to_sheet}");
    let mut ports = child_ports(&app, &child);
    ports.sort_unstable();
    assert_eq!(ports, ["EN", "VIN"]);
}

/// The place check of `place_sheet_symbol`: a child behind a linked folder is
/// refused in both directions, closed or open, and both sheets stay.
#[cfg(unix)]
#[test]
fn a_sync_asks_the_place_check_of_placing_a_sheet_symbol() {
    const REFUSED: &str = "the sheet must be inside the project folder";
    let dir = tempfile::tempdir().expect("tempdir");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).expect("the project folder");
    let mut app = app_in(&project);
    let child = charger_in_parts(&mut app, &project);
    let elsewhere = dir.path().join("elsewhere");
    std::fs::rename(project.join("parts"), &elsewhere).expect("the folder moves");
    std::os::unix::fs::symlink(&elsewhere, project.join("parts")).expect("a link");
    let on_disk = std::fs::read_to_string(&child).expect("the child file");
    let main = project.join("main.snxsch");
    let before = app.document_state.engines[&main].revision();

    for direction in ["to_symbol", "to_sheet"] {
        let reason = refusal(sync(&mut app, "Charger", direction));
        assert!(reason.contains(REFUSED), "{direction}: {reason}");
        let engines = &app.document_state.engines;
        assert!(!engines.contains_key(&child), "{direction}: still closed");
    }

    let at = Point::new(20.0, 20.0);
    let open = SchematicSheet {
        uuid: Uuid::now_v7(),
        labels: vec![Label::new("VIN", at, LabelType::Hierarchical)],
        ..Default::default()
    };
    let engine = signex_engine::Engine::new(open).expect("engine");
    app.document_state.engines.insert(child.clone(), engine);
    for direction in ["to_symbol", "to_sheet"] {
        let reason = refusal(sync(&mut app, "Charger", direction));
        assert!(reason.contains(REFUSED), "{direction}, open: {reason}");
    }

    assert_eq!(child_ports(&app, &child), ["VIN"]);
    assert!(entry_names(&app).is_empty());
    assert_eq!(app.document_state.engines[&main].revision(), before);
    let now = std::fs::read_to_string(&child).expect("the child file");
    assert_eq!(now, on_disk);
}

/// A child a newer Signex wrote is named, and keeps its ports.
#[test]
fn to_sheet_into_a_read_only_child_is_refused_by_its_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let child = write_sheet(dir.path(), "charger.snxsch", &["VIN"]);
    let mut app = app_in(dir.path());
    charger_symbol(&mut app);
    let at = Point::new(20.0, 20.0);
    let mut newer = SchematicSheet {
        uuid: Uuid::now_v7(),
        labels: vec![Label::new("VIN", at, LabelType::Hierarchical)],
        ..Default::default()
    };
    newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
    let engine = signex_engine::Engine::new(newer).expect("engine");
    app.document_state.engines.insert(child.clone(), engine);

    let reason = refusal(sync(&mut app, "Charger", "to_sheet"));

    assert_eq!(reason, format!("{} opens read-only", child.display()));
    assert_eq!(child_ports(&app, &child), ["VIN"]);
}

#[test]
fn an_unknown_direction_or_symbol_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_sheet(dir.path(), "charger.snxsch", &["SDA"]);
    let mut app = app_in(dir.path());
    charger_symbol(&mut app);
    let direction = refusal(sync(&mut app, "Charger", "both"));
    assert!(direction.contains("to_symbol or to_sheet"), "{direction}");
    let unknown = refusal(sync(&mut app, "Nope", "to_symbol"));
    assert!(unknown.contains("no sheet symbol `Nope`"), "{unknown}");
    assert!(entry_names(&app).is_empty());
}

/// What a refused sync must leave as it was: each sheet's content, its place
/// in the undo history and its unsaved mark (`None` for a closed sheet), and
/// the child file.
type Kept = (Vec<Option<(u64, usize, bool, bool)>>, Option<String>);

fn kept(app: &Signex, main: &Path, child: &Path) -> Kept {
    let docs = &app.document_state;
    let sheets = [main, child].map(|sheet| {
        docs.engines.get(sheet).map(|engine| {
            (
                engine.revision(),
                engine.undo_position(),
                engine.can_redo(),
                docs.is_document_dirty(sheet),
            )
        })
    });
    (sheets.to_vec(), std::fs::read_to_string(child).ok())
}

/// Every sync with the child of `Charger` is refused, and the same request
/// again is refused with the same reason, which holds `reason`. Neither sheet
/// changes, the child closed or open, and a later undo takes back what was
/// done before the syncs.
fn each_sync_is_refused_twice(app: &mut Signex, main: &Path, child: &Path, reason: &str) {
    let entry = [
        "sheet=Charger".to_string(),
        format!("at={}", pt(grid(20.0, 24.0))),
        "name=EN".to_string(),
    ];
    answered(run(app, "place_sheet_entry", &entry));
    let syncs: [(&str, &[&str]); 3] = [
        (
            "sync_sheet_entries",
            &["symbol=Charger", "direction=to_symbol"],
        ),
        (
            "sync_sheet_entries",
            &["symbol=Charger", "direction=to_sheet"],
        ),
        ("sync_sheet_pins", &["sheet=Charger"]),
    ];
    for is_open in [false, true] {
        if is_open {
            let at = Point::new(20.0, 20.0);
            let open = SchematicSheet {
                uuid: Uuid::now_v7(),
                labels: vec![Label::new("VIN", at, LabelType::Hierarchical)],
                ..Default::default()
            };
            let engine = signex_engine::Engine::new(open).expect("engine");
            app.document_state
                .engines
                .insert(child.to_path_buf(), engine);
        }
        let before = kept(app, main, child);
        for (id, operands) in syncs {
            let operands: Vec<String> = operands.iter().map(ToString::to_string).collect();
            let first = refusal(run(app, id, &operands));
            assert!(first.contains(reason), "{id} {operands:?}: {first}");
            let second = refusal(run(app, id, &operands));
            assert_eq!(second, first, "{id} {operands:?}: the same request again");
            assert_eq!(kept(app, main, child), before, "{id} {operands:?}");
        }
    }
    assert_eq!(entry_names(app), ["EN"]);
    undo(app);
    assert!(entry_names(app).is_empty(), "the step before the syncs");
}

/// A reference that itself leaves the folder of the sheet.
#[test]
fn a_sync_with_a_child_outside_the_folder_is_refused_each_time() {
    let dir = tempfile::tempdir().expect("tempdir");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).expect("the project folder");
    let child = write_sheet(dir.path(), "outside.snxsch", &["VIN"]);
    let mut app = app_in(&project);
    write_sheet(&project, "charger.snxsch", &["VIN"]);
    charger_symbol(&mut app);
    let main = project.join("main.snxsch");
    let mut sheet = doc(&app).clone();
    sheet.child_sheets[0].filename = "../outside.snxsch".into();
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    app.document_state.engines.insert(main.clone(), engine);

    each_sync_is_refused_twice(&mut app, &main, &child, "../outside.snxsch");
}

/// A reference inside the folder that a linked folder leads out of it.
#[cfg(unix)]
#[test]
fn a_sync_with_a_child_through_a_linked_folder_is_refused_each_time() {
    let dir = tempfile::tempdir().expect("tempdir");
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).expect("the project folder");
    let mut app = app_in(&project);
    let child = charger_in_parts(&mut app, &project);
    let elsewhere = dir.path().join("elsewhere");
    std::fs::rename(project.join("parts"), &elsewhere).expect("the folder moves");
    std::os::unix::fs::symlink(&elsewhere, project.join("parts")).expect("a link");
    let main = project.join("main.snxsch");

    each_sync_is_refused_twice(
        &mut app,
        &main,
        &child,
        "the sheet must be inside the project folder",
    );
}
