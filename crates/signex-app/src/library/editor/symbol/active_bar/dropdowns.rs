//! v0.13 — SchLib (.snxsym) editor active-bar dropdown menu
//! definitions.
//!
//! Each `SymActiveBarMenu` variant maps to a function that returns a
//! list of `DropdownEntry<LibraryMessage>` rows. Rendering lives in
//! `signex_widgets::active_bar_dropdown::view`; the chevron-trigger
//! buttons + overlay positioning are owned by `symbol/active_bar.rs`.
//!
//! Wiring philosophy mirrors the footprint editor: items that map to
//! existing primitives (Selection Filter pills, Shape tools) emit the
//! real `SymbolEditorMsg`; items that need new primitives emit
//! `SymbolActiveBarStub` so the action logs a "coming soon" warn and
//! dismisses the menu cleanly.

use std::path::PathBuf;

use signex_i18n::{I18n, MessageId, ids, t};
use signex_types::schematic::PinDirection;
use signex_types::theme::ThemeId;
use signex_widgets::active_bar_dropdown::{DropdownEntry, DropdownItem};

use crate::icons as ic;
use crate::library::editor::symbol::canvas::SymbolTool;
use crate::library::editor::symbol::state::{
    SymActiveBarMenu, SymbolFilterKind, SymbolSelectionFilter,
};
use crate::library::messages::{LibraryMessage, PrimitiveEdit, SymbolEditorMsg, SymbolToolMsg};

/// Default type / spacing scales; equal to the old literals at the default size.
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// Convenience: route a `SymbolEditorMsg` to the editor at `path`.
fn sym(path: PathBuf, msg: SymbolEditorMsg) -> LibraryMessage {
    LibraryMessage::PrimitiveEditorEvent {
        path,
        msg: PrimitiveEdit::Symbol(msg),
    }
}

/// "Coming soon" stub item with no icon.
fn stub(label: &'static str, path: PathBuf) -> DropdownItem<LibraryMessage> {
    DropdownItem::new(label, sym(path, SymbolEditorMsg::ActiveBarStub(label)))
}

/// Stub item with an icon for visual recognition.
fn stub_with_icon(
    label: &'static str,
    path: PathBuf,
    icon: iced::widget::svg::Handle,
) -> DropdownItem<LibraryMessage> {
    DropdownItem::new(label, sym(path, SymbolEditorMsg::ActiveBarStub(label))).icon(icon)
}

/// A dropdown section header, shown in capitals like the board bar's
/// group headers (mockup row 141).
fn section_header(i18n: &I18n, id: MessageId) -> DropdownEntry<LibraryMessage> {
    DropdownEntry::Header(i18n.upper_for_display(&t!(i18n, id).into_string()))
}

/// Build the entries for the dropdown matching `menu`. `tid` resolves
/// the per-theme accent tint on each SVG icon (icons reuse the
/// schematic active bar's icon set for visual consistency across
/// editors).
pub fn entries(
    menu: SymActiveBarMenu,
    selection_filter: SymbolSelectionFilter,
    active_tool: SymbolTool,
    pin_type: Option<PinDirection>,
    path: PathBuf,
    tid: ThemeId,
    i18n: &I18n,
) -> Vec<DropdownEntry<LibraryMessage>> {
    match menu {
        SymActiveBarMenu::Filter => filter_entries(selection_filter, path),
        SymActiveBarMenu::Snap => snap_entries(path),
        SymActiveBarMenu::Place => place_entries(path, tid),
        SymActiveBarMenu::Select => select_entries(path, tid),
        SymActiveBarMenu::Align => align_entries(path, tid),
        SymActiveBarMenu::Pin => pin_entries(active_tool, pin_type, path, i18n),
        SymActiveBarMenu::Text => text_entries(active_tool, path, tid),
        SymActiveBarMenu::Shapes => shapes_entries(active_tool, path, tid, i18n),
    }
}

fn filter_entries(f: SymbolSelectionFilter, path: PathBuf) -> Vec<DropdownEntry<LibraryMessage>> {
    use SymbolFilterKind as K;
    use iced::widget::{column, container, row};
    use iced::{Color, Length, Widget as _};
    use signex_widgets::active_bar_dropdown::chip_btn;

    let chip_border = Color::from_rgba8(0xE7, 0x8B, 0x2A, 1.0);

    let make_chip = |label: &'static str, kind: K| -> iced::Element<'static, LibraryMessage> {
        chip_btn(
            label,
            LibraryMessage::PrimitiveEditorEvent {
                path: path.clone(),
                msg: PrimitiveEdit::Symbol(SymbolEditorMsg::ToggleSelectionFilter(kind)),
            },
            f.get(kind),
            chip_border,
        )
    };

    // All-On / All-Off toggle.
    let all_on = K::ALTIUM_PILLS.iter().all(|k| f.get(*k));
    let all_btn = chip_btn(
        if all_on { "All - On" } else { "All - Off" },
        LibraryMessage::PrimitiveEditorEvent {
            path: path.clone(),
            msg: PrimitiveEdit::Symbol(SymbolEditorMsg::ActiveBarStub("All filters")),
        },
        all_on,
        chip_border,
    );

    let layout = column![
        container(row![all_btn].spacing(SP.s).align_y(iced::Alignment::Center))
            .padding([SP.s, SP.m]),
        container(
            row![
                make_chip("Pins", K::Pins),
                make_chip("Drawings", K::Drawings),
                make_chip("Texts", K::Texts),
                make_chip("Designators", K::Designators),
            ]
            .spacing(SP.s)
            .align_y(iced::Alignment::Center),
        )
        .padding([SP.s, SP.m]),
        container(
            row![
                make_chip("Values", K::Values),
                make_chip("Parameters", K::Parameters),
                make_chip("Other", K::Other),
            ]
            .spacing(SP.s)
            .align_y(iced::Alignment::Center),
        )
        .padding([SP.s, SP.m]),
    ]
    .spacing(0)
    .width(Length::Shrink);

    vec![DropdownEntry::Custom(layout.boxed())]
}

fn snap_entries(path: PathBuf) -> Vec<DropdownEntry<LibraryMessage>> {
    // SchLib snap surface is simpler than footprint — pin tips, line
    // endpoints, arc centres, text origins. All stubs until the
    // SchLib snap subsystem ships.
    vec![
        DropdownEntry::Header("Snap targets".into()),
        DropdownEntry::Item(DropdownItem::new(
            "Pin Tips",
            LibraryMessage::PrimitiveEditorEvent {
                path: path.clone(),
                msg: PrimitiveEdit::Symbol(SymbolEditorMsg::ActiveBarStub("Snap → Pin Tips")),
            },
        )),
        DropdownEntry::Item(DropdownItem::new(
            "Line Endpoints",
            LibraryMessage::PrimitiveEditorEvent {
                path: path.clone(),
                msg: PrimitiveEdit::Symbol(SymbolEditorMsg::ActiveBarStub("Snap → Line Endpoints")),
            },
        )),
        DropdownEntry::Item(DropdownItem::new(
            "Arc Centres",
            LibraryMessage::PrimitiveEditorEvent {
                path: path.clone(),
                msg: PrimitiveEdit::Symbol(SymbolEditorMsg::ActiveBarStub("Snap → Arc Centres")),
            },
        )),
        DropdownEntry::Item(DropdownItem::new(
            "Text Origins",
            LibraryMessage::PrimitiveEditorEvent {
                path,
                msg: PrimitiveEdit::Symbol(SymbolEditorMsg::ActiveBarStub("Snap → Text Origins")),
            },
        )),
    ]
}

fn place_entries(path: PathBuf, tid: ThemeId) -> Vec<DropdownEntry<LibraryMessage>> {
    // #426 — a symbol has no separate move tool: dragging a pin or a
    // graphic under the Select tool IS the move, exactly like the
    // footprint editor (see `footprint::active_bar_dropdowns::
    // place_entries`'s "no ratlines" comment) — a symbol has no
    // ratsnest connectivity to preserve either, so Move arms Select
    // directly rather than routing through `ActiveBarStub`. `Drag`
    // stays a stub for now (Altium's Move/Drag split on whether
    // connected wires stretch with the move — the schematic wiring
    // side of that distinction isn't decided yet for SchLib).
    vec![
        DropdownEntry::Item(
            DropdownItem::new(
                "Move",
                sym(
                    path.clone(),
                    SymbolEditorMsg::SetTool(SymbolToolMsg::Select),
                ),
            )
            .icon(ic::icon_dd_move(tid)),
        ),
        DropdownEntry::Item(stub_with_icon("Drag", path.clone(), ic::icon_dd_drag(tid))),
        DropdownEntry::Separator,
        DropdownEntry::Item(stub_with_icon(
            "Move Selection",
            path.clone(),
            ic::icon_dd_move_sel(tid),
        )),
        DropdownEntry::Item(stub_with_icon(
            "Move Selection by X, Y…",
            path.clone(),
            ic::icon_dd_move_xy(tid),
        )),
        DropdownEntry::Item(stub_with_icon(
            "Rotate Selection",
            path.clone(),
            ic::icon_dd_rotate(tid),
        )),
        DropdownEntry::Item(stub_with_icon(
            "Flip Selection",
            path,
            ic::icon_dd_flip_x(tid),
        )),
    ]
}

fn select_entries(path: PathBuf, tid: ThemeId) -> Vec<DropdownEntry<LibraryMessage>> {
    vec![
        DropdownEntry::Item(stub("Select overlapped", path.clone())),
        DropdownEntry::Item(stub("Select next", path.clone())),
        DropdownEntry::Item(stub_with_icon(
            "Lasso Select",
            path.clone(),
            ic::icon_dd_select_lasso(tid),
        )),
        DropdownEntry::Separator,
        DropdownEntry::Item(stub_with_icon(
            "Inside Area",
            path.clone(),
            ic::icon_dd_select_inside(tid),
        )),
        DropdownEntry::Item(stub_with_icon(
            "Outside Area",
            path.clone(),
            ic::icon_dd_select_outside(tid),
        )),
        DropdownEntry::Item(stub("Touching Rectangle", path.clone())),
        DropdownEntry::Item(stub("Touching Line", path.clone())),
        DropdownEntry::Separator,
        DropdownEntry::Item(stub_with_icon(
            "All",
            path.clone(),
            ic::icon_dd_select_all(tid),
        )),
        DropdownEntry::Separator,
        DropdownEntry::Item(stub_with_icon(
            "Toggle Selection",
            path,
            ic::icon_dd_select_toggle(tid),
        )),
    ]
}

fn align_entries(path: PathBuf, tid: ThemeId) -> Vec<DropdownEntry<LibraryMessage>> {
    // Same Altium align/distribute set as the footprint editor —
    // align/distribute is a graphics-agnostic operation.
    vec![
        DropdownEntry::Item(stub_with_icon(
            "Align…",
            path.clone(),
            ic::icon_dd_align_menu(tid),
        )),
        DropdownEntry::Separator,
        DropdownEntry::Item(stub_with_icon(
            "Align Left",
            path.clone(),
            ic::icon_dd_align_left(tid),
        )),
        DropdownEntry::Item(stub_with_icon(
            "Align Right",
            path.clone(),
            ic::icon_dd_align_right(tid),
        )),
        DropdownEntry::Item(stub_with_icon(
            "Align Horizontal Centers",
            path.clone(),
            ic::icon_dd_align_hcenter(tid),
        )),
        DropdownEntry::Item(stub_with_icon(
            "Distribute Horizontally",
            path.clone(),
            ic::icon_dd_dist_horiz(tid),
        )),
        DropdownEntry::Separator,
        DropdownEntry::Item(stub_with_icon(
            "Align Top",
            path.clone(),
            ic::icon_dd_align_top(tid),
        )),
        DropdownEntry::Item(stub_with_icon(
            "Align Bottom",
            path.clone(),
            ic::icon_dd_align_bottom(tid),
        )),
        DropdownEntry::Item(stub_with_icon(
            "Align Vertical Centers",
            path.clone(),
            ic::icon_dd_align_vcenter(tid),
        )),
        DropdownEntry::Item(stub_with_icon(
            "Distribute Vertically",
            path.clone(),
            ic::icon_dd_dist_vert(tid),
        )),
        DropdownEntry::Separator,
        // #426 — real implementation: snaps every pin/graphic named by
        // the current selection onto the symbol canvas's snap grid.
        DropdownEntry::Item(
            DropdownItem::new(
                "Align To Grid",
                sym(path, SymbolEditorMsg::AlignSelectedToGrid),
            )
            .icon(ic::icon_dd_align_grid(tid)),
        ),
    ]
}

/// The pin types the Place Pin dropdown offers (mockup row 141); the
/// Properties panel offers every `PinDirection`.
const PIN_TYPES: [PinDirection; 5] = [
    PinDirection::Input,
    PinDirection::Output,
    PinDirection::Passive,
    PinDirection::Bidirectional,
    PinDirection::PowerInput,
];

fn pin_entries(
    active_tool: SymbolTool,
    pin_type: Option<PinDirection>,
    path: PathBuf,
    i18n: &I18n,
) -> Vec<DropdownEntry<LibraryMessage>> {
    // A picked type is sticky: it stays for every following pin and shows
    // checked (accepted 2026-11-24, mockup row 141).
    let mut entries = vec![
        DropdownEntry::Item(
            DropdownItem::new(
                "Place Pin",
                sym(
                    path.clone(),
                    SymbolEditorMsg::SetTool(SymbolToolMsg::AddPin),
                ),
            )
            .checked(active_tool == SymbolTool::AddPin),
        ),
        DropdownEntry::Separator,
        section_header(i18n, ids::EDITORS_SYMBOL_BAR_PIN_TYPE),
    ];
    entries.extend(PIN_TYPES.into_iter().map(|kind| {
        DropdownEntry::Item(
            DropdownItem::new(
                kind.label(),
                sym(path.clone(), SymbolEditorMsg::PinTypePicked(kind)),
            )
            .checked(pin_type == Some(kind)),
        )
    }));
    entries
}

fn text_entries(
    active_tool: SymbolTool,
    path: PathBuf,
    tid: ThemeId,
) -> Vec<DropdownEntry<LibraryMessage>> {
    vec![
        DropdownEntry::Item(
            DropdownItem::new(
                "String",
                sym(
                    path.clone(),
                    SymbolEditorMsg::SetTool(SymbolToolMsg::PlaceText),
                ),
            )
            .icon(ic::icon_dd_text_string(tid))
            .checked(active_tool == SymbolTool::PlaceText),
        ),
        DropdownEntry::Item(stub_with_icon(
            "Text Frame",
            path,
            ic::icon_dd_text_frame(tid),
        )),
    ]
}

fn shapes_entries(
    active_tool: SymbolTool,
    path: PathBuf,
    tid: ThemeId,
    i18n: &I18n,
) -> Vec<DropdownEntry<LibraryMessage>> {
    // Mockup row 141: the armed tool's row is the current choice, drawn
    // with the `selected` fill and ink and no check mark.
    let row = |label: &'static str, tool: SymbolToolMsg, armed: SymbolTool| {
        DropdownItem::new(label, sym(path.clone(), SymbolEditorMsg::SetTool(tool)))
            .selected(active_tool == armed)
    };
    let shape = |label: &'static str,
                 tool: SymbolToolMsg,
                 armed: SymbolTool,
                 icon: iced::widget::svg::Handle|
     -> DropdownEntry<LibraryMessage> {
        DropdownEntry::Item(row(label, tool, armed).icon(icon))
    };
    vec![
        section_header(i18n, ids::EDITORS_SYMBOL_BAR_SHAPES),
        shape(
            "Line",
            SymbolToolMsg::PlaceLine,
            SymbolTool::PlaceLine,
            ic::icon_dd_line(tid),
        ),
        shape(
            "Arc",
            SymbolToolMsg::PlaceArc,
            SymbolTool::PlaceArc,
            ic::icon_dd_arc(tid),
        ),
        shape(
            "Elliptical Arc",
            SymbolToolMsg::PlaceEllipticalArc,
            SymbolTool::PlaceEllipticalArc,
            ic::icon_dd_elliptical_arc(tid),
        ),
        shape(
            "Bezier",
            SymbolToolMsg::PlaceBezier,
            SymbolTool::PlaceBezier,
            ic::icon_dd_bezier(tid),
        ),
        shape(
            "Polygon",
            SymbolToolMsg::PlacePolygon,
            SymbolTool::PlacePolygon,
            ic::icon_dd_polygon(tid),
        ),
        shape(
            "Rectangle",
            SymbolToolMsg::PlaceRectangle,
            SymbolTool::PlaceRectangle,
            ic::icon_dd_rect(tid),
        ),
        shape(
            "Round Rectangle",
            SymbolToolMsg::PlaceRoundRectangle,
            SymbolTool::PlaceRoundRectangle,
            ic::icon_dd_round_rect(tid),
        ),
        shape(
            "Ellipse / Circle",
            SymbolToolMsg::PlaceCircle,
            SymbolTool::PlaceCircle,
            ic::icon_dd_circle(tid),
        ),
        shape(
            "Pie Chart",
            SymbolToolMsg::PlacePie,
            SymbolTool::PlacePie,
            ic::icon_dd_pie(tid),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_i18n::menu_ids;
    use signex_types::theme::ThemeId;

    /// Look up a dropdown row by its exact label — robust against the
    /// row's position shifting as sibling stub rows are wired up.
    fn item_msg<'a>(
        entries: &'a [DropdownEntry<LibraryMessage>],
        label: &str,
    ) -> &'a SymbolEditorMsg {
        let item = entries
            .iter()
            .find_map(|e| match e {
                DropdownEntry::Item(item) if item.label == label => Some(item),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no dropdown row labelled {label:?}"));
        match item
            .on_press
            .as_ref()
            .unwrap_or_else(|| panic!("row {label:?} has no left-click action"))
        {
            LibraryMessage::PrimitiveEditorEvent {
                msg: PrimitiveEdit::Symbol(sym_msg),
                ..
            } => sym_msg,
            _ => panic!("expected a Symbol primitive-editor event on row {label:?}"),
        }
    }

    /// #426 — the Place dropdown's "Move" row used to be a dead
    /// `ActiveBarStub("Move")`. It now arms the Select tool, same
    /// decision recorded on `place_entries`'s doc comment.
    #[test]
    fn place_move_row_arms_select_tool() {
        let entries = place_entries(PathBuf::from("t.snxsym"), ThemeId::GraphiteLight);
        assert!(matches!(
            item_msg(&entries, "Move"),
            SymbolEditorMsg::SetTool(SymbolToolMsg::Select)
        ));
    }

    /// #426 — the Align dropdown's "Align To Grid" row used to be a
    /// dead `ActiveBarStub`. It now dispatches the real
    /// `AlignSelectedToGrid` snap.
    #[test]
    fn align_to_grid_row_snaps_selection() {
        let entries = align_entries(PathBuf::from("t.snxsym"), ThemeId::GraphiteLight);
        assert!(matches!(
            item_msg(&entries, "Align To Grid"),
            SymbolEditorMsg::AlignSelectedToGrid
        ));
    }

    /// #596 — Snap rows used to hardcode an empty path, so the
    /// dispatcher never found the tab and the stubs stayed inert.
    /// Contract: header + four stub rows, fixed order/labels/payloads,
    /// each row routes the real tab path.
    #[test]
    fn snap_entries_route_tab_path_and_preserve_stub_contract() {
        let tab = PathBuf::from("t.snxsym");
        let entries = snap_entries(tab.clone());
        assert_eq!(entries.len(), 5, "header + four snap rows");

        match &entries[0] {
            DropdownEntry::Header(h) => assert_eq!(h, "Snap targets"),
            _ => panic!("expected Header at index 0"),
        }

        let expected = [
            ("Pin Tips", "Snap → Pin Tips"),
            ("Line Endpoints", "Snap → Line Endpoints"),
            ("Arc Centres", "Snap → Arc Centres"),
            ("Text Origins", "Snap → Text Origins"),
        ];
        for (i, (label, stub)) in expected.iter().enumerate() {
            let DropdownEntry::Item(item) = &entries[i + 1] else {
                panic!("expected Item at index {}", i + 1);
            };
            assert_eq!(item.label, *label);
            match item.on_press.as_ref() {
                Some(LibraryMessage::PrimitiveEditorEvent {
                    path,
                    msg: PrimitiveEdit::Symbol(SymbolEditorMsg::ActiveBarStub(payload)),
                }) => {
                    assert_eq!(path, &tab, "row {label:?} must route the tab path");
                    assert_eq!(payload, stub);
                }
                other => panic!("row {label:?}: expected routed ActiveBarStub, got {other:?}"),
            }
        }
    }

    /// Mockup row 141: the Shapes menu is one list in the drawn order, with
    /// no divider.
    #[test]
    fn shapes_menu_is_one_list_in_the_drawn_order() {
        let i18n = I18n::en_us();
        let entries = shapes_entries(
            SymbolTool::Select,
            PathBuf::from("t.snxsym"),
            ThemeId::GraphiteDark,
            &i18n,
        );
        assert!(
            !entries
                .iter()
                .any(|e| matches!(e, DropdownEntry::Separator))
        );
        let labels: Vec<&str> = entries
            .iter()
            .filter_map(|e| match e {
                DropdownEntry::Item(item) => Some(item.label.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            labels,
            [
                "Line",
                "Arc",
                "Elliptical Arc",
                "Bezier",
                "Polygon",
                "Rectangle",
                "Round Rectangle",
                "Ellipse / Circle",
                "Pie Chart",
            ]
        );
    }

    /// #3306: every Shapes row carries a glyph, in both themes. Round Rectangle
    /// and Elliptical Arc reuse the schematic menu's glyphs; Pie Chart has its own.
    #[test]
    fn every_shapes_row_carries_a_glyph() {
        let i18n = I18n::en_us();
        for tid in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let entries = shapes_entries(SymbolTool::Select, PathBuf::from("t.snxsym"), tid, &i18n);
            let icon_of = |label: &str| {
                entries
                    .iter()
                    .find_map(|e| match e {
                        DropdownEntry::Item(item) if item.label == label => item.icon.clone(),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{label} has no glyph"))
            };
            for entry in &entries {
                if let DropdownEntry::Item(item) = entry {
                    assert!(item.icon.is_some(), "{} has a glyph", item.label);
                }
            }
            assert_eq!(icon_of("Elliptical Arc"), ic::icon_dd_elliptical_arc(tid));
            assert_ne!(icon_of("Elliptical Arc"), icon_of("Arc"));
            assert_eq!(icon_of("Round Rectangle"), ic::icon_dd_round_rect(tid));
            assert_eq!(icon_of("Pie Chart"), ic::icon_dd_pie(tid));
            assert_ne!(icon_of("Pie Chart"), icon_of("Ellipse / Circle"));
        }
    }

    /// DECISIONS 2026-11-22: a shape with no tool yet keeps its row, greyed,
    /// with a reason and no action; a shape with a tool stays live.
    #[test]
    fn the_unbuilt_shapes_are_disabled_with_a_reason() {
        let i18n = I18n::en_us();
        let entries = shapes_entries(
            SymbolTool::Select,
            PathBuf::from("t.snxsym"),
            ThemeId::GraphiteDark,
            &i18n,
        );
        let reason = i18n.message_plain(menu_ids::MENU_PLANNED_TOOLTIP, &[]);
        let unbuilt: [&str; 0] = [];
        let mut seen = 0;
        let mut live = 0;
        for entry in &entries {
            let DropdownEntry::Item(item) = entry else {
                continue;
            };
            if unbuilt.contains(&item.label.as_str()) {
                seen += 1;
                assert!(item.disabled, "{} is greyed", item.label);
                assert!(item.on_press.is_none(), "{} does nothing", item.label);
                assert_eq!(item.tooltip.as_ref(), Some(&reason), "{}", item.label);
            } else {
                live += 1;
                assert!(!item.disabled, "{} stays live", item.label);
                assert!(item.on_press.is_some(), "{} stays live", item.label);
                assert!(item.tooltip.is_none(), "{} has no reason", item.label);
            }
        }
        assert_eq!(seen, unbuilt.len());
        assert_eq!(live, 9, "every shape of the menu is built and was checked");
    }

    /// #2838: the built curve rows arm their own tools and show as armed.
    #[test]
    fn the_bezier_and_pie_rows_arm_their_tools() {
        let i18n = I18n::en_us();
        for (label, armed) in [
            ("Bezier", SymbolTool::PlaceBezier),
            ("Pie Chart", SymbolTool::PlacePie),
            ("Elliptical Arc", SymbolTool::PlaceEllipticalArc),
            ("Round Rectangle", SymbolTool::PlaceRoundRectangle),
        ] {
            let entries = shapes_entries(
                armed,
                PathBuf::from("t.snxsym"),
                ThemeId::GraphiteDark,
                &i18n,
            );
            let row = entries.iter().find_map(|e| match e {
                DropdownEntry::Item(item) if item.label == label => Some(item),
                _ => None,
            });
            assert!(
                row.is_some_and(|item| item.selected),
                "{label} is highlighted"
            );
            let expected = match item_msg(&entries, label) {
                SymbolEditorMsg::SetTool(SymbolToolMsg::PlaceBezier) => SymbolTool::PlaceBezier,
                SymbolEditorMsg::SetTool(SymbolToolMsg::PlacePie) => SymbolTool::PlacePie,
                SymbolEditorMsg::SetTool(SymbolToolMsg::PlaceEllipticalArc) => {
                    SymbolTool::PlaceEllipticalArc
                }
                SymbolEditorMsg::SetTool(SymbolToolMsg::PlaceRoundRectangle) => {
                    SymbolTool::PlaceRoundRectangle
                }
                other => panic!("{label}: {other:?}"),
            };
            assert_eq!(expected, armed);
        }
    }

    /// Mockup row 141: the Shapes menu opens under a "SHAPES" header and highlights
    /// the armed tool's row (and only it).
    #[test]
    fn shapes_menu_has_a_header_and_highlights_the_armed_tool() {
        let i18n = I18n::en_us();
        let entries = shapes_entries(
            SymbolTool::PlaceRectangle,
            PathBuf::from("t.snxsym"),
            ThemeId::GraphiteLight,
            &i18n,
        );
        let header = t!(i18n, ids::EDITORS_SYMBOL_BAR_SHAPES).into_string();
        assert_eq!(header, "Shapes");
        assert!(matches!(&entries[0], DropdownEntry::Header(h) if h == "SHAPES"));
        let highlighted: Vec<&str> = entries
            .iter()
            .filter_map(|e| match e {
                DropdownEntry::Item(item) if item.selected => Some(item.label.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(highlighted, ["Rectangle"]);
        assert!(matches!(
            item_msg(&entries, "Rectangle"),
            SymbolEditorMsg::SetTool(SymbolToolMsg::PlaceRectangle)
        ));
    }

    /// Mockup row 141: the armed shape draws as the current choice (the
    /// `selected` fill and ink, pinned by the dropdown widget's
    /// `the_selected_row_uses_the_selected_tokens_under_both_looks`) with no
    /// check mark, and no row claims an open submenu.
    #[test]
    fn the_armed_shape_is_the_current_choice_without_a_check() {
        let i18n = I18n::en_us();
        for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let entries = shapes_entries(
                SymbolTool::PlaceRectangle,
                PathBuf::from("t.snxsym"),
                theme,
                &i18n,
            );
            for entry in &entries {
                let DropdownEntry::Item(item) = entry else {
                    continue;
                };
                assert_eq!(item.selected, item.label == "Rectangle", "{}", item.label);
                assert!(!item.checked, "{} draws no check", item.label);
                assert!(!item.active, "{} opens no submenu", item.label);
            }
        }
    }

    /// Mockup row 141 (accepted 2026-11-24): the Place Pin dropdown's types
    /// sit under a "Pin type" header, each row picks its `PinDirection`, and
    /// the sticky type shows checked.
    #[test]
    fn the_pin_menu_picks_a_sticky_pin_type_under_a_pin_type_header() {
        let i18n = I18n::en_us();
        let entries = pin_entries(
            SymbolTool::AddPin,
            Some(PinDirection::Output),
            PathBuf::from("t.snxsym"),
            &i18n,
        );
        let header = t!(i18n, ids::EDITORS_SYMBOL_BAR_PIN_TYPE).into_string();
        assert_eq!(header, "Pin type");
        assert!(
            entries
                .iter()
                .any(|e| matches!(e, DropdownEntry::Header(h) if h == "PIN TYPE"))
        );
        assert!(
            !entries
                .iter()
                .any(|e| matches!(e, DropdownEntry::Header(h) if h.contains("Variants"))),
            "the old hint header is gone"
        );

        for kind in PIN_TYPES {
            assert!(
                matches!(
                    item_msg(&entries, kind.label()),
                    SymbolEditorMsg::PinTypePicked(picked) if *picked == kind
                ),
                "{} picks its type",
                kind.label()
            );
        }
        let checked: Vec<&str> = entries
            .iter()
            .filter_map(|e| match e {
                DropdownEntry::Item(item) if item.checked => Some(item.label.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(checked, ["Place Pin", "Output"]);
    }
}
