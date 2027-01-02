//! Which new board a project may get, and which name its new sheet may have.
//! The project `/w/foo` lists `top.snxsch` and names no board.

use std::path::{Path, PathBuf};

use super::{
    SecondBoard, SheetNameRefusal, name_new_sheet, named_board_path, new_board_path,
    strip_sheet_extension,
};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::DocumentState;

const DIR: &str = "/w/foo";

fn docs() -> DocumentState {
    app_workspace(DIR, &["top.snxsch"]).document_state
}

fn plan(docs: &DocumentState, asked: Option<&Path>, opening: &[&Path]) -> Result<(), SecondBoard> {
    docs.plan_new_board(&docs.projects[0], asked, &|path| opening.contains(&path))
}

#[test]
fn a_project_that_names_a_board_gets_no_other() {
    let mut docs = docs();
    let main = Path::new(DIR).join("main.snxpcb");
    let other = Path::new(DIR).join("other.snxpcb");
    assert_eq!(plan(&docs, Some(&other), &[]), Ok(()));

    docs.projects[0].data.pcb_file = Some("main.snxpcb".into());
    let named = Err(SecondBoard::Named(main.clone()));
    assert_eq!(plan(&docs, Some(&other), &[]), named);
    // Said before the named board is found open.
    assert_eq!(plan(&docs, Some(&other), &[&main]), named);
    // The one it names may be made when its file is gone.
    assert_eq!(plan(&docs, Some(&main), &[]), Ok(()));
    assert_eq!(plan(&docs, None, &[]), Ok(()));
}

/// The board asked about is the named one, else the one asked for, else the
/// one named after the project.
#[test]
fn a_board_that_is_open_or_opening_is_not_made_again() {
    let mut docs = docs();
    let own = new_board_path(&docs.projects[0].path);
    let asked = Path::new(DIR).join("asked.snxpcb");
    let open = |held: &PathBuf, is_named| {
        let held = held.clone();
        Err(SecondBoard::Open { held, is_named })
    };
    assert_eq!(plan(&docs, None, &[&own]), open(&own, false));
    assert_eq!(plan(&docs, Some(&asked), &[&own]), Ok(()));
    assert_eq!(plan(&docs, Some(&asked), &[&asked]), open(&asked, false));

    docs.projects[0].data.pcb_file = Some("main.snxpcb".into());
    let main = Path::new(DIR).join("main.snxpcb");
    docs.pending_opens.insert(main.clone());
    assert_eq!(plan(&docs, None, &[]), open(&main, true));
}

#[test]
fn a_board_name_gets_its_extension_once() {
    let dir = Path::new(DIR);
    for (name, file) in [
        ("Main", "Main.snxpcb"),
        (" Main.SNXPCB ", "Main.SNXPCB"),
        ("Main.v2", "Main.v2.snxpcb"),
    ] {
        assert_eq!(named_board_path(dir, name), Ok(dir.join(file)), "{name}");
    }
    for bad in ["", "../away", "con", "main."] {
        assert!(named_board_path(dir, bad).is_err(), "{bad}");
    }
}

#[test]
fn a_new_sheet_takes_a_name_the_project_does_not_list() {
    let docs = docs();
    let project = &docs.projects[0];
    for (name, file) in [
        ("Power", "Power.snxsch"),
        (" Power.SNXSCH ", "Power.snxsch"),
        ("Power.v2", "Power.v2.snxsch"),
    ] {
        let sheet = Path::new(DIR).join(file);
        assert_eq!(name_new_sheet(project, name), Ok(sheet), "{name}");
    }
    let listed = Err(SheetNameRefusal::Listed("TOP.snxsch".into()));
    assert_eq!(name_new_sheet(project, "TOP"), listed);
}

/// Another kind's extension is said before what else is wrong with the name.
#[test]
fn a_name_that_cannot_be_a_sheets_is_refused() {
    let docs = docs();
    let project = &docs.projects[0];
    for bad in ["", "a/b", "nul.snxsch", "power."] {
        let refused = Err(SheetNameRefusal::Unusable);
        assert_eq!(name_new_sheet(project, bad), refused, "{bad}");
    }
    for other in ["main.snxpcb", "a:b.snxpcb"] {
        let refused = name_new_sheet(project, other);
        assert!(
            matches!(&refused, Err(SheetNameRefusal::OtherKind(why)) if why.contains(".snxpcb")),
            "{refused:?}"
        );
    }
}

#[test]
fn the_extension_is_stripped_in_any_case() {
    assert_eq!(strip_sheet_extension("Power.SNXSCH"), "Power");
    assert_eq!(strip_sheet_extension("Power.snxsch"), "Power");
    assert_eq!(strip_sheet_extension("Power"), "Power");
}
