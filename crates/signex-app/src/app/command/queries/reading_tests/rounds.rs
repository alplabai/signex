//! Which files a query reads in a bound project, and what it says of a
//! sheet it could not read.

use signex_types::format::{BodyStorage, SnxSchematic};
use signex_types::project::ProjectLibSymbols;

use super::*;
use crate::app::state::CaseFold;

/// Three levels with none open: each file is read once, also where two
/// sheet symbols spell one name in different case on a volume that folds it.
#[test]
fn a_closed_hierarchy_is_read_once_per_file() {
    let mut scene = scene(&["top.snxsch"]);
    scene.app.document_state.projects[0].case_fold = CaseFold::FOLD;
    scene.save("top.snxsch", parent("TOP", &["mid.snxsch", "MID.snxsch"]));
    scene.save("mid.snxsch", parent("MID", &["low.snxsch"]));
    scene.save("low.snxsch", pair("LOW"));

    let answer = scene.answer();

    assert_eq!(pairs(&answer), ["LOW", "MID", "TOP"], "{answer}");
    assert_eq!(answer["unread_sheets"], json!([]), "{answer}");
    assert_eq!(answer["incomplete"], false, "{answer}");
    assert_eq!(scene.read(), ["top.snxsch", "mid.snxsch", "low.snxsch"]);
}

#[test]
fn an_open_sheet_with_unsaved_edits_beats_its_file() {
    let mut scene = scene(&["a.snxsch"]);
    scene.save("a.snxsch", pair("SAVED"));
    scene.open("a.snxsch", pair("EDITED"));

    let answer = scene.answer();

    assert_eq!(pairs(&answer), ["EDITED"], "{answer}");
    assert_eq!(scene.read(), Vec::<String>::new());
}

#[test]
fn an_edit_made_while_a_read_runs_is_in_the_answer() {
    let mut scene = scene(&["a.snxsch", "b.snxsch"]);
    scene.open("a.snxsch", pair("BEFORE"));
    scene.save("b.snxsch", pair("CLOSED"));

    let asked = scene.start();
    scene.open("a.snxsch", pair("AFTER"));
    let answer = answered(scene.settle(asked));

    assert_eq!(pairs(&answer), ["AFTER", "CLOSED"], "{answer}");
}

/// The read of `b` was asked for before the person opened it.
#[test]
fn a_sheet_opened_while_its_read_runs_counts_as_it_is_held() {
    let mut scene = scene(&["a.snxsch", "b.snxsch"]);
    scene.open("a.snxsch", pair("A"));
    scene.save("b.snxsch", pair("SAVED"));

    let asked = scene.start();
    scene.open("b.snxsch", pair("HELD"));
    let answer = answered(scene.settle(asked));

    assert_eq!(pairs(&answer), ["A", "HELD"], "{answer}");
    assert_eq!(scene.read(), ["b.snxsch"]);
}

#[test]
fn an_open_sheet_whose_file_was_deleted_still_counts() {
    let mut scene = scene(&["a.snxsch"]);
    scene.save("a.snxsch", pair("A"));
    scene.open("a.snxsch", pair("A"));
    std::fs::remove_file(scene.folder.join("a.snxsch")).expect("deleted");

    let answer = scene.answer_as_agent();

    assert_eq!(pairs(&answer), ["A"], "{answer}");
    assert_eq!(answer["unread_sheets"], json!([]), "{answer}");
}

#[test]
fn a_flat_project_with_no_root_declared_is_read_page_by_page() {
    let mut scene = scene(&["a.snxsch", "b.snxsch"]);
    scene.app.document_state.projects[0].data.schematic_root = None;
    scene.save("a.snxsch", pair("A"));
    scene.save("b.snxsch", pair("B"));

    let answer = scene.answer();

    assert_eq!(pairs(&answer), ["A", "B"], "{answer}");
}

/// `sheet` as a project save writes it: its symbol bodies are in `table`,
/// which the file names as `ProjectA.snxprj`.
fn save_without_bodies(scene: &Scene, name: &str, pair_name: &str) -> ProjectLibSymbols {
    let mut sheet = pair(pair_name);
    let body = sheet.lib_symbols.remove("TP").expect("the test point");
    let body_ref = sheet.embed_body(body).expect("the only body");
    for symbol in &mut sheet.symbols {
        symbol.body_ref.clone_from(&body_ref);
    }
    let mut table = ProjectLibSymbols::default();
    table.hoist_sheets([(name, &sheet)]).expect("one body");
    let text = SnxSchematic::new(sheet)
        .write_string_as(BodyStorage::Project {
            table: &table,
            project_file: "ProjectA.snxprj",
        })
        .expect("encodes");
    std::fs::write(scene.folder.join(name), text).expect("the sheet file");
    table
}

/// Write the project file `name` with the bodies of `table`; the open
/// project does not get them.
fn save_project_file(scene: &Scene, name: &str, table: ProjectLibSymbols) {
    let mut data = scene.app.document_state.projects[0].data.clone();
    data.lib_symbols = table;
    signex_types::project::write_project(&scene.folder.join(name), &data)
        .expect("the project file");
}

#[test]
fn symbol_bodies_the_open_project_holds_are_taken_from_it() {
    let mut scene = scene(&["a.snxsch"]);
    let table = save_without_bodies(&scene, "a.snxsch", "A");
    scene.app.document_state.projects[0].data.lib_symbols = table;

    let answer = scene.answer();

    assert_eq!(pairs(&answer), ["A"], "{answer}");
    assert_eq!(scene.read(), ["a.snxsch"]);
}

#[test]
fn the_project_file_two_sheets_name_for_their_bodies_is_read_once() {
    let mut scene = scene(&["a.snxsch", "b.snxsch"]);
    let table = save_without_bodies(&scene, "a.snxsch", "A");
    save_without_bodies(&scene, "b.snxsch", "B");
    save_project_file(&scene, "ProjectA.snxprj", table);

    let answer = scene.answer();

    assert_eq!(pairs(&answer), ["A", "B"], "{answer}");
    assert_eq!(answer["unread_sheets"], json!([]), "{answer}");
    let read = scene.read();
    let project_files = read.iter().filter(|name| *name == "ProjectA.snxprj");
    assert_eq!(project_files.count(), 1, "{read:?}");
}

/// Another project file of the folder that holds the bodies is not tried.
#[test]
fn a_sheet_whose_bodies_are_nowhere_named_is_unread() {
    let mut scene = scene(&["a.snxsch"]);
    let table = save_without_bodies(&scene, "a.snxsch", "A");
    save_project_file(&scene, "ProjectA.snxprj", ProjectLibSymbols::default());
    save_project_file(&scene, "Other.snxprj", table);

    let answer = scene.answer();

    let sheet = scene.folder.join("a.snxsch");
    assert_eq!(
        answer["unread_sheets"],
        json!([unread(&sheet, "symbol_bodies_missing")]),
        "{answer}"
    );
    assert_eq!(answer["incomplete"], true, "{answer}");
    assert!(!scene.read().contains(&"Other.snxprj".to_string()));
}

/// The bodies are in a project file above the project's folder.
#[test]
fn a_project_file_outside_the_folder_gives_no_bodies() {
    let mut scene = scene(&["a.snxsch"]);
    let table = save_without_bodies(&scene, "a.snxsch", "A");
    let sheet = scene.folder.join("a.snxsch");
    let text = std::fs::read_to_string(&sheet).expect("the sheet file");
    let above = text.replace("\"ProjectA.snxprj\"", "\"../ProjectA.snxprj\"");
    assert_ne!(above, text, "the file names its project file");
    std::fs::write(&sheet, above).expect("the sheet file");
    save_project_file(&scene, "../ProjectA.snxprj", table);

    let answer = scene.answer();

    assert_eq!(
        answer["unread_sheets"],
        json!([unread(&sheet, "symbol_bodies_missing")]),
        "{answer}"
    );
    assert_eq!(scene.read(), ["a.snxsch"]);
}

/// The reason named for the page `b.snxsch`, once `make` put something at
/// its path.
fn reason_of_page(make: impl FnOnce(&Scene, &Path)) -> Value {
    let mut scene = scene(&["a.snxsch", "b.snxsch"]);
    scene.save("a.snxsch", pair("A"));
    make(&scene, &scene.folder.join("b.snxsch"));
    let answer = scene.answer_as_agent();
    assert_eq!(pairs(&answer), ["A"], "{answer}");
    assert_eq!(answer["incomplete"], true, "{answer}");
    answer["unread_sheets"][0]["reason"].clone()
}

#[test]
fn a_folder_where_a_page_should_be_is_refused() {
    let reason = reason_of_page(|_, page| std::fs::create_dir(page).expect("a folder"));
    assert_eq!(reason, "refused");
}

#[test]
fn a_page_over_the_size_limit_is_refused() {
    let reason = reason_of_page(|_, page| {
        let file = std::fs::File::create(page).expect("a file");
        file.set_len(crate::headless::MAX_FILE_BYTES + 1)
            .expect("its length");
    });
    assert_eq!(reason, "refused");
}

#[cfg(unix)]
#[test]
fn a_page_that_links_out_of_the_folder_is_refused() {
    let reason = reason_of_page(|scene, page| {
        save(scene.base.path(), "far.snxsch", pair("FAR"));
        std::os::unix::fs::symlink(scene.base.path().join("far.snxsch"), page).expect("a link");
    });
    assert_eq!(reason, "refused");
}

#[cfg(unix)]
#[test]
fn a_page_whose_link_leads_nowhere_is_missing() {
    let reason = reason_of_page(|scene, page| {
        std::os::unix::fs::symlink(scene.base.path().join("gone.snxsch"), page).expect("a link");
    });
    assert_eq!(reason, "missing");
}

#[test]
fn a_page_whose_read_lost_its_answer_is_a_failed_read() {
    let reason = reason_of_page(|scene, page| {
        save(&scene.folder, "b.snxsch", pair("B"));
        assert!(page.exists());
        *scene.seen.loses.lock().expect("the lost file") = Some("b.snxsch");
    });
    assert_eq!(reason, "read_failed");
}

#[test]
fn a_page_outside_the_folder_that_is_not_there_is_missing() {
    let mut scene = scene(&["a.snxsch", "../gone.snxsch"]);
    scene.save("a.snxsch", pair("A"));

    let answer = scene.answer_as_agent();

    assert_eq!(answer["unread_sheets"][0]["reason"], "missing", "{answer}");
    assert_eq!(scene.read(), ["a.snxsch"]);
}
