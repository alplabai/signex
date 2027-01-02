//! What Save As asks a kind that is saved the way a sheet is: a sheet and a
//! board. A symbol and a footprint have a Save As of their own, which moves
//! the editor first and the file after (`handle_save_primitive_as`).

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;
use signex_i18n::MessageId;
use signex_types::image_asset::PendingImageCopy;

use super::saves::{of_claiming_kind, of_holding_kind};
use super::{kinds_claiming, sheet};
use crate::app::document::DocumentKey;
use crate::app::handlers::document_files::SaveRequest;
use crate::app::state::{CommitBytes, DocumentState};
use crate::app::{Message, Signex, TabKind};

/// Ask where the document of a tab, at a path, is saved as.
pub(crate) type AskSaveAs = fn(&Signex, &TabKind, &Path) -> Task<Message>;

/// How a document of one kind is saved under another name.
pub(crate) struct SaveAs {
    /// What a refusal calls the document.
    pub(crate) noun: &'static str,
    /// The extension the copy must have; a name typed without one gets it.
    pub(crate) extension: &'static str,
    pub(crate) dialog_title: MessageId,
    pub(crate) dialog_filter: MessageId,
    pub(crate) key: fn(PathBuf) -> DocumentKey,
    /// Does `active_path` name the document while its tab is in view?
    pub(crate) sets_active_path: bool,
    /// Start the write of the copy.
    pub(crate) begin: fn(&mut Signex, SaveRequest) -> anyhow::Result<Task<Message>>,
    /// The copy is written: the open document follows it.
    pub(crate) landed: fn(&mut Signex, LandedSaveAs<'_>) -> Task<Message>,
}

/// A copy a Save As wrote.
pub(crate) struct LandedSaveAs<'a> {
    pub(crate) from: &'a Path,
    pub(crate) to: &'a Path,
    /// The revision of the document the copy holds.
    pub(crate) revision: u64,
    pub(crate) saved: &'a CommitBytes,
    pub(crate) asked_by: Option<Subject>,
    /// The picture copies that went with it, and where they belong.
    pub(crate) pictures: Vec<PendingImageCopy>,
    pub(crate) picture_root: &'a Path,
}

/// The Save As of the kind that claims `path`; `None` when none does, or one
/// that is not saved the way a sheet is.
pub(crate) fn claimed_save_as(path: &Path) -> Option<&'static SaveAs> {
    kinds_claiming(path).find_map(|kind| kind.save_as())
}

/// The Save As that writes a copy to `path`. A name no kind claims is a
/// sheet's; one of a kind that is not saved this way is refused.
pub(crate) fn save_as_of(path: &Path) -> anyhow::Result<&'static SaveAs> {
    of_claiming_kind(path, &sheet::SHEET_SAVE_AS, |kind| kind.save_as())
        .ok_or_else(|| no_save_as(path))
}

/// The Save As of the document held at `from`, the source of the copy: a
/// sheet's for a held sheet, whatever its name, else as [`save_as_of`].
pub(crate) fn save_as_from(docs: &DocumentState, from: &Path) -> anyhow::Result<&'static SaveAs> {
    of_holding_kind(docs, from, &sheet::SHEET_SAVE_AS, |kind| kind.save_as())
        .ok_or_else(|| no_save_as(from))
}

fn no_save_as(path: &Path) -> anyhow::Error {
    anyhow::anyhow!("{} has no Save As of this kind", path.display())
}
