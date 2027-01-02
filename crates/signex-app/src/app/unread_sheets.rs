//! Which sheets of an assembled project were not read, so their contents are
//! unknown: the one answer for the contents-table refresh (#2742) and Smart
//! Paste (#2744). A file that exists but could not be read, a missing file a
//! sheet symbol still places, and a reference the walk refused all count. A
//! missing declared page no symbol places is not part of the design.
//!
//! A command's `unread_sheets` answer (#4122) is [`unread_sheets_with_reasons`]:
//! the same sheets, plus every declared page that could not be read, missing
//! ones too, each with why. A command was asked about the project, so a page
//! the project declares and that is not there is part of what it could not read.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_types::schematic::{SchDrawing, TableSource};

use crate::app::core::unreadable_cause::UnreadableCause;
use crate::app::document_ids::NotReadable;
use crate::app::project_sheets::{
    ChildReferenceRefusal, OpenSheets, ProjectSheetSet, lexically_normalize,
    resolve_child_reference_quiet,
};
use crate::app::state::scope::{CaseFold, path_key_with};
use crate::headless::MAX_FILE_BYTES;

/// Why a sheet of a project was not read, as a command answer names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnreadReason {
    /// Nothing is on disk where the sheet should be.
    Missing,
    /// A sheet symbol's reference leaves its sheet's folder.
    OutsideProject,
    /// The read's guard did not allow it: in a headless or confined run, a
    /// file outside the project folder, not a regular file, or too large.
    Refused,
    /// Refused for its size, `bytes`, over [`MAX_FILE_BYTES`].
    OverLimit { bytes: u64 },
    /// Larger than a read takes.
    TooLarge,
    /// A folder, device or FIFO where the sheet should be.
    NotAFile,
    /// The system refused the read.
    ReadFailed,
    /// Written by a newer Signex.
    NewerFormat,
    /// The text is not a sheet this build reads, or the file has no sheet's
    /// name.
    NotASheet,
    /// The symbols of the sheet are neither in the open project nor in the
    /// project file the sheet names.
    SymbolBodiesMissing,
}

impl UnreadReason {
    /// The word a command answer carries.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::OutsideProject => "outside_project",
            Self::Refused | Self::OverLimit { .. } => "refused",
            Self::TooLarge => "too_large",
            Self::NotAFile => "not_a_file",
            Self::ReadFailed => "read_failed",
            Self::NewerFormat => "newer_format",
            Self::NotASheet => "not_a_sheet",
            Self::SymbolBodiesMissing => "symbol_bodies_missing",
        }
    }

    /// [`Self::as_str`] for a message, with the size and the limit of a file
    /// refused for its size.
    pub(crate) fn in_words(self) -> String {
        match self {
            Self::OverLimit { bytes } => format!(
                "{}: {bytes} bytes, the limit is {MAX_FILE_BYTES} bytes",
                self.as_str()
            ),
            _ => self.as_str().to_string(),
        }
    }

    /// The reason for a sheet the reader gave `cause` for.
    pub(crate) fn of_cause(cause: Option<UnreadableCause>) -> Self {
        match cause {
            Some(UnreadableCause::NotARegularFile) => Self::NotAFile,
            Some(UnreadableCause::TooLarge) => Self::TooLarge,
            Some(UnreadableCause::NewerFormat) => Self::NewerFormat,
            Some(UnreadableCause::NotASheet) => Self::NotASheet,
            Some(UnreadableCause::Refused) => Self::Refused,
            Some(UnreadableCause::ReadFailed) | None => Self::ReadFailed,
        }
    }

    /// The reason for a file found at a path that may not be read. Only one
    /// that is not there is `missing`.
    pub(crate) fn of_refusal(why: &NotReadable) -> Self {
        match why {
            NotReadable::NotThere(_) => Self::Missing,
            NotReadable::NoFolder(_) => Self::ReadFailed,
            NotReadable::Outside(_) | NotReadable::NotAFile(_) => Self::Refused,
            NotReadable::TooLarge { bytes, .. } => Self::OverLimit { bytes: *bytes },
        }
    }

    /// `{"path", "reason"}`, and `size` and `limit` in bytes for a file
    /// refused for its size.
    fn to_json(self, path: &Path) -> Value {
        let mut json = json!({ "path": path.display().to_string(), "reason": self.as_str() });
        if let Self::OverLimit { bytes } = self {
            json["size"] = json!(bytes);
            json["limit"] = json!(MAX_FILE_BYTES);
        }
        json
    }
}

/// One sheet a command could not read, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnreadSheet {
    pub(crate) path: PathBuf,
    pub(crate) reason: UnreadReason,
}

impl UnreadSheet {
    /// `{"path", "reason"}`, and `size` and `limit` in bytes for a file
    /// refused for its size.
    pub(crate) fn to_json(&self) -> Value {
        self.reason.to_json(&self.path)
    }
}

/// The sheets of `set` a command answer lists as not read: every sheet
/// [`unread_sheets`] lists, and each of `declared` (the project's pages and
/// root) that is missing on disk, each once with why, sorted by path.
pub(crate) fn unread_sheets_with_reasons(
    set: &ProjectSheetSet,
    declared: &[PathBuf],
) -> Vec<UnreadSheet> {
    let key = |path: &Path| path_key_with(path, set.fold);
    let absent: HashSet<String> = set.absent.iter().map(|path| key(path)).collect();
    let mut out: Vec<UnreadSheet> = unread_sheets(set)
        .into_iter()
        .map(|path| {
            let reason = if set.unreadable.iter().any(|(p, _)| *p == path) {
                UnreadReason::of_cause(set.unreadable_causes.get(&path).copied())
            } else if absent.contains(&key(&path)) {
                UnreadReason::Missing
            } else {
                UnreadReason::OutsideProject
            };
            UnreadSheet { path, reason }
        })
        .collect();
    for page in declared {
        let listed = out.iter().any(|sheet| key(&sheet.path) == key(page));
        if !listed && absent.contains(&key(page)) {
            out.push(UnreadSheet {
                path: page.clone(),
                reason: UnreadReason::Missing,
            });
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// The sheets of `set` that were not read, sorted, each once.
pub(crate) fn unread_sheets(set: &ProjectSheetSet) -> Vec<PathBuf> {
    let absent: HashSet<String> = set
        .absent
        .iter()
        .map(|path| path_key_with(path, set.fold))
        .collect();
    let mut out: Vec<PathBuf> = set.unreadable.iter().map(|(p, _)| p.clone()).collect();
    out.extend(
        set.refused
            .iter()
            .map(|child| joined(parent_of(&child.parent), &child.reference)),
    );
    for (path, sheet) in &set.sheets {
        let dir = parent_of(path);
        for child in &sheet.child_sheets {
            match resolve_child_reference_quiet(dir, &child.filename) {
                Ok(file) if absent.contains(&path_key_with(&file, set.fold)) => out.push(file),
                Ok(_) | Err(ChildReferenceRefusal::Empty) => {}
                Err(ChildReferenceRefusal::Escapes { resolved, .. }) => out.push(resolved),
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Whether a stored contents link is a file name with no folder.
pub(crate) fn is_bare_link(link: &str) -> bool {
    !link.contains(['/', '\\'])
}

/// The bare contents-table links of the `open` sheets with no file in their
/// table's folder, resolved from it, sorted, each once. Reads the disk, so
/// only the compile job calls it. A check that fails for any reason but "not
/// found" leaves the file out: it may be there, so its row stays (#2742).
pub(crate) fn bare_links_missing_on_disk(open: &OpenSheets, fold: CaseFold) -> Vec<PathBuf> {
    let open_keys: HashSet<String> = open.keys().map(|p| path_key_with(p, fold)).collect();
    let mut out = Vec::new();
    for (path, sheet) in open {
        let dir = parent_of(path);
        let tables = sheet.drawings.iter().filter_map(|drawing| match drawing {
            SchDrawing::Table(t) if matches!(t.source, TableSource::ProjectSheets { .. }) => {
                Some(t)
            }
            _ => None,
        });
        for link in tables.flat_map(|t| &t.links) {
            if link.is_empty() || !is_bare_link(link) {
                continue;
            }
            let file = lexically_normalize(&dir.join(link));
            if !open_keys.contains(&path_key_with(&file, fold)) && is_confirmed_missing(&file) {
                out.push(file);
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

fn is_confirmed_missing(file: &Path) -> bool {
    matches!(
        std::fs::symlink_metadata(file),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound
    )
}

fn parent_of(path: &Path) -> &Path {
    path.parent().unwrap_or_else(|| Path::new(""))
}

fn joined(dir: &Path, reference: &str) -> PathBuf {
    lexically_normalize(&dir.join(reference.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::handlers::menu::export::tests::sheet_with_net;
    use crate::app::project_sheets::RefusedChild;

    fn set_with_child(reference: &str) -> ProjectSheetSet {
        let mut set = ProjectSheetSet::empty();
        set.sheets.insert(
            PathBuf::from("/p/top.snxsch"),
            sheet_with_net("R1", "N", &[reference]),
        );
        set
    }

    /// An open sheet in `dir` with a contents table linking to `links`.
    fn open_with_links(dir: &Path, links: &[&str]) -> OpenSheets {
        use signex_types::schematic::{Point, SchTable, SchematicSheet};
        let mut table = SchTable::new_typed(uuid::Uuid::from_u128(1), Point::new(0.0, 0.0));
        table.source = TableSource::ProjectSheets { per_channel: true };
        table.links = links.iter().map(|link| (*link).to_string()).collect();
        let mut sheet = SchematicSheet::default();
        sheet.drawings.push(SchDrawing::Table(table));
        OpenSheets::from([(dir.join("contents.snxsch"), sheet)])
    }

    #[test]
    fn only_a_bare_link_with_no_file_beside_the_table_is_missing() {
        let dir = tempfile::tempdir().expect("dir");
        std::fs::write(dir.path().join("here.snxsch"), "x").expect("seed");
        let open = open_with_links(
            dir.path(),
            &["here.snxsch", "gone.snxsch", "power/gone.snxsch", ""],
        );

        let missing = bare_links_missing_on_disk(&open, CaseFold::default());

        assert_eq!(missing, [dir.path().join("gone.snxsch")]);
    }

    #[test]
    fn an_open_sheet_not_yet_on_disk_is_not_missing() {
        let dir = tempfile::tempdir().expect("dir");
        let mut open = open_with_links(dir.path(), &["new.snxsch"]);
        open.insert(dir.path().join("new.snxsch"), Default::default());

        assert!(bare_links_missing_on_disk(&open, CaseFold::default()).is_empty());
    }

    /// A NUL in the name makes the check itself fail, not "not found".
    #[test]
    fn a_failed_disk_check_counts_as_present() {
        let dir = tempfile::tempdir().expect("dir");
        let open = open_with_links(dir.path(), &["bad\0name.snxsch"]);

        assert!(bare_links_missing_on_disk(&open, CaseFold::default()).is_empty());
    }

    #[test]
    fn a_missing_file_a_symbol_places_is_unread() {
        let mut set = set_with_child("gone.snxsch");
        set.absent.push(PathBuf::from("/p/gone.snxsch"));
        assert_eq!(unread_sheets(&set), [PathBuf::from("/p/gone.snxsch")]);
    }

    #[test]
    fn a_missing_page_no_symbol_places_is_not_unread() {
        let mut set = set_with_child("here.snxsch");
        set.absent.push(PathBuf::from("/p/page.snxsch"));
        assert!(unread_sheets(&set).is_empty());
    }

    #[test]
    fn a_refused_reference_is_unread_once() {
        let mut set = set_with_child("../power.snxsch");
        set.refused.push(RefusedChild {
            parent: PathBuf::from("/p/top.snxsch"),
            reference: "../power.snxsch".to_string(),
        });
        assert_eq!(unread_sheets(&set), [PathBuf::from("/power.snxsch")]);
    }

    #[test]
    fn a_failed_path_check_is_unread_without_a_recorded_refusal() {
        let set = set_with_child("../power.snxsch");
        assert_eq!(unread_sheets(&set), [PathBuf::from("/power.snxsch")]);
    }

    #[test]
    fn a_sheet_symbol_with_no_file_names_nothing() {
        let set = set_with_child("   ");
        assert!(unread_sheets(&set).is_empty());
    }

    fn reasons(set: &ProjectSheetSet, declared: &[&str]) -> Vec<(PathBuf, &'static str)> {
        let declared: Vec<PathBuf> = declared.iter().map(PathBuf::from).collect();
        unread_sheets_with_reasons(set, &declared)
            .into_iter()
            .map(|sheet| (sheet.path, sheet.reason.as_str()))
            .collect()
    }

    /// #4122: a declared page missing on disk that no symbol places is
    /// unread for a command, though not for the design.
    #[test]
    fn a_missing_declared_page_is_unread_for_a_command() {
        let mut set = set_with_child("here.snxsch");
        set.absent.push(PathBuf::from("/p/page.snxsch"));
        assert!(unread_sheets(&set).is_empty(), "the design rule is kept");
        assert_eq!(
            reasons(&set, &["/p/top.snxsch", "/p/page.snxsch"]),
            [(PathBuf::from("/p/page.snxsch"), "missing")]
        );
    }

    /// #4122: each sheet is listed once, with the cause the reader gave.
    #[test]
    fn each_unread_sheet_says_why_once() {
        let mut set = set_with_child("gone.snxsch");
        set.absent.push(PathBuf::from("/p/gone.snxsch"));
        for (name, cause) in [
            ("big.snxsch", UnreadableCause::TooLarge),
            ("dir.snxsch", UnreadableCause::NotARegularFile),
            ("new.snxsch", UnreadableCause::NewerFormat),
            ("bad.snxsch", UnreadableCause::NotASheet),
            ("deny.snxsch", UnreadableCause::ReadFailed),
            ("out.snxsch", UnreadableCause::Refused),
        ] {
            let path = PathBuf::from(format!("/p/{name}"));
            set.unreadable.push((path.clone(), "why".to_string()));
            set.unreadable_causes.insert(path, cause);
        }
        set.refused.push(RefusedChild {
            parent: PathBuf::from("/p/top.snxsch"),
            reference: "../power.snxsch".to_string(),
        });

        assert_eq!(
            reasons(&set, &["/p/gone.snxsch", "/p/big.snxsch"]),
            [
                (PathBuf::from("/p/bad.snxsch"), "not_a_sheet"),
                (PathBuf::from("/p/big.snxsch"), "too_large"),
                (PathBuf::from("/p/deny.snxsch"), "read_failed"),
                (PathBuf::from("/p/dir.snxsch"), "not_a_file"),
                (PathBuf::from("/p/gone.snxsch"), "missing"),
                (PathBuf::from("/p/new.snxsch"), "newer_format"),
                (PathBuf::from("/p/out.snxsch"), "refused"),
                (PathBuf::from("/power.snxsch"), "outside_project"),
            ]
        );
    }

    #[test]
    fn an_unread_sheet_answers_its_path_and_reason() {
        let sheet = UnreadSheet {
            path: PathBuf::from("page.snxsch"),
            reason: UnreadReason::Missing,
        };
        assert_eq!(
            sheet.to_json(),
            json!({ "path": "page.snxsch", "reason": "missing" })
        );
    }
}
