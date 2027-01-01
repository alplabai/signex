//! Which files Open takes, by the extension of their name.

use super::{Doc, World};
use crate::app::TabKind;
use crate::app::state::document_kinds::in_reverse_order;

/// The refusal of Open for a file named `name` that it does not take.
fn refused_as_unsupported(name: &str) -> Option<String> {
    let mut world = World::new();
    let opened = world.app.open_document_path(world.dir.path().join(name));
    let reason = opened.err()?.to_string();
    reason
        .starts_with("unsupported file type")
        .then_some(reason)
}

/// Among them a library and a BOM snapshot, which the shell opens itself.
#[test]
fn open_takes_eight_extensions_in_any_letter_case() {
    for extension in [
        "snxprj", "snxsch", "snxpcb", "snxsym", "snxfpt", "snxblk", "snxlib", "snxbom",
    ] {
        for name in [
            format!("new.{extension}"),
            format!("NEW.{}", extension.to_uppercase()),
        ] {
            assert_eq!(refused_as_unsupported(&name), None, "{name}");
        }
    }
}

/// Among them an Export Job and a notebook, though kinds claim theirs.
#[test]
fn open_refuses_any_other_file_by_the_extension_as_typed() {
    for (name, extension) in [
        ("new.snxout", "snxout"),
        ("new.snxnbk", "snxnbk"),
        ("new.standard_pro", "standard_pro"),
        ("new.standard_sch", "standard_sch"),
        ("NEW.STANDARD_PCB", "STANDARD_PCB"),
        ("new.TXT", "TXT"),
        ("snxsch", ""),
    ] {
        let want = format!(
            "unsupported file type: .{extension}; Signex opens .snxprj, .snxsch, .snxpcb, \
             .snxsym, .snxfpt, .snxlib, .snxblk and .snxbom"
        );
        assert_eq!(refused_as_unsupported(name), Some(want), "{name}");
    }
}

/// Why the project tree does not open its row `name`; `None` when it does.
fn row_refusal(name: &str) -> Option<String> {
    let mut world = World::new();
    let opened = world.app.open_project_tree_document(&[0], name.to_string());
    opened.err().map(|error| error.to_string())
}

/// A double click in the project tree opens fewer kinds than Open does, each
/// by the names Open takes it by.
#[test]
fn a_project_tree_row_opens_five_kinds_by_its_name() {
    const TAKEN: [&str; 11] = [
        "new.snxsch",
        "new.snxpcb",
        "new.snxsym",
        "new.snxfpt",
        "new.snxblk",
        "NEW.SNXSCH",
        "NEW.SNXPCB",
        "NEW.SNXSYM",
        "NEW.SNXFPT",
        "NEW.SNXBLK",
        "NEW.SNXSCH  (missing)",
    ];
    const REFUSED: [&str; 10] = [
        "new.standard_sch",
        "NEW.STANDARD_SCH",
        "new.standard_pcb",
        "NEW.STANDARD_PCB",
        "new.snxprj",
        "new.standard_pro",
        "new.snxout",
        "new.snxnbk",
        "new.txt",
        "snxsch",
    ];
    for name in TAKEN {
        assert_eq!(row_refusal(name), None, "{name}");
    }
    for name in REFUSED {
        let want = format!("unsupported project tree document: {name}");
        assert_eq!(row_refusal(name), Some(want));
    }
}

/// A name of a sheet, a board, a symbol, a footprint or a diagram that Open
/// takes, the tree takes too, and the other way round.
#[test]
fn a_project_tree_row_opens_exactly_the_documents_open_takes() {
    for extension in [
        "snxsch",
        "standard_sch",
        "snxpcb",
        "standard_pcb",
        "snxsym",
        "standard_sym",
        "snxfpt",
        "standard_mod",
        "snxblk",
    ] {
        for name in [
            format!("new.{extension}"),
            format!("New.{}", extension.to_uppercase()),
        ] {
            let by_open = refused_as_unsupported(&name).is_none();
            assert_eq!(row_refusal(&name).is_none(), by_open, "{name}");
        }
    }
}

/// The tab of a sheet or board parked with unsaved edits comes back behind
/// the tab in front, and nothing is read.
#[test]
fn an_open_behind_shows_a_parked_sheet_or_board_and_keeps_the_front_tab() {
    for doc in [Doc::Sheet, Doc::Board] {
        let mut world = World::new();
        let path = world.path(doc);
        let idx = world.tab_of(doc);
        let _ = world.app.close_tab_parking_dirty(idx);
        assert!(!world.app.has_tab_for(&path), "{doc:?}: closed");
        let docs = &mut world.app.document_state;
        docs.active_tab = (docs.tabs.iter())
            .position(|tab| matches!(tab.kind, TabKind::Project(_)))
            .expect("the project tab");
        let front = docs.active_tab;

        let opened = world.app.open_document_behind(path.clone(), true);
        assert!(opened.is_ok(), "{doc:?}");
        let docs = &world.app.document_state;
        assert_eq!(docs.active_tab, front, "{doc:?}");
        assert_eq!(docs.tabs[world.tab_of(doc)].path, path, "{doc:?}");
        assert!(!docs.pending_opens.contains(&path), "{doc:?}: read");
        assert!(world.holds(doc, &path), "{doc:?}");
        assert!(docs.is_document_dirty(&path), "{doc:?}");
    }
}

#[test]
fn open_takes_the_same_files_with_the_kinds_in_reverse_order() {
    in_reverse_order(open_takes_eight_extensions_in_any_letter_case);
    in_reverse_order(open_refuses_any_other_file_by_the_extension_as_typed);
    in_reverse_order(a_project_tree_row_opens_five_kinds_by_its_name);
    in_reverse_order(a_project_tree_row_opens_exactly_the_documents_open_takes);
    in_reverse_order(an_open_behind_shows_a_parked_sheet_or_board_and_keeps_the_front_tab);
}
