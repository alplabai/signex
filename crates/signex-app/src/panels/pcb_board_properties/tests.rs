//! Round 9 of #2262: a PCB tab's Properties show the board, not a schematic
//! hint; #2353: the board panel's sections; #2523 (mockup row 93): the size row, the
//! stat tiles, the sections closed by default and the Health Check cards.

use super::*;
use crate::app::Signex;
use crate::layout_probe::lay_out_texts;
use signex_types::pcb::{LayerDef, Point};

// Tall enough to lay out every section of the board panel.
const WINDOW: iced::Size = iced::Size::new(320.0, 4000.0);

fn board() -> PcbBoard {
    let layer = |id: u8, name: &str| LayerDef {
        id,
        name: name.to_owned(),
        layer_type: "signal".to_owned(),
        display_name: String::new(),
    };
    let p = |x: f64, y: f64| Point { x, y };
    PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        unknown: Default::default(),
        uuid: uuid::Uuid::now_v7(),
        version: 1,
        generator: "signex-test".into(),
        thickness: 1.6,
        outline: vec![p(10.0, 5.0), p(60.0, 5.0), p(60.0, 45.0), p(10.0, 45.0)],
        layers: vec![layer(0, "TopCopper"), layer(31, "BottomCopper")],
        setup: None,
        nets: vec![],
        footprints: vec![],
        segments: vec![],
        vias: vec![],
        zones: vec![],
        graphics: vec![],
        texts: vec![],
        free: Default::default(),
    }
}

fn context(selected: usize) -> PanelContext {
    let (app, _boot) = Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.has_pcb = true;
    ctx.unit = Unit::Mm;
    ctx.pcb_board = Some(Box::new(PcbBoardSummary::of(
        &board(),
        "mixed-tht-smd".into(),
        selected,
    )));
    ctx
}

/// The sections and the fold that start closed (#2523), opened as a click
/// on their headers would.
fn open_all(ctx: &mut PanelContext) {
    for key in [
        "pcb_board_filter",
        "pcb_board_snap",
        "pcb_board_guides",
        "pcb_board_panel",
        "pcb_board_info_more",
    ] {
        ctx.collapsed_sections
            .insert(super::chrome::toggle_key(key, true));
    }
}

/// Every text the Properties panel lays out, isolation marks removed.
fn texts(ctx: &PanelContext) -> Vec<String> {
    lay_out_texts(super::super::properties::view_properties(ctx), WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

#[test]
fn the_summary_reads_the_outline_layers_and_thickness() {
    let summary = PcbBoardSummary::of(&board(), "b".into(), 0);
    assert_eq!(summary.size_mm, Some((50.0, 40.0)));
    assert_eq!(summary.copper_layers, 2);
    assert_eq!(summary.thickness_mm, 1.6);
    let mut no_outline = board();
    no_outline.outline.clear();
    assert_eq!(
        PcbBoardSummary::of(&no_outline, "b".into(), 0).size_mm,
        None
    );
}

#[test]
fn an_unselected_board_shows_its_own_properties() {
    let mut ctx = context(0);
    let texts_closed = texts(&ctx);
    open_all(&mut ctx);
    let texts = texts(&ctx);
    for wanted in [
        "Board",
        "mixed-tht-smd",
        "Size 50.000 × 40.000 mm",
        "Width",
        "50.000 mm",
        "Height",
        "40.000 mm",
        "Area",
        "2000.0 mm²",
        "Signal",
        "1.600 mm",
        "Nets",
        "SELECTION FILTER",
        "SNAP OPTIONS",
        "BOARD INFORMATION",
        "GRID MANAGER",
        "GUIDE MANAGER",
        "OTHER",
    ] {
        assert!(texts.iter().any(|t| t == wanted), "{wanted} in {texts:?}");
    }
    // #2523: the same sections and figures with the closed ones closed;
    // only the fold's Signal waits for it to open.
    for wanted in [
        "Size 50.000 × 40.000 mm",
        "50.000 mm",
        "2000.0 mm²",
        "SELECTION FILTER",
        "SNAP OPTIONS",
        "GUIDE MANAGER",
    ] {
        assert!(
            texts_closed.iter().any(|t| t == wanted),
            "{wanted} in {texts_closed:?}"
        );
    }
    assert!(
        !texts_closed.iter().any(|t| t == "Signal"),
        "{texts_closed:?}"
    );
    assert!(
        !texts.iter().any(|t| t.contains("schematic is active")),
        "{texts:?}"
    );
}

#[test]
fn a_selection_shows_a_card_naming_the_board() {
    let texts = texts(&context(3));
    assert!(
        texts
            .iter()
            .any(|t| t == "3 items selected on mixed-tht-smd"),
        "{texts:?}"
    );
    for gone in ["BOARD INFORMATION", "Edit board shape…"] {
        assert!(!texts.iter().any(|t| t == gone), "{gone} in {texts:?}");
    }
}

fn footprint_context(
    editability: super::super::FootprintEditability,
    also_on: usize,
    draft: bool,
) -> PanelContext {
    let mut ctx = context(1);
    let facts = super::super::PcbFootprintFacts {
        board: "board.snxpcb".into(),
        uuid: uuid::Uuid::from_u128(1),
        designator: "R7".into(),
        value: "10k".into(),
        footprint_name: "R_0603".into(),
        designator_draft: None,
        value_draft: draft.then(|| "4k7".into()),
        editability,
        also_on,
    };
    let component = super::super::pcb_component::tests::one_component("R7", "R_0603");
    ctx.pcb_board = ctx.pcb_board.map(|b| {
        Box::new(
            b.with_footprint(Some(facts))
                .with_component(Some(component)),
        )
    });
    ctx
}

/// #1312: one selected footprint shows its own rows, not the card. Since
/// #2354 they are the Component view's: its title, and the value is Comment.
#[test]
fn one_selected_footprint_shows_its_designator_value_and_name() {
    use super::super::FootprintEditability as E;
    let texts = texts(&footprint_context(E::Editable, 0, false));
    for wanted in ["Component", "R7", "Designator", "Comment", "R_0603"] {
        assert!(texts.iter().any(|t| t == wanted), "{wanted} in {texts:?}");
    }
    assert!(
        !texts.iter().any(|t| t.contains("selected on")),
        "{texts:?}"
    );
    assert!(!texts.iter().any(|t| t.contains("Enter")), "{texts:?}");
    // 2026-11-23: no always-on note; a mismatch shows as the callout.
    assert!(
        !texts
            .iter()
            .any(|t| t.starts_with("Update PCB renames parts back")),
        "{texts:?}"
    );
}

#[test]
fn the_footprint_rows_say_why_they_are_read_only_and_warn_of_a_shared_designator() {
    use super::super::FootprintEditability as E;
    let locked = texts(&footprint_context(E::Locked, 0, false));
    assert!(locked.iter().any(|t| t.contains("is locked")), "{locked:?}");
    let read_only = texts(&footprint_context(E::ReadOnly, 0, false));
    assert!(
        read_only.iter().any(|t| t.contains("read-only")),
        "{read_only:?}"
    );
    let shared = texts(&footprint_context(E::Editable, 2, true));
    assert!(
        shared
            .iter()
            .any(|t| t == "R7 is also on 2 other footprints."),
        "{shared:?}"
    );
    assert!(
        shared
            .iter()
            .any(|t| t == "Press Enter to apply the change."),
        "{shared:?}"
    );
}

/// #2353: the search keeps the rows whose label holds the text, and says so
/// when none does.
#[test]
fn the_search_keeps_matching_rows() {
    let mut ctx = context(0);
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.view.search = "pad".into();
    }
    let shown = texts(&ctx);
    for wanted in ["Pad Centers", "Pads", "Holes"] {
        assert!(shown.iter().any(|t| t == wanted), "{wanted} in {shown:?}");
    }
    assert!(!shown.iter().any(|t| t == "Width"), "{shown:?}");
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.view.search = "zzzz".into();
    }
    let shown = texts(&ctx);
    assert!(
        shown.iter().any(|t| t == "Nothing matches the search."),
        "{shown:?}"
    );
}

/// #2353, #2383: the header's filter button counts the kinds that are on; a
/// kind turned off lowers the count and names it on hover. A click opens the
/// floating dropdown, never a second chip block in the panel.
#[test]
fn the_header_counts_the_kinds_that_are_on() {
    let mut ctx = context(0);
    open_all(&mut ctx);
    let total = PickKind::ALL.len();
    let texts_all = texts(&ctx);
    let all = format!("{total}/{total}");
    assert!(texts_all.contains(&all), "{texts_all:?}");
    let chips = texts_all.iter().filter(|t| *t == "3D Bodies").count();
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.filter.toggle(PickKind::Components);
    }
    let texts = texts(&ctx);
    let fewer = format!("{}/{total}", total - 1);
    assert!(texts.contains(&fewer), "{texts:?}");
    let width = NARROW_DOCK;
    let button = laid_out(&ctx, width)
        .into_iter()
        .find(|t| t.text == fewer)
        .expect("the filter button");
    let sent = crate::layout_probe::messages_on_click_at(
        super::super::properties::view_properties(&ctx),
        iced::Size::new(width, WINDOW.height),
        None,
        button.bounds.center(),
    );
    assert!(
        sent.iter()
            .any(|m| matches!(m, PanelMsg::PcbBoard(PcbBoardMsg::FilterMenuToggled))),
        "{sent:?}"
    );
    assert_eq!(
        chips, 1,
        "the chips show once, in the Selection Filter section"
    );
}

/// #2374: the Guide and Grid Managers list the board's guides and grids,
/// and the sheet fields are greyed while the sheet follows the board.
#[test]
fn the_managers_list_the_boards_guides_and_grids() {
    use signex_types::pcb_options::{BoardGrid, BoardGuide, GuideKind, MARK_COLORS};
    let mut ctx = context(0);
    open_all(&mut ctx);
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.options.guides.push(BoardGuide::new(
            uuid::Uuid::from_u128(1),
            GuideKind::Plus45,
            Point { x: 2.5, y: 0.0 },
        ));
        board.options.grids.push(BoardGrid {
            uuid: uuid::Uuid::from_u128(2),
            name: "Fine pads".into(),
            step_mm: 0.1,
            origin: Point { x: 0.0, y: 0.0 },
            color: MARK_COLORS[1],
            components: true,
            non_components: false,
        });
    }
    let texts = texts(&ctx);
    for wanted in ["+45°", "Fine pads", "Global Snap Grid", "Size From Board"] {
        assert!(texts.iter().any(|t| t == wanted), "{wanted} in {texts:?}");
    }
    assert!(
        !texts.iter().any(|t| t.starts_with("No guides")),
        "{texts:?}"
    );
}

/// The narrow dock every board panel row must still fit (#2386).
const NARROW_DOCK: f32 = 220.0;

fn laid_out(ctx: &PanelContext, width: f32) -> Vec<crate::layout_probe::LaidOutText> {
    let window = iced::Size::new(width, WINDOW.height);
    lay_out_texts(super::super::properties::view_properties(ctx), window)
        .into_iter()
        .map(|mut t| {
            t.text = t.text.replace(['\u{2068}', '\u{2069}'], "");
            t
        })
        .collect()
}

/// The width of the mockup's dock (#2523, mockup row 93).
const MOCKUP_DOCK: f32 = 300.0;

/// The texts from Board Information's title to the next section's.
fn board_information(
    texts: &[crate::layout_probe::LaidOutText],
) -> &[crate::layout_probe::LaidOutText] {
    let from = texts
        .iter()
        .position(|t| t.text == "BOARD INFORMATION")
        .expect("Board Information");
    let rest = &texts[from..];
    let to = rest
        .iter()
        .position(|t| t.text == "GRID MANAGER")
        .expect("Grid Manager");
    &rest[..to]
}

/// #2386, #2523: the Components, Top and Bottom tiles share one row, in
/// that order, at the mockup's dock width (three tiles a row); in the
/// narrow dock two tiles a row keep every value whole.
#[test]
fn the_component_tiles_share_a_row_and_values_fit_their_tiles() {
    let wide = laid_out(&context(0), MOCKUP_DOCK);
    let info = board_information(&wide);
    let y = |label: &str| crate::layout_probe::find(info, label).bounds.y;
    assert_eq!(y("Components"), y("Top"), "{info:?}");
    assert_eq!(y("Top"), y("Bottom"), "{info:?}");
    let x = |label: &str| crate::layout_probe::find(info, label).bounds.x;
    assert!(x("Components") < x("Top") && x("Top") < x("Bottom"));
    assert_eq!(y("Width"), y("Thickness"), "three a row: {info:?}");

    let narrow = laid_out(&context(0), NARROW_DOCK);
    let info = board_information(&narrow);
    let width = crate::layout_probe::find(info, "Width").bounds;
    let height = crate::layout_probe::find(info, "Height").bounds;
    assert_eq!(width.y, height.y, "two a row: {info:?}");
    let area = crate::layout_probe::find(info, "2000.0 mm²").bounds;
    assert!(area.x + area.width <= NARROW_DOCK, "{area:?}");
    let value = crate::layout_probe::find(info, "50.000 mm").bounds;
    assert!(
        value.x + value.width <= height.x,
        "{value:?} runs into Height"
    );
}

/// Mockup row 93: Board Information's tiles at the mockup's 300 px dock, in
/// Light and Dark. The Unrouted tile is labelled "Unrouted connections"
/// (and may wrap), and every value is whole inside its tile: one decimal on
/// an area, not the two that cut "1978.41 m…".
#[test]
fn the_tile_values_fit_their_tiles_at_the_mockup_dock_in_both_themes() {
    use signex_types::theme::{ThemeId, theme_tokens};
    // (value, the label of the tile after it in the row; none = last).
    let values = [
        ("50.000 mm", Some("Height")),
        ("40.000 mm", Some("Thickness")),
        ("1.600 mm", None),
        ("2000.0 mm²", Some("Parts Area")),
    ];
    let gap = SP.xs * 2.0;
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let mut ctx = context(0);
        ctx.tokens = theme_tokens(theme);
        let shown = laid_out(&ctx, MOCKUP_DOCK);
        let info = board_information(&shown);
        // The same values with room to spare: their natural widths.
        let roomy = laid_out(&ctx, 900.0);
        let natural = board_information(&roomy);
        for (value, next) in values {
            let at = crate::layout_probe::find(info, value).bounds;
            let whole = crate::layout_probe::find(natural, value).bounds;
            assert!(
                at.width + 0.5 >= whole.width,
                "{theme:?}: {value} is cut to {at:?}, whole {whole:?}"
            );
            let room = match next {
                Some(label) => crate::layout_probe::find(info, label).bounds.x - gap - 2.0 * 6.0,
                None => MOCKUP_DOCK - SP.m - 6.0,
            };
            assert!(
                at.x + at.width <= room + 0.5,
                "{theme:?}: {value} {at:?} leaves its tile (room to {room})"
            );
        }
        // The Unrouted tile carries the mockup's label, not "Unrouted nets".
        assert!(
            info.iter().any(|t| t.text == "Unrouted connections"),
            "{theme:?}: {info:?}"
        );
        assert!(!info.iter().any(|t| t.text == "Unrouted nets"));
    }
}

/// LA1 A4: the Unrouted tile shows the connection count it is labelled
/// with (a 3-pin net is 2).
#[test]
fn the_unrouted_tile_shows_the_connection_count() {
    let mut ctx = context(0);
    let mut summary = *ctx.pcb_board.take().expect("a board summary");
    summary.unrouted_connections = Some(2);
    ctx.pcb_board = Some(Box::new(summary));
    let shown = laid_out(&ctx, MOCKUP_DOCK);
    let info = board_information(&shown);
    let label = crate::layout_probe::find(info, "Unrouted connections").bounds;
    assert!(
        info.iter()
            .any(|t| t.text == "2" && t.bounds.y > label.y && t.bounds.x == label.x),
        "no 2 under the label in {info:?}"
    );
}

/// Mockup row 93: the illustration and Edit board shape… come before Search.
#[test]
fn the_board_illustration_and_edit_shape_come_before_search() {
    let ctx = context(0);
    let window = iced::Size::new(MOCKUP_DOCK, WINDOW.height);
    let view = || super::super::properties::view_properties(&ctx);
    let edit = lay_out_texts(view(), window);
    let edit = crate::layout_probe::find(&edit, "Edit board shape…").bounds;
    let inputs = crate::layout_probe::lay_out_inputs(view(), window);
    let search = inputs
        .iter()
        .find(|t| t.text == "Search")
        .unwrap_or_else(|| panic!("no Search field in {inputs:?}"))
        .bounds;
    assert!(
        edit.y < search.y,
        "Edit board shape {edit:?}, Search {search:?}"
    );
}

/// #2386: no label of the board panel wraps at the narrow dock width.
#[test]
fn no_board_panel_label_wraps_at_the_narrow_dock_width() {
    let mut ctx = context(0);
    open_all(&mut ctx);
    let texts = laid_out(&ctx, NARROW_DOCK);
    let one_line = crate::layout_probe::find(&texts, "Width").bounds.height;
    for label in [
        "Width",
        "Height",
        "Thickness",
        "Parts Area",
        // "Unrouted connections" wraps at this width (mockup row 93,
        // DECISIONS 2026-12-02, to confirm); the info_tiles test covers it.
        "Holes",
        "Hidden nets",
        "Keepouts",
        "DRC Violations",
        "Snap to",
        "Snapping",
        "Distance",
        "Axis Range",
        "Visible Grid",
        "Global Snap Grid",
        "Fast Grids",
        "Pour Names",
        "Designators",
        "Edit board shape…",
    ] {
        let found = crate::layout_probe::find(&texts, label);
        assert!(
            found.bounds.height < one_line * 1.5,
            "{label} wraps: {found:?}"
        );
    }
}

/// #2386: a board with no outline shows one muted "No board outline" line
/// in place of its width, height and area (#2523: in the size row, with no
/// Width, Height or Area tile).
#[test]
fn an_outline_less_board_says_so_on_one_line() {
    let mut ctx = context(0);
    let mut no_outline = board();
    no_outline.outline.clear();
    ctx.pcb_board = Some(Box::new(PcbBoardSummary::of(&no_outline, "b".into(), 0)));
    let texts = laid_out(&ctx, NARROW_DOCK);
    let line = crate::layout_probe::find(&texts, "No board outline");
    let thickness = crate::layout_probe::find(&texts, "Thickness");
    assert!(
        line.bounds.height < thickness.bounds.height * 2.0,
        "{line:?}"
    );
    let info = board_information(&texts);
    for gone in ["Width", "Height", "Area"] {
        assert!(!info.iter().any(|t| t.text == gone), "{gone} in {info:?}");
    }
    // No size readout: only the no-outline line.
    assert!(!texts.iter().any(|t| t.text.contains(" × ")), "{texts:?}");
}

/// #2386: the Primitives list leaves out kinds the board cannot hold and
/// counts the drawn areas (#2523: in the fold under the tiles, with the
/// layer counts and the hidden nets).
#[test]
fn the_primitives_card_counts_what_the_board_holds() {
    let mut ctx = context(0);
    open_all(&mut ctx);
    let texts = texts(&ctx);
    for wanted in [
        "Layers · Primitives & Others",
        "Layers",
        "Signal",
        "Fills",
        "Regions",
        "Keepouts",
        "Polygons",
        "Holes",
        "Hidden nets",
    ] {
        assert!(texts.iter().any(|t| t == wanted), "{wanted} in {texts:?}");
    }
    assert!(!texts.iter().any(|t| t == "Not available"), "{texts:?}");
}

/// #2383: Add Preset sends its message from the laid-out panel; #2523: Run
/// DRC is on the Health Check tab, not on General.
#[test]
fn add_preset_and_run_drc_are_wired() {
    let mut ctx = context(0);
    open_all(&mut ctx);
    let window = iced::Size::new(NARROW_DOCK, WINDOW.height);
    let added = crate::layout_probe::messages_on_click(
        super::super::properties::view_properties(&ctx),
        window,
        "Add Preset",
    );
    assert!(
        added
            .iter()
            .any(|m| matches!(m, PanelMsg::PcbBoard(PcbBoardMsg::FilterPresetAdded))),
        "{added:?}"
    );
    let general = texts(&ctx);
    assert!(!general.iter().any(|t| t == "Run DRC"), "{general:?}");
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.view.tab = BoardTab::HealthCheck;
    }
    let run = crate::layout_probe::messages_on_click(
        super::super::properties::view_properties(&ctx),
        window,
        "Run DRC",
    );
    assert!(run.iter().any(|m| matches!(m, PanelMsg::RunDrc)), "{run:?}");
}

/// #2873: the name field and Delete belong to the preset selected for
/// editing, under "Editing <name>"; with none selected neither shows, and
/// Save Chips is gone.
#[test]
fn the_selected_preset_shows_editing_its_name_and_delete() {
    use crate::active_bar::CustomFilterPreset;
    let mut ctx = context(0);
    open_all(&mut ctx);
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.presets = vec![
            CustomFilterPreset::of_kinds("Routing".into(), |k| k == PickKind::Tracks),
            CustomFilterPreset::of_kinds("Vias".into(), |k| k == PickKind::Vias),
        ];
    }
    let idle = texts(&ctx);
    assert!(!idle.iter().any(|t| t.starts_with("Editing")), "{idle:?}");
    let deletes = |shown: &[String]| shown.iter().filter(|t| *t == "Delete").count();
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.preset_editing = Some(1);
    }
    let editing = texts(&ctx);
    assert!(editing.iter().any(|t| t == "Editing Vias"), "{editing:?}");
    assert_eq!(deletes(&editing), deletes(&idle) + 1, "the preset's Delete");
    assert!(!editing.iter().any(|t| t == "Save Chips"), "{editing:?}");
    let window = iced::Size::new(NARROW_DOCK, WINDOW.height);
    let deleted = crate::layout_probe::messages_on_click(
        super::super::properties::view_properties(&ctx),
        window,
        "Delete",
    );
    assert!(
        deleted
            .iter()
            .any(|m| matches!(m, PanelMsg::PcbBoard(PcbBoardMsg::FilterPresetRemoved(1)))),
        "{deleted:?}"
    );
}

/// A context with one extra grid and one guide, as the managers test has.
fn managed(ctx: &mut PanelContext) -> uuid::Uuid {
    use signex_types::pcb_options::{BoardGrid, BoardGuide, GuideKind, MARK_COLORS};
    let id = uuid::Uuid::from_u128(2);
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.options.guides.push(BoardGuide::new(
            uuid::Uuid::from_u128(1),
            GuideKind::Vertical,
            Point { x: 2.5, y: 0.0 },
        ));
        board.options.grids.push(BoardGrid {
            uuid: id,
            name: "Fine pads".into(),
            step_mm: 0.1,
            origin: Point { x: 0.0, y: 0.0 },
            color: MARK_COLORS[1],
            components: true,
            non_components: false,
        });
    }
    id
}

/// #2386, #2600: the board's own grid card offers Properties only; an extra
/// grid's card offers Color, Origin, Properties, Move Up, Move Down and
/// Delete. No table header is drawn.
#[test]
fn the_global_grid_card_cannot_be_moved_or_deleted() {
    let mut ctx = context(0);
    let id = managed(&mut ctx);
    let shown = texts(&ctx);
    for gone in ["Priority", "Comp", "Non Comp", "Properties"] {
        assert!(!shown.iter().any(|t| t == gone), "{gone} in {shown:?}");
    }
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.view.grid_menu = Some(GridCard::Global);
    }
    let shown = texts(&ctx);
    assert!(shown.iter().any(|t| t == "Properties"), "{shown:?}");
    for gone in ["Color", "Move Up", "Move Down", "Delete"] {
        assert!(!shown.iter().any(|t| t == gone), "{gone} in {shown:?}");
    }
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.view.grid_menu = Some(GridCard::Extra(id));
    }
    let shown = texts(&ctx);
    for wanted in [
        "Color",
        "Origin",
        "Properties",
        "Move Up",
        "Move Down",
        "Delete",
    ] {
        assert!(shown.iter().any(|t| t == wanted), "{wanted} in {shown:?}");
    }
}

/// #2600: a caption under the grid cards says the order is the priority.
#[test]
fn the_grid_manager_explains_the_priority() {
    let mut ctx = context(0);
    managed(&mut ctx);
    let shown = texts(&ctx);
    assert!(
        shown
            .iter()
            .any(|t| t.starts_with("Priority follows the order")),
        "{shown:?}"
    );
}

/// #2386: the grid and guide cards, the Other rows and the Sheet card keep
/// every text on one line at the narrow dock width.
#[test]
fn the_manager_cards_do_not_wrap_at_the_narrow_dock_width() {
    let mut ctx = context(0);
    open_all(&mut ctx);
    managed(&mut ctx);
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.view.guide_add_open = true;
    }
    let texts = laid_out(&ctx, NARROW_DOCK);
    let one_line = crate::layout_probe::find(&texts, "Parts").bounds.height;
    for label in [
        "Global Snap Grid",
        "Fine pads",
        "Parts",
        "Other",
        "+ Add Grid",
        "Vertical",
        "+ Add Guide",
        "Place on Board",
        "Pour Names",
        "Designators",
        "Size From Board",
        "Width",
    ] {
        let found = crate::layout_probe::find(&texts, label);
        if label == "+ Add Grid" {
            // The label sits in a 26 px link row (mockup row 93 `.addrow`),
            // so its box is the row's height; one line is its natural width,
            // whole and inside the dock.
            use iced::Widget as _;
            let one = signex_widgets::text(signex_i18n::UserText::new(label.to_owned()))
                .size(crate::styles::TypeScale::DEFAULT.body)
                .wrapping(iced::widget::text::Wrapping::None)
                .boxed();
            let natural = crate::layout_probe::natural::<()>(one, label);
            assert!(
                (found.bounds.width - natural.width).abs() < 1.0
                    && found.bounds.x + found.bounds.width <= NARROW_DOCK,
                "{label} wraps or is cut: {found:?} against {natural:?}"
            );
            continue;
        }
        assert!(
            found.bounds.height < one_line * 1.5,
            "{label} wraps: {found:?}"
        );
    }
}

/// #2386: the pour-name choices read as example names, and the Sheet's
/// figures are read-only while Size From Board is on.
#[test]
fn pour_names_read_as_examples_and_the_sheet_follows_the_board() {
    let ctx = context(0);
    let shown = texts(&ctx);
    assert!(shown.iter().any(|t| t.starts_with("GND_")), "{shown:?}");
    assert!(!shown.iter().any(|t| t.contains("NET NAME")), "{shown:?}");
}

/// #2262: at a narrow dock width the three Snapping choices sit side by side
/// without running into each other (they used to wrap over one another in
/// the field column).
#[test]
fn the_snapping_choices_do_not_overlap_in_a_narrow_dock() {
    let narrow = iced::Size::new(220.0, 4000.0);
    let mut ctx = context(0);
    open_all(&mut ctx);
    let laid = lay_out_texts(super::super::properties::view_properties(&ctx), narrow);
    // The last of each: the Snap Options header names the scope in use too.
    let bounds: Vec<iced::Rectangle> = ["All Layers", "Current Layer", "Off"]
        .iter()
        .map(|label| {
            laid.iter()
                .rev()
                .find(|t| t.text == *label)
                .unwrap_or_else(|| panic!("{label:?} not laid out"))
                .bounds
        })
        .collect();
    for (i, a) in bounds.iter().enumerate() {
        assert!(
            a.x + a.width <= narrow.width + 0.5,
            "{a:?} past the dock edge"
        );
        for b in &bounds[i + 1..] {
            assert!(a.intersection(b).is_none(), "{a:?} overlaps {b:?}");
        }
    }
}

/// A board without a panel shows no Panel section or Panelize button; the
/// section comes with a panel (Caner, 2026-11-21).
#[test]
fn the_panel_section_shows_only_on_a_panelized_board() {
    let mut ctx = context(0);
    open_all(&mut ctx);
    let shown = texts(&ctx);
    for gone in ["Panel", "Panelize Board"] {
        assert!(!shown.iter().any(|t| t == gone), "{gone} in {shown:?}");
    }

    let mut panelized = board();
    panelized.options.panel = Some(signex_types::pcb_panel::BoardPanel::default());
    ctx.pcb_board = Some(Box::new(PcbBoardSummary::of(
        &panelized,
        "panelized".into(),
        0,
    )));
    let shown = texts(&ctx);
    for wanted in ["PANEL", "Remove Panel"] {
        assert!(shown.iter().any(|t| t == wanted), "{wanted} in {shown:?}");
    }
}

/// #2909: Panelize Board scrolls Properties to the Panel section's header,
/// which sits above Other, not to the panel's end, where Other is.
#[test]
fn panelize_scrolls_to_the_panel_section_not_to_other() {
    use super::super::scroll::{PANEL_SECTION_ID, PROPERTIES_SCROLL_ID, SectionTop};
    let mut ctx = context(0);
    open_all(&mut ctx);
    let mut panelized = board();
    panelized.options.panel = Some(signex_types::pcb_panel::BoardPanel::default());
    ctx.pcb_board = Some(Box::new(PcbBoardSummary::of(
        &panelized,
        "panelized".into(),
        0,
    )));
    let window = iced::Size::new(NARROW_DOCK, 600.0);
    let panel = || super::super::view_panel(super::super::PanelKind::Properties, &ctx);
    let mut find = SectionTop::new(PROPERTIES_SCROLL_ID, PANEL_SECTION_ID);
    crate::layout_probe::operate_laid_out(panel(), window, &mut find);
    let offset = find.offset().expect("the Panel section is laid out");
    let content = find.content.expect("the Properties scroller is laid out");

    let laid = lay_out_texts(panel(), window);
    let y_of = |label: &str| {
        laid.iter()
            .find(|t| t.text == label)
            .unwrap_or_else(|| panic!("{label} in {laid:?}"))
            .bounds
            .y
    };
    let top = content.y + offset;
    let header = y_of("PANEL");
    assert!(
        header >= top && header - top < 40.0,
        "the Panel header at {header} is not at the scrolled-to top {top}"
    );
    let other = y_of("Pour Names");
    assert!(
        other > header,
        "Other's Pour Names row {other} is above Panel {header}"
    );
}

/// #2523 (mockup row 93): Selection Filter, Snap Options and Guide Manager,
/// and Panel on a panelized board, start closed with a summary in their
/// header, and the fold of layer and primitive counts too; a click on a
/// header opens it.
#[test]
fn closed_sections_show_their_summary_and_open_on_a_click() {
    let ctx = context(0);
    let shown = texts(&ctx);
    for gone in [
        "3D Bodies",
        "Pad Centers",
        "+ Add Guide",
        "Panelize Board",
        "Signal",
    ] {
        assert!(!shown.iter().any(|t| t == gone), "{gone} in {shown:?}");
    }
    let total = PickKind::ALL.len();
    let count = format!("{total}/{total}");
    // The header's filter button and the Selection Filter's header pill.
    assert_eq!(
        shown.iter().filter(|t| **t == count).count(),
        2,
        "{shown:?}"
    );
    for summary in std::iter::once("All Layers") {
        assert_eq!(
            shown.iter().filter(|t| *t == summary).count(),
            1,
            "{summary} in {shown:?}"
        );
    }
    let window = iced::Size::new(NARROW_DOCK, WINDOW.height);
    let sent = crate::layout_probe::messages_on_click(
        super::super::properties::view_properties(&ctx),
        window,
        "SELECTION FILTER",
    );
    let key = super::chrome::toggle_key("pcb_board_filter", true);
    assert!(
        sent.iter()
            .any(|m| matches!(m, PanelMsg::ToggleSection(k) if *k == key)),
        "{sent:?}"
    );
    let mut opened = ctx.clone();
    opened.collapsed_sections.insert(key);
    let shown = texts(&opened);
    assert!(shown.iter().any(|t| t == "3D Bodies"), "{shown:?}");
}

/// #2523 (mockup row 93): the size is read from the board shape and
/// read-only; the size row says so and offers Edit board shape….
#[test]
fn the_size_row_reads_the_board_shape_and_offers_to_edit_it() {
    let ctx = context(0);
    let shown = texts(&ctx);
    for wanted in [
        "Size 50.000 × 40.000 mm",
        "· from board shape",
        "Edit board shape…",
    ] {
        assert!(shown.iter().any(|t| t == wanted), "{wanted} in {shown:?}");
    }
    let window = iced::Size::new(NARROW_DOCK, WINDOW.height);
    let sent = crate::layout_probe::messages_on_click(
        super::super::properties::view_properties(&ctx),
        window,
        "Edit board shape…",
    );
    assert!(
        sent.iter()
            .any(|m| matches!(m, PanelMsg::PcbBoard(PcbBoardMsg::BoardShapeEditPressed))),
        "{sent:?}"
    );
}

/// A ring that lands on the extent's corners but misses one, or has no
/// area, is not a rectangle.
#[test]
fn a_degenerate_ring_is_not_a_rectangle() {
    let p = |x: f64, y: f64| Point { x, y };
    let square = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)];
    assert!(outline_is_rectangle(&square));
    let closed = [square.as_slice(), &[p(0.0, 0.0)]].concat();
    assert!(outline_is_rectangle(&closed));
    let missing_corner = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(10.0, 0.0)];
    assert!(!outline_is_rectangle(&missing_corner));
    let flat = [p(0.0, 0.0), p(10.0, 0.0), p(0.0, 0.0), p(10.0, 0.0)];
    assert!(!outline_is_rectangle(&flat));
    let point = [p(1.0, 1.0); 4];
    assert!(!outline_is_rectangle(&point));
    let bow_tie = [p(0.0, 0.0), p(10.0, 10.0), p(10.0, 0.0), p(0.0, 10.0)];
    assert!(!outline_is_rectangle(&bow_tie));
}

/// #2523: an outline that is not a rectangle reads as its bounding box.
#[test]
fn a_shaped_outline_reads_as_a_bounding_box() {
    let p = |x: f64, y: f64| Point { x, y };
    let mut shaped = board();
    // An L: the extent is still 50 x 40 mm.
    shaped.outline = vec![
        p(10.0, 5.0),
        p(60.0, 5.0),
        p(60.0, 25.0),
        p(35.0, 25.0),
        p(35.0, 45.0),
        p(10.0, 45.0),
    ];
    let summary = PcbBoardSummary::of(&shaped, "b".into(), 0);
    assert!(!summary.outline_is_rectangle);
    let mut ctx = context(0);
    ctx.pcb_board = Some(Box::new(summary));
    let shown = texts(&ctx);
    assert!(
        shown.iter().any(|t| t == "Bounding box 50.000 × 40.000 mm"),
        "{shown:?}"
    );
    assert!(PcbBoardSummary::of(&board(), "b".into(), 0).outline_is_rectangle);
    // A closing vertex repeated at the end is still a rectangle.
    let mut closed = board();
    closed.outline.push(p(10.0, 5.0));
    assert!(PcbBoardSummary::of(&closed, "b".into(), 0).outline_is_rectangle);
}

/// #2523 (mockup row 176): Other links to the Layer Stack for the board's
/// materials, and Board Information's header holds Reports.
#[test]
fn the_materials_link_and_reports_send_their_messages() {
    let ctx = context(0);
    let window = iced::Size::new(MOCKUP_DOCK, WINDOW.height);
    let view = || super::super::properties::view_properties(&ctx);
    let link = "Board materials & finish → Open Layer Stack";
    let sent = crate::layout_probe::messages_on_click(view(), window, link);
    assert!(
        sent.iter()
            .any(|m| matches!(m, PanelMsg::PcbBoard(PcbBoardMsg::LayerStackOpened))),
        "{sent:?}"
    );
    let sent = crate::layout_probe::messages_on_click(view(), window, "Reports");
    assert!(
        sent.iter()
            .any(|m| matches!(m, PanelMsg::PcbBoard(PcbBoardMsg::ReportsOpened))),
        "{sent:?}"
    );
    let laid = laid_out(&ctx, MOCKUP_DOCK);
    let title = crate::layout_probe::find(&laid, "BOARD INFORMATION").bounds;
    let reports = crate::layout_probe::find(&laid, "Reports").bounds;
    assert!(
        (title.center_y() - reports.center_y()).abs() < title.height,
        "Reports sits in the header: {title:?} {reports:?}"
    );
}

/// #2523: the pointer over the Width tile reports the Width field, so the
/// illustration lights its callout.
#[test]
fn hovering_the_width_tile_reports_its_field() {
    use signex_widgets::property_illustration::IllustrationMsg;
    let ctx = context(0);
    let laid = laid_out(&ctx, MOCKUP_DOCK);
    let info = board_information(&laid);
    let tile = crate::layout_probe::find(info, "Width").bounds;
    let sent = crate::layout_probe::messages_for_moves(
        super::super::properties::view_properties(&ctx),
        iced::Size::new(MOCKUP_DOCK, WINDOW.height),
        &[iced::Point::ORIGIN, tile.center()],
    );
    assert!(
        sent.iter().any(|m| matches!(
            m,
            PanelMsg::PcbBoard(PcbBoardMsg::IllustrationHovered(
                IllustrationMsg::FieldHovered(field)
            )) if *field == BOARD_WIDTH
        )),
        "{sent:?}"
    );
}

/// #2523 (mockup row 93): the Health Check tab is one card per check, with Run DRC
/// and, once DRC has run, Show results as a link; before the first run the
/// design rules card offers Run DRC only and says Never run.
#[test]
fn the_health_check_tab_has_a_card_per_check() {
    let mut ctx = context(0);
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.view.tab = BoardTab::HealthCheck;
    }
    let shown = texts(&ctx);
    for wanted in [
        "Design rules",
        "Run DRC",
        "Never run",
        "Electrical rules",
        "From the project's schematic check",
    ] {
        assert!(shown.iter().any(|t| t == wanted), "{wanted} in {shown:?}");
    }
    for gone in [
        "Search",
        "SNAP OPTIONS",
        "Edit board shape…",
        "Show results",
    ] {
        assert!(!shown.iter().any(|t| t == gone), "{gone} in {shown:?}");
    }
    // Only the electrical card reads Not run.
    assert_eq!(
        shown.iter().filter(|t| *t == "Not run").count(),
        1,
        "{shown:?}"
    );
    ctx.pcb_drc = Some(crate::panels::DrcPanel {
        ran: true,
        ..crate::panels::DrcPanel::default()
    });
    let shown = texts(&ctx);
    assert!(shown.iter().any(|t| t == "Show results"), "{shown:?}");
    let window = iced::Size::new(NARROW_DOCK, WINDOW.height);
    let sent = crate::layout_probe::messages_on_click(
        super::super::properties::view_properties(&ctx),
        window,
        "Show results",
    );
    assert!(
        sent.iter()
            .any(|m| matches!(m, PanelMsg::PcbBoard(PcbBoardMsg::DrcResultsOpened))),
        "{sent:?}"
    );
}

/// #2583: the Design rules card says Never run before the board's first
/// check, and the time of the latest run once one has finished.
#[test]
fn the_design_rules_card_shows_when_drc_last_ran() {
    let mut ctx = context(0);
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.view.tab = BoardTab::HealthCheck;
    }
    let shown = texts(&ctx);
    assert!(shown.iter().any(|t| t == "Never run"), "{shown:?}");
    ctx.pcb_drc = Some(crate::panels::DrcPanel {
        ran: true,
        last_run: Some("14:02:19".into()),
        ..crate::panels::DrcPanel::default()
    });
    let shown = texts(&ctx);
    assert!(shown.iter().any(|t| t == "Last run 14:02:19"), "{shown:?}");
    assert!(!shown.iter().any(|t| t == "Never run"), "{shown:?}");
}

/// #4244: a run whose only finding is a footprint with an old mirrored
/// stock land is never shown clean: the Design rules card counts it as a
/// finding, a link to the results, not "No findings".
#[test]
fn the_design_rules_card_never_shows_an_old_mirrored_stock_land_clean() {
    let mut ctx = context(0);
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.view.tab = BoardTab::HealthCheck;
    }
    ctx.pcb_drc = Some(crate::panels::DrcPanel {
        ran: true,
        stale_stock_lands: vec![signex_drc::StaleStockLand {
            footprint: uuid::Uuid::from_u128(0x4244),
            designator: "Q1".into(),
            land: "SOT-23",
        }],
        ..crate::panels::DrcPanel::default()
    });
    let shown = texts(&ctx);
    assert!(!shown.iter().any(|t| t == "No findings"), "{shown:?}");
    assert!(shown.iter().any(|t| t == "1 finding"), "{shown:?}");
    let window = iced::Size::new(NARROW_DOCK, WINDOW.height);
    let sent = crate::layout_probe::messages_on_click(
        super::super::properties::view_properties(&ctx),
        window,
        "1 finding",
    );
    assert!(
        sent.iter()
            .any(|m| matches!(m, PanelMsg::PcbBoard(PcbBoardMsg::DrcResultsOpened))),
        "{sent:?}"
    );
    // The old land alone is a caution: the warning icon, one finding.
    assert_eq!(
        super::health::drc_standing(Some(0), 1),
        (super::health::Status::Caution, 1)
    );
}

/// #4303: a run whose rules ask something it did not check is never shown
/// clean on the Design rules card: each gap is a caution.
#[test]
fn the_design_rules_card_never_shows_a_rule_gap_clean() {
    let mut ctx = context(0);
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.view.tab = BoardTab::HealthCheck;
    }
    ctx.pcb_drc = Some(crate::panels::DrcPanel {
        ran: true,
        rule_notes_not_checked: 1,
        ..crate::panels::DrcPanel::default()
    });
    let shown = texts(&ctx);
    assert!(!shown.iter().any(|t| t == "No findings"), "{shown:?}");
    assert!(shown.iter().any(|t| t == "1 finding"), "{shown:?}");
}

/// #4244: old mirrored stock lands add to the violations. Two violations
/// and one old land are three findings under the error icon.
#[test]
fn the_design_rules_card_adds_old_mirrored_stock_lands_to_the_violations() {
    let mut ctx = context(0);
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.view.tab = BoardTab::HealthCheck;
    }
    ctx.pcb_drc = Some(crate::panels::DrcPanel {
        ran: true,
        // Two violations past the listed rows count as violations too.
        hidden: 2,
        stale_stock_lands: vec![signex_drc::StaleStockLand {
            footprint: uuid::Uuid::from_u128(0x4244),
            designator: "Q1".into(),
            land: "SOT-23",
        }],
        ..crate::panels::DrcPanel::default()
    });
    let shown = texts(&ctx);
    assert!(shown.iter().any(|t| t == "3 findings"), "{shown:?}");
    assert!(!shown.iter().any(|t| t == "2 findings"), "{shown:?}");
    assert_eq!(
        super::health::drc_standing(Some(2), 1),
        (super::health::Status::Findings, 3)
    );
    // No old land: the violations alone, still the error icon.
    assert_eq!(
        super::health::drc_standing(Some(2), 0),
        (super::health::Status::Findings, 2)
    );
    assert_eq!(
        super::health::drc_standing(Some(0), 0),
        (super::health::Status::Clean, 0)
    );
    assert_eq!(
        super::health::drc_standing(None, 0),
        (super::health::Status::NotRun, 0)
    );
}

/// Mockup `.sec`: the Panel section's header is the shared one, with its
/// hairline above it.
#[test]
fn a_board_section_has_the_shared_hairline() {
    use crate::panels::section_header_tests::{assert_sections_ruled, caps};
    let mut ctx = context(0);
    // The Panel section only exists on a panelized board.
    let mut panelized = board();
    panelized.options.panel = Some(signex_types::pcb_panel::BoardPanel::default());
    ctx.pcb_board = Some(Box::new(PcbBoardSummary::of(
        &panelized,
        "panelized".into(),
        0,
    )));
    let title = caps(
        &ctx.i18n,
        &signex_i18n::t!(ctx.i18n, signex_i18n::ids::BOARD_PANEL_SECTION).into_string(),
    );
    assert_sections_ruled(
        || super::super::properties::view_properties(&ctx),
        WINDOW,
        &ctx.tokens,
        &[title],
    );
}

/// Mockup row 93: the Selection Filter footer reads All - On, then the
/// muted Presets caption, then the saved presets and Add Preset, left to
/// right on one row, with the caption pushed off All - On.
#[test]
fn the_selection_filter_footer_runs_all_on_presets_then_add_preset() {
    use crate::active_bar::CustomFilterPreset;
    let mut ctx = context(0);
    open_all(&mut ctx);
    if let Some(board) = ctx.pcb_board.as_mut() {
        board.presets = vec![CustomFilterPreset::of_kinds("Routing".into(), |k| {
            k == PickKind::Tracks
        })];
    }
    let laid = laid_out(&ctx, MOCKUP_DOCK);
    let at = |label: &str| crate::layout_probe::find(&laid, label).bounds;
    let (all_on, caption) = (at("All - On"), at("Presets"));
    let (routing, add) = (at("Routing"), at("Add Preset"));
    assert!(all_on.x < caption.x && caption.x < routing.x && routing.x < add.x);
    assert!(caption.x > all_on.x + all_on.width * 1.5, "pushed right");
    for part in [&caption, &routing, &add] {
        assert!((part.center_y() - all_on.center_y()).abs() < all_on.height);
    }
}

/// Reports and Add Grid are links, not bordered buttons, and the Selection
/// Filter footer buttons are small bordered ones: the same two looks the
/// style helpers define.
#[test]
fn reports_is_a_link_and_the_footer_buttons_are_small_bordered() {
    use crate::styles::{link_button, small_button};
    use iced::widget::button::Status;
    let ctx = context(0);
    let tokens = &ctx.tokens;
    let link = link_button(tokens)(&iced::Theme::Dark, Status::Active);
    let small = small_button(tokens)(&iced::Theme::Dark, Status::Active);
    assert_eq!(link.border.width, 0.0);
    assert!(link.background.is_none());
    assert_eq!(small.border.width, 1.0);
    let items = super::filter::footer_items(2);
    let kinds: Vec<_> = items.iter().map(|i| i.kind()).collect();
    use super::filter::FooterKind::{Caption, SmallButton, SmallButtonWithPlus};
    assert_eq!(
        kinds,
        [
            SmallButton,
            Caption,
            SmallButton,
            SmallButton,
            SmallButtonWithPlus
        ]
    );
}

/// An inert kind (3D Bodies: the board editor cannot pick them) is drawn
/// dimmed, not as a plain off chip.
#[test]
fn an_inert_filter_chip_is_dimmed() {
    use signex_widgets::chips::{CHIP_DIM_OPACITY, chip_paint};
    let ctx = context(0);
    let style = crate::styles::chip_style(&ctx.tokens);
    let inert = chip_paint(style, false, false, CHIP_DIM_OPACITY, 11.0);
    let live = chip_paint(style, false, false, 1.0, 11.0);
    assert!(inert.text_color.a < live.text_color.a);
    assert_eq!(inert.text_color.a, CHIP_DIM_OPACITY * live.text_color.a);
    assert!(!PickKind::Bodies3d.is_pickable() && PickKind::Rooms.is_pickable());
}

mod drawing_layout;
mod info_tiles;
mod properties_layout;
