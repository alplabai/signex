//! Read-only library guard — the user-facing half of issue #329.
//!
//! The adapter boundary already refuses every write with
//! `LibraryError::ReadOnly` (`signex_library::ReadOnlyAdapter`). These
//! helpers sit one step earlier in the dispatcher so a write attempt on
//! a read-only mount (the stock library, or a library opened without its
//! Git history) stops before any draft state, modal, or buffer is created
//! and the user is told in plain language why, instead of seeing a
//! permission error or nothing at all.

use super::*;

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
    if !app.library.is_read_only(library_path) {
        return false;
    }
    let name = app
        .library
        .library_at(library_path)
        .map(|lib| lib.display_name.clone())
        .unwrap_or_else(|| library_path.display().to_string());
    crate::diagnostics::log_warning(format!(
        "[library] write refused: {name} is mounted read-only"
    ));
    let notice = if app.library.is_history_missing(library_path) {
        crate::app::state::ErrorNotice::history_missing(&name)
    } else {
        crate::app::state::ErrorNotice::read_only(&name)
    };
    app.document_view.error_notice = Some(notice);
    true
}

fn read_only_write_error(app: &Signex, path: &std::path::Path) -> Option<anyhow::Error> {
    let name = app.library.read_only_library_name_containing(path)?;
    if app.library.is_history_missing_target(path) {
        return Some(anyhow::anyhow!(app.history_missing_reason(&name)));
    }
    Some(anyhow::Error::new(signex_library::LibraryError::ReadOnly {
        library: name,
    }))
}

fn history_missing_reason(app: &Signex, library: &str) -> String {
    signex_i18n::t!(
        app.ui_state.i18n,
        signex_i18n::ids::NOTICE_LIBRARY_HISTORY_MISSING_DETAIL,
        "library" => library
    )
    .into_string()
}
