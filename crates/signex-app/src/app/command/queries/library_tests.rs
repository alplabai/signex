//! #2944: `query_library` answers an open library's rows, one row by id or
//! part number, or the rows holding a text, the same in the window and in a
//! headless run; a library that is not open is refused.

use std::path::Path;

use serde_json::Value;
use signex_i18n::RenderTranslatable;
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use signex_library::{InternalPn, LibraryAdapter, PrimitiveRef};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;
use crate::library::component_preview::test_row;

/// A library at `path` with a resistor `R-1` and a capacitor `C-1`; its id.
fn library_on_disk(path: &Path) -> Uuid {
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: Uuid::now_v7(),
        library: LibrarySection {
            name: "parts".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let options = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    let adapter = LocalGitAdapter::init(path, manifest, options).expect("init library");
    for (table, pn, mpn) in [("R", "R-1", "RC0603-10K"), ("C", "C-1", "CL10-100N")] {
        let mut row = test_row();
        row.row_id = Uuid::now_v7();
        row.internal_pn = InternalPn::new(pn);
        row.primary_mpn.mpn = mpn.into();
        row.symbol_ref = PrimitiveRef::new(adapter.library_id(), Uuid::now_v7());
        row.symbol_version = "0.0.1".into();
        adapter.insert_row(table, row, "seed").expect("insert row");
    }
    adapter.library_id()
}

/// An app with the library mounted, and the library's id.
fn mounted(dir: &tempfile::TempDir) -> (Signex, Uuid) {
    let root = dir.path().join("parts.snxlib");
    let id = library_on_disk(&root);
    let (mut app, _boot) = Signex::new();
    app.library.pending_mounts.clear();
    app.library.open_library(root).expect("mount");
    (app, id)
}

fn args(operands: &[&str]) -> (AppCommandId, CommandArgs) {
    let command = AppCommandId::new("query_library").expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    (command, args)
}

/// The answer through the window's query path.
fn in_window(app: &mut Signex, operands: &[&str]) -> CommandOutcome {
    let (command, args) = args(operands);
    app.run_query(&command, &args).expect("a query").0
}

/// The answer through a headless run's dispatch.
fn headless(app: &mut Signex, operands: &[&str]) -> CommandOutcome {
    let (command, args) = args(operands);
    app.run_headless_command_in_test(&command, args).0
}

fn answer(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

fn part_numbers(answer: &Value) -> Vec<String> {
    answer["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|row| row["internal_pn"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn every_row_one_row_and_a_search_answer_the_same_in_both_paths() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = mounted(&dir);
    let library = format!("library={id}");
    for operands in [
        vec![library.as_str()],
        vec![library.as_str(), "part=R-1"],
        vec![library.as_str(), "text=cl10"],
    ] {
        let window = answer(in_window(&mut app, &operands));
        let run = answer(headless(&mut app, &operands));
        assert_eq!(window, run, "{operands:?}");
    }
    let all = answer(in_window(&mut app, &[library.as_str()]));
    // Tables in name order: C before R.
    assert_eq!(part_numbers(&all), ["C-1", "R-1"]);
    assert_eq!(all["count"], 2);
    assert_eq!(all["library"]["id"], id.to_string());
    let one = answer(in_window(&mut app, &[library.as_str(), "part=R-1"]));
    assert_eq!(part_numbers(&one), ["R-1"]);
    let row = &one["rows"][0];
    assert_eq!(row["table"], "R");
    assert_eq!(row["mpn"], "RC0603-10K");
    assert!(row["state"].is_string());
    let found = answer(in_window(&mut app, &[library.as_str(), "text=cl10"]));
    assert_eq!(part_numbers(&found), ["C-1"]);
}

#[test]
fn a_library_that_is_not_open_or_a_part_it_has_not_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = mounted(&dir);
    let other = format!("library={}", Uuid::now_v7());
    let CommandOutcome::Disabled { reason } = in_window(&mut app, &[other.as_str()]) else {
        panic!("not refused");
    };
    assert!(reason.render_en_us().contains("is not open"));
    let library = format!("library={id}");
    let CommandOutcome::Disabled { reason } = in_window(&mut app, &[library.as_str(), "part=X-9"])
    else {
        panic!("not refused");
    };
    assert!(reason.render_en_us().contains("has no part `X-9`"));
}

/// A JSON list of parts answers every part in one result, each entry the
/// answer the part gets alone; a part not found says so in its own entry and
/// does not refuse the call.
#[test]
fn a_part_list_answers_every_part_and_names_the_one_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = mounted(&dir);
    let library = format!("library={id}");
    let alone = answer(in_window(&mut app, &[library.as_str(), "part=R-1"]));
    let operands = [library.as_str(), r#"part=["R-1","X-9","C-1"]"#];
    let listed = answer(in_window(&mut app, &operands));
    assert_eq!(listed["library"]["id"], id.to_string());
    let parts = listed["parts"].as_array().expect("parts");
    assert_eq!(parts.len(), 3, "{listed}");
    assert_eq!(parts[0], alone, "a listed part answers as it does alone");
    assert_eq!(parts[1]["part"], "X-9");
    let error = parts[1]["error"].as_str().expect("an error");
    assert!(error.contains("has no part `X-9`"), "{error}");
    assert_eq!(part_numbers(&parts[2]), ["C-1"]);
    assert_eq!(answer(headless(&mut app, &operands)), listed);
}

/// A plain `part` is one value, its comma kept (`4,7k` is a decimal comma):
/// refused as that one part, as before lists, with no `parts` wrapper; in a
/// JSON list the same text is one item.
#[test]
fn a_comma_in_a_part_is_part_of_the_value() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = mounted(&dir);
    let library = format!("library={id}");
    let CommandOutcome::Disabled { reason } = in_window(&mut app, &[library.as_str(), "part=4,7k"])
    else {
        panic!("a plain `4,7k` is one part, not found");
    };
    assert!(reason.render_en_us().contains("has no part `4,7k`"));
    let CommandOutcome::Disabled { .. } = in_window(&mut app, &[library.as_str(), "part=R-1,C-1"])
    else {
        panic!("a plain `R-1,C-1` is one part, not a list");
    };

    let listed = answer(in_window(&mut app, &[library.as_str(), r#"part=["4,7k"]"#]));
    let parts = listed["parts"].as_array().expect("parts");
    assert_eq!(parts.len(), 1, "{listed}");
    assert_eq!(parts[0]["part"], "4,7k");
    let error = parts[0]["error"].as_str().expect("an error");
    assert!(error.contains("has no part `4,7k`"), "{error}");
}

/// The id of a placed part on the active sheet names the row it was placed
/// from, with `resolved_from`; a placed part with no row says so, and an id
/// that is no placed part keeps the plain refusal.
#[test]
fn a_placed_part_id_resolves_to_its_library_row() {
    use signex_types::schematic::{SchematicSheet, Symbol};

    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = mounted(&dir);
    let library = format!("library={id}");
    let alone = answer(in_window(&mut app, &[library.as_str(), "part=R-1"]));
    let row_id: Uuid = alone["rows"][0]["id"].as_str().unwrap().parse().unwrap();
    let placed = Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:R".into(),
        reference: "R7".into(),
        unit: 1,
        library_id: Some(id),
        row_id: Some(row_id),
        ..Symbol::default()
    };
    let unlinked = Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:R".into(),
        reference: "R8".into(),
        unit: 1,
        ..Symbol::default()
    };
    let sheet_id = Uuid::now_v7();
    let mut sheet = SchematicSheet {
        uuid: sheet_id,
        ..SchematicSheet::default()
    };
    sheet.symbols.push(placed.clone());
    sheet.symbols.push(unlinked.clone());
    let path = dir.path().join("top.snxsch");
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.active_path = Some(path);

    let by_symbol = format!("part={}", placed.uuid);
    let resolved = answer(in_window(&mut app, &[library.as_str(), &by_symbol]));
    assert_eq!(resolved["rows"], alone["rows"]);
    assert_eq!(resolved["count"], 1);
    let from = &resolved["resolved_from"];
    assert_eq!(from["symbol"], placed.uuid.to_string());
    assert_eq!(from["designator"], "R7");
    assert_eq!(from["document"], sheet_id.to_string());
    assert!(
        alone.get("resolved_from").is_none(),
        "a row's own id is not resolved"
    );

    let no_row = format!("part={}", unlinked.uuid);
    let CommandOutcome::Disabled { reason } = in_window(&mut app, &[library.as_str(), &no_row])
    else {
        panic!("not refused");
    };
    assert!(
        reason
            .render_en_us()
            .contains("placed part R8 was not placed from a library row"),
        "{}",
        reason.render_en_us()
    );
    let unknown = format!("part={}", Uuid::now_v7());
    let CommandOutcome::Disabled { reason } = in_window(&mut app, &[library.as_str(), &unknown])
    else {
        panic!("not refused");
    };
    assert!(reason.render_en_us().contains("has no part"));
}

/// #3568: the library every library row answers with is declared by its row,
/// so an attached run's scrub judges its `path`; two projects' libraries are
/// told apart by that path.
#[test]
fn a_library_row_answers_only_the_library_object_it_declares() {
    use crate::command::catalog::{PathKey, metadata_for_str};

    for id in [
        "query_library",
        "library_add_row",
        "library_set_row",
        "library_remove_row",
        "library_set_state",
        "library_set_part",
    ] {
        let row = metadata_for_str(id).expect("a catalog row");
        assert_eq!(row.path_keys, [PathKey::document("library")], "{id}");
    }

    let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_a) = mounted(&dir_a);
    let root_b = dir_b.path().join("parts.snxlib");
    let id_b = library_on_disk(&root_b);
    app.library.open_library(root_b).expect("mount B");
    let in_project_a = |path: &str| Path::new(path).starts_with(dir_a.path());

    for (id, is_a) in [(id_a, true), (id_b, false)] {
        let library = format!("library={id}");
        let found = answer(in_window(&mut app, &[library.as_str()]));
        let mut keys: Vec<&str> = found
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, ["count", "library", "rows"]);
        let named = found["library"].as_object().expect("the library object");
        assert_eq!(named["id"], id.to_string());
        let path = named["path"].as_str().expect("the library's path");
        assert_eq!(in_project_a(path), is_a, "{path}");
    }
}

/// #4096: the id of a symbol of the library names the rows that use it, with
/// `resolved_from.library_symbol`: one row answers alone, several as a list,
/// and a symbol no row uses is refused naming it. In a list it is one item.
#[test]
fn a_library_symbol_id_resolves_to_the_rows_that_use_it() {
    use signex_library::{PrimitiveKind, PrimitiveSummary};

    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = mounted(&dir);
    let library = format!("library={id}");
    let r1 = answer(in_window(&mut app, &[library.as_str(), "part=R-1"]));
    let symbol = r1["rows"][0]["symbol"]["id"].as_str().unwrap().to_string();

    let by_symbol = format!("part={symbol}");
    let one = answer(in_window(&mut app, &[library.as_str(), &by_symbol]));
    assert_eq!(one["rows"], r1["rows"]);
    assert_eq!(one["count"], 1);
    assert_eq!(one["resolved_from"]["library_symbol"], symbol);
    assert_eq!(
        answer(headless(&mut app, &[library.as_str(), &by_symbol])),
        one
    );
    let keyed = format!("part={id}:{symbol}");
    let by_key = answer(in_window(&mut app, &[library.as_str(), &keyed]));
    assert_eq!(by_key["rows"], r1["rows"], "the placed symbol's key form");

    let listed = format!(r#"part=["{symbol}","R-1"]"#);
    let listed = answer(in_window(&mut app, &[library.as_str(), &listed]));
    let parts = listed["parts"].as_array().expect("parts");
    assert_eq!(parts.len(), 2, "{listed}");
    assert_eq!(parts[0], one);
    assert_eq!(parts[1], r1);

    // C-1 now uses R-1's symbol too: both rows answer, tables in name order.
    let shared: Uuid = symbol.parse().unwrap();
    let open = app
        .library
        .open_libraries
        .iter_mut()
        .find(|open| open.library_id == id)
        .expect("the mounted library");
    for row in open.tables.get_mut("C").expect("table C") {
        row.symbol_ref = PrimitiveRef::new(id, shared);
    }
    let unused = Uuid::now_v7();
    open.cached_symbols.push(PrimitiveSummary {
        uuid: unused,
        name: "Spare".into(),
        kind: PrimitiveKind::Symbol,
        used_by_count: 0,
        file: None,
    });
    let both = answer(in_window(&mut app, &[library.as_str(), &by_symbol]));
    assert_eq!(both["library"]["id"], id.to_string());
    let parts = both["parts"]
        .as_array()
        .expect("several rows answer as a list");
    let numbers: Vec<Vec<String>> = parts.iter().map(part_numbers).collect();
    assert_eq!(numbers, [vec!["C-1"], vec!["R-1"]]);
    for part in parts {
        assert_eq!(part["count"], 1);
        assert_eq!(part["resolved_from"]["library_symbol"], symbol);
    }

    let spare = format!("part={unused}");
    let CommandOutcome::Disabled { reason } = in_window(&mut app, &[library.as_str(), &spare])
    else {
        panic!("a symbol no row uses is refused");
    };
    let expected = format!("`{unused}` is a symbol of parts that no part uses");
    assert!(
        reason.render_en_us().contains(&expected),
        "{}",
        reason.render_en_us()
    );
}
