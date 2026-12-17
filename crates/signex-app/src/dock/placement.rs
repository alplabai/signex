//! Default dock placement — one home region per panel kind.

use super::types::{DockArea, EditorContext, EditorSeeds, FloatingPanel, PanelPosition};
use crate::panels::PanelKind;
use crate::styles::TypeScale;
use crate::styles::typography::DEFAULT_BASE_SIZE;

/// A length that was 1:1 pixels at the default font size, scaled by the
/// default type scale's body size. Compile-time only: it does not follow a
/// UI scale chosen at runtime.
const fn em(px_at_default: f32) -> f32 {
    TypeScale::DEFAULT.body * px_at_default / DEFAULT_BASE_SIZE
}

/// Drop zone depth of a collapsed side rail.
const SIDE_RAIL_ZONE: f32 = em(40.0);
/// Smallest drop zone of an expanded side region.
const SIDE_MIN_ZONE: f32 = em(80.0);
/// Drop zone of a side with no panels in it.
const SIDE_EMPTY_ZONE: f32 = em(140.0);
/// Drop zone depth of a collapsed bottom rail.
const BOTTOM_RAIL_ZONE: f32 = em(32.0);
/// Smallest drop zone of an expanded bottom region.
const BOTTOM_MIN_ZONE: f32 = em(60.0);
/// Drop zone of a bottom region with no panels in it.
const BOTTOM_EMPTY_ZONE: f32 = em(120.0);

/// One dock region as the drop decision sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegionExtent {
    /// Whether the region holds any panel.
    pub occupied: bool,
    /// Whether it is folded to its rail.
    pub collapsed: bool,
    /// Its configured width (side regions) or height (bottom).
    pub size: f32,
}

impl RegionExtent {
    /// Depth of the drop zone, from the window edge inward.
    fn zone(self, rail: f32, min: f32, empty: f32) -> f32 {
        match (self.occupied, self.collapsed) {
            (false, _) => empty,
            (true, true) => rail,
            (true, false) => self.size.max(min),
        }
    }

    /// Depth of the area the preview paints: what the region takes once the
    /// panel lands in it. An empty region opens at its configured size.
    fn preview_depth(self, rail: f32, min: f32) -> f32 {
        match (self.occupied, self.collapsed) {
            (true, true) => rail,
            (true, false) => self.size.max(min),
            (false, _) => self.size,
        }
    }
}

/// Window and dock region extents a drop is decided against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropGeometry {
    pub window: (f32, f32),
    pub left: RegionExtent,
    pub right: RegionExtent,
    pub bottom: RegionExtent,
}

impl DropGeometry {
    /// Depth of the strip the preview covers for `position`.
    pub fn preview_depth(&self, position: PanelPosition) -> f32 {
        match position {
            PanelPosition::Left => self.left.preview_depth(SIDE_RAIL_ZONE, SIDE_MIN_ZONE),
            PanelPosition::Right => self.right.preview_depth(SIDE_RAIL_ZONE, SIDE_MIN_ZONE),
            PanelPosition::Bottom => self.bottom.preview_depth(BOTTOM_RAIL_ZONE, BOTTOM_MIN_ZONE),
        }
    }
}

/// The region a floating `panel` docks into if released where it is, or
/// `None` to stay floating. The one decision behind both the live drop
/// preview and the release, so they cannot disagree. It tests the panel's
/// top-centre (`x + width/2`, `y + height/4`), left edge first.
pub fn drop_target(panel: &FloatingPanel, geometry: &DropGeometry) -> Option<PanelPosition> {
    let (window_w, window_h) = geometry.window;
    let x = panel.x + panel.width / 2.0;
    let y = panel.y + panel.height / 4.0;
    let left = geometry
        .left
        .zone(SIDE_RAIL_ZONE, SIDE_MIN_ZONE, SIDE_EMPTY_ZONE);
    let right = geometry
        .right
        .zone(SIDE_RAIL_ZONE, SIDE_MIN_ZONE, SIDE_EMPTY_ZONE);
    let bottom = geometry
        .bottom
        .zone(BOTTOM_RAIL_ZONE, BOTTOM_MIN_ZONE, BOTTOM_EMPTY_ZONE);
    if x <= left {
        Some(PanelPosition::Left)
    } else if x >= window_w - right {
        Some(PanelPosition::Right)
    } else if y >= window_h - bottom {
        Some(PanelPosition::Bottom)
    } else {
        None
    }
}

impl DockArea {
    /// The drop geometry for a window of `window` size and the configured
    /// region sizes `(left width, right width, bottom height)`.
    pub fn drop_geometry(&self, window: (f32, f32), sizes: (f32, f32, f32)) -> DropGeometry {
        let extent = |position, size| RegionExtent {
            occupied: self.has_panels(position),
            collapsed: self.is_collapsed(position),
            size,
        };
        DropGeometry {
            window,
            left: extent(PanelPosition::Left, sizes.0),
            right: extent(PanelPosition::Right, sizes.1),
            bottom: extent(PanelPosition::Bottom, sizes.2),
        }
    }
}

impl PanelPosition {
    /// The region `kind` opens into when it is not already on screen.
    ///
    /// Every "open panel X" gesture routes through here — the View
    /// menu, the status-bar panel list, an ERC run surfacing its
    /// results, TAB during placement surfacing Properties, re-docking
    /// a floating panel, closing a detached panel window. Before #641
    /// each of those picked its own region, so the same kind could be
    /// docked in all three at once: a panel booted Left, the View menu
    /// added a second one Bottom, and the panel list a third Right.
    ///
    /// The values match the first-run layout (`dock::graphite_first_run`
    /// and the editor seeds below) for the kinds it seeds. Kinds reachable
    /// only from the panel list default to `Right`, which is where
    /// that list used to send everything.
    pub fn default_for(kind: PanelKind) -> Self {
        match kind {
            PanelKind::Projects
            | PanelKind::Components
            | PanelKind::Library
            | PanelKind::SchLibrary
            | PanelKind::FootprintLibrary
            // A sibling tab of Projects (#1308, DECISIONS 2026-11-19).
            | PanelKind::CompiledDesign => PanelPosition::Left,
            // Beside Messages, the mockup's default layout (#3479 D6; DRC
            // as mockup row 86's "DRC Results" tab, #3515).
            PanelKind::Erc | PanelKind::Drc => PanelPosition::Bottom,
            // A wide table, like the mock's bottom dock (#2458).
            PanelKind::CommandLog => PanelPosition::Bottom,
            PanelKind::Navigator
            | PanelKind::Properties
            | PanelKind::Messages
            | PanelKind::Filter
            | PanelKind::ObjectList
            | PanelKind::LayerStack
            | PanelKind::Layers
            // Beside Properties and Layers, mockup row 93 (#3515).
            | PanelKind::PcbNets
            | PanelKind::NetClasses
            | PanelKind::Variants
            | PanelKind::OutputJobs
            | PanelKind::BomStudio
            | PanelKind::Favorites
            | PanelKind::Snippets
            | PanelKind::Todo
            | PanelKind::History
            | PanelKind::NetInspector
            | PanelKind::Unions
            | PanelKind::Modules
            | PanelKind::Annotations
            // Beside the board while routing (mockup row 107).
            | PanelKind::LengthMatching => PanelPosition::Right,
            // The home region the extension registered (#2495).
            PanelKind::Extension(panel) => panel.home(),
        }
    }
}

impl DockArea {
    /// Give a fresh Graphite layout the panels an editor tab needs: the
    /// footprint editor gets Layers and the Library panel (in front) on the
    /// left, the symbol editor the Library panel in front on the left (it
    /// opens on that editor's kind, mockup row 119), the board editor Layers
    /// and its PCB panel behind Properties on the right (mockup row 93) and a
    /// DRC tab behind Messages and ERC at the bottom (mockup row 86; #3479
    /// D6, #3515), the component editor folds the left dock to its rail. Runs once per context and only for a layout
    /// `graphite_first_run` built; a saved layout (the user's own
    /// arrangement) never has a seed owed, so it is never touched.
    pub fn seed_for_editor(&mut self, context: EditorContext) {
        match context {
            EditorContext::Footprint if self.editor_seeds.footprint => {
                self.editor_seeds.footprint = false;
                self.add_panel(PanelPosition::Left, PanelKind::Layers);
                self.show_panel_at(PanelPosition::Left, PanelKind::Library);
            }
            EditorContext::Symbol if self.editor_seeds.symbol => {
                self.editor_seeds.symbol = false;
                self.show_panel_at(PanelPosition::Left, PanelKind::Library);
            }
            EditorContext::Pcb if self.editor_seeds.pcb => {
                self.editor_seeds.pcb = false;
                // Right Properties / Layers / PCB, bottom Messages / ERC /
                // DRC, the mockup's default (#3479 D6, #3515). The DRC
                // results keep their own tab (#2262), not a block at the top
                // of Messages; Properties and Messages stay in front.
                self.add_panel(PanelPosition::Right, PanelKind::Layers);
                self.add_panel(PanelPosition::Right, PanelKind::PcbNets);
                self.add_panel(PanelPosition::Bottom, PanelKind::Drc);
            }
            EditorContext::Component if self.editor_seeds.component => {
                self.editor_seeds.component = false;
                self.left.collapsed = self.has_panels(PanelPosition::Left);
            }
            _ => {}
        }
    }

    /// Owe no editor its default dock: a saved arrangement, like a saved
    /// layout, is the user's own and is never seeded (#3069).
    pub(crate) fn drop_owed_seeds(&mut self) {
        self.editor_seeds = EditorSeeds::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: (f32, f32) = (1200.0, 800.0);

    fn region(occupied: bool, collapsed: bool, size: f32) -> RegionExtent {
        RegionExtent {
            occupied,
            collapsed,
            size,
        }
    }

    fn geometry() -> DropGeometry {
        DropGeometry {
            window: WINDOW,
            left: region(true, false, 250.0),
            right: region(true, false, 300.0),
            bottom: region(true, false, 200.0),
        }
    }

    /// A panel whose drop point (`x + w/2`, `y + h/4`) is `(cx, cy)`.
    fn panel_at(cx: f32, cy: f32) -> FloatingPanel {
        FloatingPanel {
            kind: PanelKind::Messages,
            x: cx - 140.0,
            y: cy - 100.0,
            width: 280.0,
            height: 400.0,
            dragging: true,
        }
    }

    #[test]
    fn expanded_regions_use_their_own_size() {
        let g = geometry();
        assert_eq!(
            drop_target(&panel_at(250.0, 300.0), &g),
            Some(PanelPosition::Left)
        );
        assert_eq!(drop_target(&panel_at(251.0, 300.0), &g), None);
        assert_eq!(
            drop_target(&panel_at(900.0, 300.0), &g),
            Some(PanelPosition::Right)
        );
        assert_eq!(drop_target(&panel_at(899.0, 300.0), &g), None);
        assert_eq!(
            drop_target(&panel_at(600.0, 600.0), &g),
            Some(PanelPosition::Bottom)
        );
        assert_eq!(drop_target(&panel_at(600.0, 599.0), &g), None);
    }

    #[test]
    fn a_narrow_region_still_has_the_minimum_zone() {
        let mut g = geometry();
        g.left = region(true, false, 10.0);
        assert_eq!(
            drop_target(&panel_at(SIDE_MIN_ZONE, 300.0), &g),
            Some(PanelPosition::Left)
        );
        assert_eq!(drop_target(&panel_at(SIDE_MIN_ZONE + 1.0, 300.0), &g), None);
        g.bottom = region(true, false, 10.0);
        let edge = WINDOW.1 - BOTTOM_MIN_ZONE;
        assert_eq!(
            drop_target(&panel_at(600.0, edge), &g),
            Some(PanelPosition::Bottom)
        );
        assert_eq!(drop_target(&panel_at(600.0, edge - 1.0), &g), None);
    }

    #[test]
    fn a_collapsed_region_is_only_its_rail() {
        let mut g = geometry();
        g.left = region(true, true, 250.0);
        g.right = region(true, true, 300.0);
        g.bottom = region(true, true, 200.0);
        assert_eq!(
            drop_target(&panel_at(SIDE_RAIL_ZONE, 300.0), &g),
            Some(PanelPosition::Left)
        );
        assert_eq!(
            drop_target(&panel_at(SIDE_RAIL_ZONE + 1.0, 300.0), &g),
            None
        );
        let right_edge = WINDOW.0 - SIDE_RAIL_ZONE;
        assert_eq!(
            drop_target(&panel_at(right_edge, 300.0), &g),
            Some(PanelPosition::Right)
        );
        assert_eq!(drop_target(&panel_at(right_edge - 1.0, 300.0), &g), None);
        let bottom_edge = WINDOW.1 - BOTTOM_RAIL_ZONE;
        assert_eq!(
            drop_target(&panel_at(600.0, bottom_edge), &g),
            Some(PanelPosition::Bottom)
        );
        assert_eq!(drop_target(&panel_at(600.0, bottom_edge - 1.0), &g), None);
    }

    #[test]
    fn an_empty_region_has_a_generous_zone() {
        let mut g = geometry();
        g.left = region(false, false, 250.0);
        g.right = region(false, false, 300.0);
        g.bottom = region(false, false, 200.0);
        assert_eq!(
            drop_target(&panel_at(SIDE_EMPTY_ZONE, 300.0), &g),
            Some(PanelPosition::Left)
        );
        assert_eq!(
            drop_target(&panel_at(SIDE_EMPTY_ZONE + 1.0, 300.0), &g),
            None
        );
        let right_edge = WINDOW.0 - SIDE_EMPTY_ZONE;
        assert_eq!(
            drop_target(&panel_at(right_edge, 300.0), &g),
            Some(PanelPosition::Right)
        );
        let bottom_edge = WINDOW.1 - BOTTOM_EMPTY_ZONE;
        assert_eq!(
            drop_target(&panel_at(600.0, bottom_edge), &g),
            Some(PanelPosition::Bottom)
        );
        assert_eq!(drop_target(&panel_at(600.0, bottom_edge - 1.0), &g), None);
    }

    #[test]
    fn the_left_edge_wins_a_corner_and_the_middle_floats() {
        let g = geometry();
        assert_eq!(
            drop_target(&panel_at(10.0, 790.0), &g),
            Some(PanelPosition::Left)
        );
        assert_eq!(
            drop_target(&panel_at(1190.0, 790.0), &g),
            Some(PanelPosition::Right)
        );
        assert_eq!(drop_target(&panel_at(600.0, 300.0), &g), None);
    }

    #[test]
    fn the_preview_covers_what_the_region_will_occupy() {
        let mut g = geometry();
        assert_eq!(g.preview_depth(PanelPosition::Left), 250.0);
        g.left = region(true, true, 250.0);
        assert_eq!(g.preview_depth(PanelPosition::Left), SIDE_RAIL_ZONE);
        g.right = region(false, false, 300.0);
        assert_eq!(g.preview_depth(PanelPosition::Right), 300.0);
    }

    #[test]
    fn a_fresh_layout_seeds_each_editor_dock_once() {
        let mut dock = crate::dock::graphite_first_run();
        let bottom = dock.panel_kinds(PanelPosition::Bottom).to_vec();
        dock.seed_for_editor(EditorContext::Footprint);
        assert!(matches!(
            dock.locate(PanelKind::Layers),
            Some(crate::dock::PanelSite::Docked(PanelPosition::Left, _))
        ));
        // Mockup row 119: the footprint editor opens with the Library panel in front.
        assert!(matches!(
            dock.locate(PanelKind::Library),
            Some(crate::dock::PanelSite::Docked(PanelPosition::Left, _))
        ));
        assert!(dock.is_frontmost(PanelKind::Library));
        // The user brings Layers to the front, then opens a symbol tab.
        dock.show_panel(PanelKind::Layers);
        dock.seed_for_editor(EditorContext::Symbol);
        // #2262, mockup row 119: the symbol editor opens with the Library
        // panel as the left tab, and docks nothing at the bottom (mockup row
        // 122: no Pins panel).
        assert!(dock.is_frontmost(PanelKind::Library));
        assert_eq!(dock.panel_kinds(PanelPosition::Bottom), bottom.as_slice());
        // The aliases are never docked.
        assert!(dock.locate(PanelKind::SchLibrary).is_none());
        assert!(dock.locate(PanelKind::FootprintLibrary).is_none());
        // A panel the user closed stays closed on the next tab switch.
        assert!(dock.close_panel(PanelKind::Library));
        dock.seed_for_editor(EditorContext::Symbol);
        dock.seed_for_editor(EditorContext::Footprint);
        assert!(dock.locate(PanelKind::Library).is_none());
    }

    /// #2262: the first component tab of a fresh layout folds the left
    /// dock to its Projects / Components / Navigator rail, once; the user
    /// opening it again is not undone by the next component tab.
    #[test]
    fn a_fresh_layout_folds_the_left_dock_for_the_component_editor_once() {
        let mut dock = crate::dock::graphite_first_run();
        assert!(!dock.is_collapsed(PanelPosition::Left));
        dock.seed_for_editor(EditorContext::Component);
        assert!(dock.is_collapsed(PanelPosition::Left));
        assert!(dock.locate(PanelKind::Projects).is_some());
        dock.update(crate::dock::DockMessage::ToggleCollapse(
            PanelPosition::Left,
        ));
        dock.seed_for_editor(EditorContext::Component);
        assert!(!dock.is_collapsed(PanelPosition::Left));
    }

    #[test]
    fn a_saved_layout_is_never_seeded() {
        let mut dock = DockArea::new();
        dock.seed_for_editor(EditorContext::Component);
        assert!(!dock.is_collapsed(PanelPosition::Left));
        dock.seed_for_editor(EditorContext::Footprint);
        dock.seed_for_editor(EditorContext::Symbol);
        assert!(dock.locate(PanelKind::Layers).is_none());
        assert!(dock.locate(PanelKind::Library).is_none());
        assert!(dock.locate(PanelKind::SchLibrary).is_none());
    }

    /// #2262: a fresh layout's first board tab docks the DRC results as a
    /// tab of their own, behind Messages in the bottom dock (#3479 D6,
    /// #3515: mockup row 86); a saved layout gets none.
    #[test]
    fn a_fresh_layout_docks_a_drc_tab_for_the_board_editor() {
        let mut dock = crate::dock::graphite_first_run();
        let front = dock.is_frontmost(PanelKind::Messages);
        dock.seed_for_editor(EditorContext::Pcb);
        assert!(matches!(
            dock.locate(PanelKind::Drc),
            Some(crate::dock::PanelSite::Docked(PanelPosition::Bottom, _))
        ));
        assert_eq!(dock.is_frontmost(PanelKind::Messages), front);
        assert!(!dock.is_frontmost(PanelKind::Drc));

        let mut saved = DockArea::new();
        saved.seed_for_editor(EditorContext::Pcb);
        assert!(saved.locate(PanelKind::Drc).is_none());
        assert!(saved.locate(PanelKind::Layers).is_none());
        assert!(saved.locate(PanelKind::PcbNets).is_none());
    }

    /// #1259: the Object List opens as a tab of the group that holds
    /// Properties and Navigator.
    #[test]
    fn the_object_list_opens_beside_properties_and_navigator() {
        let home = PanelPosition::default_for(PanelKind::ObjectList);
        assert_eq!(home, PanelPosition::default_for(PanelKind::Properties));
        assert_eq!(home, PanelPosition::default_for(PanelKind::Navigator));

        let mut dock = crate::dock::graphite_first_run();
        dock.show_panel_at(home, PanelKind::ObjectList);
        let tabs = dock.panel_kinds(home);
        assert!(tabs.contains(&PanelKind::Properties));
        assert!(tabs.contains(&PanelKind::ObjectList));
    }
}
