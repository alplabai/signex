//! One change of a `LibraryRequest::Write`, made in an open library.

use std::path::{Component, Path, PathBuf};

use signex_library::ports::{LibraryAnswer, LibraryChange, LibraryOutcome, LibraryWritten, RowAt};
use signex_library::{LibraryAdapter, LibraryError, RowId, cascade_after_saves};

use super::{Backing, Mounted};

pub(super) fn write(mounted: &Mounted, change: LibraryChange, message: &str) -> LibraryOutcome {
    mounted.may_write()?;
    let row = existing_row(&change);
    let make = || mounted.with(|library| apply(library, change, message));
    let written = match (&mounted.backing, row) {
        (Backing::Server(server), Some(at)) => mounted.locks.write_under(server, &at, make)?,
        _ => make()?,
    };
    Ok(LibraryAnswer::Written {
        written,
        held_back: mounted.with(|library| library.take_held_back_files()),
    })
}

/// The row `change` writes that is already in the library: the one a library
/// server locks for the write. An added row has nothing to lock yet.
fn existing_row(change: &LibraryChange) -> Option<RowAt> {
    match change {
        LibraryChange::UpdateRow { table, row, .. } => Some(RowAt {
            table: table.clone(),
            row: RowId::from_uuid(row.row_id),
        }),
        LibraryChange::DeleteRow { at, .. } => Some(at.clone()),
        LibraryChange::InsertRow { .. }
        | LibraryChange::InsertPart { .. }
        | LibraryChange::CreateTable(_)
        | LibraryChange::RenameTable { .. }
        | LibraryChange::DeleteTable(_)
        | LibraryChange::SaveSymbol(_)
        | LibraryChange::SaveSim(_)
        | LibraryChange::ReplaceFile { .. }
        | LibraryChange::Cascade(_)
        | LibraryChange::CommitFile(_)
        | LibraryChange::CommitPending => None,
    }
}

fn apply(
    library: &dyn LibraryAdapter,
    change: LibraryChange,
    message: &str,
) -> Result<LibraryWritten, LibraryError> {
    match change {
        LibraryChange::InsertRow { table, row } => library.insert_row(&table, *row, message)?,
        LibraryChange::UpdateRow { table, row, assets } => {
            let revision = library.update_row_with_assets(&table, *row, message, &assets)?;
            return Ok(LibraryWritten::Row(revision));
        }
        LibraryChange::DeleteRow { at, base } => {
            library.delete_row(&at.table, at.row, base, message)?;
        }
        LibraryChange::InsertPart {
            table,
            row,
            symbol,
            footprint,
        } => library.insert_part(&table, *row, &symbol, &footprint, message)?,
        LibraryChange::CreateTable(table) => library.create_empty_table(&table, message)?,
        LibraryChange::RenameTable { from, to } => library.rename_table(&from, &to, message)?,
        LibraryChange::DeleteTable(table) => library.delete_empty_table(&table, message)?,
        LibraryChange::SaveSymbol(symbol) => library.save_symbol(*symbol, message)?,
        LibraryChange::SaveSim(sim) => library.save_sim(*sim, message)?,
        LibraryChange::ReplaceFile { path, read, bytes } => {
            let file = file_in(library, &path)?;
            return replace_file(library, &file, read, bytes, message);
        }
        LibraryChange::Cascade(saves) => {
            let mode = library.manifest().workflow.mode;
            return cascade_after_saves(library, &saves, mode).map(LibraryWritten::Cascaded);
        }
        LibraryChange::CommitFile(path) => {
            let file = file_in(library, &path)?;
            let outcome = library.commit_external_change(&file, message)?;
            return Ok(LibraryWritten::Committed(outcome));
        }
        LibraryChange::CommitPending => {
            return library
                .commit_pending(message)
                .map(LibraryWritten::Committed);
        }
    }
    Ok(LibraryWritten::Done)
}

/// Replace `file` under the library's write lock, only while it still holds
/// what the caller `read`.
fn replace_file(
    library: &dyn LibraryAdapter,
    file: &Path,
    read: Option<Vec<u8>>,
    bytes: Vec<u8>,
    message: &str,
) -> Result<LibraryWritten, LibraryError> {
    // The adapter asks again when the file changes just before its write.
    let mut changed = None;
    library.rewrite_file_locked(file, message, &mut |current| {
        if current == read.as_deref() {
            changed = None;
            return Ok(Some(bytes.clone()));
        }
        changed = Some(current.map(<[u8]>::to_vec));
        Ok(None)
    })?;
    Ok(changed.map_or(LibraryWritten::Done, |current| {
        LibraryWritten::FileChanged { current }
    }))
}

/// `path` in the library's folder. One that is not a plain path below it is
/// refused, so no request names a file of another folder.
fn file_in(library: &dyn LibraryAdapter, path: &Path) -> Result<PathBuf, LibraryError> {
    let root = library.root_dir().ok_or_else(|| {
        LibraryError::Backend("a library on a server keeps no files in a folder".into())
    })?;
    let mut parts = path.components();
    let plain = parts.all(|part| matches!(part, Component::Normal(_)));
    if !plain || path.as_os_str().is_empty() {
        return Err(LibraryError::Backend(format!(
            "{} is not a file below the library's folder",
            path.display()
        )));
    }
    Ok(root.join(path))
}
