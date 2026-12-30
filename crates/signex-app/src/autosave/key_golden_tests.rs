//! The recovery file name of every key form, per host family (ADR-0006,
//! "Host facts"). The names are literals from a separate FNV-1a calculation,
//! never from this code: a copy an earlier build filed under one of them is
//! found only while the names stay as they are.

use std::path::{Path, PathBuf};

use super::keys::{KeyForm, all_keys, key_for};

/// The forms in the order each golden row lists their names.
const FORMS: [KeyForm; 6] = [
    KeyForm::Keyed(false),
    KeyForm::Keyed(true),
    KeyForm::AsGiven,
    KeyForm::Raw,
    KeyForm::FoldedAsGiven,
    KeyForm::FoldedRaw,
];

type Row = (&'static str, [&'static str; 6]);

const DOT_SEGMENTS: &str = "/w/Power/../Sub/Main Board.snxsch";
/// A decomposed accent and a word ending in a capital sigma.
const LETTERS: &str = "/w/Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch";

#[cfg(not(windows))]
const GOLDEN: &[Row] = &[
    (
        DOT_SEGMENTS,
        [
            "Main Board.snxsch-8852f6d86e138f3f.recovery",
            "main board.snxsch-21b1dd6cfd64431f.recovery",
            "Main Board.snxsch-8852f6d86e138f3f.recovery",
            "Main Board.snxsch-76807862972a57de.recovery",
            "main board.snxsch-21b1dd6cfd64431f.recovery",
            "main board.snxsch-21b1dd6cfd64431f.recovery",
        ],
    ),
    #[cfg(not(target_os = "macos"))]
    (
        LETTERS,
        [
            "Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch-6da91948470a4b3f.recovery",
            "cafe\u{301}_\u{3bf}\u{3b4}\u{3bf}\u{3c3}.snxsch-a84f14bfa7cee784.recovery",
            "Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch-6da91948470a4b3f.recovery",
            "Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch-6da91948470a4b3f.recovery",
            "cafe\u{301}_\u{3bf}\u{3b4}\u{3bf}\u{3c3}.snxsch-a84f14bfa7cee784.recovery",
            "cafe\u{301}_\u{3bf}\u{3b4}\u{3bf}\u{3c3}.snxsch-a84f14bfa7cee784.recovery",
        ],
    ),
    // APFS reads a decomposed and a composed accent as one name.
    #[cfg(target_os = "macos")]
    (
        LETTERS,
        [
            "Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch-6da91948470a4b3f.recovery",
            "caf\u{e9}_\u{3bf}\u{3b4}\u{3bf}\u{3c3}.snxsch-0211fca1bff1e80c.recovery",
            "Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch-6da91948470a4b3f.recovery",
            "Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch-6da91948470a4b3f.recovery",
            "caf\u{e9}_\u{3bf}\u{3b4}\u{3bf}\u{3c3}.snxsch-0211fca1bff1e80c.recovery",
            "caf\u{e9}_\u{3bf}\u{3b4}\u{3bf}\u{3c3}.snxsch-0211fca1bff1e80c.recovery",
        ],
    ),
    (
        "/w/a\\B.snxsch",
        [
            "a\\B.snxsch-8b95407bd4145a0e.recovery",
            "a\\b.snxsch-c5994e3ec998ccae.recovery",
            "a\\B.snxsch-8b95407bd4145a0e.recovery",
            "a\\B.snxsch-8b95407bd4145a0e.recovery",
            "a\\b.snxsch-c5994e3ec998ccae.recovery",
            "a\\b.snxsch-c5994e3ec998ccae.recovery",
        ],
    ),
    (
        "/",
        [
            "document-af63a24c860189fe.recovery",
            "document-af63a24c860189fe.recovery",
            "document-af63a24c860189fe.recovery",
            "document-af63a24c860189fe.recovery",
            "document-af63a24c860189fe.recovery",
            "document-af63a24c860189fe.recovery",
        ],
    ),
];

#[cfg(windows)]
const GOLDEN: &[Row] = &[
    (
        DOT_SEGMENTS,
        [
            "Main Board.snxsch-8852f6d86e138f3f.recovery",
            "main board.snxsch-21b1dd6cfd64431f.recovery",
            "Main Board.snxsch-b02bfec7f8634f54.recovery",
            "Main Board.snxsch-76807862972a57de.recovery",
            "main board.snxsch-4c12df14553d5934.recovery",
            "main board.snxsch-21b1dd6cfd64431f.recovery",
        ],
    ),
    (
        LETTERS,
        [
            "Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch-6da91948470a4b3f.recovery",
            "cafe\u{301}_\u{3bf}\u{3b4}\u{3bf}\u{3c3}.snxsch-a84f14bfa7cee784.recovery",
            "Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch-0c4631010dccb643.recovery",
            "Cafe\u{301}_\u{39f}\u{394}\u{39f}\u{3a3}.snxsch-6da91948470a4b3f.recovery",
            "cafe\u{301}_\u{3bf}\u{3b4}\u{3bf}\u{3c3}.snxsch-eed2e057c5d61cf8.recovery",
            "cafe\u{301}_\u{3bf}\u{3b4}\u{3bf}\u{3c3}.snxsch-a84f14bfa7cee784.recovery",
        ],
    ),
    (
        "C:\\Work\\..\\Lib\\U1.snxsym",
        [
            "U1.snxsym-9df99f4a5ee06a7d.recovery",
            "u1.snxsym-67b91249a674f61d.recovery",
            "U1.snxsym-26eea20c6772cd21.recovery",
            "U1.snxsym-e07705825480d626.recovery",
            "u1.snxsym-3e18e4ce526bf1c1.recovery",
            "u1.snxsym-67b91249a674f61d.recovery",
        ],
    ),
    (
        "/",
        [
            "document-af63a24c860189fe.recovery",
            "document-af63a24c860189fe.recovery",
            "document-af64114c8602469b.recovery",
            "document-af63a24c860189fe.recovery",
            "document-af64114c8602469b.recovery",
            "document-af63a24c860189fe.recovery",
        ],
    ),
];

#[test]
fn every_key_form_keeps_its_file_name() {
    for (document, names) in GOLDEN {
        for (form, name) in FORMS.into_iter().zip(names) {
            assert_eq!(
                key_for(Path::new("r"), Path::new(document), form),
                Path::new("r").join(name),
                "{document} as {form:?}"
            );
        }
    }
}

/// The lookup order decides which copy is adopted first: the current rule,
/// the other rule, then the older builds' forms, each name once.
#[test]
fn the_names_are_looked_up_in_a_fixed_order_without_repeats() {
    for (document, names) in GOLDEN {
        for (ignores_case, order) in [(false, [0, 1, 2, 3, 4, 5]), (true, [1, 0, 2, 3, 4, 5])] {
            let mut expected: Vec<PathBuf> = Vec::new();
            for index in order {
                let path = Path::new("r").join(names[index]);
                if !expected.contains(&path) {
                    expected.push(path);
                }
            }
            let listed: Vec<PathBuf> = all_keys(Path::new("r"), Path::new(document), ignores_case)
                .into_iter()
                .map(|(_, path)| path)
                .collect();
            assert_eq!(listed, expected, "{document}");
        }
    }
}

/// A name that is not UTF-8 is hashed by its replacement text, as every
/// earlier build did.
#[cfg(unix)]
#[test]
fn a_name_that_is_not_utf8_is_hashed_by_its_replacement_text() {
    use std::os::unix::ffi::OsStrExt;
    let document = Path::new(std::ffi::OsStr::from_bytes(b"/w/\xff.snxsch"));
    for form in FORMS {
        assert_eq!(
            key_for(Path::new("r"), document, form),
            Path::new("r/\u{fffd}.snxsch-7ccfb55993a8340a.recovery"),
            "{form:?}"
        );
    }
}
