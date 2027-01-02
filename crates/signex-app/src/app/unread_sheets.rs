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
    /// Which of these it was is not known here.
    Refused,
    /// Refused because it is outside the project folder, or a link out of it.
    RefusedOutside,
    /// Refused because it is not a regular file.
    RefusedNotAFile,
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
    /// The text is not a board this build reads, or the file has no board's
    /// name.
    NotABoard,
    /// The symbols of the sheet are neither in the open project nor in the
    /// project file the sheet names.
    SymbolBodiesMissing,
    /// The project folder is not bound, so nothing in it was read.
    FolderNotBound,
}

impl UnreadReason {
    /// The word a command answer carries.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::OutsideProject => "outside_project",
            Self::Refused
            | Self::RefusedOutside
            | Self::RefusedNotAFile
            | Self::OverLimit { .. } => "refused",
            Self::TooLarge => "too_large",
            Self::NotAFile => "not_a_file",
            Self::ReadFailed => "read_failed",
            Self::NewerFormat => "newer_format",
            Self::NotASheet => "not_a_sheet",
            Self::NotABoard => "not_a_board",
            Self::SymbolBodiesMissing => "symbol_bodies_missing",
            Self::FolderNotBound => "folder_not_bound",
        }
    }

    /// [`Self::as_str`] for a message, with why a file was refused.
    pub(crate) fn in_words(self) -> String {
        let word = self.as_str();
        match self {
            Self::OverLimit { bytes } => {
                format!("{word}: {bytes} bytes, the limit is {MAX_FILE_BYTES} bytes")
            }
            Self::RefusedOutside => format!("{word}: outside the project folder"),
            Self::RefusedNotAFile => format!("{word}: not a regular file"),
            Self::Missing
            | Self::OutsideProject
            | Self::Refused
            | Self::TooLarge
            | Self::NotAFile
            | Self::ReadFailed
            | Self::NewerFormat
            | Self::NotASheet
            | Self::NotABoard
            | Self::SymbolBodiesMissing
            | Self::FolderNotBound => word.to_string(),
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
            NotReadable::NoFolder(_) | NotReadable::Unresolved(_) => Self::ReadFailed,
            NotReadable::Outside(_) => Self::RefusedOutside,
            NotReadable::NotAFile(_) => Self::RefusedNotAFile,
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
    /// For a sheet without its symbol bodies, the project file it names for
    /// them when that file is there and was not read, and why.
    pub(crate) bodies_file: Option<(PathBuf, UnreadReason)>,
}

impl UnreadSheet {
    pub(crate) fn new(path: impl Into<PathBuf>, reason: UnreadReason) -> Self {
        Self {
            path: path.into(),
            reason,
            bodies_file: None,
        }
    }

    /// The sheet at `path` read without its symbol bodies, with what the
    /// read of the project file it names came to. A file that is not there
    /// adds nothing to the reason.
    pub(crate) fn without_bodies(
        path: impl Into<PathBuf>,
        file: Option<(PathBuf, UnreadReason)>,
    ) -> Self {
        Self {
            bodies_file: file.filter(|(_, reason)| *reason != UnreadReason::Missing),
            ..Self::new(path, UnreadReason::SymbolBodiesMissing)
        }
    }

    /// `{"path", "reason"}`, `size` and `limit` in bytes for a file refused
    /// for its size, and `bodies_file` of the same shape.
    pub(crate) fn to_json(&self) -> Value {
        let mut json = self.reason.to_json(&self.path);
        if let Some((file, reason)) = &self.bodies_file {
            json["bodies_file"] = reason.to_json(file);
        }
        json
    }

    /// The sheet in a message: its path in backticks, then why.
    pub(crate) fn in_words(&self) -> String {
        format!("`{}` ({})", self.path.display(), self.why_in_words())
    }

    /// The reason, and after it the project file that was not read for the
    /// symbol bodies, with its own.
    pub(crate) fn why_in_words(&self) -> String {
        let why = self.reason.in_words();
        match &self.bodies_file {
            Some((file, reason)) => {
                format!("{why}; `{}`: {}", file.display(), reason.in_words())
            }
            None => why,
        }
    }
}

/// The sheets without which a result over the whole project would be wrong:
/// [`unread_sheets_noted`], and every other sheet of `set` that still waits
/// for its symbol bodies. The one rule of every query that needs each sheet.
pub(crate) fn sheets_a_whole_result_lacks(
    set: &ProjectSheetSet,
    declared: &[PathBuf],
    noted: &dyn Fn(&Path) -> Option<UnreadSheet>,
) -> Vec<UnreadSheet> {
    let mut out = unread_sheets_noted(set, declared, noted);
    let waiting: Vec<UnreadSheet> = (set.sheets.iter())
        .filter(|(path, sheet)| {
            sheet.unknown.bodies_pending && !out.iter().any(|listed| listed.path == **path)
        })
        .map(|(path, _)| UnreadSheet::without_bodies(path, None))
        .collect();
    out.extend(waiting);
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// [`unread_sheets_with_reasons`], where `noted` is what the reader itself
/// said of a sheet, if anything: its word counts before the set's, and a
/// sheet of the set it names is listed too. Sorted by path.
pub(crate) fn unread_sheets_noted(
    set: &ProjectSheetSet,
    declared: &[PathBuf],
    noted: &dyn Fn(&Path) -> Option<UnreadSheet>,
) -> Vec<UnreadSheet> {
    let mut out: Vec<UnreadSheet> = unread_sheets_with_reasons(set, declared)
        .into_iter()
        .map(|sheet| noted(&sheet.path).unwrap_or(sheet))
        .collect();
    out.extend(set.sheets.keys().filter_map(|path| noted(path)));
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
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
            UnreadSheet::new(path, reason)
        })
        .collect();
    for page in declared {
        let listed = out.iter().any(|sheet| key(&sheet.path) == key(page));
        if !listed && absent.contains(&key(page)) {
            out.push(UnreadSheet::new(page, UnreadReason::Missing));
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
        let sheet = UnreadSheet::new("page.snxsch", UnreadReason::Missing);
        assert_eq!(
            sheet.to_json(),
            json!({ "path": "page.snxsch", "reason": "missing" })
        );
    }

    /// A program matches on `refused`; a person reads why.
    #[test]
    fn a_refused_file_says_why_after_the_word() {
        let at = |why: fn(PathBuf) -> NotReadable| {
            let reason = UnreadReason::of_refusal(&why(PathBuf::from("/far.snxsch")));
            assert_eq!(reason.as_str(), "refused");
            reason.in_words()
        };
        assert_eq!(
            at(NotReadable::Outside),
            "refused: outside the project folder"
        );
        assert_eq!(at(NotReadable::NotAFile), "refused: not a regular file");
    }

    /// The one set of reason words a program reads in an answer or a refusal
    /// (Hakan, 2027-01-02). A word is not changed once it is out: a client
    /// matches on it. Each is in the table of `docs/CLI.md`, which
    /// `docs/AGENT_SOCKET.md` points to.
    #[test]
    fn the_reason_words_are_these_and_are_documented() {
        use UnreadReason as R;
        let words = |reason| match reason {
            R::Missing => "missing",
            R::OutsideProject => "outside_project",
            R::Refused | R::RefusedOutside | R::RefusedNotAFile | R::OverLimit { .. } => "refused",
            R::TooLarge => "too_large",
            R::NotAFile => "not_a_file",
            R::ReadFailed => "read_failed",
            R::NewerFormat => "newer_format",
            R::NotASheet => "not_a_sheet",
            R::NotABoard => "not_a_board",
            R::SymbolBodiesMissing => "symbol_bodies_missing",
            R::FolderNotBound => "folder_not_bound",
        };
        let cli = include_str!("../../../../docs/CLI.md");
        let table = cli.split("{#unread-reasons}").nth(1).expect("the section");
        let table = table.split("\n## ").next().expect("its text");
        for reason in [
            R::Missing,
            R::OutsideProject,
            R::Refused,
            R::RefusedOutside,
            R::RefusedNotAFile,
            R::OverLimit { bytes: 1 },
            R::TooLarge,
            R::NotAFile,
            R::ReadFailed,
            R::NewerFormat,
            R::NotASheet,
            R::NotABoard,
            R::SymbolBodiesMissing,
            R::FolderNotBound,
        ] {
            assert_eq!(reason.as_str(), words(reason));
            let row = format!("| `{}` |", reason.as_str());
            assert!(table.contains(&row), "{row}");
        }
        let socket = include_str!("../../../../docs/AGENT_SOCKET.md");
        assert!(socket.contains("CLI.md#unread-reasons"));
    }
}
