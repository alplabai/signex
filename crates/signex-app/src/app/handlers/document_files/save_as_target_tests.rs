//! #1823: Save As refuses a target that is a project file or whose extension
//! does not match the document, and writes nothing.

use std::path::{Path, PathBuf};

use signex_types::format::SnxSchematic;

use crate::app::handlers::menu::export::tests::{app_workspace, sheet_with_net};
use crate::app::state::document_kinds::names_of_other_kinds;
use crate::app::{FootprintDocument, Signex, SymbolDocument, TabInfo, TabKind};
use crate::test_scope::OwnLines;

const PROJECT_BYTES: &[u8] = b"{\"project\":\"bytes that must survive\"}";

/// A project in `dir` whose `.snxprj` holds [`PROJECT_BYTES`] and whose one
/// sheet `a.snxsch` is open and active.
fn schematic_fixture(dir: &Path) -> (Signex, PathBuf, PathBuf) {
    let sheet = dir.join("a.snxsch");
    let text = SnxSchematic::new(sheet_with_net("R1", "N", &[]))
        .write_string()
        .expect("encode");
    std::fs::write(&sheet, text).expect("write sheet");
    let mut app = app_workspace(&dir.to_string_lossy(), &["a.snxsch"]);
    let project = app.document_state.projects[0].path.clone();
    std::fs::write(&project, PROJECT_BYTES).expect("write project");
    app.open_or_focus_sheet_path(sheet.clone());
    crate::test_adapter::saves_to_disk(&mut app);
    (app, sheet, project)
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn save_as_onto_the_projects_snxprj_is_refused_and_leaves_it_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, sheet, project) = schematic_fixture(dir.path());
    let error = app
        .save_active_document_as(&sheet, project.clone())
        .expect_err("a project file is not a Save As target");
    assert!(error.to_string().contains("project file"), "{error}");
    assert_eq!(std::fs::read(&project).unwrap(), PROJECT_BYTES);
    assert_eq!(app.active_tab_path().as_deref(), Some(sheet.as_path()));
}

#[test]
fn save_as_onto_a_project_file_that_is_not_loaded_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, sheet, _project) = schematic_fixture(dir.path());
    let other = dir.path().join("Other.SNXPRJ");
    std::fs::write(&other, PROJECT_BYTES).unwrap();
    let error = app
        .save_active_document_as(&sheet, other.clone())
        .expect_err("any project file is refused");
    assert!(error.to_string().contains("project file"), "{error}");
    assert_eq!(std::fs::read(&other).unwrap(), PROJECT_BYTES);
}

#[test]
fn an_upper_case_footprint_extension_is_a_footprint() {
    assert_eq!(super::primitive_extension(Path::new("X.SNXFPT")), "snxfpt");
    assert_eq!(super::primitive_extension(Path::new("x.snxsym")), "snxsym");
}

#[test]
fn save_as_to_a_foreign_extension_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, sheet, _project) = schematic_fixture(dir.path());
    let before = entries(dir.path());
    let error = app
        .save_active_document_as(&sheet, dir.path().join("copy.txt"))
        .expect_err("not a .snxsch");
    assert!(error.to_string().contains(".snxsch"), "{error}");
    assert_eq!(entries(dir.path()), before);
}

/// The refusal names the file and the kind that has the extension, writes
/// nothing, and the project still lists the sheet under its old name.
#[test]
fn save_as_of_a_sheet_refuses_another_kinds_name() {
    for has_file in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, sheet, _project) = schematic_fixture(dir.path());
        for (name, noun) in names_of_other_kinds("copy") {
            let target = dir.path().join(&name);
            if has_file {
                std::fs::write(&target, PROJECT_BYTES).unwrap();
            }
            let before = entries(dir.path());
            let undo_position = app.document_state.engines[&sheet].undo_position();
            let error = app
                .save_active_document_as(&sheet, target.clone())
                .expect_err(&name)
                .to_string();
            assert!(error.contains(&name) && error.contains(noun), "{error}");
            assert!(error.contains("nothing was written"), "{error}");
            assert_eq!(entries(dir.path()), before, "{name}");
            if has_file {
                assert_eq!(std::fs::read(&target).unwrap(), PROJECT_BYTES, "{name}");
            }
            assert_eq!(app.active_tab_path().as_deref(), Some(sheet.as_path()));
            let listed = &app.document_state.projects[0].data.sheets;
            assert_eq!(listed[0].filename, "a.snxsch", "{name}");
            let held = &app.document_state.engines[&sheet];
            assert_eq!(held.undo_position(), undo_position, "{name}");
        }
    }
}

#[test]
fn save_as_without_an_extension_is_saved_as_snxsch() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, sheet, _project) = schematic_fixture(dir.path());
    let task = app
        .save_active_document_as(&sheet, dir.path().join("copy"))
        .expect("starts");
    crate::app::path_ops::settle_task(&mut app, task);
    assert!(dir.path().join("copy.snxsch").exists());
    assert!(!dir.path().join("copy").exists());
}

#[test]
fn an_extensionless_save_as_never_overwrites_an_existing_snxsch() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, sheet, _project) = schematic_fixture(dir.path());
    let before = std::fs::read(&sheet).unwrap();
    let task = app
        .save_active_document_as(&sheet, dir.path().join("a"))
        .expect("refusal is a message, not an error");
    crate::app::path_ops::settle_task(&mut app, task);
    assert_eq!(std::fs::read(&sheet).unwrap(), before);
}

/// #3301: Save As of a sheet still waiting for its project's bodies is
/// refused with `BodiesNotLoaded` and a Messages line, and writes nothing:
/// the copy would name a `.snxprj` that never gives it its bodies.
#[test]
fn save_as_of_a_sheet_waiting_for_its_bodies_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let body: signex_types::schematic::LibSymbol = serde_json::from_value(serde_json::json!({
        "id": "L:A",
        "pin_name_offset": 0.5,
    }))
    .expect("lib symbol");
    let mut sheet = signex_types::schematic::SchematicSheet::default();
    let key = sheet.embed_body(body).expect("embed");
    sheet.symbols.push(signex_types::schematic::Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "L:A".into(),
        body_ref: key,
        reference: "U1".into(),
        ..Default::default()
    });
    let mut table = signex_types::project::ProjectLibSymbols::default();
    table
        .hoist_sheets([("pending3301.snxsch", &sheet)])
        .expect("hoist");
    // Refs only, naming a project file that is not there.
    let text = SnxSchematic::new(sheet)
        .write_string_as(signex_types::format::BodyStorage::Project {
            table: &table,
            project_file: "Gone.snxprj",
        })
        .expect("encode");
    let from = dir.path().join("pending3301.snxsch");
    std::fs::write(&from, text).expect("write sheet");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["pending3301.snxsch"]);
    app.open_or_focus_sheet_path(from.clone());
    assert!(
        app.document_state.engines[&from]
            .document()
            .unknown
            .bodies_pending,
        "the sheet waits for its bodies"
    );
    let copy = dir.path().join("elsewhere").join("copy.snxsch");
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();

    let error = app
        .save_active_document_as(&from, copy.clone())
        .expect_err("refused");
    assert!(
        matches!(
            error.downcast_ref::<signex_types::format::FormatError>(),
            Some(signex_types::format::FormatError::BodiesNotLoaded)
        ),
        "{error:#}"
    );
    assert!(!copy.exists(), "nothing written");

    let needle = "pending3301.snxsch: the sheet's library symbol bodies were not read";
    let caught = OwnLines::begin();
    let task = app.handle_active_document_save_as_requested(from.clone(), copy.clone());
    crate::app::path_ops::settle_task(&mut app, task);
    assert!(!copy.exists(), "nothing written");
    assert_eq!(caught.count(needle), 1);
    assert_eq!(app.active_tab_path().as_deref(), Some(from.as_path()));
}

/// Symbol / footprint editor `from` in `dir`, beside a project whose
/// `.snxprj` holds [`PROJECT_BYTES`].
fn primitive_fixture(dir: &Path, ext: &str) -> (Signex, PathBuf, PathBuf) {
    primitive_fixture_named(dir, "new", ext)
}

/// [`primitive_fixture`] with the editor's file named `stem.ext`.
fn primitive_fixture_named(dir: &Path, stem: &str, ext: &str) -> (Signex, PathBuf, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let project = app.document_state.projects[0].path.clone();
    std::fs::write(&project, PROJECT_BYTES).unwrap();
    let from = dir.join(format!("{stem}.{ext}"));
    let kind = if ext == "snxsym" {
        let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("s"));
        app.document_state
            .symbol_editors
            .insert(from.clone(), SymbolDocument::new(from.clone(), file));
        TabKind::SymbolEditor(from.clone())
    } else {
        let file =
            signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("f"));
        app.document_state
            .footprint_editors
            .insert(from.clone(), FootprintDocument::new(from.clone(), file));
        TabKind::FootprintEditor(from.clone())
    };
    app.document_state.tabs.push(TabInfo {
        title: "new".to_string(),
        path: from.clone(),
        project_id: None,
        kind,
    });
    app.document_state.active_tab = 0;
    (app, from, project)
}

#[test]
fn symbol_and_footprint_save_as_refuse_the_snxprj_and_a_foreign_extension() {
    for ext in ["snxsym", "snxfpt"] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, from, project) = primitive_fixture(dir.path(), ext);
        assert!(app.handle_save_primitive_as(&from, &project).is_err());
        assert_eq!(std::fs::read(&project).unwrap(), PROJECT_BYTES, "{ext}");
        let wrong = dir.path().join("copy.snxsch");
        assert!(app.handle_save_primitive_as(&from, &wrong).is_err());
        assert!(!wrong.exists(), "{ext}");
        assert!(
            app.document_state.tabs.iter().any(|t| t.path == from),
            "{ext}: the editor stays where it was"
        );
    }
}

/// #3320: a symbol / footprint Save As onto another spelling of the editor's
/// own file saves that file, and Messages says the picked name was not written.
#[test]
fn save_as_onto_a_case_variant_says_the_picked_name_was_not_written() {
    for ext in ["snxsym", "snxfpt"] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, from, _project) = primitive_fixture_named(dir.path(), "caseu5", ext);
        let picked = dir.path().join(format!("CASEU5.{ext}"));
        let needle = format!("CASEU5.{ext} was not written: it spells caseu5.{ext}");
        let caught = OwnLines::begin();
        let task = app
            .handle_save_primitive_as(&from, &picked)
            .expect("a save of the editor's own file starts");
        crate::app::path_ops::settle_task(&mut app, task);
        assert_eq!(caught.count(&needle), 1, "{ext}");
        // Names as listed, so a case-insensitive volume reads the same.
        let names = entries(dir.path());
        assert!(names.contains(&format!("caseu5.{ext}")), "{ext}: {names:?}");
        assert!(
            !names.contains(&format!("CASEU5.{ext}")),
            "{ext}: {names:?}"
        );
        assert!(
            app.document_state.tabs.iter().any(|t| t.path == from),
            "{ext}: the editor keeps its path"
        );
    }
}

/// #3320: the same for a name whose accent is encoded another way (NFD).
#[test]
fn save_as_onto_an_nfd_variant_says_the_picked_name_was_not_written() {
    let composed = "caf\u{e9}u5";
    let decomposed = "cafe\u{301}u5";
    let dir = tempfile::tempdir().unwrap();
    let (mut app, from, _project) = primitive_fixture_named(dir.path(), composed, "snxsym");
    let picked = dir.path().join(format!("{decomposed}.snxsym"));
    let needle = format!("{decomposed}.snxsym was not written");
    let caught = OwnLines::begin();
    let task = app
        .handle_save_primitive_as(&from, &picked)
        .expect("a save of the editor's own file starts");
    crate::app::path_ops::settle_task(&mut app, task);
    assert_eq!(caught.count(&needle), 1);
    assert!(app.document_state.tabs.iter().any(|t| t.path == from));
}

/// #3320: Save As onto the very same name is a plain save with no such line.
#[test]
fn save_as_onto_the_same_name_says_nothing_about_a_spelling() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, from, _project) = primitive_fixture_named(dir.path(), "sameu5", "snxsym");
    let needle = "sameu5.snxsym was not written";
    let caught = OwnLines::begin();
    let task = app
        .handle_save_primitive_as(&from, &from)
        .expect("a plain save starts");
    crate::app::path_ops::settle_task(&mut app, task);
    assert_eq!(caught.count(needle), 0);
    assert!(from.exists());
}

/// A name typed without the extension is completed; when that file is there,
/// nobody agreed to replace it, so nothing is written and nothing moves.
#[test]
fn a_symbol_or_footprint_save_as_does_not_replace_a_file_it_completed_the_name_of() {
    for ext in ["snxsym", "snxfpt"] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, from, _project) = primitive_fixture(dir.path(), ext);
        let there = dir.path().join(format!("therek7.{ext}"));
        std::fs::write(&there, b"someone's").unwrap();
        let caught = OwnLines::begin();
        let task = app
            .handle_save_primitive_as(&from, &dir.path().join("therek7"))
            .expect("it is no error");
        crate::app::path_ops::settle_task(&mut app, task);
        assert_eq!(std::fs::read(&there).unwrap(), b"someone's", "{ext}");
        let said = format!("therek7.{ext} already exists");
        assert_eq!(caught.count(&said), 1, "{ext}");
        assert!(app.document_state.tabs.iter().any(|t| t.path == from));
    }
}

/// #3320: when only a folder is spelled another way the line shows the full
/// paths, since the two file names are the same.
#[test]
fn the_spelling_line_shows_paths_when_only_the_folder_differs() {
    let line = super::save::spelling_merged_line(
        Path::new("/w/LIB/r.snxsym"),
        Path::new("/w/lib/r.snxsym"),
    );
    assert!(line.contains("/w/LIB/r.snxsym"), "{line}");
    assert!(line.contains("/w/lib/r.snxsym"), "{line}");
    let names = super::save::spelling_merged_line(
        Path::new("/w/lib/R.snxsym"),
        Path::new("/w/lib/r.snxsym"),
    );
    assert!(names.starts_with("R.snxsym was not written"), "{names}");
    assert!(!names.contains("/w/"), "{names}");
}
