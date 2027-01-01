//! Properties panel of the active PCB (#2353): with nothing selected, the
//! board itself (the header row, the tabs, Search, the board illustration
//! with its size row, then Selection Filter, Snap Options, Board
//! Information, Grid Manager, Guide Manager, Panel and Other; #2523); the
//! Component view when only footprints are selected (`pcb_component`); the
//! track, via or pad panel when only one such kind is selected
//! (`pcb_primitive_properties`); a card naming the board for any other
//! selection. A pure view over data the panel context copies from the board
//! and the editor settings. Guides, extra grids, the sheet and the naming
//! options are board options (#2374).
//!
//! What the board model cannot store, or the editor cannot act on, yet is
//! drawn disabled with a tooltip saying why.

mod cards;
mod chrome;
mod drawing;
mod fields;
mod filter;
mod grids;
mod guides;
mod header;
mod health;
mod info;
mod other;
mod panel;
mod snap;

pub use drawing::{BOARD_HEIGHT, BOARD_WIDTH, SNAP_STEP, VISIBLE_GRID, grid_field, size_readout};
// The PCB Active Bar's Selection Filter names the kinds as the chips do.
pub(crate) use filter::kind_label as pick_kind_label;
use panel::PanelFacts;
pub use panel::section_open_key as panel_section_open_key;

use std::collections::BTreeMap;
use std::path::PathBuf;

use iced::widget::{Column, container};
use iced::{Element, Length, Widget as _};
use pcb_geom::{BoardStats, PickFilter, PickKind};
use signex_engine::pcb::snap::SnapObject;
use signex_i18n::{ids, t};
use signex_types::coord::Unit;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_options::{
    AngleStep, BoardOptions, DesignatorDisplay, GuideKind, PolygonNaming,
};
use signex_types::pcb_panel::{PanelField, PanelSeparation};
use signex_widgets::property_illustration::{IllustrationHover, IllustrationMsg};
use uuid::Uuid;

use super::{PanelContext, PanelMsg};
use crate::pcb_canvas::{PcbSnapOptions, SnapScope};
use crate::styles::Spacing;
use chrome::Form;

const SP: Spacing = Spacing::DEFAULT;

/// The tabs under the panel title.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BoardTab {
    #[default]
    General,
    Parameters,
    HealthCheck,
}

/// The panel's own view state: kept for the session, never in the board.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PcbBoardPanelView {
    pub tab: BoardTab,
    /// Text in the search field; rows whose label holds it stay.
    pub search: String,
    /// The snap grid step being typed, until Enter applies it.
    pub grid_draft: Option<String>,
    /// The board that step was typed on: only that board shows or takes it
    /// (#3477).
    pub grid_draft_board: Option<std::path::PathBuf>,
    /// Other fields being typed, until Enter applies them (#2374).
    pub drafts: BTreeMap<BoardField, String>,
    /// The board those fields were typed on: only that board shows or takes
    /// them, as with the step (#3519).
    pub drafts_board: Option<std::path::PathBuf>,
    /// The grid card whose ⋯ menu is open (#2386).
    pub grid_menu: Option<GridCard>,
    /// The grid card whose fields are shown under it.
    pub grid_editing: Option<GridCard>,
    /// The extra grid card whose Origin fields are shown under it (#2600).
    pub grid_origin_editing: Option<Uuid>,
    /// The extra grid being dragged by its handle (#2600).
    pub grid_drag: Option<Uuid>,
    /// The extra grid card under the pointer; the drop target of a drag.
    pub grid_hover: Option<Uuid>,
    /// The guide card whose ⋯ menu is open.
    pub guide_menu: Option<Uuid>,
    /// The Add Guide dropdown is open.
    pub guide_add_open: bool,
    /// The Add Guide dropdown places the guide with a click on the board
    /// instead of adding it through the origin.
    pub guide_place: bool,
    /// The field under the pointer, in a row or on the board illustration
    /// (#2523): each side lights the other.
    pub illustration_hover: IllustrationHover,
}

/// One card of the Grid Manager: the board's own grid, or an extra grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridCard {
    Global,
    Extra(Uuid),
}

/// A text field of the panel whose draft is kept until Enter (#2374).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BoardField {
    /// Snap Distance, a length (#2879).
    SnapDistance,
    AxisRange,
    GuideX(Uuid),
    GuideY(Uuid),
    GridName(Uuid),
    GridStep(Uuid),
    GridOriginX(Uuid),
    GridOriginY(Uuid),
    SheetX,
    SheetY,
    SheetWidth,
    SheetHeight,
    /// The board's solder mask expansion (#3716): a length or a percentage.
    SolderMaskExpansion,
    /// The board's paste expansion (#3716): a length or a percentage.
    PasteMaskExpansion,
    /// A setting of the board's panel (#2410).
    Panel(PanelField),
}

impl BoardField {
    /// The board expansion this field edits, if it is one.
    pub fn mask_kind(self) -> Option<signex_types::pcb_pad_mask::MaskKind> {
        use signex_types::pcb_pad_mask::MaskKind;
        match self {
            Self::SolderMaskExpansion => Some(MaskKind::Solder),
            Self::PasteMaskExpansion => Some(MaskKind::Paste),
            _ => None,
        }
    }
}

/// The board expansion `kind` as its field shows and reads it: a paste
/// expansion still at its default is a percentage, as in the Pad panel,
/// so a bare number typed there is one.
pub fn shown_mask_value(
    rule: &signex_types::pcb_pad_mask::MaskExpansionRule,
    kind: signex_types::pcb_pad_mask::MaskKind,
) -> signex_types::pcb_pad_mask::MaskValue {
    use signex_types::pcb_pad_mask::{MaskKind, MaskValue};
    match (kind, rule.get(kind)) {
        (MaskKind::Paste, value) if value == MaskValue::default() => {
            MaskValue::Percent { pct: 0.0 }
        }
        (_, value) => value,
    }
}

/// Which of the board's components a Board Information count selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentSide {
    All,
    Top,
    Bottom,
}

/// What the user did in the board Properties panel.
#[derive(Debug, Clone, PartialEq)]
pub enum PcbBoardMsg {
    TabPicked(BoardTab),
    SearchChanged(String),
    /// The header's filter button: open or close the Active Bar's Selection
    /// Filter dropdown.
    FilterMenuToggled,
    /// A Selection Filter chip.
    FilterKindToggled(PickKind),
    /// The `All - On` chip: every kind on, or off when all are on.
    FilterAllToggled,
    /// The filter dropdown's All (`true`) or None (`false`) cell.
    FilterAllSet(bool),
    /// Save the chips that are on as a new preset (#2383), selected for
    /// editing.
    FilterPresetAdded,
    /// A preset was clicked: its kinds become the filter and it is selected
    /// for editing, or, if it was the selected one, editing ends (#2873).
    FilterPresetApplied(usize),
    FilterPresetRenamed(usize, String),
    FilterPresetRemoved(usize),
    SnapToGridsToggled,
    SnapScopePicked(SnapScope),
    /// `cycle_board_snapping` (Shift+E on a board, #2879): Snapping steps
    /// All Layers, Current Layer, Off.
    SnappingCycled,
    SnapObjectToggled(SnapObject),
    /// A components count was clicked: select those components.
    ComponentsSelected(ComponentSide),
    /// The DRC violations count was clicked.
    DrcResultsOpened,
    /// The Reports button: Board Reports opens on the BOM (#2404).
    ReportsOpened,
    /// The pointer entered or left a field row or a part of the board
    /// illustration (#2523).
    IllustrationHovered(IllustrationMsg),
    /// Edit board shape…: runs `board_sketch`, as Design ▸ Board Sketch
    /// does (#2523; the board size follows the outline).
    BoardShapeEditPressed,
    /// Other's board materials link: runs `board_layer_stack`, where the
    /// board's materials and finish live (#2523).
    LayerStackOpened,
    /// Text typed in a Global Snap Grid step field (the card's header or
    /// its Step).
    GridStepTyped(String),
    /// Enter in that field, or the field left: apply the typed step.
    GridStepSubmitted,
    /// Esc in that field: drop the typed step; it arrives ahead of the
    /// blur, so leaving with Esc applies nothing (#3519).
    GridStepEscaped,
    SnapToGuidesToggled,
    SnapToAxesToggled,
    /// Text typed in one of the panel's fields (#2374).
    FieldTyped(BoardField, String),
    /// Enter in that field: apply what was typed.
    FieldSubmitted(BoardField),
    /// Esc in a field that leaving applies: drop its draft (#3519).
    FieldEscaped(BoardField),
    /// The Guide Manager's Add: a guide of this kind through the origin.
    GuideAdded(GuideKind),
    /// The Guide Manager's Place: the next click on the board sets a guide
    /// of this kind there.
    GuidePlaceArmed(GuideKind),
    GuideEnabledToggled(Uuid),
    /// The guide's swatch was clicked: its next colour.
    GuideColorStepped(Uuid),
    /// The guide card's ⋯ menu Delete.
    GuideDeleted(Uuid),
    /// Open or close a guide card's ⋯ menu.
    GuideMenuToggled(Uuid),
    /// Open or close the Add Guide dropdown.
    GuideAddMenuToggled,
    /// The Add Guide dropdown's Place on Board row.
    GuidePlaceModeToggled,
    /// The Grid Manager's Add: a new grid at the top priority.
    GridAdded,
    /// Open or close a grid card's ⋯ menu.
    GridMenuToggled(GridCard),
    /// The ⋯ menu's Properties: show or hide the card's fields.
    GridEditToggled(GridCard),
    /// The ⋯ menu's Origin: show or hide the grid's Origin X and Y (#2600).
    GridOriginToggled(Uuid),
    /// A grid card's handle was pressed: a drag began (#2600).
    GridDragStarted(Uuid),
    /// The pointer entered or left a grid card.
    GridRowEntered(Uuid),
    GridRowLeft(Uuid),
    /// The drag was released over grid `to`: grid `from` takes its place in
    /// the priority order, one undo step.
    GridDropped {
        from: Uuid,
        to: Uuid,
    },
    /// The ⋯ menu's Move Up or Move Down: one place in priority
    /// (`true`: up).
    GridMoved(Uuid, bool),
    /// The ⋯ menu's Delete.
    GridDeleted(Uuid),
    GridComponentsToggled(Uuid),
    GridNonComponentsToggled(Uuid),
    GridColorStepped(Uuid),
    PolygonNamingPicked(PolygonNaming),
    DesignatorDisplayPicked(DesignatorDisplay),
    /// A Fast Grids button: set the board's snap step to that fast grid.
    FastGridApplied(usize),
    /// The Grid Manager's Angle step dropdown (#3672).
    AngleStepPicked(AngleStep),
    /// Get Size From Sheet Layer.
    SheetFromBoardToggled,
    /// The Panel section's Remove Panel (#2410): runs `remove_board_panel`.
    PanelRemoveClicked,
    /// Its Mouse Bites | V-Score control.
    PanelSeparationPicked(PanelSeparation),
}

impl PcbBoardMsg {
    /// Whether this acts on the board in view, so an undocked window's
    /// panel runs it on that window's board. The rest are session settings
    /// or the panel's own state. No wildcard: a new message must say which.
    pub fn acts_on_board(&self) -> bool {
        match self {
            Self::ComponentsSelected(_)
            | Self::ReportsOpened
            | Self::BoardShapeEditPressed
            | Self::LayerStackOpened
            // Typed and applied in the same window, so the draft is tied to
            // the board both see (#3477).
            | Self::GridStepTyped(_)
            | Self::GridStepSubmitted
            | Self::GridStepEscaped
            | Self::FieldSubmitted(_)
            | Self::GuideAdded(_)
            | Self::GuidePlaceArmed(_)
            | Self::GuideEnabledToggled(_)
            | Self::GuideColorStepped(_)
            | Self::GuideDeleted(_)
            | Self::GridAdded
            | Self::GridMoved(..)
            | Self::GridDropped { .. }
            | Self::GridDeleted(_)
            | Self::GridComponentsToggled(_)
            | Self::GridNonComponentsToggled(_)
            | Self::GridColorStepped(_)
            | Self::PolygonNamingPicked(_)
            | Self::DesignatorDisplayPicked(_)
            | Self::FastGridApplied(_)
            | Self::AngleStepPicked(_)
            | Self::SheetFromBoardToggled
            | Self::PanelRemoveClicked
            | Self::PanelSeparationPicked(_) => true,
            Self::TabPicked(_)
            | Self::SearchChanged(_)
            | Self::FilterMenuToggled
            | Self::FilterKindToggled(_)
            | Self::FilterAllToggled
            | Self::FilterAllSet(_)
            | Self::FilterPresetAdded
            | Self::FilterPresetApplied(_)
            | Self::FilterPresetRenamed(..)
            | Self::FilterPresetRemoved(_)
            | Self::SnapToGridsToggled
            | Self::SnapScopePicked(_)
            | Self::SnappingCycled
            | Self::SnapObjectToggled(_)
            | Self::DrcResultsOpened
            | Self::IllustrationHovered(_)
            | Self::SnapToGuidesToggled
            | Self::SnapToAxesToggled
            | Self::FieldTyped(..)
            | Self::FieldEscaped(_)
            | Self::GuideMenuToggled(_)
            | Self::GuideAddMenuToggled
            | Self::GuidePlaceModeToggled
            | Self::GridMenuToggled(_)
            | Self::GridEditToggled(_)
            | Self::GridOriginToggled(_)
            | Self::GridDragStarted(_)
            | Self::GridRowEntered(_)
            | Self::GridRowLeft(_) => false,
        }
    }
}

/// The board facts and editor settings the panel shows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PcbBoardSummary {
    /// The document's name, as its tab shows it.
    pub name: String,
    /// Width and height of the outline's extent in mm; `None` without an
    /// outline.
    pub size_mm: Option<(f64, f64)>,
    /// The outline's extent in model mm, `(min x, min y, max x, max y)`,
    /// y down; `None` without an outline.
    pub extent_mm: Option<(f64, f64, f64, f64)>,
    /// The outline is an axis-aligned rectangle, so its extent is its size;
    /// otherwise the size row reads as a bounding box.
    pub outline_is_rectangle: bool,
    pub copper_layers: usize,
    pub layers: usize,
    pub thickness_mm: f64,
    /// The board's totals.
    pub stats: BoardStats,
    /// The board and revision `stats` were counted for; a refresh at the
    /// same revision reuses them.
    pub stats_key: Option<(PathBuf, u64)>,
    /// Connections left to route (the status bar's Unrouted); `None` until
    /// the ratsnest of this revision is worked out.
    pub unrouted_connections: Option<usize>,
    /// Nets whose ratsnest is hidden.
    pub hidden_nets: usize,
    /// The snap grid step in use, mm; `None` when the board has no setup
    /// to hold one.
    pub grid_mm: Option<f64>,
    /// The board's guides, extra grids, sheet and naming options (#2374).
    pub options: BoardOptions,
    /// What the board's panel comes to (#2410); `None` without a panel,
    /// the reason when it does not lay out.
    pub panel: Option<Result<PanelFacts, String>>,
    /// The board opened read-only (a newer format).
    pub read_only: bool,
    pub filter: PickFilter,
    /// The filter's saved presets (#2383) and the one selected for editing
    /// (#2873).
    pub presets: Vec<crate::active_bar::CustomFilterPreset<PickKind>>,
    pub preset_editing: Option<usize>,
    pub snap: PcbSnapOptions,
    /// The fast grid preferences (#1672) the Grid Manager offers.
    pub fast_grids_mm: [f32; 2],
    pub view: PcbBoardPanelView,
    /// Board items selected in the main window.
    pub selected: usize,
    /// The one selected footprint, when the selection is exactly one.
    pub footprint: Option<super::PcbFootprintFacts>,
    /// The selected footprints, when the selection holds nothing else.
    pub component: Option<super::PcbComponentFacts>,
    /// The selected tracks, vias or pads, when the selection is only those
    /// of one kind (#2355).
    pub primitive: Option<super::PcbPrimitiveFacts>,
    /// The one selected room (#2457).
    pub room: Option<super::pcb_room_properties::RoomFacts>,
    /// The Interactive Routing page, while a route tool is armed (#3497).
    pub route: Option<Box<super::route_page::RoutePageFacts>>,
}

impl PcbBoardSummary {
    pub fn of(board: &PcbBoard, name: String, selected: usize) -> Self {
        Self::with_stats(board, name, selected, BoardStats::of(board))
    }

    /// The summary of `board` with totals already counted.
    pub fn with_stats(board: &PcbBoard, name: String, selected: usize, stats: BoardStats) -> Self {
        let extent_mm = outline_extent(&board.outline);
        let size_mm = extent_mm.map(|(x0, y0, x1, y1)| (x1 - x0, y1 - y0));
        Self {
            name,
            size_mm,
            extent_mm,
            outline_is_rectangle: extent_mm
                .is_some_and(|extent| is_rectangle(&board.outline, extent)),
            copper_layers: signex_renderer::pcb::board_copper_layers(&board.layers).len(),
            layers: board.layers.len(),
            thickness_mm: board.thickness,
            stats,
            grid_mm: board
                .setup
                .as_ref()
                .map(|_| signex_engine::pcb::placement::grid_step_mm(board)),
            options: board.options.clone(),
            panel: PanelFacts::of(board),
            read_only: board.unknown.newer_minor_source.is_some(),
            selected,
            ..Self::default()
        }
    }

    /// This summary showing `footprint`'s properties.
    pub fn with_footprint(self, footprint: Option<super::PcbFootprintFacts>) -> Self {
        Self { footprint, ..self }
    }

    /// This summary showing the selected components.
    pub fn with_component(self, component: Option<super::PcbComponentFacts>) -> Self {
        Self { component, ..self }
    }

    /// This summary showing the selected tracks', vias' or pads' panel.
    pub fn with_primitive(self, primitive: Option<super::PcbPrimitiveFacts>) -> Self {
        Self { primitive, ..self }
    }

    /// This summary showing the selected room (#2457).
    pub fn with_room(self, room: Option<super::pcb_room_properties::RoomFacts>) -> Self {
        Self { room, ..self }
    }
}

/// Whether `outline` is an axis-aligned rectangle, by the rule of the Size
/// row here: the board sketch's Board section reads its size the same way.
pub fn outline_is_rectangle(outline: &[signex_types::pcb::Point]) -> bool {
    outline_extent(outline).is_some_and(|extent| is_rectangle(outline, extent))
}

/// The bounding box of `outline` as `(x0, y0, x1, y1)`; `None` when empty.
fn outline_extent(outline: &[signex_types::pcb::Point]) -> Option<(f64, f64, f64, f64)> {
    let (first, rest) = outline.split_first()?;
    Some(rest.iter().fold(
        (first.x, first.y, first.x, first.y),
        |(x0, y0, x1, y1), p| (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)),
    ))
}

/// Whether `outline` is the rectangle `extent`: an extent with area and four
/// vertices, one on each of its corners (a repeated closing vertex is
/// ignored).
fn is_rectangle(outline: &[signex_types::pcb::Point], extent: (f64, f64, f64, f64)) -> bool {
    // One nanometre, the file's resolution.
    const SAME: f64 = 1e-6;
    let ring = match outline {
        [first, .., last] if first == last => &outline[..outline.len() - 1],
        _ => outline,
    };
    let (x0, y0, x1, y1) = extent;
    if ring.len() != 4 || x1 - x0 < SAME || y1 - y0 < SAME {
        return false;
    }
    // The corner a coordinate sits on: 0 at the low edge, 1 at the high one.
    let side = |v: f64, lo: f64, hi: f64| {
        if (v - lo).abs() < SAME {
            Some(0)
        } else if (v - hi).abs() < SAME {
            Some(1)
        } else {
            None
        }
    };
    let mut at = [(0_u8, 0_u8); 4];
    for (slot, p) in at.iter_mut().zip(ring) {
        let (Some(sx), Some(sy)) = (side(p.x, x0, x1), side(p.y, y0, y1)) else {
            return false;
        };
        *slot = (sx, sy);
    }
    let corners = at
        .iter()
        .fold(0_u8, |seen, &(sx, sy)| seen | (1 << (sx + 2 * sy)));
    // Each side runs along an edge of the extent, so the ring is no bow tie.
    let along = (0..4).all(|i| {
        let (a, b) = (at[i], at[(i + 1) % 4]);
        a.0 == b.0 || a.1 == b.1
    });
    corners == 0b1111 && along
}

/// The unit the panel shows and reads lengths in: mm, mil or µm, as its
/// Units toggle offers (`Unit::BOARD`); any other unit reads as mm.
pub fn shown_unit(unit: Unit) -> Unit {
    unit.settled_in(&Unit::BOARD)
}

/// The panel body for `board`.
pub fn view<'a>(ctx: &'a PanelContext, board: &'a PcbBoardSummary) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    // An armed route tool shows its page in place of the Track form.
    if let Some(route) = board.route.as_deref() {
        return super::route_page::view(ctx, route);
    }
    if let Some(room) = board.room.as_ref() {
        return super::pcb_room_properties::view(ctx, room);
    }
    if let Some(component) = board.component.as_ref() {
        return super::pcb_component::view(ctx, component, board.footprint.as_ref());
    }
    if let Some(primitive) = board.primitive.as_ref() {
        return super::pcb_primitive_properties::view(ctx, primitive);
    }
    if board.selected > 0 {
        return container(super::empty_state::empty_state_card(
            &ctx.tokens,
            t!(i18n, ids::PCB_PROPERTIES_TITLE),
            t!(
                i18n, ids::PCB_PROPERTIES_SELECTION,
                "count" => board.selected, "board" => board.name.clone()
            ),
            Some(t!(i18n, ids::PCB_PROPERTIES_SELECTION_HINT)),
        ))
        .padding(SP.m)
        .width(Length::Fill)
        .boxed();
    }
    let form = Form::new(ctx, &board.view.search, &board.view.illustration_hover);
    // Mockup row 93: the header row and the tabs, the illustration with Edit
    // board shape, Search, then the sections. (The component row does the
    // same; the other PCB objects put Search first.)
    let mut col: Column<Element<'a, PanelMsg>> = Column::new()
        .width(Length::Fill)
        .push(header::view(&form, board));
    if board.view.tab == BoardTab::HealthCheck {
        return col.push(health::view(&form)).boxed();
    }
    col = col
        .push(drawing::view(&form, board))
        .push(header::search(&form, board));
    let sections = [
        filter::section(&form, board),
        snap::section(&form, board),
        info::section(&form, board),
        grids::section(&form, board),
        guides::section(&form, board),
        panel::section(&form, board),
        other::section(&form, board),
    ];
    let mut shown = 0;
    for section in sections.into_iter().flatten() {
        col = col.push(section);
        shown += 1;
    }
    if shown == 0 {
        col = col.push(form.note(t!(i18n, ids::PCB_BOARD_SEARCH_EMPTY)));
    }
    col.boxed()
}

#[cfg(test)]
mod tests;
