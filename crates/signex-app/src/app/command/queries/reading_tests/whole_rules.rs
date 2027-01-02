//! The rules the queries that need every sheet share, `variant_bom` too
//! (2027-01-01): where the walk starts, the size limit, a sheet whose symbol
//! bodies did not load, and that a file which cannot be read is never called
//! missing.

use super::rounds::{save_project_file, save_without_bodies};
use super::whole_projects::{
    CHILD, PAGE, TOP, WHOLE, named, outcome, project, refusal_of, with_part,
};
use super::*;
use crate::app::state::CaseFold;
use crate::headless::MAX_FILE_BYTES;
use signex_types::project::ProjectLibSymbols;

/// [`WHOLE`] and `variant_bom`, which reads in the window code.
fn every_whole_query() -> impl Iterator<Item = &'static str> {
    WHOLE.into_iter().chain(["variant_bom"])
}

/// A file at `path`, one byte over the limit.
pub(super) fn over_the_limit(path: &Path) {
    let file = std::fs::File::create(path).expect("a file");
    file.set_len(MAX_FILE_BYTES + 1).expect("its length");
}

pub(super) const OVER_LIMIT: &str = "refused: 67108865 bytes, the limit is 67108864 bytes";

#[test]
fn a_sheet_over_the_limit_is_named_with_its_size_and_the_limit() {
    for query in every_whole_query() {
        let mut scene = project(scene, &[PAGE]);
        scene.save(CHILD, with_part("U1", "Load"));
        over_the_limit(&scene.folder.join(PAGE));

        let told = refusal_of(&mut scene, query);

        let named = named(&scene, PAGE, OVER_LIMIT);
        assert!(told.contains(&named), "{query}: {told}");
    }
}

/// The word stays `refused`; the numbers stand beside it.
#[test]
fn a_listed_sheet_over_the_limit_carries_its_size_and_the_limit() {
    let mut scene = scene(&["a.snxsch", "b.snxsch"]);
    scene.save("a.snxsch", pair("A"));
    let big = scene.folder.join("b.snxsch");
    over_the_limit(&big);

    let answer = scene.answer();

    let mut want = unread(&big, "refused");
    want["size"] = json!(MAX_FILE_BYTES + 1);
    want["limit"] = json!(MAX_FILE_BYTES);
    assert_eq!(answer["unread_sheets"], json!([want]), "{answer}");
}

#[test]
fn a_board_over_the_limit_is_a_warning_with_its_size_and_the_limit() {
    let mut scene = project(scene, &[]);
    scene.open(CHILD, with_part("U1", "Load"));
    scene.app.document_state.projects[0].data.pcb_file = Some("big.snxpcb".to_string());
    let big = scene.folder.join("big.snxpcb");
    over_the_limit(&big);

    let answer = answered(outcome(&mut scene, "query_rail_budget", true));

    let warnings = answer["warnings"].to_string();
    assert!(warnings.contains("big.snxpcb"), "{warnings}");
    assert!(warnings.contains(OVER_LIMIT), "{warnings}");
    let mut want = unread(&big, "refused");
    want["size"] = json!(MAX_FILE_BYTES + 1);
    want["limit"] = json!(MAX_FILE_BYTES);
    assert_eq!(answer["unread_boards"], json!([want]), "{answer}");
    assert_eq!(answer["incomplete"], true, "{answer}");
}

/// The read by `variant_bom` keeps to the project folder for a person too,
/// as the store's does.
#[test]
fn a_page_outside_the_folder_refuses_a_variant_bom_for_a_person_too() {
    let mut scene = project(scene, &["../far.snxsch"]);
    scene.save(CHILD, with_part("U1", "Load"));
    save(scene.base.path(), "far.snxsch", with_part("U9", "Load"));

    let told = refusal_of(&mut scene, "variant_bom");

    assert!(
        told.contains("far.snxsch` (refused: outside the project folder)"),
        "{told}"
    );
}

/// The first page is closed and the second is open: the answer starts at the
/// first and says so, whichever sheet is open.
#[test]
fn a_project_without_a_root_sheet_starts_at_its_first_page() {
    for query in ["compare_variants", "variant_bom"] {
        let mut scene = project(scene, &[PAGE]);
        scene.save(CHILD, with_part("U1", "Load"));
        scene.save(PAGE, with_part("U2", "Load"));
        let data = &mut scene.app.document_state.projects[0].data;
        data.schematic_root = None;
        data.sheets.reverse();

        let answer = answered(outcome(&mut scene, query, true));

        let first = scene.folder.join(PAGE).display().to_string();
        assert_eq!(answer["start_page"], first, "{query}: {answer}");
        assert_eq!(answer["root_declared"], false, "{query}: {answer}");
        let text = answer.to_string();
        for part in ["\"J1\"", "\"U1\"", "\"U2\""] {
            assert!(text.contains(part), "{query}: {part} in {text}");
        }
    }
}

#[test]
fn a_declared_root_sheet_is_named_as_declared() {
    for query in ["compare_variants", "variant_bom"] {
        let mut scene = project(scene, &[]);
        scene.save(CHILD, with_part("U1", "Load"));

        let answer = answered(outcome(&mut scene, query, true));

        let root = scene.folder.join(TOP).display().to_string();
        assert_eq!(answer["start_page"], root, "{query}: {answer}");
        assert_eq!(answer["root_declared"], true, "{query}: {answer}");
    }
}

/// The project spells the page another way than the tab it is open in, on a
/// volume that folds case: the edit in the tab counts, not the file.
#[test]
fn an_open_sheet_spelled_in_another_case_counts_with_its_unsaved_edits() {
    for query in every_whole_query() {
        let mut scene = project(scene, &["Page.snxsch"]);
        scene.app.document_state.projects[0].case_fold = CaseFold::FOLD;
        scene.save(CHILD, with_part("U1", "Load"));
        scene.save(PAGE, with_part("U2", "Load"));
        scene.open(PAGE, with_part("U3", "Load"));

        let answer = answered(outcome(&mut scene, query, true)).to_string();

        assert!(answer.contains("\"U3\""), "{query}: {answer}");
        assert!(!answer.contains("\"U2\""), "{query}: {answer}");
    }
}

/// The bodies are in another project file of the folder, which no query
/// takes them from.
#[test]
fn a_sheet_without_its_symbol_bodies_counts_as_not_read() {
    for query in every_whole_query() {
        let mut scene = project(scene, &[]);
        let table = save_without_bodies(&scene, CHILD, pair("A"));
        save_project_file(&scene, "ProjectA.snxprj", ProjectLibSymbols::default());
        save_project_file(&scene, "Other.snxprj", table);

        let told = refusal_of(&mut scene, query);

        let named = named(&scene, CHILD, "symbol_bodies_missing");
        assert!(told.contains(&named), "{query}: {told}");
    }
}

/// The open project holds the bodies, its file on disk does not.
#[test]
fn symbol_bodies_the_open_project_holds_complete_a_sheet() {
    for query in every_whole_query() {
        let mut scene = project(scene, &[]);
        let table = save_without_bodies(&scene, CHILD, pair("A"));
        scene.app.document_state.projects[0].data.lib_symbols = table;

        answered(outcome(&mut scene, query, true));
    }
}

#[test]
fn an_open_sheet_that_waits_for_its_symbol_bodies_counts_as_not_read() {
    for query in every_whole_query() {
        let mut scene = project(scene, &[]);
        let mut waiting = with_part("U1", "Load");
        waiting.unknown.bodies_pending = true;
        scene.open(CHILD, waiting);

        let told = refusal_of(&mut scene, query);

        let named = named(&scene, CHILD, "symbol_bodies_missing");
        assert!(told.contains(&named), "{query}: {told}");
    }
}

/// The project file that should give the bodies is there and was not read:
/// the refusal says so, and how large it is.
#[test]
fn a_project_file_not_read_for_its_symbol_bodies_is_named() {
    for query in every_whole_query() {
        let mut scene = project(scene, &[]);
        save_without_bodies(&scene, CHILD, pair("A"));
        over_the_limit(&scene.folder.join("ProjectA.snxprj"));

        let told = refusal_of(&mut scene, query);

        let file = scene.folder.join("ProjectA.snxprj");
        let why = format!("symbol_bodies_missing; `{}`: {OVER_LIMIT}", file.display());
        let named = named(&scene, CHILD, &why);
        assert!(told.contains(&named), "{query}: {told}");
    }
}

/// A folder nobody may look into, with its rights given back at the end.
#[cfg(unix)]
struct Locked(PathBuf);

#[cfg(unix)]
impl Locked {
    /// `None` where the user of the test may look into every folder.
    fn new(folder: PathBuf) -> Option<Self> {
        std::fs::create_dir(&folder).expect("a folder");
        std::fs::write(folder.join("in.snxsch"), "x").expect("a file in it");
        set_mode(&folder, 0o000);
        let locked = Self(folder);
        let is_closed = std::fs::metadata(locked.0.join("in.snxsch")).is_err();
        is_closed.then_some(locked)
    }
}

#[cfg(unix)]
impl Drop for Locked {
    fn drop(&mut self) {
        set_mode(&self.0, 0o700);
    }
}

#[cfg(unix)]
fn set_mode(folder: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt as _;
    let rights = std::fs::Permissions::from_mode(mode);
    std::fs::set_permissions(folder, rights).expect("the rights of the folder");
}

/// Inside the project folder and beside it: the file is there, and only the
/// system refuses to show it.
#[cfg(unix)]
#[test]
fn a_sheet_in_a_folder_that_cannot_be_opened_is_not_missing() {
    for page in ["locked/in.snxsch", "../locked/in.snxsch"] {
        for query in every_whole_query() {
            let mut scene = project(scene, &[page]);
            scene.save(CHILD, with_part("U1", "Load"));
            let folder = scene.folder.join(page);
            let folder = folder.parent().expect("its folder").to_path_buf();
            let Some(_locked) = Locked::new(folder) else {
                return;
            };

            let told = refusal_of(&mut scene, query);

            assert!(told.contains("in.snxsch` (read_failed)"), "{query}: {told}");
            assert!(!told.contains("missing"), "{query}: {told}");
        }
    }
}

/// A link to itself is there; only nothing can be read through it.
#[cfg(unix)]
#[test]
fn a_link_to_itself_is_not_missing() {
    for query in every_whole_query() {
        let mut scene = project(scene, &[PAGE]);
        scene.save(CHILD, with_part("U1", "Load"));
        let page = scene.folder.join(PAGE);
        std::os::unix::fs::symlink(&page, &page).expect("a link");

        let told = refusal_of(&mut scene, query);

        let named = named(&scene, PAGE, "read_failed");
        assert!(told.contains(&named), "{query}: {told}");
    }
}

/// The one difference left: `variant_bom` reads by path, so it answers where
/// the others are refused until the folder is bound. It ends when the query
/// moves to the document store.
#[test]
fn a_variant_bom_still_reads_in_a_folder_that_is_not_bound() {
    let mut scene = project(unbound_scene, &[]);
    scene.save(CHILD, with_part("U1", "Load"));

    let told = refusal_of(&mut scene, "compare_variants");
    assert!(told.contains("was not bound"), "{told}");

    let answer = answered(outcome(&mut scene, "variant_bom", true));
    assert_eq!(answer["parts"], 2, "{answer}");
}
