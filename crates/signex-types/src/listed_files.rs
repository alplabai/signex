//! Which files are read as the sheets and the board of a project.
//!
//! A project names its sheets and its board by file name, and a sheet symbol
//! names a sheet the same way. Such a file is read only when its name carries
//! an extension its kind of document claims, in any letter case; any other one
//! stays as it is, and the caller says the reason.
//!
//! The document kinds of the app take their extensions from here, so this is
//! the one place that lists them. It is in this crate because the headless
//! checks and outputs read projects without the app.

use std::ffi::OsStr;
use std::path::Path;

/// The extensions of a sheet file, without the dot.
pub const SHEET_FILE_EXTENSIONS: &[&str] = &[crate::reuse::SHEET_EXTENSION];

/// The extensions of a board file, without the dot.
pub const BOARD_FILE_EXTENSIONS: &[&str] = &["snxpcb"];

/// May the file at `path` be read as a sheet? Judged by its name alone; the
/// reason follows the file's name in a message and is English, as the command
/// line and the dialogs share it.
pub fn may_read_as_sheet(path: &Path) -> Result<(), String> {
    may_read_as(path, "sheet", SHEET_FILE_EXTENSIONS)
}

/// [`may_read_as_sheet`] for a board.
pub fn may_read_as_board(path: &Path) -> Result<(), String> {
    may_read_as(path, "board", BOARD_FILE_EXTENSIONS)
}

fn may_read_as(path: &Path, noun: &str, claimed: &[&str]) -> Result<(), String> {
    let extension = path.extension().filter(|found| !found.is_empty());
    let is_claimed = |found: &OsStr| claimed.iter().any(|one| found.eq_ignore_ascii_case(one));
    if extension.is_some_and(is_claimed) {
        return Ok(());
    }
    let found = extension.map_or_else(
        || "it has no extension".to_owned(),
        |found| format!("its extension is .{}", found.to_string_lossy()),
    );
    Err(format!(
        "is not read: {found}, and a {noun} file has the extension .{}",
        claimed.join(" or .")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_claimed_extension_is_read_in_any_letter_case() {
        for name in ["a.snxsch", "A.SNXSCH", "sub/a.SnxSch", "a.txt.snxsch"] {
            assert_eq!(may_read_as_sheet(Path::new(name)), Ok(()), "{name}");
        }
        for name in ["a.snxpcb", "A.SNXPCB", "sub/a.SnxPcb"] {
            assert_eq!(may_read_as_board(Path::new(name)), Ok(()), "{name}");
        }
    }

    #[test]
    fn any_other_name_is_refused_with_both_extensions() {
        assert_eq!(
            may_read_as_sheet(Path::new("sub/Flow.TXT")),
            Err(
                "is not read: its extension is .TXT, and a sheet file has the extension .snxsch"
                    .to_owned()
            )
        );
        assert_eq!(
            may_read_as_board(Path::new("main.standard_pcb")),
            Err(
                "is not read: its extension is .standard_pcb, and a board file has the \
                 extension .snxpcb"
                    .to_owned()
            )
        );
        for name in ["flow", ".snxsch", "flow."] {
            assert_eq!(
                may_read_as_sheet(Path::new(name)),
                Err(
                    "is not read: it has no extension, and a sheet file has the extension .snxsch"
                        .to_owned()
                ),
                "{name}"
            );
        }
    }

    #[test]
    fn a_sheet_and_a_board_do_not_stand_in_for_each_other() {
        assert!(may_read_as_sheet(Path::new("main.snxpcb")).is_err());
        assert!(may_read_as_board(Path::new("main.snxsch")).is_err());
    }
}
