//! The file extensions each kind of document claims, and which kind reads a
//! file back by them.

use std::path::{Path, PathBuf};

use crate::app::Signex;
use crate::app::restore_job::RestoreKind;
use crate::app::state::document_kinds::{
    claimed_reader, document_kinds, in_reverse_order, kinds_claiming,
};

/// Every claimed extension, how many kinds claim it, and what its file is
/// read back as. A project's notebook and design report share theirs.
const CLAIMS: [(&str, usize, Option<RestoreKind>); 11] = [
    ("snxsch", 1, Some(RestoreKind::Schematic)),
    ("standard_sch", 1, Some(RestoreKind::Schematic)),
    ("snxpcb", 1, Some(RestoreKind::Pcb)),
    ("standard_pcb", 1, Some(RestoreKind::Pcb)),
    ("snxsym", 1, Some(RestoreKind::Symbol)),
    ("snxfpt", 1, Some(RestoreKind::Footprint)),
    ("snxblk", 1, Some(RestoreKind::BlockDiagram)),
    ("snxprj", 1, None),
    ("standard_pro", 1, None),
    ("snxout", 1, None),
    ("snxnbk", 2, None),
];

#[test]
fn a_file_is_read_by_the_kind_that_claims_its_extension() {
    for (extension, claiming, read_as) in CLAIMS {
        for name in [
            format!("a.{extension}"),
            format!("A.{}", extension.to_uppercase()),
        ] {
            let path = Path::new(&name);
            assert_eq!(kinds_claiming(path).count(), claiming, "{name}");
            let reader = claimed_reader(path).map(|reader| reader.reads());
            assert_eq!(reader, read_as, "{name}");
        }
    }
    for name in ["a.snxlib", "a.standard_sym", "a.txt", "snxsch", ""] {
        assert_eq!(kinds_claiming(Path::new(name)).count(), 0, "{name}");
    }
}

/// Two readers of one extension would let the order of the kinds pick.
#[test]
fn every_claimed_extension_is_listed_and_has_at_most_one_reader() {
    for kind in document_kinds() {
        for extension in kind.file_extensions() {
            let listed = CLAIMS.iter().any(|(known, ..)| known == extension);
            assert!(listed, "{extension}");
            let name = format!("a.{extension}");
            let readers = kinds_claiming(Path::new(&name))
                .filter(|claiming| claiming.file_reader().is_some())
                .count();
            assert!(readers <= 1, "{extension}");
        }
    }
}

/// A sheet's and a project's file. Not under their `.standard_*` extensions:
/// whether those should count is a decision of the maintainers.
#[test]
fn an_edit_of_a_sheet_or_project_file_outdates_the_erc_results() {
    const OUTDATE: [&str; 2] = ["snxsch", "snxprj"];
    let (mut app, _boot) = Signex::new();
    let docs = &mut app.document_state;
    for (extension, ..) in CLAIMS {
        for extension in [extension.to_string(), extension.to_uppercase()] {
            let path = PathBuf::from(format!("/erc/a.{extension}"));
            let is_counted = OUTDATE.contains(&extension.to_lowercase().as_str());
            let before = docs.sheet_edit_epoch;
            docs.mark_document_dirty(&path);
            assert_eq!(docs.sheet_edit_epoch != before, is_counted, "{extension}");

            let before = docs.sheet_edit_epoch;
            docs.mark_document_dirty_display_only(&path);
            assert_eq!(docs.sheet_edit_epoch, before, "{extension}: its look");
        }
    }

    // An edit from a sheet's own history.
    for (name, is_counted) in [("open.snxsch", true), ("open.standard_sch", false)] {
        let path = PathBuf::from("/erc").join(name);
        let engine = signex_engine::Engine::new(Default::default()).unwrap();
        docs.insert_engine(path.clone(), engine);
        let before = docs.sheet_edit_epoch;
        docs.mark_history_edit_dirty(&path);
        assert_eq!(docs.sheet_edit_epoch != before, is_counted, "{name}");
    }
}

/// A kind claims a format token exactly when it claims an extension, the
/// token is named after that extension, and only kinds that share their
/// extensions share a token.
#[test]
fn every_kind_with_a_file_claims_the_format_token_named_after_it() {
    let mut claimed: Vec<(&str, &[&str])> = Vec::new();
    for kind in document_kinds() {
        let extensions = kind.file_extensions();
        let Some(format) = kind.format() else {
            assert!(extensions.is_empty(), "{extensions:?} has no format");
            continue;
        };
        let (token, _version) = format.current.split_once('/').expect("a format token");
        assert!(extensions.contains(&token), "{token}: {extensions:?}");
        let shared = claimed.iter().filter(|(taken, _)| *taken == token);
        for (_, by) in shared {
            assert_eq!(*by, extensions, "{token} is claimed twice");
        }
        claimed.push((token, extensions));
    }
}

/// ADR-0006: "a test permutes the order of the kinds".
#[test]
fn the_claims_answer_the_same_with_the_kinds_in_reverse_order() {
    in_reverse_order(a_file_is_read_by_the_kind_that_claims_its_extension);
    in_reverse_order(an_edit_of_a_sheet_or_project_file_outdates_the_erc_results);
}
