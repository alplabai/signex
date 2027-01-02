//! The runs that number the parts of a whole project are made from one state
//! of it (#4445): Annotate and its resets, as commands, from the menu and
//! from the dialog, and Re-prefix. A run waits as an export does and checks
//! again before it numbers. One the person started from a list shown is
//! refused instead, because another list may come out of the new state.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use iced::Task;
use signex_engine::AnnotateMode::{Incremental, ResetAndRenumber};
use signex_i18n::RenderTranslatable;
use signex_types::designator::{DesignatorStandard, NumberingScheme};
use signex_types::format::SnxSchematic;
use signex_types::object_id::UuidV7Ids;
use signex_types::schematic::{ChildSheet, Point, SchematicSheet, Symbol};
use uuid::Uuid;

use super::{CLOSED, OPEN, PROJECT, Scene, brought_by, refused, write_sheet};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::open_with;
use crate::app::state::{LoadedProject, ProjectId};
use crate::app::{AnnotateMsg, Message, TabKind};
use crate::keymap::AppCommandId;
use crate::library::reprefix_lookup::{ReprefixLookup, RowFacts};

const QUIETLY: &str = "annotate_schematic_quietly";
const FORCE: &str = "force_annotate_all_schematics";
const COMMANDS: [&str; 2] = [QUIETLY, FORCE];

/// The designators on the open sheet and on the closed one.
type Pages = (&'static [&'static str], &'static [&'static str]);

/// Numbered from sheets of two branches the new part would be R4.
const BEFORE: Pages = (&["R?"], &["R1"]);
const AFTER: Pages = (&["R5", "R?"], &["R3"]);

/// The designators of the project once `id` numbered the sheets of `pages`.
fn numbered(id: &str, pages: Pages) -> Vec<&'static str> {
    match (id, pages.0.len()) {
        (QUIETLY, 1) => vec!["R1", "R2"],
        (QUIETLY, _) => vec!["R3", "R5", "R6"],
        (_, 1) => vec!["R1", "R2"],
        (_, _) => vec!["R1", "R2", "R3"],
    }
}

fn page(id: u128, designators: &[&str]) -> SchematicSheet {
    let part = |(row, designator): (usize, &&str)| Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:R".into(),
        reference: (*designator).into(),
        unit: 1,
        position: Point::new(0.0, 10.0 * row as f64),
        ..Symbol::default()
    };
    SchematicSheet {
        uuid: Uuid::from_u128(id),
        paper_size: "A4".into(),
        symbols: designators.iter().enumerate().map(part).collect(),
        ..SchematicSheet::default()
    }
}

fn open_page(pages: Pages) -> SchematicSheet {
    page(0xa4445, pages.0)
}

fn closed_page(pages: Pages) -> SchematicSheet {
    page(0xb4445, pages.1)
}

/// The project of `BEFORE` with its open sheet in view.
fn unnumbered_scene() -> Scene {
    let dir = tempfile::tempdir().expect("a folder");
    write_sheet(dir.path(), OPEN, open_page(BEFORE));
    write_sheet(dir.path(), CLOSED, closed_page(BEFORE));
    let mut scene = Scene::of(dir, &[OPEN, CLOSED], open_page(BEFORE));
    let docs = &mut scene.app.document_state;
    docs.active_project = Some(docs.projects[0].id);
    docs.active_tab = 0;
    docs.active_path = Some(scene.folder.join(OPEN));
    scene
}

/// The switch to `AFTER` landed. The task holds the reload of the open sheet.
fn switch(scene: &mut Scene) -> Task<Message> {
    scene.begin_switch();
    write_sheet(&scene.folder, OPEN, open_page(AFTER));
    write_sheet(&scene.folder, CLOSED, closed_page(AFTER));
    scene.land_switch(&[OPEN, CLOSED])
}

/// The switch changed the closed sheet only: no reload runs, and nothing in
/// memory tells that a list read before is old.
fn switch_closed_only(scene: &mut Scene) {
    scene.begin_switch();
    write_sheet(&scene.folder, CLOSED, closed_page(AFTER));
    let landed = scene.land_switch(&[CLOSED]);
    scene.settle(landed);
}

fn leave_open_sheet_behind(scene: &mut Scene) {
    let reloads = switch(scene);
    std::fs::remove_file(scene.folder.join(OPEN)).expect("remove the sheet");
    scene.settle(reloads);
}

/// The designators of the sheet `name`: of the document in memory, else of
/// the file.
fn designators_on(scene: &Scene, name: &str) -> Vec<String> {
    let path = scene.folder.join(name);
    let of = |sheet: &SchematicSheet| {
        let symbols = sheet.symbols.iter();
        symbols.map(|symbol| symbol.reference.clone()).collect()
    };
    if let Some(engine) = scene.app.document_state.engines.get(&path) {
        return of(engine.document());
    }
    let text = std::fs::read_to_string(&path).expect("read the sheet");
    of(&SnxSchematic::parse(&text).expect("parse the sheet").sheet)
}

fn designators(scene: &Scene) -> Vec<String> {
    let mut all = designators_on(scene, OPEN);
    all.extend(designators_on(scene, CLOSED));
    all.sort();
    all
}

/// Every run here would give the part `R?` of the open sheet a number.
fn assert_untouched(scene: &Scene, id: &str) {
    let open = designators_on(scene, OPEN);
    assert!(open.contains(&"R?".to_string()), "`{id}`: {open:?}");
    let closed = scene.folder.join(CLOSED);
    let is_loaded = (scene.app.document_state.engines).contains_key(&closed);
    assert!(!is_loaded, "`{id}` changed the closed sheet");
    let runs = &scene.app.ui_state.annotate_runs;
    assert!(!runs.is_running(), "`{id}` still runs");
}

/// `id` for the open sheet, or for the sheet in view.
fn send(scene: &mut Scene, id: &str, is_named: bool) -> (CommandOutcome, Task<Message>) {
    let command = AppCommandId::new(id).expect("a catalog id");
    let document = format!("document={}", scene.folder.join(OPEN).display());
    let operands: Vec<&str> = is_named.then_some(document.as_str()).into_iter().collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    scene.app.run_operands(&command, &args)
}

fn assert_refused(scene: &Scene, id: &str, outcome: CommandOutcome, words: &[&str]) {
    let text = refused(id, outcome);
    for word in words {
        assert!(text.contains(word), "`{id}` does not say {word:?}: {text}");
    }
    assert_untouched(scene, id);
    assert!(scene.app.agent.readings.is_empty(), "{id}");
}

/// What the notice of a run of the window says.
fn notice(scene: &Scene) -> String {
    let notice = scene.app.document_view.error_notice.as_ref();
    notice.expect("a notice").detail.render_en_us()
}

fn assert_notice(scene: &Scene, words: &[&str]) {
    let text = notice(scene);
    for word in words {
        assert!(text.contains(word), "it does not say {word:?}: {text}");
    }
    assert_untouched(scene, "the run");
}

/// Annotate or Reset & Renumber, from the menu or from the open dialog.
fn press_run(scene: &mut Scene, id: &str) -> Task<Message> {
    let mode = if id == QUIETLY {
        Incremental
    } else {
        ResetAndRenumber
    };
    scene.app.update(Message::Annotate(AnnotateMsg::Run(mode)))
}

#[test]
fn a_numbering_command_waits_for_the_reload_and_takes_the_new_branch() {
    for (id, is_named) in COMMANDS
        .into_iter()
        .flat_map(|id| [(id, true), (id, false)])
    {
        let mut scene = unnumbered_scene();
        let reloads = switch(&mut scene);

        let asked = send(&mut scene, id, is_named);
        assert!(scene.is_waiting(), "`{id}` did not wait: {:?}", asked.0);
        assert_untouched(&scene, id);
        let outcome = scene.outcome(asked, reloads);

        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{outcome:?}"
        );
        assert_eq!(designators(&scene), numbered(id, AFTER), "{id}");
        assert!(scene.app.agent.readings.is_empty(), "{id}");
    }
}

#[test]
fn a_numbering_command_whose_project_changed_while_it_read_reads_again() {
    for id in COMMANDS {
        let mut scene = unnumbered_scene();
        let (asked, work) = send(&mut scene, id, true);
        let read = brought_by(work);
        let reloads = switch(&mut scene);

        let left = scene.report(read);

        assert!(scene.is_waiting(), "`{id}` went on with what it had read");
        assert_untouched(&scene, id);
        let outcome = scene.outcome((asked, left), reloads);
        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{outcome:?}"
        );
        assert_eq!(designators(&scene), numbered(id, AFTER), "{id}");
    }
}

#[test]
fn a_numbering_command_beside_a_sheet_left_behind_is_refused_by_its_name() {
    for id in COMMANDS {
        let mut scene = unnumbered_scene();
        leave_open_sheet_behind(&mut scene);

        let asked = send(&mut scene, id, true);
        let outcome = scene.outcome(asked, Task::none());

        let words = ["Nothing was changed", "before the branch switch", OPEN];
        assert_refused(&scene, id, outcome, &words);
    }
}

#[test]
fn a_numbering_command_with_no_time_left_is_refused_by_the_name_of_the_document() {
    for id in COMMANDS {
        let mut scene = unnumbered_scene();
        scene.app.agent.read_wait = Duration::ZERO;
        let _reloads = switch(&mut scene);

        let asked = send(&mut scene, id, true);
        let outcome = scene.outcome(asked, Task::none());

        let words = ["Nothing was changed", "is still being read again", OPEN];
        assert_refused(&scene, id, outcome, &words);
    }
}

/// With no time to wait, a run that waited would be refused.
#[test]
fn with_no_switch_no_numbering_waits() {
    for id in COMMANDS {
        let mut scene = unnumbered_scene();
        scene.app.agent.read_wait = Duration::ZERO;
        let asked = send(&mut scene, id, true);
        let outcome = scene.outcome(asked, Task::none());
        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{outcome:?}"
        );
        assert_eq!(designators(&scene), numbered(id, BEFORE), "{id}");

        let mut scene = unnumbered_scene();
        scene.app.agent.read_wait = Duration::ZERO;
        let run = press_run(&mut scene, id);
        scene.settle(run);
        assert_eq!(designators(&scene), numbered(id, BEFORE), "{id}");
    }
}

#[test]
fn a_run_of_the_menu_waits_for_the_reload_and_takes_the_new_branch() {
    for id in COMMANDS {
        let mut scene = unnumbered_scene();
        let reloads = switch(&mut scene);

        let run = press_run(&mut scene, id);
        assert!(scene.is_waiting(), "`{id}` did not wait");
        assert_untouched(&scene, id);
        scene.settle(reloads);
        scene.settle(run);

        assert_eq!(designators(&scene), numbered(id, AFTER), "{id}");
    }
}

#[test]
fn a_run_of_the_menu_whose_project_changed_while_it_read_reads_again() {
    for id in COMMANDS {
        let mut scene = unnumbered_scene();
        let run = press_run(&mut scene, id);
        let read = brought_by(run);
        let reloads = switch(&mut scene);

        let left = scene.report(read);

        assert_untouched(&scene, id);
        scene.settle(reloads);
        scene.settle(left);
        assert_eq!(designators(&scene), numbered(id, AFTER), "{id}");
    }
}

#[test]
fn a_run_of_the_menu_beside_a_sheet_left_behind_says_why_it_did_nothing() {
    for id in COMMANDS {
        let mut scene = unnumbered_scene();
        leave_open_sheet_behind(&mut scene);

        let run = press_run(&mut scene, id);
        scene.settle(run);

        assert_notice(&scene, &["Nothing was changed", OPEN]);
    }
}

/// Another open project, in `folder`, that lists the one sheet `sheet`.
pub(super) fn second_project(scene: &mut Scene, folder: &Path, sheet: String) -> LoadedProject {
    let docs = &mut scene.app.document_state;
    let mut second = docs.projects[0].clone();
    second.id = docs.mint_project_id();
    second.path = folder.join("ProjectB.snxprj");
    second.data.name = "ProjectB".into();
    second.data.dir = folder.display().to_string();
    second.data.sheets.truncate(1);
    second.data.schematic_root = Some(sheet.clone());
    second.data.sheets[0].filename = sheet;
    second
}

/// A project in `folder`, first in load order, that lists the open sheet too.
/// The tab of the sheet is of the project of the scene, which a run numbers.
fn list_in_a_second_project(scene: &mut Scene, folder: &Path) {
    let shared = scene.folder.join(OPEN).display().to_string();
    let second = second_project(scene, folder, shared);
    scene.app.document_state.projects.insert(0, second);
}

/// The switch is of the project that is numbered, and no file of the other
/// one changes in it.
#[test]
fn a_run_on_a_sheet_of_two_projects_waits_for_the_one_it_numbers() {
    for (id, is_named) in COMMANDS
        .into_iter()
        .flat_map(|id| [(id, true), (id, false)])
    {
        let mut scene = unnumbered_scene();
        let other = tempfile::tempdir().expect("a folder");
        list_in_a_second_project(&mut scene, other.path());
        let reloads = switch(&mut scene);

        let asked = send(&mut scene, id, is_named);
        assert!(scene.is_waiting(), "`{id}` did not wait: {:?}", asked.0);
        assert_untouched(&scene, id);
        let outcome = scene.outcome(asked, reloads);

        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{outcome:?}"
        );
        assert_eq!(designators(&scene), numbered(id, AFTER), "{id}");
    }
}

#[test]
fn a_run_of_the_menu_on_a_sheet_of_two_projects_waits_for_the_one_it_numbers() {
    for id in COMMANDS {
        let mut scene = unnumbered_scene();
        let other = tempfile::tempdir().expect("a folder");
        list_in_a_second_project(&mut scene, other.path());
        let reloads = switch(&mut scene);

        let run = press_run(&mut scene, id);
        assert!(scene.is_waiting(), "`{id}` did not wait");
        assert_untouched(&scene, id);
        scene.settle(reloads);
        scene.settle(run);

        assert_eq!(designators(&scene), numbered(id, AFTER), "{id}");
    }
}

/// The sheet read again is one the other project does not list: a run that
/// waited for that project would go on at once.
#[test]
fn a_run_on_a_sheet_of_two_projects_waits_for_every_sheet_of_the_one_it_numbers() {
    for (id, numbered) in [(QUIETLY, ["R3", "R4"]), (FORCE, ["R1", "R2"])] {
        let mut scene = unnumbered_scene();
        let closed = scene.folder.join(CLOSED);
        assert!(scene.app.open_or_focus_sheet_path(closed));
        let other = tempfile::tempdir().expect("a folder");
        list_in_a_second_project(&mut scene, other.path());
        scene.begin_switch();
        write_sheet(&scene.folder, CLOSED, closed_page(AFTER));
        let reloads = scene.land_switch(&[CLOSED]);

        let asked = send(&mut scene, id, true);
        assert!(scene.is_waiting(), "`{id}` did not wait: {:?}", asked.0);
        assert_eq!(designators_on(&scene, OPEN), ["R?"], "{id}");
        let outcome = scene.outcome(asked, reloads);

        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{outcome:?}"
        );
        assert_eq!(designators(&scene), numbered, "{id}");
    }
}

/// A sheet in a folder of the project, which does not list it.
const LEAF: &str = "sub/leaf.snxsch";

/// [`closed_page`], which places [`LEAF`].
fn page_with_leaf(pages: Pages) -> SchematicSheet {
    let (from, to) = (Point::new(100.0, 100.0), Point::new(120.0, 120.0));
    let symbol = signex_engine::child_sheet_from_corners(from, to, "Leaf", &mut UuidV7Ids);
    SchematicSheet {
        child_sheets: vec![ChildSheet {
            filename: LEAF.into(),
            ..symbol.expect("big enough")
        }],
        ..closed_page(pages)
    }
}

/// [`unnumbered_scene`] with [`LEAF`] in view. Only the closed page places
/// it, so no project is known to hold it before that page is read.
fn leaf_scene() -> Scene {
    let mut scene = unnumbered_scene();
    let (leaf, path) = (page(0xc4445, &["R?"]), scene.folder.join(LEAF));
    std::fs::create_dir_all(scene.folder.join("sub")).expect("a folder");
    write_sheet(&scene.folder, LEAF, leaf.clone());
    write_sheet(&scene.folder, CLOSED, page_with_leaf(BEFORE));
    show(&mut scene, &path, leaf, None);
    scene
}

/// Open `sheet` in a tab of `project` and bring it into view.
pub(super) fn show(
    scene: &mut Scene,
    path: &Path,
    sheet: SchematicSheet,
    project: Option<ProjectId>,
) {
    let docs = &mut scene.app.document_state;
    open_with(docs, path, sheet);
    let mut tab = crate::test_adapter::boardless_tab("leaf", path, TabKind::Schematic);
    tab.project_id = project;
    docs.tabs.push(tab);
    docs.active_tab = docs.tabs.len() - 1;
    docs.active_path = Some(path.to_path_buf());
}

/// The open sheet that is read again is one folder up from the sheet in view.
#[test]
fn a_run_on_a_sheet_that_a_closed_page_places_waits_for_the_project_of_its_folder() {
    let after = [
        (QUIETLY, ["R3", "R5", "R6", "R7"]),
        (FORCE, ["R1", "R2", "R3", "R4"]),
    ];
    for (id, numbered) in after {
        let mut scene = leaf_scene();
        scene.begin_switch();
        write_sheet(&scene.folder, OPEN, open_page(AFTER));
        write_sheet(&scene.folder, CLOSED, page_with_leaf(AFTER));
        let reloads = scene.land_switch(&[OPEN, CLOSED]);

        let asked = send(&mut scene, id, false);
        assert!(scene.is_waiting(), "`{id}` did not wait: {:?}", asked.0);
        assert_untouched(&scene, id);
        let outcome = scene.outcome(asked, reloads);

        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{outcome:?}"
        );
        let mut all = designators(&scene);
        all.extend(designators_on(&scene, LEAF));
        all.sort();
        assert_eq!(all, numbered, "{id}");
    }
}

#[test]
fn a_run_on_a_sheet_that_a_closed_page_places_is_refused_beside_a_sheet_left_behind() {
    for id in COMMANDS {
        let mut scene = leaf_scene();
        leave_open_sheet_behind(&mut scene);

        let asked = send(&mut scene, id, false);
        let outcome = scene.outcome(asked, Task::none());

        let words = ["Nothing was changed", "before the branch switch", OPEN];
        assert_refused(&scene, id, outcome, &words);
        assert_eq!(designators_on(&scene, LEAF), ["R?"], "{id}");
    }
}

/// `PWR` is a sheet prefix in the project of the run only, where it goes with
/// the number. By the project in view it would stay, as `PWR?`.
#[test]
fn a_reset_of_duplicates_that_waited_keeps_the_scheme_of_its_own_project() {
    let mut scene = unnumbered_scene();
    let other = tempfile::tempdir().expect("a folder");
    let shown = other.path().join("other.snxsch");
    let second = second_project(&mut scene, other.path(), "other.snxsch".into());
    let second_id = second.id;
    let docs = &mut scene.app.document_state;
    docs.projects.push(second);
    let data = &mut docs.projects[0].data;
    data.set_annotate_numbering(NumberingScheme::SheetPrefix);
    data.set_sheet_prefix(OPEN, "PWR").expect("a prefix");
    let twice = page(0xa4445, &["PWR_R5", "PWR_R5", "R9"]);
    scene.begin_switch();
    write_sheet(&scene.folder, OPEN, twice);
    let reloads = scene.land_switch(&[OPEN]);

    let run = scene.app.handle_reset_duplicate_designators();
    assert!(scene.is_waiting(), "it did not wait");
    let sheet = page(0xd4445, &["PWR_R7", "PWR_R7"]);
    show(&mut scene, &shown, sheet, Some(second_id));
    scene.settle(reloads);
    scene.settle(run);

    assert_eq!(designators_on(&scene, OPEN), ["R?", "R?", "R9"]);
    let in_view = &scene.app.document_state.engines[&shown].document().symbols;
    assert!(in_view.iter().all(|symbol| symbol.reference == "PWR_R7"));
}

fn open_dialog(scene: &mut Scene) {
    let opened = scene.app.update(Message::Annotate(AnnotateMsg::OpenDialog));
    scene.settle(opened);
    let preview = &scene.app.ui_state.annotate_preview;
    assert!(!preview.loading && !preview.entries.is_empty(), "no list");
}

/// The dialog shows `R?` as R2. On the other branch it would become R4, which
/// the person has not seen.
#[test]
fn accept_of_a_list_read_before_a_switch_is_refused_and_the_list_read_again() {
    for id in COMMANDS {
        let mut scene = unnumbered_scene();
        open_dialog(&mut scene);
        switch_closed_only(&mut scene);

        let run = press_run(&mut scene, id);
        assert_notice(&scene, &["Nothing was changed", "branch switch", PROJECT]);
        scene.settle(run);

        assert_untouched(&scene, id);
        let entries = &scene.app.ui_state.annotate_preview.entries;
        let shown = entries.iter().find(|entry| entry.current == "R?");
        assert_eq!(shown.expect("the new part is listed").proposed, "R4");
        let run = press_run(&mut scene, QUIETLY);
        scene.settle(run);
        assert_eq!(designators(&scene), ["R3", "R4"]);
    }
}

#[test]
fn accept_whose_project_changed_while_it_read_is_refused() {
    for id in COMMANDS {
        let mut scene = unnumbered_scene();
        open_dialog(&mut scene);
        let run = press_run(&mut scene, id);
        let read = brought_by(run);
        let reloads = switch(&mut scene);

        let left = scene.report(read);

        assert!(!scene.is_waiting(), "`{id}` waits to start again");
        assert_notice(&scene, &["Nothing was changed", OPEN]);
        scene.settle(reloads);
        scene.settle(left);
        assert_untouched(&scene, id);
    }
}

const LIBRARY: Uuid = Uuid::from_u128(0x4445_1001);
const ROW: Uuid = Uuid::from_u128(0x4445_1002);
const PART: Uuid = Uuid::from_u128(0x4445_1003);

/// A sheet with a diode of the library row [`ROW`].
fn diode_page(id: u128, part: Uuid, designator: &str) -> SchematicSheet {
    let mut sheet = page(id, &[designator]);
    sheet.symbols[0].uuid = part;
    sheet.symbols[0].library_id = Some(LIBRARY);
    sheet.symbols[0].row_id = Some(ROW);
    sheet
}

/// A project that follows a standard under which a diode is a `V`.
fn diode_scene() -> Scene {
    let closed = |designator| diode_page(0xb4445, Uuid::from_u128(0x4445_1004), designator);
    let dir = tempfile::tempdir().expect("a folder");
    write_sheet(dir.path(), OPEN, diode_page(0xa4445, PART, "D1"));
    write_sheet(dir.path(), CLOSED, closed("D2"));
    let open = diode_page(0xa4445, PART, "D1");
    let mut scene = Scene::of(dir, &[OPEN, CLOSED], open);
    let docs = &mut scene.app.document_state;
    docs.active_project = Some(docs.projects[0].id);
    docs.active_tab = 0;
    docs.active_path = Some(scene.folder.join(OPEN));
    let data = &mut docs.projects[0].data;
    data.set_designator_standard(Some(DesignatorStandard::Din40719_2));
    scene
}

/// The libraries answered the request for a Re-prefix.
fn rows_resolved(scene: &mut Scene) -> Task<Message> {
    let facts = RowFacts {
        internal_pn: "PN-1".into(),
        symbol: (LIBRARY, Uuid::from_u128(0x4445_1005)),
        class: "diode".into(),
        prefix_override: None,
    };
    let generation = scene.app.ui_state.reprefix_generation;
    let lookup = ReprefixLookup {
        generation,
        project: Some(scene.folder.join(PROJECT)),
        libraries: HashMap::from([(LIBRARY, HashMap::from([(ROW, facts)]))]),
        problems: Vec::new(),
    };
    let result = Arc::new(Ok(lookup));
    let resolved = AnnotateMsg::ReprefixRowsResolved { generation, result };
    scene.app.update(Message::Annotate(resolved))
}

/// The other branch has the diode of the closed sheet as `D9`.
fn switch_diodes(scene: &mut Scene) -> Task<Message> {
    scene.begin_switch();
    write_other_diode(&scene.folder);
    scene.land_switch(&[CLOSED])
}

/// [`switch_diodes`], with the one of the open sheet as `D5`.
fn switch_both_diodes(scene: &mut Scene) -> Task<Message> {
    scene.begin_switch();
    write_other_diode(&scene.folder);
    write_sheet(&scene.folder, OPEN, diode_page(0xa4445, PART, "D5"));
    scene.land_switch(&[OPEN, CLOSED])
}

fn write_other_diode(folder: &Path) {
    let closed = diode_page(0xb4445, Uuid::from_u128(0x4445_1004), "D9");
    write_sheet(folder, CLOSED, closed);
}

fn confirm(scene: &mut Scene) -> Task<Message> {
    scene
        .app
        .update(Message::Annotate(AnnotateMsg::ReprefixConfirmed))
}

#[test]
fn the_list_of_a_reprefix_waits_for_the_reload() {
    let mut scene = diode_scene();
    let reloads = switch_both_diodes(&mut scene);

    let read = rows_resolved(&mut scene);

    assert!(scene.is_waiting(), "it did not wait");
    assert!(scene.app.ui_state.reprefix_confirm.is_none());
    scene.settle(reloads);
    scene.settle(read);
    let shown = scene.app.ui_state.reprefix_confirm.as_ref();
    let rows = &shown.expect("the list is shown").changes;
    let shown: Vec<&str> = rows.iter().map(|row| row.reference.as_str()).collect();
    assert_eq!(shown, ["D9", "D5"], "by the path of the sheet");
}

/// The read for the list starts while a sheet of another project is in view.
/// `comes_back`: the sheet it was asked for is in view again when it lands.
fn reprefix_past_another_tab(comes_back: bool) -> Scene {
    let mut scene = diode_scene();
    let other = tempfile::tempdir().expect("a folder");
    let shown = other.path().join("other.snxsch");
    let second = second_project(&mut scene, other.path(), "other.snxsch".into());
    let second_id = second.id;
    scene.app.document_state.projects.push(second);
    let mut left = switch_both_diodes(&mut scene);
    let read = rows_resolved(&mut scene);
    assert!(scene.is_waiting(), "it did not wait");
    let sheet = diode_page(0xd4445, Uuid::from_u128(0x4445_1006), "D7");
    show(&mut scene, &shown, sheet, Some(second_id));
    for _ in 0..8 {
        if scene.is_waiting() {
            left = scene.step(left);
        }
    }
    assert!(!scene.is_waiting(), "the wait did not end");
    if comes_back {
        let docs = &mut scene.app.document_state;
        docs.active_tab = 0;
        docs.active_path = Some(scene.folder.join(OPEN));
    }
    scene.settle(left);
    scene.settle(read);
    scene
}

#[test]
fn the_list_of_a_reprefix_that_waited_is_of_the_project_it_was_asked_for() {
    let scene = reprefix_past_another_tab(true);
    let shown = scene.app.ui_state.reprefix_confirm.as_ref();
    let shown = shown.expect("the list is shown");
    let rows: Vec<&str> = (shown.changes.iter())
        .map(|row| row.reference.as_str())
        .collect();
    assert_eq!(rows, ["D9", "D5"], "by the path of the sheet");
    assert_eq!(shown.project, Some(scene.folder.join(PROJECT)));
}

#[test]
fn the_list_of_a_reprefix_is_not_shown_over_another_project() {
    let scene = reprefix_past_another_tab(false);
    assert!(scene.app.ui_state.reprefix_confirm.is_none());
}

/// The new prefixes are the same on both branches, so comparing them with the
/// ones shown finds nothing: only the state the list was read in tells.
#[test]
fn a_reprefix_confirmed_after_a_switch_is_refused() {
    let mut scene = diode_scene();
    let read = rows_resolved(&mut scene);
    scene.settle(read);
    assert!(scene.app.ui_state.reprefix_confirm.is_some(), "no list");
    let landed = switch_diodes(&mut scene);
    scene.settle(landed);

    let run = confirm(&mut scene);
    scene.settle(run);

    let text = notice(&scene);
    assert!(text.contains("Nothing was changed"), "{text}");
    assert!(text.contains(PROJECT), "{text}");
    assert_eq!(designators(&scene), ["D1", "D9"]);
}

#[test]
fn a_reprefix_whose_project_changed_while_it_read_is_refused() {
    let mut scene = diode_scene();
    let read = rows_resolved(&mut scene);
    scene.settle(read);
    let run = confirm(&mut scene);
    let read = brought_by(run);
    let landed = switch_diodes(&mut scene);

    let left = scene.report(read);
    scene.settle(landed);
    scene.settle(left);

    let text = notice(&scene);
    assert!(text.contains("Nothing was changed"), "{text}");
    assert_eq!(designators(&scene), ["D1", "D9"]);
}

#[test]
fn a_reprefix_confirmed_with_no_switch_changes_every_part() {
    let mut scene = diode_scene();
    let read = rows_resolved(&mut scene);
    scene.settle(read);

    let run = confirm(&mut scene);
    scene.settle(run);

    let all = designators(&scene);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all.iter().all(|name| name.starts_with('V')), "{all:?}");
}
