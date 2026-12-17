//! Which overlay slot each detachable modal occupies.

use crate::app::view::overlay_id::OverlayId;

/// Which overlay slot a detachable modal occupies in the main window
/// (#547).
///
/// The pairing exists so an Esc typed in a detached window can be
/// answered from the SAME rung table the in-window card resolves
/// against, instead of a second list of Close messages that would drift
/// out of step with it. Exhaustive over `ModalId`, so a new detachable
/// modal is a compile error here rather than a silent fall-through to
/// the main window's tool reset.
///
/// `None` is not an omission: `MoveSelection` and `NetColorPalette` have no
/// `OverlayId` and no `OpenOverlays` field — they are part of the
/// `every_modal_claims_escape` gap, and Esc does nothing over their
/// in-window cards either. `ParameterManager` and `ParameterImport` have no
/// `OverlayId` because they have no in-window card; their Esc is answered by
/// `detached_modal_escape_message` directly.
pub(crate) fn modal_overlay_id(modal: crate::app::state::ModalId) -> Option<OverlayId> {
    use crate::app::state::ModalId;
    match modal {
        ModalId::AnnotateDialog => Some(OverlayId::AnnotateDialog),
        ModalId::AnnotateResetConfirm => Some(OverlayId::AnnotateResetConfirm),
        ModalId::ReprefixConfirm => Some(OverlayId::ReprefixConfirm),
        ModalId::ErcDialog => Some(OverlayId::ErcDialog),
        ModalId::Preferences => Some(OverlayId::Preferences),
        ModalId::FindReplace => Some(OverlayId::FindReplace),
        ModalId::RenameDialog => Some(OverlayId::RenameDialog),
        ModalId::RemoveDialog => Some(OverlayId::RemoveDialog),
        ModalId::PrintPreview => Some(OverlayId::PrintPreview),
        ModalId::BomPreview => Some(OverlayId::BomPreview),
        ModalId::EnableVersionControl => Some(OverlayId::EnableVersionControl),
        ModalId::GridProperties => Some(OverlayId::GridProperties),
        ModalId::SelectionFilterCustom => Some(OverlayId::SelectionFilterCustom),
        ModalId::NewProject => Some(OverlayId::NewProject),
        ModalId::About => Some(OverlayId::About),
        ModalId::KeyboardShortcuts => Some(OverlayId::KeyboardShortcuts),
        ModalId::PassiveCalculator => Some(OverlayId::PassiveCalculator),
        ModalId::FirstRunTour => Some(OverlayId::FirstRunTour),
        ModalId::CreateChildSheet => Some(OverlayId::CreateChildSheetConfirm),
        ModalId::ErrorNotice => Some(OverlayId::ErrorNotice),
        ModalId::NetlistIncompletePrompt => Some(OverlayId::NetlistIncompletePrompt),
        ModalId::AutosaveRecovery => Some(OverlayId::AutosaveRecovery),
        ModalId::ProjectCloseConfirm => Some(OverlayId::ProjectCloseConfirm),
        ModalId::AppQuitConfirm => Some(OverlayId::AppQuitConfirm),
        ModalId::LibraryPicker => Some(OverlayId::LibraryPicker),
        ModalId::LibraryEditRow => Some(OverlayId::EditRowModal),
        ModalId::LibraryPrimitivePicker => Some(OverlayId::PrimitivePicker),
        ModalId::LibraryDocumentOptions => Some(OverlayId::DocumentOptions),
        ModalId::LibraryCreateOptions => Some(OverlayId::CreateOptions),
        ModalId::LibraryStockCopy => Some(OverlayId::StockCopy),
        ModalId::LibraryUpdates => Some(OverlayId::LibraryUpdates),
        ModalId::LibraryImport => Some(OverlayId::LibraryImport),
        ModalId::LibraryCloseConfirm => Some(OverlayId::CloseLibraryConfirm),
        ModalId::LibraryDeleteConfirm => Some(OverlayId::DeleteConfirm),
        ModalId::LibraryRecovery => Some(OverlayId::LibraryRecovery),
        ModalId::NetColorCustom => Some(OverlayId::NetColorCustom),
        ModalId::MoveSelection
        | ModalId::NetColorPalette
        | ModalId::ParameterManager
        | ModalId::ParameterImport
        | ModalId::PinImport => None,
    }
}
