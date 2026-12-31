//! Which files Open takes, by the extension of their name.

use super::World;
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
fn open_takes_eleven_extensions_in_any_letter_case() {
    for extension in [
        "snxprj",
        "standard_pro",
        "snxsch",
        "standard_sch",
        "snxpcb",
        "standard_pcb",
        "snxsym",
        "snxfpt",
        "snxblk",
        "snxlib",
        "snxbom",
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
        ("new.TXT", "TXT"),
        ("snxsch", ""),
    ] {
        let want = format!("unsupported file type: .{extension}");
        assert_eq!(refused_as_unsupported(name), Some(want), "{name}");
    }
}

#[test]
fn open_takes_the_same_files_with_the_kinds_in_reverse_order() {
    in_reverse_order(open_takes_eleven_extensions_in_any_letter_case);
    in_reverse_order(open_refuses_any_other_file_by_the_extension_as_typed);
}
