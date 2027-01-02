//! A preview runs on a copy of its sheet. The edits whose handlers have not
//! moved to the core are listed (`OLD_HANDLERS_ON_A_COPY`). Each of them, and
//! each that has moved since, leaves the project, the boards and every open
//! sheet as they were; so does a list that is refused halfway.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::format::SnxSchematic;
use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

use super::wire::{OLD_HANDLERS_ON_A_COPY, editable_ids};
use crate::app::Signex;
use crate::app::command::part_operand_tests::{Library, library};
use crate::app::command::project_name_tests::project_app;
use crate::app::command::{CommandArgs, CommandOutcome, built_in_commands};
use crate::app::state::command_registry::CommandRoute;
use crate::keymap::AppCommandId;

/// The edits that were on the list and have moved to the core.
const MOVED_TO_THE_CORE: [&str; 9] = [
    "place_sheet_symbol",
    "place_snippet",
    "set_object_position",
    "set_object_rotation",
    "set_object_text",
    "set_part_text",
    "set_sheet_variable",
    "set_symbol_parameter",
    "sync_sheet_entries",
];

#[test]
fn the_list_names_every_edit_whose_handler_is_not_the_cores() {
    let commands = built_in_commands().expect("no built-in id is registered twice");
    let mut old: Vec<&str> = editable_ids(&commands)
        .into_iter()
        .filter(|id| !matches!(commands.route(id), Some(CommandRoute::Core(_))))
        .collect();
    old.sort_unstable();

    let listed: Vec<&str> = OLD_HANDLERS_ON_A_COPY.iter().map(|(id, _)| *id).collect();
    assert_eq!(listed, old);
}

/// A project with a library, a saved snippet, its board and its child sheet
/// open, and the top sheet in view with U1 on it.
struct Scene {
    dir: tempfile::TempDir,
    lib: Library,
    app: Signex,
    top: PathBuf,
    part: Uuid,
}

fn scene() -> Scene {
    let dir = tempfile::tempdir().expect("tempdir");
    let second = SnxSchematic::new(SchematicSheet::default());
    let text = second.write_string().expect("encode");
    std::fs::write(dir.path().join("second.snxsch"), text).expect("write sheet");
    let mut app = project_app(&dir);
    let lib = library();
    app.library.open_library(lib.snxlib.clone()).expect("mount");
    let top = dir.path().join("top.snxsch");

    let board = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5},
        "outline": [{"x": 0.0, "y": 0.0}, {"x": 60.0, "y": 0.0}, {"x": 60.0, "y": 40.0}],
        "layers": [{"id": 0, "name": "TopCopper", "layer_type": "signal"}],
        "footprints": []
    }))
    .expect("a board");
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    app.open_pcb_tab(dir.path().join("board.snxpcb"), "board".into(), board);
    assert!(app.open_or_focus_sheet_path(dir.path().join("child.snxsch")));
    assert!(app.open_or_focus_sheet_path(top.clone()));

    let place = [
        format!("library={}", lib.id),
        "part=SNX-TWO".to_string(),
        "at=25.4,101.6".to_string(),
    ];
    answered(run(&mut app, "place_component", &place));
    let part = app.document_state.engines[&top].document().symbols[0].uuid;
    let save = ["name=ldo".to_string(), format!("ids={part}")];
    answered(run(&mut app, "save_snippet", &save));
    Scene {
        dir,
        lib,
        app,
        top,
        part,
    }
}

impl Scene {
    fn preview(&mut self, edits: &Value) -> CommandOutcome {
        let revision = self.app.document_state.engines[&self.top].revision();
        let operands = [
            format!("document={}", self.top.display()),
            format!("expect_revision={revision}"),
            format!("edits={edits}"),
        ];
        run(&mut self.app, "preview_edits", &operands)
    }

    /// One edit of the command `id` that does something. A new row of the
    /// list needs its case here.
    fn edit(&self, id: &str) -> Value {
        let (library, part) = (self.lib.id.to_string(), self.part.to_string());
        let args = match id {
            "change_component" => json!({"id": part, "library": library, "part": "SNX-TWO-B"}),
            "place_component" => json!({"library": library, "part": "SNX-TWO", "at": "76.2,101.6"}),
            "place_sheet_symbol" => json!({
                "start": "100,140", "end": "120,160", "name": "Second", "file": "second.snxsch",
            }),
            "place_snippet" => json!({"name": "ldo", "at": "76.2,127"}),
            "set_object_position" => json!({"id": part, "at": "50.8,101.6"}),
            "set_object_rotation" => json!({"id": part, "rotation": 90}),
            "set_object_text" => json!({"id": part, "field": "value", "value": "10k"}),
            "set_part_text" => json!({"id": part, "text": "value", "at": "30,90"}),
            "set_sheet_variable" => json!({"name": "REV", "value": "B"}),
            "set_symbol_parameter" => json!({"id": part, "name": "Grade", "value": "A"}),
            "sync_sheet_entries" => json!({"symbol": "U", "direction": "to_symbol"}),
            other => panic!("{other} is on the list and has no case here"),
        };
        json!({"id": id, "args": args})
    }
}

fn run(app: &mut Signex, id: &str, operands: &[String]) -> CommandOutcome {
    let id = AppCommandId::new(id).expect("a catalog id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&id, &refs).expect("operands parse");
    app.run_operands_settled(&id, &args).0
}

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// Every document the app holds: the content, the revision and the undo
/// position of each sheet, the boards and the projects.
#[derive(Debug, PartialEq)]
struct Held {
    sheets: BTreeMap<PathBuf, (Value, u64, usize)>,
    boards: BTreeMap<PathBuf, (Value, usize)>,
    projects: Vec<Value>,
}

fn value(document: &impl serde::Serialize) -> Value {
    serde_json::to_value(document).expect("serialisable")
}

fn held(app: &Signex) -> Held {
    let docs = &app.document_state;
    Held {
        sheets: (docs.engines.iter())
            .map(|(path, engine)| {
                let kept = (
                    value(engine.document()),
                    engine.revision(),
                    engine.undo_position(),
                );
                (path.clone(), kept)
            })
            .collect(),
        boards: (docs.boards.iter())
            .map(|(path, engine)| (path.clone(), (value(engine.board()), engine.undo_len())))
            .collect(),
        projects: docs.projects.iter().map(|p| value(&p.data)).collect(),
    }
}

/// The names of the files in `dir`, and what each holds.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let entries = std::fs::read_dir(dir).expect("listed");
    (entries.map(|entry| entry.expect("entry").path()))
        .filter(|path| path.is_file())
        .map(|path| (path.clone(), std::fs::read(path).expect("read")))
        .collect()
}

#[test]
fn a_preview_leaves_every_document_as_it_was_by_either_handler() {
    let mut s = scene();
    let (before, on_disk) = (held(&s.app), files(s.dir.path()));
    assert_eq!(before.sheets.len(), 2, "the top sheet and its child");
    assert_eq!(before.boards.len(), 1, "the board");

    let old = OLD_HANDLERS_ON_A_COPY.iter().map(|(id, _)| *id);
    for id in old.chain(MOVED_TO_THE_CORE) {
        let edits = json!([s.edit(id)]);
        let answer = answered(s.preview(&edits));
        assert!(answer["results"][0].is_object(), "{id} ran: {answer}");
        assert_eq!(held(&s.app), before, "{id}");
        assert_eq!(files(s.dir.path()), on_disk, "{id}: the files");
    }
}

/// The one of the moved edits that writes another sheet: open or closed, the child stays
/// as it was, and the preview is refused.
#[test]
fn a_preview_that_would_write_the_child_sheet_is_refused_and_leaves_it() {
    let edits = json!([
        {"id": "place_sheet_entry", "args": {"sheet": "U", "at": "0,65", "name": "VIN"}},
        {"id": "sync_sheet_entries", "args": {"symbol": "U", "direction": "to_sheet"}},
    ]);
    for child_is_open in [true, false] {
        let mut s = scene();
        if !child_is_open {
            let child = s.dir.path().join("child.snxsch");
            let tabs = &s.app.document_state.tabs;
            let index = tabs.iter().position(|tab| tab.path == child);
            let _closed = s.app.close_tab_now(index.expect("its tab"));
            assert!(!s.app.document_state.engines.contains_key(&child));
        }
        let (before, on_disk) = (held(&s.app), files(s.dir.path()));

        let reason = refusal(s.preview(&edits));

        let why = "an edit writes a sheet the call did not name";
        assert!(reason.contains(why), "{reason}");
        assert_eq!(held(&s.app), before, "child open: {child_is_open}");
        assert_eq!(files(s.dir.path()), on_disk);
    }
}

/// The first edit runs on the copy, the second is refused there: content,
/// revision and undo position of the real sheet stay.
#[test]
fn a_list_refused_on_the_copy_leaves_the_real_sheet_as_it_was() {
    let mut s = scene();
    let before = held(&s.app);
    assert!(before.sheets[&s.top].2 > 0, "the sheet has an undo step");
    let unknown = Uuid::from_u128(0xBAD).to_string();
    let edits = json!([
        s.edit("set_object_position"),
        {"id": "set_object_position", "args": {"id": unknown, "at": "10.16,10.16"}},
    ]);

    let reason = refusal(s.preview(&edits));

    assert!(reason.ends_with("No preview was made"), "{reason}");
    assert_eq!(held(&s.app), before);
}
