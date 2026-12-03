//! First-run panel layout of the Graphite themes: a short Messages dock at
//! the bottom (ERC and History as its other tabs, ERC beside Messages per
//! the #3479 D6 default layout). A saved layout never comes through here.

use super::types::{DockArea, EditorSeeds, PanelPosition};
use crate::panels::PanelKind;

/// Height of the bottom dock in the Graphite design.
pub const GRAPHITE_BOTTOM_HEIGHT: f32 = 208.0;

/// Fresh layout: Projects, Components and Navigator on the left, Properties
/// on the right, Messages, ERC and History at the bottom. Library
/// opens on demand (View menu, Library menu) into its default home.
pub fn graphite_first_run() -> DockArea {
    let mut dock = DockArea::new();
    let layout = [
        (PanelPosition::Left, PanelKind::Projects),
        (PanelPosition::Left, PanelKind::Components),
        (PanelPosition::Left, PanelKind::Navigator),
        (PanelPosition::Right, PanelKind::Properties),
        (PanelPosition::Bottom, PanelKind::Messages),
        (PanelPosition::Bottom, PanelKind::Erc),
        (PanelPosition::Bottom, PanelKind::History),
    ];
    for (position, kind) in layout {
        dock.add_panel(position, kind);
    }
    dock.editor_seeds = EditorSeeds {
        footprint: true,
        symbol: true,
        pcb: true,
        component: true,
    };
    dock
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::PanelSite;

    #[test]
    fn messages_leads_the_bottom_dock() {
        let dock = graphite_first_run();
        assert_eq!(
            dock.locate(PanelKind::Messages),
            Some(PanelSite::Docked(PanelPosition::Bottom, 0))
        );
        assert!(dock.locate(PanelKind::Erc).is_some());
        assert!(dock.locate(PanelKind::History).is_some());
    }

    /// #3479 D6 (the mockup's default layout): a fresh layout docks ERC at
    /// the bottom, a tab behind Messages, and its default home is the
    /// bottom dock too; the right dock opens on Properties alone.
    #[test]
    fn erc_is_a_bottom_dock_tab_behind_messages() {
        let dock = graphite_first_run();
        assert_eq!(
            dock.panel_kinds(PanelPosition::Bottom),
            [PanelKind::Messages, PanelKind::Erc, PanelKind::History]
        );
        assert!(dock.is_frontmost(PanelKind::Messages));
        assert!(!dock.is_frontmost(PanelKind::Erc));
        assert!(
            !dock
                .panel_kinds(PanelPosition::Right)
                .contains(&PanelKind::Erc)
        );
        assert_eq!(
            PanelPosition::default_for(PanelKind::Erc),
            PanelPosition::Bottom
        );
    }
}
