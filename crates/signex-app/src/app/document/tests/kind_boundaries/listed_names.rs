//! A listed sheet, a placed sheet and a project's board are read only under a
//! name their kind claims (decided on 2027-01-01). The checks and outputs say
//! what they left out; their tests are beside them.

use std::path::{Path, PathBuf};

use signex_types::format::{SnxPcb, SnxSchematic};
use signex_types::listed_files::{may_read_as_board, may_read_as_sheet};
use signex_types::project::parse_project;
use signex_types::schematic::SchematicSheet;

use crate::app::Signex;
use crate::app::handlers::menu::export::tests::{app_workspace, sheet_with_net};
use crate::app::path_ops::settle_task;
use crate::app::project_sheets::{OpenSheets, assemble_project_sheets_from};
use crate::app::state::CaseFold;
use crate::app::state::document_kinds::{in_reverse_order, kinds_claiming};
use crate::persist::ContentHash;

/// The decision is the kinds' own: a name may be read as a sheet, or as a
/// board, exactly when that kind claims it.
#[test]
fn what_may_be_read_is_what_the_kind_claims() {
    let claims = |path: &Path, noun: &str| kinds_claiming(path).any(|kind| kind.noun() == noun);
    let check = || {
        for stem in ["a", "A.B"] {
            for extension in [
                "snxsch",
                "SNXSCH",
                "snxpcb",
                "SnxPcb",
                "snxsym",
                "snxblk",
                "standard_sch",
                "standard_pcb",
                "txt",
                "",
            ] {
                let name = format!("{stem}.{extension}");
                let path = Path::new(&name);
                let (sheet, board) = (may_read_as_sheet(path), may_read_as_board(path));
                assert_eq!(sheet.is_ok(), claims(path, "schematic"), "{name}");
                assert_eq!(board.is_ok(), claims(path, "PCB"), "{name}");
            }
        }
    };
    check();
    in_reverse_order(check);
}

fn write_sheet(path: &Path, children: &[&str]) {
    let text = SnxSchematic::new(sheet_with_net("R1", "N1", children))
        .write_string()
        .expect("encode");
    std::fs::write(path, text).expect("a sheet's file");
}

/// `top.snxsch`, which places `child`, the page `listed`, and the board
/// `board`, each a whole document on disk.
fn project(dir: &Path, listed: &str, child: &str, board: &str) -> Signex {
    write_sheet(&dir.join("top.snxsch"), &[child]);
    write_sheet(&dir.join(listed), &[]);
    write_sheet(&dir.join(child), &[]);
    let text = SnxPcb::new(
        signex_types::project::SetupProfile::Standard
            .pcb(2)
            .new_board(),
    )
    .write_string()
    .expect("encode");
    std::fs::write(dir.join(board), text).expect("a board's file");
    let mut app = app_workspace(&dir.to_string_lossy(), &["top.snxsch", listed]);
    app.document_state.projects[0].data.pcb_file = Some(board.to_owned());
    let project = &app.document_state.projects[0];
    signex_types::project::write_project(&project.path, &project.data).expect("the project file");
    app
}

fn files_of(dir: &Path, names: &[&str]) -> Vec<Vec<u8>> {
    let read = |name: &&str| std::fs::read(dir.join(name)).expect("a file");
    names.iter().map(read).collect()
}

/// The sheets read, and the ones that were not with the reason.
fn walked(app: &Signex, dir: &Path) -> (Vec<PathBuf>, Vec<(PathBuf, String)>) {
    let pages: Vec<PathBuf> = app.document_state.projects[0]
        .data
        .sheets
        .iter()
        .map(|sheet| dir.join(&sheet.filename))
        .collect();
    let set = assemble_project_sheets_from(
        &OpenSheets::new(),
        &pages,
        &dir.join("top.snxsch"),
        CaseFold::host_default(),
    );
    let mut read: Vec<PathBuf> = set.sheets.keys().cloned().collect();
    read.sort();
    let mut unread = set.unreadable;
    unread.sort();
    (read, unread)
}

#[test]
fn a_listed_and_a_placed_sheet_under_another_name_are_not_read_and_stay_as_they_are() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dir = dir.path();
    let names = ["page.txt", "child.standard_sch", "main.txt", "top.snxsch"];
    let mut app = project(dir, names[0], names[1], names[2]);
    crate::test_adapter::saves_to_disk(&mut app);
    let before = files_of(dir, &names);

    let (read, unread) = walked(&app, dir);

    assert_eq!(read, [dir.join("top.snxsch")]);
    let reason = |extension: &str| {
        format!(
            "is not read: its extension is .{extension}, and a sheet file has the extension \
             .snxsch"
        )
    };
    assert_eq!(
        unread,
        [
            (dir.join("child.standard_sch"), reason("standard_sch")),
            (dir.join("page.txt"), reason("txt")),
        ]
    );
    for name in &names[..2] {
        app.document_view.error_notice = None;
        assert!(!app.open_or_focus_sheet_path(dir.join(name)), "{name}");
        let card = app.document_view.error_notice.take().expect("a card");
        let said = card.detail_line_en_us();
        assert!(
            said.contains(name) && said.contains("is not read"),
            "{said}"
        );
    }
    assert!(app.document_state.tabs.is_empty());

    // A save of the project writes the project file alone, with each entry.
    let (id, path) = {
        let project = &app.document_state.projects[0];
        (project.id, project.path.clone())
    };
    let on_disk = std::fs::read(&path).expect("the project file");
    app.record_disk_baseline(&path, ContentHash::of(&on_disk));
    app.document_state.projects[0].data.description = Some("edited".into());
    app.document_state.mark_document_dirty(&path);
    let task = app.begin_project_save(id).expect("the save starts");
    settle_task(&mut app, task);

    let saved = parse_project(&path).expect("the project reads");
    assert_eq!(saved.description.as_deref(), Some("edited"));
    let listed: Vec<&str> = (saved.sheets.iter())
        .map(|sheet| sheet.filename.as_str())
        .collect();
    assert_eq!(listed, ["top.snxsch", "page.txt"]);
    assert_eq!(saved.pcb_file.as_deref(), Some("main.txt"));
    assert_eq!(files_of(dir, &names), before, "no other file is written");
}

#[test]
fn a_name_in_capital_letters_is_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dir = dir.path();
    let mut app = project(dir, "PAGE.SNXSCH", "CHILD.SnxSch", "MAIN.SNXPCB");

    let (read, unread) = walked(&app, dir);

    assert!(unread.is_empty(), "{unread:?}");
    let all = ["CHILD.SnxSch", "PAGE.SNXSCH", "top.snxsch"];
    assert_eq!(read, all.map(|name| dir.join(name)));
    assert!(app.open_or_focus_sheet_path(dir.join("PAGE.SNXSCH")));
}

/// A file that is not there is missing, whatever its name: the sheet can be
/// created from there.
#[test]
fn a_missing_sheet_under_another_name_stays_missing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dir = dir.path();
    write_sheet(&dir.join("top.snxsch"), &["gone.txt"]);

    let set = assemble_project_sheets_from(
        &OpenSheets::new(),
        &[],
        &dir.join("top.snxsch"),
        CaseFold::host_default(),
    );

    assert_eq!(set.absent, [dir.join("gone.txt")]);
    assert!(set.unreadable.is_empty(), "{:?}", set.unreadable);
}

/// An open sheet counts as it is held, also under a name that is not read.
#[test]
fn a_held_sheet_is_used_under_any_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dir = dir.path();
    write_sheet(&dir.join("top.snxsch"), &["child.txt"]);
    write_sheet(&dir.join("child.txt"), &[]);
    let mut open = OpenSheets::new();
    open.insert(dir.join("child.txt"), SchematicSheet::default());

    let set = assemble_project_sheets_from(
        &open,
        &[],
        &dir.join("top.snxsch"),
        CaseFold::host_default(),
    );

    assert!(set.unreadable.is_empty(), "{:?}", set.unreadable);
    assert!(set.sheets.contains_key(&dir.join("child.txt")));
}
