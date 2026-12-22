//! A symbol or footprint document an extension opens from content, and the
//! replacement of its content against a revision (#4043). The document is
//! a normal editor tab: unwritten until a save, with undo and a revision.

use std::path::{Path, PathBuf};

use iced::Task;

use super::{
    Asker, DocumentContentReplaced, DocumentOpened, LibraryContent, WriteAsk, WriteRefused,
};
use crate::app::document_ids::DocumentTarget;
use crate::app::{Message, Signex};
use crate::extension::EditKind;
use crate::keymap::permission::PermissionClass;

/// Check the open, then look at the path off the UI thread; the answer
/// comes back as [`WriteAsk::OpenChecked`].
pub(super) fn open(
    app: &mut Signex,
    asker: &Asker,
    path: PathBuf,
    content: LibraryContent,
) -> Task<Message> {
    if let Err(refused) = open_refusal(app, asker, &path, &content) {
        let result = Err(refused);
        return asker.reply(DocumentOpened { path, result });
    }
    let then = asker.clone();
    super::probe::something_at(path.clone(), move |found| {
        then.message(WriteAsk::OpenChecked {
            path,
            content,
            found,
        })
    })
}

/// The path was looked at: open the tab when nothing is there and nothing
/// changed meanwhile that refuses it.
pub(super) fn open_checked(
    app: &mut Signex,
    asker: &Asker,
    path: PathBuf,
    content: LibraryContent,
    found: Result<bool, String>,
) -> Task<Message> {
    let result = match found {
        Ok(true) => Err(WriteRefused::Refused(format!(
            "{}: a file is already there",
            path.display()
        ))),
        Ok(false) => {
            open_refusal(app, asker, &path, &content).map(|()| install(app, asker, &path, content))
        }
        Err(reason) => Err(WriteRefused::Refused(reason)),
    };
    asker.reply(DocumentOpened { path, result })
}

/// Open `content` at `path` as an unwritten editor tab; its revision.
fn install(app: &mut Signex, asker: &Asker, path: &Path, content: LibraryContent) -> u64 {
    match content {
        LibraryContent::Symbol(file) => app.open_symbol_editor_tab(path.to_path_buf(), file),
        LibraryContent::Footprint(file) => app.open_footprint_editor_tab(path.to_path_buf(), file),
    }
    app.document_state.mark_library_draft_unwritten(path);
    app.extensions.written.opened(path, &asker.owner);
    app.document_state
        .library_draft_revision(path)
        .unwrap_or_default()
}

/// Why `content` cannot open at `path`, every reason naming the path.
fn open_refusal(
    app: &Signex,
    asker: &Asker,
    path: &Path,
    content: &LibraryContent,
) -> Result<(), WriteRefused> {
    asker.permits(PermissionClass::Edit)?;
    let refused = |why: &str| Err(WriteRefused::Refused(format!("{}: {why}", path.display())));
    if !path.is_absolute() {
        return refused("not an absolute path");
    }
    let (extension, empty) = match content {
        LibraryContent::Symbol(file) => ("snxsym", file.symbols.is_empty()),
        LibraryContent::Footprint(file) => ("snxfpt", file.footprints.is_empty()),
    };
    if !has_extension(path, extension) {
        return refused(&format!("the content needs a .{extension} path"));
    }
    if empty {
        return refused("the content holds nothing to edit");
    }
    if is_held(app, path) {
        return refused("another open document holds this path");
    }
    if is_in_stock_library(app, path) {
        return refused("the stock library takes no new documents");
    }
    Ok(())
}

fn has_extension(path: &Path, extension: &str) -> bool {
    (path.extension().and_then(|e| e.to_str())).is_some_and(|e| e.eq_ignore_ascii_case(extension))
}

/// Is `path` a document the app holds or lists, or a tab's, under the
/// path's identity rule?
fn is_held(app: &Signex, path: &Path) -> bool {
    let target = DocumentTarget::Path(path.display().to_string());
    let listed = app
        .entry_named(app.all_document_entries(), &target)
        .is_some();
    let tab = (app.document_state.tabs.iter()).any(|tab| tab.path == path);
    listed || tab || app.document_state.holds_document(path)
}

/// Does `path` go into the bundled stock library?
fn is_in_stock_library(app: &Signex, path: &Path) -> bool {
    let fold = app.identity_fold_for(path);
    let target = app.library.write_target_library(path, fold);
    target.is_some_and(|library| app.library.is_stock_mount(&library.root))
}

/// Replace the content of a document the extension opened, as one undo
/// step, when it still holds `expected_revision`.
pub(super) fn replace(
    app: &mut Signex,
    asker: &Asker,
    path: PathBuf,
    content: LibraryContent,
    expected_revision: u64,
) -> Task<Message> {
    let result = replace_content(app, asker, &path, content, expected_revision);
    asker.reply(DocumentContentReplaced { path, result })
}

fn replace_content(
    app: &mut Signex,
    asker: &Asker,
    path: &Path,
    content: LibraryContent,
    expected_revision: u64,
) -> Result<u64, WriteRefused> {
    asker.permits(PermissionClass::Edit)?;
    if !app.extensions.written.is_owner(path, &asker.owner) {
        return Err(WriteRefused::Refused(format!(
            "{}: the extension did not open this document",
            path.display()
        )));
    }
    if let Some(line) = app.refuse_if_leased(path, EditKind::Edit) {
        return Err(WriteRefused::Refused(line));
    }
    let replaced = match content {
        LibraryContent::Symbol(file) => {
            (app.document_state).replace_symbol_draft(path, file, expected_revision)
        }
        LibraryContent::Footprint(file) => {
            (app.document_state).replace_footprint_draft(path, file, expected_revision)
        }
    };
    let revision = replaced.map_err(WriteRefused::Refused)?;
    app.refresh_panel_ctx();
    Ok(revision)
}
