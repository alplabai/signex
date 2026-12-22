//! #4078 part (b): a command's net-class and rules steps go back with its
//! group. On the command channel, `revert` of an `update_pcb_from_schematic`
//! apply takes back its board, the project's net classes and its design
//! rules together, naming the project file among the group's documents; a
//! net-class command answers a group `revert` takes back by the project
//! file; a board the run opened is named in `left_in_place`; and the
//! person's Undo and Redo move the whole group from the rules or the net
//! classes. Each test but the last fails on b793564e2 (part (a)), where the
//! group names the board alone and neither project history moves; the last
//! pins a group with no project step as it was.

use serde_json::{Value, json};
use signex_engine::NetClassCommand;
use signex_types::document_id::DocumentId;
use signex_types::format::{SnxPcb, SnxSchematic};
use signex_types::net_class::NetClass;
use signex_types::project::ProjectData;
use signex_types::schematic::{NetRules, Point, SchDirective, SchematicSheet};

use super::{call, call_settled};
use crate::app::handlers::editing_commands::net_color_driver as fixture;
use crate::app::state::LoadedProject;
use crate::app::{ProjectId, Signex};

const BOARD: &str =
    include_str!("../../../../../signex-types/tests/corpus/pcb/real/linear-regulator.snxpcb");

/// The sample sheet with R1's value changed: one board row differs.
fn r1_changed_sheet() -> SchematicSheet {
    let mut sheet = SnxSchematic::parse(crate::sample_project::SHEET_SOURCE)
        .expect("the sample sheet parses")
        .sheet;
    let r1 = sheet.symbols.iter_mut().find(|s| s.reference == "R1");
    let r1 = r1.expect("R1 on the sample sheet");
    r1.value = format!("{}0", r1.value);
    sheet
}

/// [`r1_changed_sheet`] with a Net Parameters directive on its first wire:
/// net class HS with a 0.3 mm width, so an apply writes a class and a rule
/// too.
fn class_and_rule_sheet() -> SchematicSheet {
    let mut sheet = r1_changed_sheet();
    let wire = sheet.wires.first().expect("a wire").clone();
    sheet.directives.push(SchDirective::NetParameters {
        uuid: uuid::Uuid::now_v7(),
        position: Point::new(
            (wire.start.x + wire.end.x) / 2.0,
            (wire.start.y + wire.end.y) / 2.0,
        ),
        net_class: Some("HS".to_string()),
        diff_pair_class: None,
        rules: NetRules {
            width_mm: Some(0.3),
            ..NetRules::default()
        },
        show_on_flag: false,
        display: Default::default(),
    });
    sheet
}

/// The project `demo` in `dir`: its sheet open and in front, its board
/// open behind it (`board_open`) or only on disk, the command channel on
/// and the project's clients trusted fully.
pub(super) fn app_with_project(dir: &std::path::Path, board_open: bool) -> Signex {
    app_with_sheet(dir, board_open, class_and_rule_sheet())
}

/// [`app_with_project`] with `sheet` as the project's sheet.
fn app_with_sheet(dir: &std::path::Path, board_open: bool, sheet: SchematicSheet) -> Signex {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _task) = Signex::new();
    let board_path = dir.join("demo.snxpcb");
    if board_open {
        let board = SnxPcb::parse(BOARD).expect("the corpus board parses").board;
        app.open_pcb_tab(board_path, "demo.snxpcb".to_string(), board);
    } else {
        std::fs::write(&board_path, BOARD).expect("write the board");
    }
    let path = dir.join("demo.snxsch");
    fixture::add_sheet_with(&mut app, &path, sheet);
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: dir.join("demo.snxprj"),
        data: ProjectData {
            document_id: Some(DocumentId::new()),
            description: None,
            name: "demo".into(),
            dir: dir.to_string_lossy().into_owned(),
            schematic_root: Some("demo.snxsch".into()),
            pcb_file: Some("demo.snxpcb".into()),
            sheets: vec![super::sheet_entry("demo")],
            variant_definitions: Vec::new(),
            active_variant: None,
            variant_settings: Default::default(),
            libraries: Vec::new(),
            enable_git: false,
            net_classes: Vec::new(),
            rules: None,
            annotation: None,
            schematic_defaults: Default::default(),
            project_defaults: Default::default(),
            agent_journal: Default::default(),
            schematic_design: Default::default(),
            fab_outputs: None,
            router_tool_diameter: None,
            bom_alternates: Vec::new(),
            layout: None,
            extensions: Default::default(),
            lib_symbols: Default::default(),
            requirements: Default::default(),
            parameters: Default::default(),
            unknown: Default::default(),
        },
        pending_libraries: Default::default(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(id);
    for tab in &mut app.document_state.tabs {
        tab.project_id = Some(id);
    }
    fixture::activate(&mut app, &path);
    app.ui_state.agent_connections_enabled = true;
    app.agent.endpoint = Some("test-endpoint".into());
    app.agent.lists_projects = true;
    app.agent.permission.project_modes.insert(
        dir.join("demo.snxprj"),
        crate::keymap::permission::AgentPermissionMode::FullAuto,
    );
    app
}

pub(super) fn doc(dir: &std::path::Path, file: &str) -> String {
    dir.join(file).display().to_string()
}

pub(super) fn project(app: &Signex) -> ProjectId {
    app.document_state.projects[0].id
}

pub(super) fn has_class(app: &Signex, name: &str) -> bool {
    let table = &app.document_state.projects[0].data.net_classes;
    table.iter().any(|class| class.name == name)
}

/// The value of R1's footprint on the board, the one board row the
/// fixture's sheet changes; `None` while the board is not open.
fn board_text(app: &Signex, dir: &std::path::Path) -> Option<String> {
    let board = app.document_state.pcb_board(&dir.join("demo.snxpcb"))?;
    let r1 = board.footprints.iter().find(|f| f.reference == "R1");
    Some(r1.expect("R1 on the board").value.clone())
}

/// The revision of the board at `path`, `None` while it is not open.
pub(super) fn board_revision(app: &Signex, path: &std::path::Path) -> Option<u64> {
    let engine = app.document_state.board_engine(path)?;
    Some(engine.revision())
}

/// A `revert` of `group` on the board naming every document the update's
/// answer `data` listed.
fn whole_revert(dir: &std::path::Path, group: u64, data: &Value) -> Value {
    let documents = data["group_documents"].clone();
    json!({"document": doc(dir, "demo.snxpcb"), "group": group, "documents": documents})
}

/// The reason of a refused `reply`.
pub(super) fn refusal(reply: Value) -> String {
    assert_eq!(reply["status"], "refused", "{reply}");
    reply["reason"].as_str().unwrap_or_default().to_string()
}

/// Apply the update on the channel: its reply's `data`.
fn apply_update(app: &mut Signex, dir: &std::path::Path) -> Value {
    let args = json!({"document": doc(dir, "demo.snxsch"), "apply": true});
    let reply = call_settled(app, "update_pcb_from_schematic", args);
    assert_eq!(reply["status"], "answered", "{reply}");
    assert!(has_class(app, "HS"), "the class was written: {reply}");
    let rules = &app.document_state.projects[0].data.rules;
    assert!(rules.is_some(), "the rule was written: {reply}");
    reply["data"].clone()
}

/// The group of an update that wrote a class
/// and a rule names the board and the project file; a revert naming the
/// board alone is refused, naming the project file by path, and changes
/// nothing; a revert naming both takes back the board, the class and the
/// rule, with nothing to redo and nothing left in place (the board was
/// open). Fails on b793564e2: the group names the board alone, and that
/// revert leaves the class and the rule.
#[test]
fn an_update_reverted_takes_back_its_board_net_classes_and_rules() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_project(dir.path(), true);
    let board_before = board_text(&app, dir.path());
    let board = doc(dir.path(), "demo.snxpcb");
    let prj = doc(dir.path(), "demo.snxprj");

    let data = apply_update(&mut app, dir.path());
    let group = data["group"].as_u64().expect("a group");
    assert_eq!(data["group_documents"], json!([board, prj]), "{data}");
    let left = data.get("left_in_place");
    assert!(left.is_none(), "the board was open: {data}");
    let board_after = board_text(&app, dir.path());

    let alone = json!({"document": board, "group": group});
    let reason = refusal(call(&mut app, "revert", alone));
    let frozen = "does not cover exactly the sheets named";
    assert!(reason.contains(frozen), "{reason}");
    assert!(reason.contains(&format!("not named: `{prj}`")), "{reason}");
    assert!(has_class(&app, "HS"), "nothing was changed");
    assert_eq!(board_text(&app, dir.path()), board_after);

    let whole = whole_revert(dir.path(), group, &data);
    let reverted = call(&mut app, "revert", whole);
    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
    let left = reverted["data"].get("left_in_place");
    assert!(left.is_none(), "{reverted}");
    assert_eq!(board_text(&app, dir.path()), board_before, "the board");
    assert!(!has_class(&app, "HS"), "the net class");
    let rules = &app.document_state.projects[0].data.rules;
    assert!(rules.is_none(), "the rules");
    let id = project(&app);
    let docs = &app.document_state;
    assert!(!docs.net_class_history[&id].can_redo(), "no class redo");
    assert!(!docs.rules_history[&id].can_redo(), "no rules redo");
    let group = signex_engine::UndoGroupId::new(group);
    assert!(!docs.undo_groups.contains_key(&group), "the record went");
}

/// Acceptance 3: an update on a project whose board was closed opens it
/// behind the person's tab and names it in `left_in_place`; a revert takes
/// the rest back, names it again and leaves its tab open. Fails on
/// b793564e2: neither answer has `left_in_place`.
#[test]
fn an_update_that_opened_the_board_names_it_left_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_project(dir.path(), false);
    let board = doc(dir.path(), "demo.snxpcb");

    let data = apply_update(&mut app, dir.path());
    let opened = json!([{"kind": "document_opened", "what": board}]);
    assert_eq!(data["left_in_place"], opened, "{data}");
    let group = data["group"].as_u64().expect("a group");

    let revert = whole_revert(dir.path(), group, &data);
    let reverted = call(&mut app, "revert", revert);
    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
    assert_eq!(reverted["data"]["left_in_place"], opened, "{reverted}");
    assert!(!has_class(&app, "HS"));
    let board_path = dir.path().join("demo.snxpcb");
    assert!(app.document_state.has_pcb_tab(&board_path), "its tab stays");
}

/// Acceptance 2: a net-class command answers a group whose one document is
/// the project file; `revert` naming that file takes the class back, with
/// nothing to redo. Fails on b793564e2: the command answers no group.
#[test]
fn a_net_class_command_is_reverted_by_its_project_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_project(dir.path(), true);
    let prj = doc(dir.path(), "demo.snxprj");

    let args = json!({"document": doc(dir.path(), "demo.snxpcb"), "name": "Fast"});
    let added = call(&mut app, "add_net_class", args);
    assert!(has_class(&app, "Fast"), "{added}");
    let group = added["data"]["group"].as_u64().expect("a group");
    assert_eq!(added["data"]["group_documents"], json!([prj]), "{added}");

    let reverted = call(&mut app, "revert", json!({"document": prj, "group": group}));
    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
    assert!(!has_class(&app, "Fast"));
    let id = project(&app);
    assert!(!app.document_state.net_class_history[&id].can_redo());
}

/// Acceptance 4: a class the person added after the update refuses the
/// revert with the reason and changes nothing; so does a Rules tab row the
/// person is typing in, whose refusal leaves the group revertable. Fails on
/// b793564e2: the revert takes the board back and leaves both.
#[test]
fn the_persons_later_class_or_rules_typing_refuses_the_revert() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_project(dir.path(), true);
    let data = apply_update(&mut app, dir.path());
    let group = data["group"].as_u64().expect("a group");
    let revert = whole_revert(dir.path(), group, &data);
    let id = project(&app);
    let board_path = dir.path().join("demo.snxpcb");
    let revision = board_revision(&app, &board_path);

    // The person types in a Rules tab row.
    let tab = app.document_view.project_tabs.entry(id).or_default();
    tab.rules.pour_edit = Some("0.4".to_string());
    let reason = refusal(call(&mut app, "revert", revert.clone()));
    assert!(reason.contains("editing the design rules"), "{reason}");
    let rules = &app.document_state.projects[0].data.rules;
    assert!(has_class(&app, "HS") && rules.is_some(), "nothing moved");
    assert_eq!(board_revision(&app, &board_path), revision, "the board");

    // The person adds a class of their own instead.
    let tab = app.document_view.project_tabs.entry(id).or_default();
    tab.rules.pour_edit = None;
    let mine = NetClassCommand::Add {
        class: NetClass::named("Mine"),
    };
    let added = app.edit_board_net_classes(&board_path, mine);
    added.expect("the person's class");
    let reason = refusal(call(&mut app, "revert", revert));
    let why = "not the newest step of the net classes";
    assert!(reason.contains(why), "{reason}");
    assert!(has_class(&app, "HS") && has_class(&app, "Mine"));
    assert_eq!(board_revision(&app, &board_path), revision, "the board");
}

/// The person's Undo from the Rules tab takes back
/// the whole group (board, class, rule) and Redo from the board's Net
/// Classes panel brings all of it back. Fails on b793564e2: the Undo moves
/// the rules alone.
#[test]
fn the_persons_undo_and_redo_move_the_whole_group() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_project(dir.path(), true);
    let board_before = board_text(&app, dir.path());
    apply_update(&mut app, dir.path());
    let board_after = board_text(&app, dir.path());
    let rules_after = app.document_state.projects[0].data.rules.clone();
    let id = project(&app);

    assert!(app.step_rules_of(id, true), "the Undo ran");
    assert_eq!(board_text(&app, dir.path()), board_before, "the board");
    assert!(!has_class(&app, "HS"), "the net class");
    let rules = &app.document_state.projects[0].data.rules;
    assert!(rules.is_none(), "the rules");

    let board_path = dir.path().join("demo.snxpcb");
    let redone = app.step_board_net_classes(&board_path, true);
    assert!(redone, "the Redo ran");
    assert_eq!(board_text(&app, dir.path()), board_after, "the board");
    assert!(has_class(&app, "HS"), "the net class");
    assert_eq!(app.document_state.projects[0].data.rules, rules_after);
}

/// Design test 5: a rules step the person undid sits on the redo side of
/// the rules history and refuses the revert, with nothing changed. Fails on
/// b793564e2: the revert takes the board back and leaves the rules.
#[test]
fn a_rules_redo_refuses_the_revert() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_project(dir.path(), true);
    let data = apply_update(&mut app, dir.path());
    let group = data["group"].as_u64().expect("a group");
    let id = project(&app);
    let mut state = app.rule_state_of(id).expect("the rules");
    state.router_tool_diameter = Some(2.5);
    let stepped = app.replace_rule_state_of(id, state, true);
    stepped.expect("the person's step");
    assert!(app.step_rules_of(id, true), "the person undid it");
    let board_after = board_text(&app, dir.path());

    let revert = whole_revert(dir.path(), group, &data);
    let reason = refusal(call(&mut app, "revert", revert));
    let why = "design rules of demo.snxprj have a step";
    assert!(reason.contains(why), "{reason}");
    assert_eq!(board_text(&app, dir.path()), board_after, "nothing moved");
    assert!(has_class(&app, "HS"));
}

/// Design test 6: a lease on the project file refuses the revert with the
/// holder's reason and changes nothing. Fails on b793564e2, where the
/// group never names the project file and its lease is not asked.
#[test]
fn a_lease_on_the_project_file_refuses_the_revert() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
    let dir = tempfile::tempdir().unwrap();
    let (host, book) = holder_host();
    let mut app = app_with_project(dir.path(), true).with_extensions(host);
    let data = apply_update(&mut app, dir.path());
    let group = data["group"].as_u64().expect("a group");
    hold(&book, &dir.path().join("demo.snxprj"));
    let board_after = board_text(&app, dir.path());

    let revert = whole_revert(dir.path(), group, &data);
    let reason = refusal(call(&mut app, "revert", revert));
    assert!(reason.contains(HELD_REASON), "{reason}");
    assert_eq!(board_text(&app, dir.path()), board_after, "nothing moved");
    let rules = &app.document_state.projects[0].data.rules;
    assert!(has_class(&app, "HS") && rules.is_some(), "nothing moved");
}

/// A lease on the project file refuses the person's Undo and Redo of a
/// command's net-class group (`Signex::step_board_undo_group`, which every
/// panel and sheet reaches) with nothing moved: the classes, the net-class
/// history and the rules history stay as they were. The scan of project-file
/// writers lists `move_class_step` under it.
#[test]
fn a_lease_on_the_project_file_refuses_the_persons_undo_and_redo_of_the_group() {
    use crate::app::document_lease::tests::{hold, holder_host, release};
    let dir = tempfile::tempdir().unwrap();
    let (host, book) = holder_host();
    let mut app = app_with_project(dir.path(), true).with_extensions(host);
    let args = json!({"document": doc(dir.path(), "demo.snxpcb"), "name": "Fast"});
    let added = call(&mut app, "add_net_class", args);
    let group = added["data"]["group"].as_u64().expect("a group");
    let group = signex_engine::UndoGroupId::new(group);
    let id = project(&app);
    let histories = |app: &Signex| {
        let docs = &app.document_state;
        let classes = docs.net_class_history.get(&id);
        let rules = docs.rules_history.get(&id);
        (
            classes.map(|h| (h.next_undo_group(), h.next_redo_group())),
            rules.map(|h| (h.next_undo_group(), h.next_redo_group())),
        )
    };
    let prj = dir.path().join("demo.snxprj");

    hold(&book, &prj);
    let before = histories(&app);
    assert!(
        !app.step_board_undo_group(group, true),
        "the undo is refused"
    );
    assert!(has_class(&app, "Fast"), "the class stays");
    assert_eq!(histories(&app), before, "neither history moved");

    release(&book);
    assert!(
        app.step_board_undo_group(group, true),
        "free, the undo runs"
    );
    assert!(!has_class(&app, "Fast"));

    hold(&book, &prj);
    let before = histories(&app);
    assert!(
        !app.step_board_undo_group(group, false),
        "the redo is refused"
    );
    assert!(!has_class(&app, "Fast"), "the class stays gone");
    assert_eq!(histories(&app), before, "neither history moved");
}

/// The forms that take steps back as a new step (a list of
/// groups, chosen `edits`) refuse a group with net-class or rules steps,
/// saying why, and change nothing. Fails on b793564e2: the group names no
/// project file, which `revert` does not take as its document.
#[test]
fn the_new_step_forms_refuse_a_group_with_project_steps() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_project(dir.path(), true);
    let prj = doc(dir.path(), "demo.snxprj");
    let args = json!({"document": doc(dir.path(), "demo.snxpcb"), "name": "Fast"});
    let added = call(&mut app, "add_net_class", args);
    let group = added["data"]["group"].as_u64().expect("a group");

    let list = format!("[{group}, {}]", group + 1000);
    let edits = json!({"document": prj, "group": group, "edits": "[1]"});
    for args in [json!({"document": prj, "group": list}), edits] {
        let reason = refusal(call(&mut app, "revert", args));
        let why = "also changed the net classes or design rules of demo.snxprj";
        assert!(reason.contains(why), "{reason}");
        assert!(has_class(&app, "Fast"), "nothing was changed");
    }
}

/// The other half of the board-alone refusal, pinned: a group with no
/// net-class or rules step refuses a revert that does not name its
/// documents as before, counting them and naming no path. Passes on
/// b793564e2 too: it guards that part (b) changes nothing for such a group.
#[test]
fn a_group_without_project_steps_refuses_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_sheet(dir.path(), true, r1_changed_sheet());
    let args = json!({"document": doc(dir.path(), "demo.snxsch"), "apply": true});
    let reply = call_settled(&mut app, "update_pcb_from_schematic", args);
    let group = reply["data"]["group"].as_u64().expect("a group");
    let board = doc(dir.path(), "demo.snxpcb");
    assert_eq!(reply["data"]["group_documents"], json!([board]), "{reply}");

    let sheet = doc(dir.path(), "demo.snxsch");
    let revert = json!({"document": sheet, "group": group});
    let reason = refusal(call(&mut app, "revert", revert));
    let counted = "(1 not named, 1 named that are not in it); nothing was changed";
    assert!(reason.ends_with(counted), "{reason}");
    assert!(!reason.contains("not named: "), "{reason}");
}

/// A command client's `assign_net_class` of GND into `Power` on the
/// fixture's sheet: its group's one document is the project file, and the
/// sheet holds the pick marker of its class step without being a document
/// of it. The group.
fn picked_on_sheet(app: &mut Signex, dir: &std::path::Path) -> u64 {
    let classes = &mut app.document_state.projects[0].data.net_classes;
    classes.push(NetClass::named("Power"));
    let sheet = doc(dir, "demo.snxsch");
    let args = json!({"document": sheet, "net_name": "GND", "class": "Power"});
    let picked = call_settled(app, "assign_net_class", args);
    let group = picked["data"]["group"].as_u64().expect("a group");
    let prj = doc(dir, "demo.snxprj");
    assert_eq!(picked["data"]["group_documents"], json!([prj]), "{picked}");
    let record = &app.document_state.undo_groups[&signex_engine::UndoGroupId::new(group)];
    assert_eq!(record.pick_sheets, [dir.join("demo.snxsch")], "{record:?}");
    group
}

/// What a refused revert leaves as it was: the board's revision, the pick
/// sheet's revision, its marker on top and its redo side, and the
/// project's net classes and design rules.
fn untouched(app: &Signex, dir: &std::path::Path) -> String {
    let sheet = app.document_state.engines.get(&dir.join("demo.snxsch"));
    let sheet = sheet.map(|e| (e.revision(), e.next_class_pick(true), e.can_redo()));
    let project = &app.document_state.projects[0].data;
    let board = board_revision(app, &dir.join("demo.snxpcb"));
    format!("{:?}", (board, sheet, &project.net_classes, &project.rules))
}

/// Whether GND is listed in the project's `Power` class.
pub(super) fn gnd_in_power(app: &Signex) -> bool {
    let table = &app.document_state.projects[0].data.net_classes;
    (table.iter()).any(|class| class.name == "Power" && class.nets.iter().any(|n| n == "GND"))
}

/// A lease on a sheet whose pick marker goes back with the
/// group refuses the revert with the holder's reason, naming that sheet as
/// a member sheet's refusal does, and changes nothing; once the lease is
/// let go the same revert goes through. Fails without the fix: `revert`
/// asks the leases of the group's documents only (the project file), so it
/// takes the marker off the held sheet.
#[test]
fn a_lease_on_a_pick_sheet_refuses_the_revert() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host, release};
    let dir = tempfile::tempdir().unwrap();
    let (host, book) = holder_host();
    let mut app = app_with_project(dir.path(), true).with_extensions(host);
    let group = picked_on_sheet(&mut app, dir.path());
    hold(&book, &dir.path().join("demo.snxsch"));
    let before = untouched(&app, dir.path());

    let revert = json!({"document": doc(dir.path(), "demo.snxprj"), "group": group});
    let reason = refusal(call(&mut app, "revert", revert.clone()));
    assert!(reason.contains(HELD_REASON), "{reason}");
    assert!(reason.contains("demo.snxsch"), "names the sheet: {reason}");
    assert_eq!(untouched(&app, dir.path()), before, "nothing moved");
    assert!(gnd_in_power(&app), "the pick stays");

    release(&book);
    let reverted = call(&mut app, "revert", revert);
    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
    assert!(!gnd_in_power(&app), "the pick went back");
}

/// The person drawing on a sheet whose pick marker goes back
/// with the group refuses the revert with the reason a member sheet gives
/// (`Signex::person_busy_refusal`) and changes nothing; once the wire is done
/// the same revert goes through. Fails without the fix: `revert` asks the
/// person's work on the group's documents only, so it takes the marker
/// off the sheet under the wire.
#[test]
fn the_person_busy_on_a_pick_sheet_refuses_the_revert() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_project(dir.path(), true);
    let group = picked_on_sheet(&mut app, dir.path());
    app.interaction_state.wire_drawing = true;
    let sheet = dir.path().join("demo.snxsch");
    let busy = app
        .person_busy_refusal(&sheet)
        .expect("the person is drawing");
    let before = untouched(&app, dir.path());

    let revert = json!({"document": doc(dir.path(), "demo.snxprj"), "group": group});
    let reason = refusal(call(&mut app, "revert", revert.clone()));
    assert_eq!(reason, busy, "a member sheet's reason");
    assert_eq!(untouched(&app, dir.path()), before, "nothing moved");
    assert!(gnd_in_power(&app), "the pick stays");

    app.interaction_state.wire_drawing = false;
    let reverted = call(&mut app, "revert", revert);
    assert_eq!(reverted["data"]["reverted"], true, "{reverted}");
    assert!(!gnd_in_power(&app), "the pick went back");
}

/// A revert by the project file, refused for the person busy on
/// a pick sheet, names that sheet's file before the busy words, as the
/// lease refusal names it, and changes nothing. Fails without the fix: the
/// reason is the busy words alone, while the call named only the
/// `.snxprj`, so it does not say which sheet holds it.
#[test]
fn a_revert_by_the_project_file_names_the_pick_sheet_the_person_is_busy_on() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_project(dir.path(), true);
    let group = picked_on_sheet(&mut app, dir.path());
    app.ui_state.move_pick = Some(crate::canvas::MovePick::Selection);
    app.interaction_state.canvas.move_pick = Some(crate::canvas::MovePick::Selection);
    let before = untouched(&app, dir.path());

    let revert = json!({"document": doc(dir.path(), "demo.snxprj"), "group": group});
    let reason = refusal(call(&mut app, "revert", revert));
    assert_eq!(
        reason,
        "demo.snxsch: the person has a move armed on this sheet; try again when it is done"
    );
    assert_eq!(untouched(&app, dir.path()), before, "nothing moved");
    assert!(gnd_in_power(&app), "the pick stays");
}

/// Part (b) changed the refusal of a `document` of another kind: `revert`
/// takes a project file too, and says so. Pins the text; fails on
/// b793564e2, which reads "acts on a sheet or a board".
#[test]
fn a_document_of_another_kind_is_refused_naming_a_sheet_a_board_or_a_project() {
    use signex_i18n::RenderTranslatable;
    use signex_library::{Symbol, SymbolFile};

    use crate::app::command::{CommandArgs, CommandOutcome};
    use crate::keymap::AppCommandId;

    let mut app = crate::app::command::queries::tests::app_with(&[]);
    let path = std::path::PathBuf::from("/lib/t.snxsym");
    let file = SymbolFile::from_symbol(Symbol::empty("T"));
    let id = DocumentId::from_uuid(file.file_uuid).expect("a file id");
    let editor = crate::app::SymbolDocument::new(path.clone(), file);
    app.document_state.symbol_editors.insert(path, editor);

    let command = AppCommandId::new("revert").expect("a valid id");
    let document = format!("document={id}");
    let args = CommandArgs::parse_operands(&command, &[&document, "group=1"]);
    let args = args.expect("operands parse");
    let reason = match app.run_operands_settled(&command, &args).0 {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    };
    let text = "`revert` acts on a sheet, a board or a project, and ";
    assert!(reason.contains(text), "{reason}");
    assert!(reason.ends_with(" is a symbol"), "{reason}");
}

/// A command client edit whose one document is the project file (its net
/// classes) spans no sheet: the person's Undo from the board's Net Classes
/// panel says "the command client edit" in Messages, not "the cross-sheet
/// command client edit".
///
/// The record's kind is set to `AgentEdit` by hand: a net-class command's
/// own group is recorded as `Command`. The real route to an `AgentEdit`
/// record holding only the project file is a client-named group (#4166)
/// folded with a label and no sheet step (`fold_steps_into`).
#[test]
fn a_command_client_edit_of_the_project_file_alone_is_not_called_cross_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_project(dir.path(), true);
    let args = json!({"document": doc(dir.path(), "demo.snxpcb"), "name": "Fast"});
    let added = call(&mut app, "add_net_class", args);
    let group = added["data"]["group"].as_u64().expect("a group");
    let group = signex_engine::UndoGroupId::new(group);
    let record = app.document_state.undo_groups.get_mut(&group);
    let record = record.expect("the group's record");
    record.kind = crate::app::UndoGroupKind::AgentEdit;
    assert!(!record.has_documents() && record.has_project_members());

    let caught = crate::diagnostics::Capture::begin();
    let board = dir.path().join("demo.snxpcb");
    assert!(app.step_board_net_classes(&board, false), "the Undo ran");
    let lines: Vec<String> = caught.finish().into_iter().map(|e| e.message).collect();
    assert!(!has_class(&app, "Fast"), "the class went back");
    let undone = "Undone: the command client edit: net classes";
    assert!(lines.iter().any(|l| l == undone), "{lines:?}");
}
