//! v0.13 — SchLib (.snxsym) editor active-bar dropdown menu
//! definitions.
//!
//! Each `SymActiveBarMenu` variant maps to a function that returns a
//! list of `DropdownEntry<LibraryMessage>` rows. Rendering lives in
//! `signex_widgets::active_bar_dropdown::view`; the chevron-trigger
//! buttons + overlay positioning are owned by `symbol/active_bar.rs`.
//!
//! Wiring philosophy mirrors the footprint editor: items that map to
//! existing primitives (the Selection Filter and its All / None, Shape
//! tools) emit the real `SymbolEditorMsg`. The Move, Select, Align and Text
//! rows (#3482) each run the command the schematic editor's row runs, or
//! show greyed with the reason (`unavailable`, `gated`); none is a
//! live-looking dead click. The Snap rows (#3506) switch the snap targets.

use std::path::PathBuf;

use signex_i18n::{I18n, MessageId, ids, t};
use signex_library::Symbol;
use signex_types::schematic::PinDirection;
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::active_bar_dropdown::{DropdownEntry, DropdownItem};

use crate::active_bar::{FilterChip, FilterMenu, filter_menu_entry};
use crate::icons as ic;
use crate::library::editor::symbol::canvas::SymbolTool;
use crate::library::editor::symbol::state::{
    PartView, SymActiveBarMenu, SymbolAlign, SymbolFilterKind, SymbolSelection,
    SymbolSelectionFilter, SymbolSnapKind, SymbolSnapTargets, selected_len,
};
use crate::library::messages::{
    LibraryMessage, PrimitiveEdit, SymbolEditorMsg, SymbolRotatePivotMsg, SymbolSelectionMsg,
    SymbolToolMsg,
};

/// The editor state the dropdown rows show: the selection filter, the snap
/// targets, the active tool, the pin type picked for the next pin, and what
/// the selection allows.
#[derive(Debug, Clone, Copy)]
pub struct MenuState {
    pub selection_filter: SymbolSelectionFilter,
    pub snap_targets: SymbolSnapTargets,
    pub active_tool: SymbolTool,
    pub pin_type: Option<PinDirection>,
    pub facts: SelectionFacts,
}

/// What the selection allows, for the rows that act on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SelectionFacts {
    /// Pins and graphics the selection names.
    pub items: usize,
    /// One pin or one graphic: the only selection Rotate turns.
    pub rotatable: bool,
}

impl SelectionFacts {
    pub fn of(sym: &Symbol, sel: &Option<SymbolSelection>, view: PartView) -> Self {
        Self {
            items: selected_len(sym, sel, view),
            rotatable: matches!(
                sel,
                Some(SymbolSelection::Pin(_) | SymbolSelection::Graphic(_))
            ),
        }
    }
}

/// Convenience: route a `SymbolEditorMsg` to the editor at `path`.
fn sym(path: PathBuf, msg: SymbolEditorMsg) -> LibraryMessage {
    LibraryMessage::PrimitiveEditorEvent {
        path,
        msg: PrimitiveEdit::Symbol(msg),
    }
}

/// A row that runs `msg` while `enabled`, and otherwise shows greyed with
/// `why` as its tooltip and no action.
fn gated(
    label: &'static str,
    icon: iced::widget::svg::Handle,
    msg: LibraryMessage,
    enabled: bool,
    why: MessageId,
    i18n: &I18n,
) -> DropdownEntry<LibraryMessage> {
    let row = DropdownItem::new(label, msg).icon(icon);
    DropdownEntry::Item(if enabled {
        row
    } else {
        row.disabled(true).tooltip(t!(i18n, why).into_string())
    })
}

/// A row the symbol editor cannot run: greyed, with `why`, no action.
fn unavailable(
    label: &'static str,
    icon: Option<iced::widget::svg::Handle>,
    why: MessageId,
    i18n: &I18n,
) -> DropdownEntry<LibraryMessage> {
    let row = DropdownItem::passive(label)
        .disabled(true)
        .tooltip(t!(i18n, why).into_string());
    DropdownEntry::Item(match icon {
        Some(icon) => row.icon(icon),
        None => row,
    })
}

/// A dropdown section header, shown in capitals like the board bar's
/// group headers (mockup row 141).
fn section_header(i18n: &I18n, id: MessageId) -> DropdownEntry<LibraryMessage> {
    DropdownEntry::Header(i18n.upper_for_display(&t!(i18n, id).into_string()))
}

/// Build the entries for the dropdown matching `menu`. `tid` resolves
/// the per-theme accent tint on each SVG icon (icons reuse the
/// schematic active bar's icon set for visual consistency across
/// editors); `tokens` paint the Selection Filter's chips.
pub fn entries(
    menu: SymActiveBarMenu,
    state: MenuState,
    path: PathBuf,
    tid: ThemeId,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Vec<DropdownEntry<LibraryMessage>> {
    let MenuState {
        selection_filter,
        snap_targets,
        active_tool,
        pin_type,
        facts,
    } = state;
    match menu {
        SymActiveBarMenu::Filter => filter_entries(selection_filter, path, tokens, i18n),
        SymActiveBarMenu::Snap => snap_entries(snap_targets, path, tokens, i18n),
        SymActiveBarMenu::Place => place_entries(path, tid, facts, i18n),
        SymActiveBarMenu::Select => select_entries(path, tid, i18n),
        SymActiveBarMenu::Align => align_entries(path, tid, facts, i18n),
        SymActiveBarMenu::Pin => pin_entries(active_tool, pin_type, path, i18n),
        SymActiveBarMenu::Text => text_entries(active_tool, path, tid),
        SymActiveBarMenu::Shapes => shapes_entries(active_tool, path, tid, i18n),
        // Built from the bar's hidden slots (`super::dropdown_overlay`).
        SymActiveBarMenu::More(_) => Vec::new(),
    }
}

/// The Selection Filter menu: the schematic's dropdown (one builder,
/// `active_bar::filter_menu_entry`, mockup row #61) with the symbol kinds.
/// All / None sets every kind on or off; a chip toggles its kind.
fn filter_entries(
    f: SymbolSelectionFilter,
    path: PathBuf,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Vec<DropdownEntry<LibraryMessage>> {
    vec![filter_menu_entry(tokens, filter_menu(f, path, i18n))]
}

/// What the Selection Filter menu shows and sends for the filter `f`. A
/// chip's name comes from the catalog, as the trigger's tooltip does.
fn filter_menu(f: SymbolSelectionFilter, path: PathBuf, i18n: &I18n) -> FilterMenu<LibraryMessage> {
    let chips = SymbolFilterKind::FILTER_CHIPS
        .iter()
        .map(|&kind| FilterChip {
            label: t!(i18n, ids::EDITORS_SYMBOL_BAR_FILTER_KIND, "kind" => kind.label())
                .into_string(),
            on: f.get(kind),
            msg: Some(sym(
                path.clone(),
                SymbolEditorMsg::ToggleSelectionFilter(kind),
            )),
            why: None,
        })
        .collect();
    FilterMenu {
        chips,
        presets: Vec::new(),
        editing: None,
        on: f.on_count(),
        all: sym(path.clone(), SymbolEditorMsg::AllFiltersPicked),
        none: sym(path, SymbolEditorMsg::NoFiltersPicked),
    }
}

/// Snap menu (mockup row #226): one row per snap target, its check in the
/// leading column, then the caption saying the choice lasts for this
/// session only.
fn snap_entries(
    targets: SymbolSnapTargets,
    path: PathBuf,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Vec<DropdownEntry<LibraryMessage>> {
    let mut entries = vec![section_header(i18n, ids::EDITORS_SYMBOL_SNAP_HEADER)];
    entries.extend(SymbolSnapKind::ALL.into_iter().map(|kind| {
        DropdownEntry::Item(
            DropdownItem::new(
                t!(i18n, kind.row_label()).into_string(),
                sym(path.clone(), SymbolEditorMsg::SnapTargetToggled(kind)),
            )
            .lead_check(targets.is_on(kind)),
        )
    }));
    entries.push(DropdownEntry::Separator);
    entries.push(DropdownEntry::Custom(session_caption(tokens, i18n)));
    entries
}

/// The muted caption under the Snap rows.
fn session_caption(tokens: &ThemeTokens, i18n: &I18n) -> iced::Element<'static, LibraryMessage> {
    const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
    const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;
    use iced::Widget as _;
    let ink = crate::styles::tokens::resolve(tokens).ink4;
    iced::widget::container(
        signex_widgets::text(t!(i18n, ids::EDITORS_SYMBOL_SNAP_SESSION_NOTE))
            .size(TS.caption)
            .color(ink),
    )
    .padding([SP.xs, SP.s])
    .width(iced::Length::Fill)
    .boxed()
}

/// Move menu. A symbol has no separate move tool: dragging a pin or a
/// graphic under the Select tool IS the move (as in the footprint editor),
/// so Move and Move Selection arm Select. Drag differs from Move only by
/// stretching wires, which a symbol has none of.
fn place_entries(
    path: PathBuf,
    tid: ThemeId,
    facts: SelectionFacts,
    i18n: &I18n,
) -> Vec<DropdownEntry<LibraryMessage>> {
    let picked = facts.items > 0;
    let select_tool = || {
        sym(
            path.clone(),
            SymbolEditorMsg::SetTool(SymbolToolMsg::Select),
        )
    };
    vec![
        DropdownEntry::Item(DropdownItem::new("Move", select_tool()).icon(ic::icon_dd_move(tid))),
        unavailable(
            "Drag",
            Some(ic::icon_dd_drag(tid)),
            ids::EDITORS_SYMBOL_BAR_DRAG_IS_MOVE,
            i18n,
        ),
        DropdownEntry::Separator,
        gated(
            "Move Selection",
            ic::icon_dd_move_sel(tid),
            select_tool(),
            picked,
            ids::EDITORS_SYMBOL_BAR_NEEDS_SELECTION,
            i18n,
        ),
        gated(
            "Move Selection by X, Y…",
            ic::icon_dd_move_xy(tid),
            sym(path.clone(), SymbolEditorMsg::MoveByOpen),
            picked,
            ids::EDITORS_SYMBOL_BAR_NEEDS_SELECTION,
            i18n,
        ),
        // Counter-clockwise about the world origin, as Space on the canvas.
        gated(
            "Rotate Selection",
            ic::icon_dd_rotate(tid),
            sym(
                path.clone(),
                SymbolEditorMsg::RotateSelected {
                    clockwise: false,
                    pivot: SymbolRotatePivotMsg::WorldOrigin,
                },
            ),
            facts.rotatable,
            ids::EDITORS_SYMBOL_BAR_ROTATE_ONE,
            i18n,
        ),
        gated(
            "Flip Selection",
            ic::icon_dd_flip_x(tid),
            sym(path.clone(), SymbolEditorMsg::FlipSelected),
            picked,
            ids::EDITORS_SYMBOL_BAR_NEEDS_SELECTION,
            i18n,
        ),
    ]
}

/// Select menu. The schematic's Inside, Outside, Touching and Toggle rows
/// only re-arm its Select tool, so here they re-arm the symbol Select tool.
/// Its Lasso is a real gesture the symbol canvas has not got, and overlapped
/// selection needs overlap data it lacks: those rows are greyed with the
/// reason. All runs the same select-all as the keyboard.
fn select_entries(path: PathBuf, tid: ThemeId, i18n: &I18n) -> Vec<DropdownEntry<LibraryMessage>> {
    let missing = ids::EDITORS_SYMBOL_BAR_UNAVAILABLE;
    let select_tool = || {
        sym(
            path.clone(),
            SymbolEditorMsg::SetTool(SymbolToolMsg::Select),
        )
    };
    let arm = |label: &'static str, icon: Option<iced::widget::svg::Handle>| {
        let row = DropdownItem::new(label, select_tool());
        DropdownEntry::Item(match icon {
            Some(icon) => row.icon(icon),
            None => row,
        })
    };
    vec![
        unavailable("Select overlapped", None, missing, i18n),
        unavailable("Select next", None, missing, i18n),
        unavailable(
            "Lasso Select",
            Some(ic::icon_dd_select_lasso(tid)),
            missing,
            i18n,
        ),
        DropdownEntry::Separator,
        arm("Inside Area", Some(ic::icon_dd_select_inside(tid))),
        arm("Outside Area", Some(ic::icon_dd_select_outside(tid))),
        arm("Touching Rectangle", None),
        arm("Touching Line", None),
        DropdownEntry::Separator,
        DropdownEntry::Item(
            DropdownItem::new(
                "All",
                sym(
                    path.clone(),
                    SymbolEditorMsg::Select(SymbolSelectionMsg::All),
                ),
            )
            .icon(ic::icon_dd_select_all(tid)),
        ),
        DropdownEntry::Separator,
        arm("Toggle Selection", Some(ic::icon_dd_select_toggle(tid))),
    ]
}

/// Align menu: each row runs the schematic's align or distribute on the
/// symbol's pins and graphics (`state::align_selected`), one undo step.
fn align_entries(
    path: PathBuf,
    tid: ThemeId,
    facts: SelectionFacts,
    i18n: &I18n,
) -> Vec<DropdownEntry<LibraryMessage>> {
    let row = |label: &'static str, icon, op: SymbolAlign| {
        let (why, enough) = if op.min_items() > 2 {
            (ids::EDITORS_SYMBOL_BAR_NEEDS_THREE, facts.items >= 3)
        } else {
            (ids::EDITORS_SYMBOL_BAR_NEEDS_TWO, facts.items >= 2)
        };
        gated(
            label,
            icon,
            sym(path.clone(), SymbolEditorMsg::AlignSelected(op)),
            enough,
            why,
            i18n,
        )
    };
    vec![
        unavailable(
            "Align…",
            Some(ic::icon_dd_align_menu(tid)),
            ids::EDITORS_SYMBOL_BAR_UNAVAILABLE,
            i18n,
        ),
        DropdownEntry::Separator,
        row("Align Left", ic::icon_dd_align_left(tid), SymbolAlign::Left),
        row(
            "Align Right",
            ic::icon_dd_align_right(tid),
            SymbolAlign::Right,
        ),
        row(
            "Align Horizontal Centers",
            ic::icon_dd_align_hcenter(tid),
            SymbolAlign::HorizontalCenters,
        ),
        row(
            "Distribute Horizontally",
            ic::icon_dd_dist_horiz(tid),
            SymbolAlign::DistributeHorizontally,
        ),
        DropdownEntry::Separator,
        row("Align Top", ic::icon_dd_align_top(tid), SymbolAlign::Top),
        row(
            "Align Bottom",
            ic::icon_dd_align_bottom(tid),
            SymbolAlign::Bottom,
        ),
        row(
            "Align Vertical Centers",
            ic::icon_dd_align_vcenter(tid),
            SymbolAlign::VerticalCenters,
        ),
        row(
            "Distribute Vertically",
            ic::icon_dd_dist_vert(tid),
            SymbolAlign::DistributeVertically,
        ),
        DropdownEntry::Separator,
        // #426 — snaps every pin/graphic named by the selection onto the
        // symbol canvas's snap grid.
        gated(
            "Align To Grid",
            ic::icon_dd_align_grid(tid),
            sym(path.clone(), SymbolEditorMsg::AlignSelectedToGrid),
            facts.items > 0,
            ids::EDITORS_SYMBOL_BAR_NEEDS_SELECTION,
            i18n,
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
        // The schematic's Text Frame arms its Text tool too (a bounded text
        // box is not placeable there yet), so here it arms the text tool.
        DropdownEntry::Item(
            DropdownItem::new(
                "Text Frame",
                sym(path, SymbolEditorMsg::SetTool(SymbolToolMsg::PlaceText)),
            )
            .icon(ic::icon_dd_text_frame(tid)),
        ),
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
mod row_tests;

#[cfg(test)]
mod snap_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::SymbolDocument;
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

    /// #426 — the Place dropdown's "Move" row used to be a dead "coming
    /// soon" row. It now arms the Select tool, same decision recorded on
    /// `place_entries`'s doc comment.
    #[test]
    fn place_move_row_arms_select_tool() {
        let entries = place_entries(
            PathBuf::from("t.snxsym"),
            ThemeId::GraphiteLight,
            SelectionFacts::default(),
            &I18n::en_us(),
        );
        assert!(matches!(
            item_msg(&entries, "Move"),
            SymbolEditorMsg::SetTool(SymbolToolMsg::Select)
        ));
    }

    /// #426 — the Align dropdown's "Align To Grid" row used to be a
    /// dead "coming soon" row. It now dispatches the real
    /// `AlignSelectedToGrid` snap.
    #[test]
    fn align_to_grid_row_snaps_selection() {
        let facts = SelectionFacts {
            items: 1,
            rotatable: true,
        };
        let entries = align_entries(
            PathBuf::from("t.snxsym"),
            ThemeId::GraphiteLight,
            facts,
            &I18n::en_us(),
        );
        assert!(matches!(
            item_msg(&entries, "Align To Grid"),
            SymbolEditorMsg::AlignSelectedToGrid
        ));
    }

    const WINDOW: iced::Size = iced::Size::new(1200.0, 800.0);

    fn filter_editor() -> SymbolDocument {
        use signex_library::{Symbol, SymbolFile};
        let mut editor = SymbolDocument::new(
            PathBuf::from("t.snxsym"),
            SymbolFile::from_symbol(Symbol::empty("T")),
        );
        editor.gui.active_bar_menu = Some(SymActiveBarMenu::Filter);
        editor
    }

    /// The Selection Filter dropdown of `editor`, laid out as one chip grid.
    fn filter_grid(
        editor: &SymbolDocument,
        tokens: &ThemeTokens,
    ) -> iced::Element<'static, LibraryMessage> {
        let mut entries = filter_entries(
            editor.gui.selection_filter,
            editor.path.clone(),
            tokens,
            I18n::en_us_ref(),
        );
        assert_eq!(entries.len(), 1, "the filter menu is one entry");
        match entries.pop() {
            Some(DropdownEntry::Custom(grid)) => grid,
            _ => panic!("the filter menu is one chip grid"),
        }
    }

    /// #3506 (Caner 2026-12-03, mockup row #61): the Selection Filter's All /
    /// None cells, clicked in the laid-out menu, turn every kind on or off as
    /// the schematic's do; the menu then reads the new state (all lit, or
    /// none), stays open, and neither pick is an undo step or an edit.
    #[test]
    fn all_and_none_set_every_filter_kind_and_are_not_undo_steps() {
        use crate::library::editor::symbol::updates::apply_symbol_primitive_edit;
        use signex_types::theme::theme_tokens;
        for tid in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(tid);
            let mut editor = filter_editor();
            // A mixed set: neither cell is lit.
            editor.gui.selection_filter.toggle(SymbolFilterKind::Pins);
            let menu = filter_menu(
                editor.gui.selection_filter,
                editor.path.clone(),
                I18n::en_us_ref(),
            );
            assert_eq!(menu.on, SymbolFilterKind::FILTER_CHIPS.len() - 1);

            for (cell, all) in [
                ("All", true),
                ("None", false),
                ("None", false),
                ("All", true),
            ] {
                let sent = crate::layout_probe::messages_on_click(
                    filter_grid(&editor, &tokens),
                    WINDOW,
                    cell,
                );
                let [
                    LibraryMessage::PrimitiveEditorEvent {
                        path,
                        msg: PrimitiveEdit::Symbol(msg),
                    },
                ] = sent.as_slice()
                else {
                    panic!("{tid:?} {cell}: one symbol event, got {sent:?}");
                };
                assert_eq!(path, &editor.path, "{cell} routes the tab path");
                apply_symbol_primitive_edit(&mut editor, msg.clone());

                for &kind in SymbolFilterKind::FILTER_CHIPS {
                    assert_eq!(
                        editor.gui.selection_filter.get(kind),
                        all,
                        "{tid:?} {cell}: {kind:?}"
                    );
                }
                let menu = filter_menu(
                    editor.gui.selection_filter,
                    editor.path.clone(),
                    I18n::en_us_ref(),
                );
                let expected_on = if all { menu.chips.len() } else { 0 };
                assert_eq!(menu.on, expected_on, "{tid:?} {cell}: the lit cell");
                assert!(menu.chips.iter().all(|chip| chip.on == all), "{cell}");
                assert_eq!(editor.draft.history.undo_len(), 0, "{cell} is no undo step");
                assert!(!editor.is_dirty(), "{cell} is no edit");
                assert_eq!(
                    editor.gui.active_bar_menu,
                    Some(SymActiveBarMenu::Filter),
                    "the menu stays open"
                );
            }
        }
    }

    /// #3506: the Selection Filter lays out like the schematic's (mockup row
    /// #61) in Light and Dark: All / None on one line above the kind chips,
    /// every label on one line, no two labels overlapping.
    #[test]
    fn the_filter_menu_lays_out_all_none_above_the_kinds_in_both_themes() {
        use signex_types::theme::theme_tokens;
        let editor = filter_editor();
        for tid in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(tid);
            let texts = crate::layout_probe::lay_out_texts(filter_grid(&editor, &tokens), WINDOW);
            let labels: Vec<&str> = texts.iter().map(|t| t.text.as_str()).collect();
            let mut expected = vec!["All", "None"];
            expected.extend(SymbolFilterKind::FILTER_CHIPS.iter().map(|k| k.label()));
            assert_eq!(labels, expected, "{tid:?}");

            let all = crate::layout_probe::find(&texts, "All").bounds;
            let none = crate::layout_probe::find(&texts, "None").bounds;
            assert!(
                (all.y - none.y).abs() < 1.0,
                "{tid:?}: All / None share a line"
            );
            for text in &texts[2..] {
                assert!(
                    text.bounds.y > all.y + all.height / 2.0,
                    "{tid:?}: {} under All",
                    text.text
                );
            }
            for text in &texts {
                assert!(
                    text.bounds.height <= all.height * 1.5,
                    "{tid:?}: {} on one line",
                    text.text
                );
            }
            for (i, a) in texts.iter().enumerate() {
                for b in &texts[i + 1..] {
                    let same_line = (a.bounds.y - b.bounds.y).abs() < 1.0;
                    let apart = a.bounds.x + a.bounds.width <= b.bounds.x
                        || b.bounds.x + b.bounds.width <= a.bounds.x;
                    assert!(
                        !same_line || apart,
                        "{tid:?}: {} and {} overlap",
                        a.text,
                        b.text
                    );
                }
            }
        }
    }

    /// #3549 nit 25: a Selection Filter chip is named from the catalog, as
    /// the board's filter and the trigger's tooltip are, so a translation
    /// reaches it.
    #[test]
    fn the_filter_chips_are_named_from_the_catalog() {
        let xa = I18n::new(&signex_i18n::LanguagePref::Locale("en-XA".into()));
        let editor = filter_editor();
        let menu = filter_menu(editor.gui.selection_filter, editor.path.clone(), &xa);
        assert_eq!(menu.chips.len(), SymbolFilterKind::FILTER_CHIPS.len());
        for (chip, &kind) in menu.chips.iter().zip(SymbolFilterKind::FILTER_CHIPS) {
            let named = t!(xa, ids::EDITORS_SYMBOL_BAR_FILTER_KIND, "kind" => kind.label());
            assert_eq!(chip.label, named.into_string(), "{kind:?}");
            assert_ne!(
                chip.label,
                kind.label(),
                "{kind:?}: the pseudo-locale rewrites it"
            );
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
