//! Read-only library guard — the user-facing half of issue #329.
//!
//! The adapter boundary already refuses every write with
//! `LibraryError::ReadOnly` (`signex_library::ReadOnlyAdapter`). These
//! helpers sit one step earlier in the dispatcher so a write attempt on
//! a read-only mount (the stock library, or a library opened without its
//! Git history) stops before any draft state, modal, or buffer is created
//! and the user is told in plain language why, instead of seeing a
//! permission error or nothing at all.

use std::collections::HashMap;

use super::*;
use crate::app::core::document_key::DocumentKey;
use crate::app::core::save_refusal::{LibraryRefusal, ReadOnlyMount};
use crate::library::server_gate::ServerFeature;

impl Signex {
    /// Refuse an edit aimed at the library at `library_path` (its tables and
    /// rows) when it is mounted read-only, when a branch switch of its
    /// repository is still checking out (the write would race it), or when
    /// an extension's lease hook holds it (#3076). Returns `true` when the
    /// edit was refused, in which case the card or the Messages line is
    /// already raised and the caller must stop.
    pub(crate) fn refuse_read_only_write(&mut self, library_path: &std::path::Path) -> bool {
        refuse_read_only_write(self, library_path)
    }

    /// [`Signex::refuse_during_branch_switch`] for a library write, said in
    /// Messages. `true` when refused.
    fn refuse_library_write_during_switch(&mut self, library_path: &std::path::Path) -> bool {
        refuse_library_write_during_switch(self, library_path)
    }

    /// [`Self::refuse_read_only_write`] without the lease hook: for a Save,
    /// which is never asked of it.
    pub(crate) fn refuse_read_only_mount(&mut self, library_path: &std::path::Path) -> bool {
        refuse_read_only_mount(self, library_path)
    }

    /// Error for a direct file write (the standalone symbol / footprint
    /// editors write the container themselves, bypassing the adapter)
    /// into a read-only library, `None` when `path` is writable.
    pub(crate) fn read_only_write_error(&self, path: &std::path::Path) -> Option<anyhow::Error> {
        read_only_write_error(self, path)
    }

    /// Why the library of the symbol or footprint file `path` takes no save
    /// of it: the check the save runs, which `save_refused` reports. It
    /// resolves the path names on disk and reads no file.
    pub(crate) fn library_save_refusal(&self, path: &std::path::Path) -> Option<LibraryRefusal> {
        library_save_refusal(self, path)
    }

    /// `refusal` as the error a save fails with.
    pub(crate) fn library_refusal_error(&self, refusal: LibraryRefusal) -> anyhow::Error {
        library_refusal_error(self, refusal)
    }

    /// Why the library of the document held under `key` takes no save of it.
    pub(crate) fn library_refusal_of(&self, key: &DocumentKey) -> Option<LibraryRefusal> {
        library_refusal_of(self, key)
    }

    /// [`Self::library_refusal_of`] for every held symbol, footprint and row
    /// that has one.
    pub(crate) fn library_refusals(&self) -> HashMap<DocumentKey, LibraryRefusal> {
        library_refusals(self)
    }

    /// Why a write is refused into `library`, open read-only because its
    /// Git history is missing, in the UI language.
    pub(crate) fn history_missing_reason(&self, library: &str) -> String {
        history_missing_reason(self, library)
    }
}

fn refuse_read_only_write(app: &mut Signex, library_path: &std::path::Path) -> bool {
    app.refuse_read_only_mount(library_path)
        || app.refuse_library_write_during_switch(library_path)
        || (app.refuse_if_leased(library_path, crate::extension::EditKind::Edit)).is_some()
}

fn refuse_library_write_during_switch(app: &mut Signex, library_path: &std::path::Path) -> bool {
    let Err(why) = app.refuse_during_branch_switch(library_path) else {
        return false;
    };
    crate::diagnostics::log_warning(format!("[library] write refused: {why}"));
    true
}

fn refuse_read_only_mount(app: &mut Signex, library_path: &std::path::Path) -> bool {
    let Some(mount) = read_only_mount_at(app, library_path) else {
        return false;
    };
    let name = mount.library;
    crate::diagnostics::log_warning(format!(
        "[library] write refused: {name} is mounted read-only"
    ));
    let notice = if mount.is_history_missing {
        crate::app::state::ErrorNotice::history_missing(&name)
    } else {
        crate::app::state::ErrorNotice::read_only(&name)
    };
    app.document_view.error_notice = Some(notice);
    true
}

/// The library at `library_path`, when it is mounted read-only.
fn read_only_mount_at(app: &Signex, library_path: &std::path::Path) -> Option<ReadOnlyMount> {
    let library = (app.library.library_at(library_path))
        .filter(|_| app.library.is_read_only(library_path))?;
    Some(ReadOnlyMount {
        library: library.display_name.clone(),
        is_history_missing: app.library.is_history_missing(library_path),
    })
}

/// The read-only library that holds the file `path`.
fn read_only_mount_containing(app: &Signex, path: &std::path::Path) -> Option<ReadOnlyMount> {
    let library = app.library.read_only_library_name_containing(path)?;
    Some(ReadOnlyMount {
        library,
        is_history_missing: app.library.is_history_missing_target(path),
    })
}

fn library_save_refusal(app: &Signex, path: &std::path::Path) -> Option<LibraryRefusal> {
    if let Some(mount) = read_only_mount_containing(app, path) {
        return Some(LibraryRefusal::ReadOnly(mount));
    }
    let server = (app.library).server_library_owning(path, app.identity_fold_for(path))?;
    let label = app.library.library_label(&server.root);
    Some(LibraryRefusal::OnServer(label))
}

/// A sheet, a board or a project beside a library's files is not the
/// library's, and its save asks nothing of it.
fn library_refusal_of(app: &Signex, key: &DocumentKey) -> Option<LibraryRefusal> {
    match key {
        DocumentKey::Symbol(path) | DocumentKey::Footprint(path) => library_save_refusal(app, path),
        DocumentKey::Row(address) => {
            read_only_mount_at(app, &address.library_path).map(LibraryRefusal::ReadOnly)
        }
        DocumentKey::Schematic(_)
        | DocumentKey::Pcb(_)
        | DocumentKey::BlockDiagram(_)
        | DocumentKey::Project(_) => None,
    }
}

fn library_refusals(app: &Signex) -> HashMap<DocumentKey, LibraryRefusal> {
    let docs = &app.document_state;
    let symbols = docs.symbol_editors.keys().cloned().map(DocumentKey::Symbol);
    let footprints = (docs.footprint_editors.keys().cloned()).map(DocumentKey::Footprint);
    let rows = docs.row_drafts.keys().cloned().map(DocumentKey::Row);
    symbols
        .chain(footprints)
        .chain(rows)
        .filter_map(|key| library_refusal_of(app, &key).map(|refusal| (key, refusal)))
        .collect()
}

fn read_only_write_error(app: &Signex, path: &std::path::Path) -> Option<anyhow::Error> {
    read_only_mount_containing(app, path).map(|mount| read_only_mount_error(app, mount))
}

fn read_only_mount_error(app: &Signex, mount: ReadOnlyMount) -> anyhow::Error {
    let library = mount.library;
    if mount.is_history_missing {
        return anyhow::anyhow!(app.history_missing_reason(&library));
    }
    anyhow::Error::new(signex_library::LibraryError::ReadOnly { library })
}

fn library_refusal_error(app: &Signex, refusal: LibraryRefusal) -> anyhow::Error {
    match refusal {
        LibraryRefusal::ReadOnly(mount) => read_only_mount_error(app, mount),
        LibraryRefusal::OnServer(library) => {
            anyhow::anyhow!(app.server_refusal_named(&library, ServerFeature::PrimitiveFiles))
        }
    }
}

fn history_missing_reason(app: &Signex, library: &str) -> String {
    signex_i18n::t!(
        app.ui_state.i18n,
        signex_i18n::ids::NOTICE_LIBRARY_HISTORY_MISSING_DETAIL,
        "library" => library
    )
    .into_string()
}
