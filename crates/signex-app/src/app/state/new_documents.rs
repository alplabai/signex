//! Which new board a project may get and which name its new sheet may have,
//! as core operations. The free `Sheet<n>` name is looked for on the disk, in
//! `document_setup/command.rs`; what a refusal says is the shell's too.

use std::path::{Path, PathBuf};

use super::document_kinds::{PathTest, refuse_other_kinds_name};
use super::file_stem::{NameProblem, check_name};
use super::{DocumentState, LoadedProject};

/// Why a project gets no new board: it holds one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SecondBoard {
    /// It names this board, and another file was asked for.
    Named(PathBuf),
    /// The board's file is open or opening as `held`; `is_named` when the
    /// project names it.
    Open { held: PathBuf, is_named: bool },
}

/// The file a new board of `project` is made at: the board it names, else
/// `asked`, else the one named after the project.
pub(crate) fn new_board_target(project: &LoadedProject, asked: Option<&Path>) -> PathBuf {
    project
        .board_path()
        .or_else(|| asked.map(Path::to_path_buf))
        .unwrap_or_else(|| new_board_path(&project.path))
}

/// Why a new sheet may not have a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SheetNameRefusal {
    /// Another kind of document has the extension; the sentence says which.
    OtherKind(String),
    /// It cannot be a file name.
    Unusable,
    /// The project lists this file already.
    Listed(String),
}

impl DocumentState {
    /// Whether `project` may get a new board: at `asked`, else at the file it
    /// names, else at the one named after the project. `is_opening`: whether
    /// the board of a path is being opened. A file on the disk is asked for
    /// later, off the update thread.
    pub(crate) fn plan_new_board(
        &self,
        project: &LoadedProject,
        asked: Option<&Path>,
        is_opening: PathTest<'_>,
    ) -> Result<(), SecondBoard> {
        let named = project.board_path();
        if let (Some(named), Some(asked)) = (&named, asked)
            && named != asked
        {
            return Err(SecondBoard::Named(named.clone()));
        }
        let is_named = named.is_some();
        let path = new_board_target(project, asked);
        match self.board_holding(&path, is_opening) {
            Some(held) => Err(SecondBoard::Open { held, is_named }),
            None => Ok(()),
        }
    }

    /// The path the file `path` names is held under by an open board, one
    /// parked with unsaved edits or one still opening, in whatever spelling
    /// that has (#1149). A new board has no file yet, so the disk cannot say
    /// it is there.
    pub(crate) fn board_holding(&self, path: &Path, is_opening: PathTest<'_>) -> Option<PathBuf> {
        self.held_spelling(path)
            .or_else(|| is_opening(path).then(|| path.to_path_buf()))
    }
}

/// `<project folder>/<project name>.snxpcb`.
pub(crate) fn new_board_path(project: &Path) -> PathBuf {
    let stem = project
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    project.with_file_name(format!("{stem}.snxpcb"))
}

/// The board file `name` names in the project folder `dir`: `name` with
/// `.snxpcb` added when it has no such extension.
pub(crate) fn named_board_path(dir: &Path, name: &str) -> Result<PathBuf, NameProblem> {
    const EXT: &str = ".snxpcb";
    let name = check_name(name)?;
    let has_ext = name.len() > EXT.len()
        && name.is_char_boundary(name.len() - EXT.len())
        && name[name.len() - EXT.len()..].eq_ignore_ascii_case(EXT);
    Ok(if has_ext {
        dir.join(name)
    } else {
        dir.join(format!("{name}{EXT}"))
    })
}

/// The new sheet `name` names in the folder of `project`, with or without
/// its extension. A file of that name the project does not list is found by
/// the write, which replaces none.
pub(crate) fn name_new_sheet(
    project: &LoadedProject,
    name: &str,
) -> Result<PathBuf, SheetNameRefusal> {
    refuse_other_kinds_name(Path::new(name.trim())).map_err(SheetNameRefusal::OtherKind)?;
    let stem = check_name(name).map_err(|_| SheetNameRefusal::Unusable)?;
    let file = format!("{}.snxsch", strip_sheet_extension(stem));
    if listed_sheet_names(project).contains(&file.to_lowercase()) {
        return Err(SheetNameRefusal::Listed(file));
    }
    Ok(project.dir().join(file))
}

/// The sheets `project` lists, in lower case: a new sheet takes none of
/// these names, on any volume.
pub(crate) fn listed_sheet_names(project: &LoadedProject) -> Vec<String> {
    let sheets = project.data.sheets.iter();
    sheets.map(|sheet| sheet.filename.to_lowercase()).collect()
}

/// `name` without a trailing `.snxsch`, in any case.
fn strip_sheet_extension(name: &str) -> &str {
    const EXT: &str = ".snxsch";
    match name.len().checked_sub(EXT.len()) {
        Some(at) if name.is_char_boundary(at) && name[at..].eq_ignore_ascii_case(EXT) => {
            &name[..at]
        }
        _ => name,
    }
}

#[cfg(test)]
#[path = "new_documents_tests.rs"]
mod tests;
