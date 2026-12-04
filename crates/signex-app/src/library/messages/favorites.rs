//! Messages of the Favorites panel and of the star on a Components panel row
//! (#3504, mockup row 224). Placing from the panel reuses the Components
//! panel's messages (`ComponentsPanelRowPressed`, `ComponentsPanelPlace`).
//! Routed by `dispatch/library/favorites.rs`.

use crate::library::state::ComponentsPanelRowKey;

#[derive(Debug, Clone, PartialEq)]
pub enum FavoritesMsg {
    /// The star of a row was pressed: the component is starred, or
    /// unstarred when it was starred.
    StarToggled(ComponentsPanelRowKey),
    /// Remove was pressed on a favorite that no loaded library has.
    RemoveClicked(ComponentsPanelRowKey),
    /// The search field changed.
    QueryChanged(String),
    /// The Components group heading was pressed: it folds or opens.
    GroupToggled,
    /// The pointer entered a favorite's row.
    RowEntered(ComponentsPanelRowKey),
    /// The pointer left a favorite's row.
    RowExited(ComponentsPanelRowKey),
}
