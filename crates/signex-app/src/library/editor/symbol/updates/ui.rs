//! Symbol editor — toolbar / active-bar / selection-filter UI update logic.

use super::{SymEditor, commit_or_discard_polygon};
use crate::library::messages::{SymbolEditorMsg, SymbolToolMsg};

pub(super) fn apply_symbol_ui(editor: &mut SymEditor, msg: SymbolEditorMsg) {
    use crate::library::editor::symbol::canvas::SymbolTool;
    match msg {
        SymbolEditorMsg::SetTool(tool) => {
            let new_tool = match tool {
                SymbolToolMsg::Select => SymbolTool::Select,
                SymbolToolMsg::AddPin => SymbolTool::AddPin,
                SymbolToolMsg::PlaceRectangle => SymbolTool::PlaceRectangle,
                SymbolToolMsg::PlaceLine => SymbolTool::PlaceLine,
                SymbolToolMsg::PlaceCircle => SymbolTool::PlaceCircle,
                SymbolToolMsg::PlaceArc => SymbolTool::PlaceArc,
                SymbolToolMsg::PlaceText => SymbolTool::PlaceText,
                SymbolToolMsg::PlacePolygon => SymbolTool::PlacePolygon,
                SymbolToolMsg::PlaceBezier => SymbolTool::PlaceBezier,
                SymbolToolMsg::PlacePie => SymbolTool::PlacePie,
                SymbolToolMsg::PlaceEllipticalArc => SymbolTool::PlaceEllipticalArc,
                SymbolToolMsg::PlaceRoundRectangle => SymbolTool::PlaceRoundRectangle,
            };
            // A Bezier needs all four clicks: leaving the tool drops the
            // partial curve rather than placing one.
            if editor.gui.tool == SymbolTool::PlaceBezier && new_tool != SymbolTool::PlaceBezier {
                editor.gui.polygon_vertices.clear();
                editor.gui.canvas_cache.clear();
            }
            // Footprint parity ("leaving Place Polygon commits (>= 3
            // vertices) / discards it (< 3)"): flush the in-flight
            // stash HERE, synchronously, in the same handler that
            // changes `editor.tool` — not deferred to a later canvas
            // event. `editor.polygon_vertices` lives on this
            // document's own editor model, so there's no cross-tab
            // window: switching to a footprint/schematic tab or a
            // different `.snxsym` tab can never see, let alone
            // mis-commit, another document's in-flight stash.
            if editor.gui.tool == SymbolTool::PlacePolygon
                && new_tool != SymbolTool::PlacePolygon
                && !editor.gui.polygon_vertices.is_empty()
            {
                commit_or_discard_polygon(editor);
            }
            // Any real change ends the half-placed gesture on the canvas.
            if editor.gui.tool != new_tool {
                editor.gui.tool_epoch = editor.gui.tool_epoch.wrapping_add(1);
                editor.gui.canvas_cache.clear();
            }
            editor.gui.tool = new_tool;
            editor.gui.active_bar_menu = None;
        }
        SymbolEditorMsg::ToggleActiveBarMenu(menu) => {
            editor.gui.active_bar_menu = match editor.gui.active_bar_menu {
                Some(m) if m == menu => None,
                _ => Some(menu),
            };
        }
        SymbolEditorMsg::CloseActiveBarMenu => {
            editor.gui.active_bar_menu = None;
        }
        SymbolEditorMsg::ActiveBarStub(label) => {
            crate::diagnostics::log_info(unbuilt_row_note(label));
            editor.gui.active_bar_menu = None;
        }
        SymbolEditorMsg::ToggleSelectionFilter(kind) => {
            editor.gui.selection_filter.toggle(kind);
            editor.gui.canvas_cache.clear();
        }
        SymbolEditorMsg::AllFiltersPicked | SymbolEditorMsg::NoFiltersPicked => {
            let all = matches!(msg, SymbolEditorMsg::AllFiltersPicked);
            editor.gui.selection_filter.set_all(all);
            editor.gui.canvas_cache.clear();
        }
        SymbolEditorMsg::PinTypePicked(pin_type) => {
            // Sticky (mockup row 141): the type stays for every following
            // pin; picking the checked type again goes back to unclassified.
            if editor.gui.pin_type == Some(pin_type) {
                editor.gui.pin_type = None;
                editor.gui.active_bar_menu = None;
            } else {
                editor.gui.pin_type = Some(pin_type);
                apply_symbol_ui(editor, SymbolEditorMsg::SetTool(SymbolToolMsg::AddPin));
            }
        }
        _ => {}
    }
}

/// The Messages line of an active bar row with no tool yet.
fn unbuilt_row_note(label: &str) -> String {
    format!("Symbol active bar: {label} — coming soon")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::editor::symbol::canvas::SymbolTool;
    use crate::library::editor::symbol::updates::apply_symbol_primitive_edit;
    use signex_library::{Symbol, SymbolFile};
    use std::path::PathBuf;

    fn new_editor(name: &str) -> SymEditor {
        SymEditor::new(
            PathBuf::from(format!("{name}.snxsym")),
            SymbolFile::from_symbol(Symbol::empty(name)),
        )
    }

    #[test]
    fn an_unbuilt_row_says_only_that_it_is_coming() {
        assert_eq!(
            unbuilt_row_note("Bezier"),
            "Symbol active bar: Bezier — coming soon"
        );
    }

    /// Footprint parity: switching the tool away from `PlacePolygon`
    /// with >= 3 vertices collected commits synchronously, in the
    /// same handler that changes `editor.tool` — no separate message
    /// round-trip.
    #[test]
    fn set_tool_away_from_polygon_commits_synchronously() {
        let mut editor = new_editor("A");
        editor.gui.tool = SymbolTool::PlacePolygon;
        editor.gui.polygon_vertices = vec![(0.0, 0.0), (4.0, 0.0), (2.0, 3.0)];

        apply_symbol_ui(&mut editor, SymbolEditorMsg::SetTool(SymbolToolMsg::Select));

        assert_eq!(editor.gui.tool, SymbolTool::Select);
        assert_eq!(
            editor.primitive().graphics.len(),
            1,
            "stash committed on tool switch"
        );
        assert_eq!(editor.draft.history.undo_len(), 1);
        assert!(editor.gui.polygon_vertices.is_empty());
    }

    /// Switching away from `PlacePolygon` with < 3 vertices discards
    /// the stash — no graphic, no undo entry.
    #[test]
    fn set_tool_away_from_polygon_discards_short_stash() {
        let mut editor = new_editor("A");
        editor.gui.tool = SymbolTool::PlacePolygon;
        editor.gui.polygon_vertices = vec![(0.0, 0.0), (4.0, 0.0)];

        apply_symbol_ui(&mut editor, SymbolEditorMsg::SetTool(SymbolToolMsg::Select));

        assert!(editor.primitive().graphics.is_empty());
        assert_eq!(editor.draft.history.undo_len(), 0);
        assert!(editor.gui.polygon_vertices.is_empty());
    }

    /// Regression for the cross-tab corruption class this fix
    /// replaces (the vertex stash used to live on the canvas
    /// `Program::State`, which iced reuses across `.snxsym` tabs).
    /// The stash now lives on each document's own `SymbolDocument`,
    /// so two independent editors — standing in for two open tabs —
    /// never share it: placing vertices and switching tools on editor
    /// A must not create, touch, or leak into editor B in any way.
    #[test]
    fn polygon_stash_never_crosses_between_two_editors() {
        let mut editor_a = new_editor("A");
        let mut editor_b = new_editor("B");

        editor_a.gui.tool = SymbolTool::PlacePolygon;
        apply_symbol_primitive_edit(
            &mut editor_a,
            SymbolEditorMsg::PolygonClick { x: 0.0, y: 0.0 },
        );
        apply_symbol_primitive_edit(
            &mut editor_a,
            SymbolEditorMsg::PolygonClick { x: 4.0, y: 0.0 },
        );
        apply_symbol_primitive_edit(
            &mut editor_a,
            SymbolEditorMsg::PolygonClick { x: 2.0, y: 3.0 },
        );

        // Simulate the bug scenario's "click tab B" — but B is now a
        // wholly separate `SymbolDocument`, not a shared canvas
        // widget slot, so there's nothing for B's first event to
        // observe from A.
        apply_symbol_primitive_edit(
            &mut editor_b,
            SymbolEditorMsg::SetTool(SymbolToolMsg::Select),
        );

        assert!(
            editor_b.gui.polygon_vertices.is_empty(),
            "B never saw A's in-flight stash"
        );
        assert!(
            editor_b.primitive().graphics.is_empty(),
            "B's symbol stays untouched"
        );
        assert_eq!(
            editor_b.draft.history.undo_len(),
            0,
            "B never pushed an undo entry"
        );

        // A's own (still-pending) tool switch now correctly commits
        // A's — and only A's — polygon.
        apply_symbol_primitive_edit(
            &mut editor_a,
            SymbolEditorMsg::SetTool(SymbolToolMsg::Select),
        );
        assert_eq!(editor_a.primitive().graphics.len(), 1);
        assert_eq!(editor_a.draft.history.undo_len(), 1);
    }

    /// Mockup row 141 (accepted 2026-11-24): a type picked in the Place Pin
    /// dropdown arms Place Pin and stays for every following pin.
    #[test]
    fn a_picked_pin_type_stays_for_every_following_pin() {
        use signex_types::schematic::PinDirection;
        let mut editor = new_editor("A");
        editor.gui.active_bar_menu =
            Some(crate::library::editor::symbol::state::SymActiveBarMenu::Pin);

        apply_symbol_primitive_edit(
            &mut editor,
            SymbolEditorMsg::PinTypePicked(PinDirection::Output),
        );
        assert_eq!(editor.gui.pin_type, Some(PinDirection::Output));
        assert_eq!(editor.gui.tool, SymbolTool::AddPin, "Place Pin is armed");
        assert_eq!(editor.gui.active_bar_menu, None, "the menu closes");

        apply_symbol_primitive_edit(&mut editor, SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 });
        apply_symbol_primitive_edit(&mut editor, SymbolEditorMsg::AddPin { x: 0.0, y: 5.0 });
        let types: Vec<PinDirection> = editor
            .primitive()
            .pins
            .iter()
            .map(|p| p.electrical)
            .collect();
        assert_eq!(types, [PinDirection::Output, PinDirection::Output]);
    }

    /// With no type picked, a placed pin is unclassified; picking the
    /// checked type again goes back to that.
    #[test]
    fn picking_the_checked_type_again_places_unclassified_pins() {
        use signex_types::schematic::PinDirection;
        let mut editor = new_editor("A");
        apply_symbol_primitive_edit(&mut editor, SymbolEditorMsg::AddPin { x: 0.0, y: 0.0 });

        apply_symbol_primitive_edit(
            &mut editor,
            SymbolEditorMsg::PinTypePicked(PinDirection::Passive),
        );
        apply_symbol_primitive_edit(
            &mut editor,
            SymbolEditorMsg::PinTypePicked(PinDirection::Passive),
        );
        assert_eq!(editor.gui.pin_type, None);
        apply_symbol_primitive_edit(&mut editor, SymbolEditorMsg::AddPin { x: 0.0, y: 5.0 });

        let types: Vec<PinDirection> = editor
            .primitive()
            .pins
            .iter()
            .map(|p| p.electrical)
            .collect();
        assert_eq!(
            types,
            [PinDirection::Unclassified, PinDirection::Unclassified]
        );
    }
}
