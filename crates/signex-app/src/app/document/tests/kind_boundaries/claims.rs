//! The file extensions each kind of document claims, and which kind reads a
//! file back by them.

use std::path::Path;

use crate::app::restore_job::RestoreKind;
use crate::app::state::document_kinds::{
    claimed_reader, document_kinds, in_reverse_order, kinds_claiming,
};

/// Every claimed extension, how many kinds claim it, and what its file is
/// read back as. A project's notebook and design report share theirs.
const CLAIMS: [(&str, usize, Option<RestoreKind>); 8] = [
    ("snxsch", 1, Some(RestoreKind::Schematic)),
    ("snxpcb", 1, Some(RestoreKind::Pcb)),
    ("snxsym", 1, Some(RestoreKind::Symbol)),
    ("snxfpt", 1, Some(RestoreKind::Footprint)),
    ("snxblk", 1, Some(RestoreKind::BlockDiagram)),
    ("snxprj", 1, None),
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
    for name in [
        "a.snxlib",
        "a.standard_sch",
        "a.standard_pcb",
        "a.standard_pro",
        "a.txt",
        "snxsch",
        "",
    ] {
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
}
