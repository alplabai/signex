//! Test-only popups of the symbol editor, for the app's tests that drive an
//! editor tab (#4039), so they do not name the slice's `state` (layer
//! ratchet, docs/architecture/layer-ratchet.md). The tool is the
//! test-only `symbol::SymbolTool` re-export.

use super::state::{SymbolContextMenuState, SymbolContextTarget};

/// The right-click menu as opened on bare canvas.
pub(crate) fn context_menu_on_empty() -> SymbolContextMenuState {
    SymbolContextMenuState {
        x: 1.0,
        y: 2.0,
        target: SymbolContextTarget::Empty,
        open_submenu: None,
    }
}
