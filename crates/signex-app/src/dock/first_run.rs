//! First-run panel layout of the Graphite themes: a short Messages dock at
//! the bottom with ERC as its other tab, the mockup's default layout
//! (#3479 D6, built in #3515). The board editor adds its own panels on its
//! first tab (`DockArea::seed_for_editor`). A saved layout never comes
//! through here.

use super::types::{DockArea, EditorSeeds, PanelPosition};
use crate::panels::PanelKind;

/// Height of the bottom dock in the Graphite design.
pub const GRAPHITE_BOTTOM_HEIGHT: f32 = 208.0;

/// Fresh layout: Projects, Components and Navigator on the left, Properties
/// on the right, Messages and ERC at the bottom (mockup row 86 draws the
/// bottom dock Messages / ERC / DRC Results; the DRC tab joins it with the
/// first board tab, since it needs a board). Library opens on demand (View
/// menu, Library menu) into its default home.
pub fn graphite_first_run() -> DockArea {
    let mut dock = DockArea::new();
    let layout = [
        (PanelPosition::Left, PanelKind::Projects),
        (PanelPosition::Left, PanelKind::Components),
        (PanelPosition::Left, PanelKind::Navigator),
        (PanelPosition::Right, PanelKind::Properties),
        (PanelPosition::Bottom, PanelKind::Messages),
        (PanelPosition::Bottom, PanelKind::Erc),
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
    use crate::dock::{EditorContext, PanelSite};

    #[test]
    fn messages_leads_the_bottom_dock() {
        let dock = graphite_first_run();
        assert_eq!(
            dock.locate(PanelKind::Messages),
            Some(PanelSite::Docked(PanelPosition::Bottom, 0))
        );
        assert!(dock.locate(PanelKind::Erc).is_some());
        // #3515 (D6): mockup row 86's bottom dock has no History tab.
        assert!(dock.locate(PanelKind::History).is_none());
    }

    /// #3479 D6 (the mockup's default layout): a fresh layout docks ERC at
    /// the bottom, a tab behind Messages, and its default home is the
    /// bottom dock too; the right dock opens on Properties alone.
    #[test]
    fn erc_is_a_bottom_dock_tab_behind_messages() {
        let dock = graphite_first_run();
        assert_eq!(
            dock.panel_kinds(PanelPosition::Bottom),
            [PanelKind::Messages, PanelKind::Erc]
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

    /// #3515 (D6), per editor. Schematic: left Projects / Components /
    /// Navigator, right Properties, bottom Messages / ERC. The first board
    /// tab completes the mockup's board layout: right Properties / Layers /
    /// PCB (mockup row 93), bottom Messages / ERC / DRC (mockup row 86's
    /// "DRC Results"), with Properties and Messages still in front and the
    /// left dock as it was.
    #[test]
    fn a_fresh_layout_is_the_mockups_default_in_each_editor() {
        let mut dock = graphite_first_run();
        let left = [
            PanelKind::Projects,
            PanelKind::Components,
            PanelKind::Navigator,
        ];
        assert_eq!(dock.panel_kinds(PanelPosition::Left), left);
        assert_eq!(
            dock.panel_kinds(PanelPosition::Right),
            [PanelKind::Properties]
        );
        assert_eq!(
            dock.panel_kinds(PanelPosition::Bottom),
            [PanelKind::Messages, PanelKind::Erc]
        );

        dock.seed_for_editor(EditorContext::Pcb);
        assert_eq!(dock.panel_kinds(PanelPosition::Left), left);
        assert!(dock.is_frontmost(PanelKind::Projects));
        assert_eq!(
            dock.panel_kinds(PanelPosition::Right),
            [PanelKind::Properties, PanelKind::Layers, PanelKind::PcbNets]
        );
        assert!(dock.is_frontmost(PanelKind::Properties));
        assert_eq!(
            dock.panel_kinds(PanelPosition::Bottom),
            [PanelKind::Messages, PanelKind::Erc, PanelKind::Drc]
        );
        assert!(dock.is_frontmost(PanelKind::Messages));
        // Each panel the board seeds opens again where the default put it.
        for (kind, home) in [
            (PanelKind::Layers, PanelPosition::Right),
            (PanelKind::PcbNets, PanelPosition::Right),
            (PanelKind::Drc, PanelPosition::Bottom),
        ] {
            assert_eq!(PanelPosition::default_for(kind), home, "{kind:?}");
        }
    }
}
