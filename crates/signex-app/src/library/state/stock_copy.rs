//! Questions the stock-copy flow asks of the open libraries (#813).

use std::path::{Path, PathBuf};

use super::LibraryState;
use crate::app::CaseFold;
use crate::library::stock_copy::StockPrimitiveKind;

/// The pinned `library_id` of the bundled stock library (#323).
pub const STOCK_LIBRARY_ID: uuid::Uuid = uuid::uuid!("019df45d-af5e-7a00-8c3b-dd3bf89b40ae");

impl LibraryState {
    /// The bundled stock library was looked for and is neither mounted nor
    /// still mounting: not found, or it failed to open.
    pub(crate) fn is_stock_missing(&self) -> bool {
        self.stock_expected
            && self.stock_library.is_none()
            && !self.pending_mounts.keys().any(|p| self.is_stock_root(p))
    }

    /// Refuse a library at `root` that is a copy of the bundled stock
    /// library (it carries the stock id but is not the stock file), so the
    /// bundled one always wins, whichever mount finishes first (#1894).
    pub(crate) fn refuse_stock_copy(
        &mut self,
        root: &Path,
        library_id: uuid::Uuid,
    ) -> Result<(), signex_library::LibraryError> {
        // Only while the bundled stock is mounted or still mounting: when it
        // failed to open (#814), a copy is all that keeps stock references in
        // designs resolving, so it is let through.
        let stock_live = self.stock_library.is_some()
            || self.pending_mounts.keys().any(|p| self.is_stock_root(p));
        if library_id != STOCK_LIBRARY_ID || !stock_live || self.is_stock_root(root) {
            return Ok(());
        }
        if !self.stock_copies_refused.iter().any(|p| p == root) {
            self.stock_copies_refused.push(root.to_path_buf());
        }
        Err(signex_library::LibraryError::Conflict(format!(
            "{} is a copy of the bundled stock library, so it was not opened: the bundled \
             stock library is used instead. To change a stock part, copy it into your own \
             library with Copy to Library.",
            root.display()
        )))
    }

    /// The bundled stock at `root` failed to mount: request the copies
    /// refused while it was mounting, so stock references in designs keep
    /// resolving. Returns the paths whose mount must be spawned.
    pub(crate) fn readmit_stock_copies_after_failure(&mut self, root: &Path) -> Vec<PathBuf> {
        if !self.is_stock_root(root) || self.stock_library.is_some() {
            return Vec::new();
        }
        std::mem::take(&mut self.stock_copies_refused)
            .into_iter()
            .filter(|copy| {
                self.request_mount(copy, crate::library::mount::MountIntent::Silent)
                    == crate::library::mount::MountRequest::Spawn
            })
            .collect()
    }

    /// The kind of `path` when it is a primitive file inside the locked
    /// stock library; `None` for any other path, and for every path while
    /// a maintainer edits the stock library itself (#1892).
    pub(crate) fn stock_primitive_kind(
        &self,
        path: &Path,
        fold: CaseFold,
    ) -> Option<StockPrimitiveKind> {
        let kind = StockPrimitiveKind::of_path(path)?;
        self.containing_library_with(path, fold)
            .is_some_and(|lib| self.is_locked_stock_root(&lib.root))
            .then_some(kind)
    }

    /// Whether the mounted library at `root` is the stock mount `update`
    /// recorded in `stock_library`. Safe in `view`: unlike
    /// [`Self::is_stock_root`], no path is resolved on disk.
    pub(crate) fn is_stock_mount(&self, root: &Path) -> bool {
        self.stock_library.as_deref() == Some(root)
    }

    /// Mounted libraries that accept writes, as `(.snxlib path, name)`.
    pub fn writable_libraries(&self) -> Vec<(&Path, &str)> {
        self.open_libraries
            .iter()
            .filter(|lib| self.can_receive_stock_copy(&lib.root))
            .map(|lib| (lib.root.as_path(), lib.display_name.as_str()))
            .collect()
    }

    /// The writable library the Copy to Library dialog copies into when
    /// confirmed, as `(.snxlib path, name)`: the row `selected` while it
    /// can still take the copy, else the library used last, else the first
    /// writable one (mockup row 134). `None` when none is open.
    ///
    /// The dialog fixes `selected` to this choice when it opens, so the
    /// radio never moves by itself. It opens only when the library used
    /// last cannot take the copy (else the copy starts at once), so in
    /// practice the preselect is the first writable library.
    pub fn stock_copy_choice(&self, selected: Option<&Path>) -> Option<(&Path, &str)> {
        let writable = self.writable_libraries();
        let listed = |want: &Path| writable.iter().copied().find(|(root, _)| *root == want);
        selected
            .and_then(listed)
            .or_else(|| self.usable_stock_copy_target().and_then(listed))
            .or_else(|| writable.first().copied())
    }

    /// The remembered copy target, if that library is still mounted and
    /// writable; `None` means the user has to be asked.
    pub fn usable_stock_copy_target(&self) -> Option<&Path> {
        self.stock_copy_target
            .as_deref()
            .filter(|root| self.can_receive_stock_copy(root))
    }

    /// Whether the library at `root` is mounted, writable, not the stock
    /// library itself and not a library-server library (the copy writes a
    /// file beside the library file, which a server library does not keep).
    pub fn can_receive_stock_copy(&self, root: &Path) -> bool {
        self.library_at(root)
            .is_some_and(|lib| lib.root_dir().is_some())
            && !self.is_read_only(root)
            && !self.is_stock_mount(root)
            && !self.is_server_library_at(root)
    }

    /// What to call the stock file at `path` in the dialog: the name the
    /// library lists for it when the file name is its uuid, else the file
    /// name without extension.
    pub fn stock_primitive_label(
        &self,
        path: &Path,
        kind: StockPrimitiveKind,
        fold: CaseFold,
    ) -> String {
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Some(lib) = self.containing_library_with(path, fold) else {
            return stem;
        };
        let summaries = match kind {
            StockPrimitiveKind::Symbol => &lib.cached_symbols,
            StockPrimitiveKind::Footprint => &lib.cached_footprints,
        };
        uuid::Uuid::parse_str(&stem)
            .ok()
            .and_then(|id| summaries.iter().find(|s| s.uuid == id))
            .map_or(stem, |s| s.name.clone())
    }

    /// The directory of the library `path` lives in, for resolving the
    /// STEP models its footprints attach.
    pub(crate) fn library_dir_of(&self, path: &Path, fold: CaseFold) -> Option<PathBuf> {
        self.containing_library_with(path, fold)
            .and_then(|lib| lib.root_dir())
            .map(Path::to_path_buf)
    }
}
