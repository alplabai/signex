//! A dock panel body sits one side inset in from the left and ends, at the
//! right, the same inset in from the panel edge, plus the scrollbar's room
//! while the body scrolls (Caner, 2026-12-03, #3473, #3480; the room only
//! while it scrolls, Caner, 2026-12-11, #3844): nothing runs under the bar
//! and a body that fits has equal side insets. Every dock panel,
//! at the default and the narrowest dock width, in Graphite Light and Dark,
//! in a window short enough that the body scrolls and in one tall enough that
//! it does not. The main panels are filled with long rows, so text reaches
//! the right edge.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Size;
use signex_i18n::I18n;
use signex_types::reuse::ReuseScope;
use signex_types::reuse::summary::SnippetSummary;
use signex_types::schematic::{SelectedItem, SelectedKind};
use signex_types::theme::{ThemeId, canvas_colors, theme_tokens};

use super::components_panel::details::symbol_canvas::SheetGrid;
use super::components_panel::details::{ComponentDetails, view as details_view};
use super::drc::{DrcPanel, DrcRow};
use super::erc_panel::{ErcDiagnosticEntry, ErcSeverityLite};
use super::net_inspector::{NetListStatus, NetRow};
use super::object_list::model::{RowName, RowValue};
use super::object_list::{
    ObjectKind, ObjectListState, ObjectListStatus, ObjectListView, ObjectRef, ObjectRow,
};
use super::{
    ALL_PANELS, NetInspectorView, PanelContext, PanelKind, PcbNetsSummary, PcbPanelMode, view_panel,
};
use crate::app::snippets_panel::{SnippetCard, SnippetGroup, SnippetsStatus, SnippetsView};
use crate::diagnostics::{DiagnosticEntry, DiagnosticLevel};
use crate::dock::{DEFAULT_RIGHT_DOCK_WIDTH, MIN_SIDE_DOCK_WIDTH};
use crate::kit::metrics::{PANE_SCROLL_ROOM, PANEL_SIDE_INSET};
use crate::layout_probe::{LaidOutScroll, LaidOutText, lay_out_scrollables, lay_out_texts};
use crate::library::state::{ComponentsPanelRowKey, ComponentsPanelState};
use crate::render_config::GridStyle;

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const WIDTHS: [f32; 2] = [DEFAULT_RIGHT_DOCK_WIDTH, MIN_SIDE_DOCK_WIDTH];
/// Tall enough that no body scrolls.
const TALL: f32 = 1600.0;
/// Short enough that every body scrolls, and tall enough that none does.
const HEIGHTS: [f32; 2] = [120.0, TALL];

/// Slack for the rounding of the fractional insets.
const EPSILON: f32 = 0.5;

/// A sentence long enough to wrap in the narrowest dock.
const LONG: &str = "Pin 14 of U7 drives the net VDD_CORE_1V8_SWITCHED_FILTERED twice";

/// Panels the dock draws elsewhere: the Components and Library panels have
/// their own views, the Output Jobs panel opens as a tab.
fn is_drawn_here(kind: PanelKind) -> bool {
    !matches!(
        kind,
        PanelKind::Components
            | PanelKind::Library
            | PanelKind::SchLibrary
            | PanelKind::FootprintLibrary
            | PanelKind::OutputJobs
            | PanelKind::Extension(_)
    )
}

/// The text boxes of `texts` in a vertical scroller of the view that start
/// left of the side inset or end right of the content edge, and how many
/// were checked.
fn crossings(scrolls: &[LaidOutScroll], texts: &[LaidOutText]) -> (Vec<String>, usize) {
    let mut crossed = Vec::new();
    let mut checked = 0;
    for scroll in scrolls {
        // A sideways scroller holds content wider than its viewport.
        if scroll.max_x() > EPSILON {
            continue;
        }
        let start = scroll.bounds.x + PANEL_SIDE_INSET;
        let scrolls = scroll.content.height > scroll.bounds.height + EPSILON;
        let room = if scrolls { PANE_SCROLL_ROOM } else { 0.0 };
        let end = scroll.bounds.x + scroll.bounds.width - PANEL_SIDE_INSET - room;
        for text in texts {
            if !scroll.bounds.contains(text.bounds.center()) {
                continue;
            }
            checked += 1;
            let right = text.bounds.x + text.bounds.width;
            if text.bounds.x < start - EPSILON {
                crossed.push(format!("{:?} starts at {}", text.text, text.bounds.x));
            }
            if right > end + EPSILON {
                crossed.push(format!("{:?} ends at {right}", text.text));
            }
        }
    }
    (crossed, checked)
}

/// The scrollers of `scrolls` that no other one holds: a panel's pane, not a
/// scroller nested inside it. Of two with the same bounds the first in tree
/// order, the outer one, is kept.
pub(in crate::panels) fn outermost(scrolls: &[LaidOutScroll]) -> Vec<&LaidOutScroll> {
    let holds = |outer: &LaidOutScroll, inner: &LaidOutScroll| {
        let (o, i) = (outer.bounds, inner.bounds);
        o.x <= i.x + EPSILON
            && o.y <= i.y + EPSILON
            && o.x + o.width >= i.x + i.width - EPSILON
            && o.y + o.height >= i.y + i.height - EPSILON
    };
    scrolls
        .iter()
        .enumerate()
        .filter(|&(at, inner)| {
            !scrolls.iter().enumerate().any(|(other, outer)| {
                other != at && holds(outer, inner) && (other < at || !holds(inner, outer))
            })
        })
        .map(|(_, scroll)| scroll)
        .collect()
}

/// How far the leftmost text shown in `scroll` starts in from its left edge;
/// `None` when it shows no text.
pub(in crate::panels) fn leftmost_offset(
    scroll: &LaidOutScroll,
    texts: &[LaidOutText],
) -> Option<f32> {
    texts
        .iter()
        .filter(|text| scroll.bounds.contains(text.bounds.center()))
        .map(|text| text.bounds.x - scroll.bounds.x)
        .reduce(f32::min)
}

/// Asserts the leftmost text of `scroll` starts at the side inset: not
/// before it, and no more than `slack` past it (a card's own padding), so a
/// second inset, a whole inset past it, fails (#3529).
pub(in crate::panels) fn assert_starts_at_inset(
    scroll: &LaidOutScroll,
    texts: &[LaidOutText],
    slack: f32,
    what: &str,
) {
    let at = leftmost_offset(scroll, texts).unwrap_or_else(|| panic!("{what}: no text shown"));
    assert!(
        at >= PANEL_SIDE_INSET - EPSILON && at <= PANEL_SIDE_INSET + slack + EPSILON,
        "{what}: the leftmost text starts {at} px in, not at the {PANEL_SIDE_INSET} px inset \
         (+{slack})"
    );
}

/// Checks every outermost scroller of `kind`'s body at each dock width, in
/// a window tall enough that nothing scrolls out of view.
fn check_starts(kind: PanelKind, ctx: &PanelContext, slack: f32, label: &str) {
    for width in WIDTHS {
        let window = Size::new(width, TALL);
        let scrolls = lay_out_scrollables(view_panel(kind, ctx), window);
        let texts = lay_out_texts(view_panel(kind, ctx), window);
        let panes = outermost(&scrolls);
        assert!(
            !panes.is_empty(),
            "{kind:?} {label} {width}: no pane scroller"
        );
        for pane in panes {
            let what = format!("{kind:?} {label} {width}");
            assert_starts_at_inset(pane, &texts, slack, &what);
        }
    }
}

fn context(id: ThemeId) -> PanelContext {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.tokens = theme_tokens(id);
    ctx
}

fn diagnostic(id: u64, level: DiagnosticLevel) -> DiagnosticEntry {
    DiagnosticEntry {
        id,
        level,
        code: "SIGNEX-LIBRARY".into(),
        message: format!("{LONG} ({id})"),
        at: chrono::Utc::now(),
        link: None,
        document: Some(PathBuf::from("/w/p/power_supply_sheet.snxsch")),
        object: None,
    }
}

fn erc_entry(index: usize, severity: ErcSeverityLite) -> ErcDiagnosticEntry {
    ErcDiagnosticEntry {
        global_index: index,
        sheet_name: "power".into(),
        sheet_path: "power.snxsch".into(),
        severity,
        rule_label: "Pin type conflict".into(),
        rule_kind: None,
        message: format!("{LONG} ({index})"),
        world_x: 120.65,
        world_y: 88.9,
        shown_y: 88.9,
        select: None,
        locatable: true,
        net: None,
        rule_id: "builtin::pin_type_conflict".into(),
        waiver_key: None,
    }
}

fn drc_row(index: usize) -> DrcRow {
    DrcRow {
        index,
        kind: signex_drc::ViolationKind::Clearance,
        a: "VDD_CORE_1V8_SWITCHED_FILTERED".into(),
        b: "GND_ANALOG_SENSE_RETURN".into(),
        measured_mm: "0.100".into(),
        required_mm: "0.150".into(),
        over_maximum: false,
        x_mm: "1.000".into(),
        y_mm: "2.000".into(),
        layer: Some(signex_types::pcb_layer::CopperLayer::Top),
        layers: vec![signex_types::pcb_layer::CopperLayer::Top],
        key: format!("k{index}"),
        rule: "builtin::clearance".into(),
        severity: Some(signex_types::violation::Severity::Error),
        objects: 2,
        waiver: None,
        courtyard: None,
    }
}

fn snippet_card(name: &str) -> SnippetCard {
    SnippetCard {
        name: name.to_string(),
        file: PathBuf::from(format!("/p/snippets/{name}.snxsch")),
        relative: format!("snippets/{name}.snxsch"),
        summary: Arc::new(Ok(SnippetSummary {
            parts: 12,
            wires: 30,
            net_labels: 7,
            ..Default::default()
        })),
        art: None,
        hovered: false,
        dragged: false,
    }
}

/// The main panels, each holding rows long enough to reach the right edge.
fn filled(id: ThemeId) -> Vec<(PanelKind, PanelContext)> {
    let mut messages = context(id);
    messages.diagnostics = (1..=8)
        .map(|n| {
            let level = if n % 2 == 0 {
                DiagnosticLevel::Warning
            } else {
                DiagnosticLevel::Info
            };
            diagnostic(n, level)
        })
        .collect();
    messages.diagnostics_level = "info".into();

    let mut erc = context(id);
    erc.erc_ran = true;
    erc.erc_diagnostics = (0..6)
        .map(|n| {
            let severity = if n % 2 == 0 {
                ErcSeverityLite::Error
            } else {
                ErcSeverityLite::Warning
            };
            erc_entry(n, severity)
        })
        .collect();

    let mut drc = context(id);
    drc.pcb_drc = Some(DrcPanel {
        ran: true,
        rows: (0..6).map(drc_row).collect(),
        ..DrcPanel::default()
    });

    let mut snippets = context(id);
    snippets.snippets = Arc::new(SnippetsView {
        status: SnippetsStatus::Ready,
        query: String::new(),
        total: 4,
        has_project: true,
        has_library: true,
        groups: vec![SnippetGroup {
            scope: ReuseScope::Project,
            count: 4,
            folded: false,
            cards: (0..4)
                .map(|n| snippet_card(&format!("Switching regulator feedback divider {n}")))
                .collect(),
        }],
    });

    let mut inspector = context(id);
    inspector.net_inspector = NetInspectorView {
        status: NetListStatus::Ready,
        total: 6,
        nets: (0..6)
            .map(|n| NetRow {
                name: format!("VDD_CORE_1V8_SWITCHED_FILTERED_{n}"),
                class: None,
                pins: 14,
                expanded: false,
                members: Vec::new(),
                more: 0,
            })
            .collect(),
        ..NetInspectorView::default()
    };

    let nets: Vec<serde_json::Value> = (1..=8)
        .map(|n| serde_json::json!({"number": n, "name": format!("DDR_DATA_BYTE_LANE_{n}_P")}))
        .collect();
    let board: signex_types::pcb::PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": uuid::Uuid::from_u128(1),
        "nets": nets,
    }))
    .expect("a board");
    let mut pcb_nets = context(id);
    pcb_nets.pcb_nets = Some(PcbNetsSummary::of(&board));
    pcb_nets.pcb_layers.board = Some("board.snxpcb".into());
    pcb_nets.pcb_panel.mode = PcbPanelMode::Nets;

    let mut object_list = context(id);
    let sheet = PathBuf::from("proj").join("power_supply_sheet.snxsch");
    let mut state = ObjectListState::default();
    state.source.rows = Arc::new(
        (0..8u128)
            .map(|n| ObjectRow {
                kind: ObjectKind::Part,
                name: RowName::Text(format!("U{n}_{LONG}")),
                value: RowValue::Text(format!("{LONG} ({n})")),
                sheet: "power_supply_sheet".into(),
                target: ObjectRef {
                    sheet: sheet.clone(),
                    item: SelectedItem::new(uuid::Uuid::from_u128(n + 1), SelectedKind::Symbol),
                    at: signex_types::schematic::Point { x: 0.0, y: 0.0 },
                },
            })
            .collect(),
    );
    object_list.object_list = ObjectListView::build(
        &state,
        &state.source,
        ObjectListStatus::Ready,
        Some(sheet),
        &[],
        I18n::en_us_ref(),
    );

    vec![
        (PanelKind::ObjectList, object_list),
        (PanelKind::Messages, messages),
        (PanelKind::Erc, erc),
        (PanelKind::Drc, drc),
        (PanelKind::Snippets, snippets),
        (PanelKind::NetInspector, inspector),
        (PanelKind::PcbNets, pcb_nets),
    ]
}

fn check(kind: PanelKind, ctx: &PanelContext, label: &str) -> usize {
    let mut checked = 0;
    for width in WIDTHS {
        for height in HEIGHTS {
            let window = Size::new(width, height);
            let scrolls = lay_out_scrollables(view_panel(kind, ctx), window);
            let texts = lay_out_texts(view_panel(kind, ctx), window);
            let (crossed, seen) = crossings(&scrolls, &texts);
            assert!(
                crossed.is_empty(),
                "{kind:?} {label} {width}x{height}: {crossed:?}"
            );
            checked += seen;
        }
    }
    checked
}

#[test]
fn no_dock_panel_body_leaves_its_side_insets_or_the_scrollbar_room() {
    let mut checked = 0;
    for id in THEMES {
        let ctx = context(id);
        for &kind in ALL_PANELS.iter().filter(|k| is_drawn_here(**k)) {
            checked += check(kind, &ctx, &format!("{id:?} empty"));
        }
    }
    assert!(checked > 0, "no text was laid out in a panel scroller");
}

/// The filled panels show their long rows: each reaches the edge, so the
/// check has something to catch.
#[test]
fn the_main_panels_with_long_rows_keep_their_insets() {
    for id in THEMES {
        for (kind, ctx) in filled(id) {
            let seen = check(kind, &ctx, &format!("{id:?} filled"));
            assert!(seen > 0, "{kind:?} {id:?}: no text was laid out");
        }
    }
}

/// The Properties panel with a placed part selected and its footprint read:
/// the General rows, the Footprint section with its preview, the Pins table.
fn properties_with_part(id: ThemeId) -> PanelContext {
    use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind, Symbol};

    use super::{FootprintCardFacts, FootprintCardStatus, FootprintCardView};
    use crate::app::{TabInfo, TabKind};

    let (mut app, _boot) = crate::app::Signex::new();
    let path = PathBuf::from("main.snxsch");
    app.document_state.tabs.push(TabInfo {
        title: "main.snxsch".into(),
        path,
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    let part = uuid::Uuid::from_u128(1);
    let sheet = SchematicSheet {
        paper_size: "A4".into(),
        symbols: vec![Symbol {
            uuid: part,
            lib_id: "Stock/R:STOCK-R".into(),
            reference: "R3".into(),
            value: LONG.into(),
            footprint: "Chip-0201".into(),
            position: Point::new(10.0, 10.0),
            ..Default::default()
        }],
        ..Default::default()
    };
    app.apply_loaded_schematic(Some(sheet), false, false, false);
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(part, SelectedKind::Symbol)];
    app.update_selection_info();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.tokens = theme_tokens(id);
    let mut footprint = signex_library::primitive::Footprint::empty("Chip-0201");
    footprint.pads = [("1", -0.33), ("2", 0.33)]
        .into_iter()
        .map(|(number, x)| signex_library::primitive::Pad {
            number: number.into(),
            position: [x, 0.0],
            size: [0.46, 0.42],
            ..Default::default()
        })
        .collect();
    ctx.footprint_card = Some(FootprintCardView {
        name: "Chip-0201".into(),
        key: None,
        version: 0,
        status: FootprintCardStatus::Ready(Arc::new(FootprintCardFacts::of(&footprint))),
    });
    ctx
}

/// The Properties rows, the Footprint section and its preview start and end
/// where every other panel's body does (#3480, #3494).
#[test]
fn the_properties_panel_with_a_selected_part_keeps_its_insets() {
    for id in THEMES {
        let ctx = properties_with_part(id);
        assert!(
            ctx.selected_kind.is_some(),
            "{id:?}: the part is selected in the panel context"
        );
        let seen = check(PanelKind::Properties, &ctx, &format!("{id:?} part"));
        assert!(seen > 0, "{id:?}: no text was laid out");
    }
}

/// The Components details pane with a part selected: the card, the notes and
/// the parameter table all start and end at the same places, scrolling or
/// not.
#[test]
fn the_components_details_keep_their_insets() {
    let mut panel = ComponentsPanelState {
        selected: Some(ComponentsPanelRowKey {
            library_path: PathBuf::from("Lib.snxlib"),
            table: "parts".into(),
            row_id: signex_library::RowId(uuid::Uuid::from_u128(1)),
        }),
        ..Default::default()
    };
    panel.details.loaded = Some(Box::new(ComponentDetails {
        internal_pn: "IC-1".into(),
        class: "IC".into(),
        lifecycle: "Released".into(),
        state: signex_library::LifecycleState::Released,
        manufacturer: "Maker".into(),
        mpn: "MPN-1".into(),
        description: "A part with a description long enough to wrap in a narrow dock".into(),
        has_footprint_ref: false,
        symbol_unbound: true,
        footprint_unbound: true,
        symbol: None,
        footprint: None,
        default_footprint: None,
        alternate_footprints: Vec::new(),
        parameters: (0..12)
            .map(|n| (format!("Param {n}"), format!("Value {n}")))
            .collect(),
        notes: (0..6).map(|n| format!("{LONG} {n}")).collect(),
    }));
    let i18n = I18n::en_us();
    let grid = SheetGrid {
        visible: true,
        pitch_mm: 2.54,
        style: GridStyle::Dots,
    };
    let mut checked = 0;
    for id in THEMES {
        let tokens = theme_tokens(id);
        let colors = canvas_colors(id);
        for width in WIDTHS {
            for height in HEIGHTS {
                let window = Size::new(width, height);
                let build = || details_view(&panel, None, &tokens, &colors, grid, 1.0, &i18n);
                let scrolls = lay_out_scrollables(build(), window);
                let texts = lay_out_texts(build(), window);
                let (crossed, seen) = crossings(&scrolls, &texts);
                assert!(crossed.is_empty(), "{id:?} {width}x{height}: {crossed:?}");
                checked += seen;
            }
        }
    }
    assert!(checked > 0, "no text was laid out in the details scroller");
}

/// The Library browser with the stock library open (read through
/// `LibraryState`, as its own tests do): the sidebar and the grid keep their
/// insets in both themes, at the widest and the narrowest supported tab.
#[test]
fn the_library_browser_with_a_library_keeps_its_insets() {
    use crate::library::browser::narrow_tests::{app_with_the_stock_open, stock_file};
    use crate::library::browser::{MIN_BROWSER_W, PreviewLook, view_at};

    let app = app_with_the_stock_open();
    let stock = stock_file();
    let mut checked = 0;
    for id in THEMES {
        let tokens = theme_tokens(id);
        for width in [1600.0, MIN_BROWSER_W] {
            for height in HEIGHTS {
                let window = Size::new(width, height);
                let build = || {
                    view_at(
                        width,
                        &stock,
                        &app.library,
                        &app.library.library_browsers[&stock],
                        &tokens,
                        &app.ui_state.i18n,
                        PreviewLook::for_tests(),
                    )
                };
                let scrolls = lay_out_scrollables(build(), window);
                let texts = lay_out_texts(build(), window);
                let (crossed, seen) = crossings(&scrolls, &texts);
                assert!(crossed.is_empty(), "{id:?} {width}x{height}: {crossed:?}");
                checked += seen;
            }
        }
    }
    assert!(checked > 0, "no text was laid out in a browser scroller");
}

// #3529: the leftmost text of a panel starts AT the side inset, not only
// not before it. A scroller nested in the pane's, or a body that keeps its
// own side padding inside it, starts it a whole second inset in.

/// The Navigator with a project's sheets: the filter, the Sheets rows and
/// the hint start at the pane's inset, with no scroller of their own.
#[test]
fn the_navigator_starts_at_the_inset() {
    use crate::app::sheet_hierarchy::{SheetHierarchy, SheetNode, SheetNodeKind};
    let node = |name: &str, file: &str, children: Vec<SheetNode>| SheetNode {
        name: name.to_string(),
        filename: file.to_string(),
        placed_as: None,
        path: PathBuf::from("/proj").join(file),
        kind: SheetNodeKind::Present,
        detail: None,
        children,
    };
    for id in THEMES {
        let mut ctx = context(id);
        ctx.navigator.hierarchy = Some(SheetHierarchy {
            fold: Default::default(),
            root: Some(node(
                "root",
                "root.snxsch",
                vec![node("Power supply", "power_supply_sheet.snxsch", vec![])],
            )),
            loose: Vec::new(),
        });
        ctx.navigator.rebuild_tree(None, &[]);
        check_starts(PanelKind::Navigator, &ctx, 0.0, &format!("{id:?}"));
    }
}

/// The Properties panel with parts selected: the Multi-Selection body
/// starts at the pane's inset, with no scroller of its own.
#[test]
fn the_multi_selection_starts_at_the_inset() {
    use signex_engine::{SelectionGroups, Shared, SymbolGroup};
    for id in THEMES {
        let mut ctx = context(id);
        ctx.has_schematic = true;
        ctx.selection_count = 3;
        ctx.multi_groups = SelectionGroups {
            symbols: Some(SymbolGroup {
                count: 3,
                value: Shared::Same("10k".into()),
                footprint: Shared::Mixed,
                dnp: Shared::Same(false),
                in_bom: Shared::Same(true),
                on_board: Shared::Mixed,
                parameters: Vec::new(),
            }),
            ..SelectionGroups::default()
        };
        let parts: Vec<SelectedItem> = (1..=3u128)
            .map(|n| SelectedItem::new(uuid::Uuid::from_u128(n), SelectedKind::Symbol))
            .collect();
        ctx.selection_form.kinds = super::multi_selection::SelectionKinds::of(&parts);
        check_starts(PanelKind::Properties, &ctx, 0.0, &format!("{id:?}"));
    }
}

/// The Compiled Design panel, compiled, in both modes: the rows pad their
/// own sides, so they start at the inset, as Drill Pairs does.
#[test]
fn the_compiled_design_rows_start_at_the_inset() {
    use super::compiled_design::{CompiledMode, CompiledStatus};
    for id in THEMES {
        for mode in [CompiledMode::Sheets, CompiledMode::Nets] {
            let mut ctx = context(id);
            ctx.compiled_design.panel.status = CompiledStatus::Ready;
            ctx.compiled_design.panel.mode = mode;
            check_starts(
                PanelKind::CompiledDesign,
                &ctx,
                0.0,
                &format!("{id:?} {mode:?}"),
            );
        }
    }
}

/// The History panel's message cards (no file, no repository, loading, a
/// failed read, the graph still loading) start at the inset; their text is
/// the card's own padding in.
#[test]
fn the_history_cards_start_at_the_inset() {
    use super::history::HistoryRenderMode;
    const CARD_PAD: f32 = crate::styles::Spacing::DEFAULT.m;
    let modes = [
        (HistoryRenderMode::NoActiveFile, false),
        (HistoryRenderMode::NoRepo, false),
        (HistoryRenderMode::FolderMissing("board".into()), false),
        (HistoryRenderMode::Loading, false),
        (HistoryRenderMode::Error("unreadable".into()), false),
        (HistoryRenderMode::Ready, true),
    ];
    for id in THEMES {
        for (mode, repo_loading) in modes.clone() {
            let mut ctx = context(id);
            ctx.history.mode = mode.clone();
            ctx.history.repo = None;
            ctx.history.repo_loading = repo_loading;
            check_starts(
                PanelKind::History,
                &ctx,
                CARD_PAD,
                &format!("{id:?} {mode:?}"),
            );
        }
    }
}
