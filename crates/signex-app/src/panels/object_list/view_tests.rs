//! #1259: the Object List as laid out: the empty state, the chips with their
//! counts, the footer, and a row click that names its object.

use std::path::PathBuf;
use std::sync::Arc;

use signex_types::schematic::{SelectedItem, SelectedKind};

use super::model::{ObjectListState, ObjectListStatus, ObjectListView, SheetLook, sheet_rows};
use super::model_tests::power_sheet;
use super::*;
use crate::layout_probe::{lay_out_texts, messages_on_click};

const WINDOW: iced::Size = iced::Size::new(900.0, 2400.0);

fn power_path() -> PathBuf {
    PathBuf::from("proj").join("Power.snxsch")
}

fn context(view: ObjectListView) -> PanelContext {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.object_list = view;
    ctx
}

fn listed(selected: &[SelectedItem]) -> PanelContext {
    let mut state = ObjectListState::default();
    state.source.rows = Arc::new(sheet_rows(
        &power_sheet(),
        &power_path(),
        &SheetLook::default(),
        &|_: uuid::Uuid| None,
    ));
    context(ObjectListView::build(
        &state,
        &state.source,
        ObjectListStatus::Ready,
        Some(power_path()),
        selected,
        signex_i18n::I18n::en_us_ref(),
    ))
}

fn texts(ctx: &PanelContext) -> Vec<String> {
    lay_out_texts(view(ctx), WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

#[test]
fn without_a_schematic_the_panel_shows_the_empty_card() {
    let shown = texts(&context(ObjectListView::default()));
    assert!(
        shown
            .iter()
            .any(|t| t == "Open a schematic to list its objects."),
        "{shown:?}"
    );
    assert!(!shown.iter().any(|t| t == "Filter objects"), "{shown:?}");
}

#[test]
fn the_list_shows_its_columns_chips_rows_and_footer() {
    let shown = texts(&listed(&[SelectedItem::new(
        uuid::Uuid::from_u128(1),
        SelectedKind::Symbol,
    )]));
    for want in [
        "This sheet",
        "Project",
        "All",
        "Parts",
        "Labels",
        "Wires",
        "More ▾",
        "NAME",
        "VALUE / TEXT",
        "SHEET",
        "U3",
        "INA226",
        "VOUT_3V3",
        "net label",
        "power port",
        "input.snxsch",
        "11 objects · 1 selected",
    ] {
        assert!(shown.iter().any(|t| t == want), "{want} in {shown:?}");
    }
    // Counts sit beside their chip labels.
    assert!(shown.iter().any(|t| t == "11"), "{shown:?}");
    assert!(!shown.iter().any(|t| t == "Junctions"), "More is closed");
}

/// Mockup #57: the heading is the kit header (upper case) and its Name cell
/// starts over the Name cells of the rows; the table sits in a frame with
/// its own margin, so the heading starts inside the panel edge. Both themes.
#[test]
fn the_heading_lines_up_with_the_rows_inside_the_frame() {
    use signex_types::theme::{ThemeId, theme_tokens};
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let mut ctx = listed(&[]);
        ctx.tokens = theme_tokens(id);
        let laid = lay_out_texts(view(&ctx), WINDOW);
        let at = |label: &str| {
            laid.iter()
                .find(|t| t.text.replace(['\u{2068}', '\u{2069}'], "") == label)
                .unwrap_or_else(|| panic!("{id:?}: no {label:?}"))
                .bounds
        };
        let (head, cell) = (at("NAME"), at("VOUT_3V3"));
        assert!((head.x - cell.x).abs() < 0.5, "{id:?} {head:?} {cell:?}");
        let margin = crate::kit::metrics::TABLE_FRAME_MARGIN_LEFT;
        assert!(
            head.x >= margin,
            "{id:?}: inside the frame margin: {head:?}"
        );
    }
}

#[test]
fn clicking_a_row_names_that_object() {
    let ctx = listed(&[]);
    let pressed = messages_on_click(view(&ctx), WINDOW, "R3");
    let [PanelMsg::ObjectList(ObjectListMsg::RowClicked(target))] = pressed.as_slice() else {
        panic!("one row click: {pressed:?}");
    };
    assert_eq!(
        target.item,
        SelectedItem::new(uuid::Uuid::from_u128(2), SelectedKind::Symbol)
    );
    assert_eq!(target.sheet, power_path());
}

#[test]
fn the_chips_and_scope_send_their_picks() {
    let ctx = listed(&[]);
    let pressed = messages_on_click(view(&ctx), WINDOW, "Wires");
    assert!(
        matches!(
            pressed.as_slice(),
            [PanelMsg::ObjectList(ObjectListMsg::KindChipToggled(
                KindChip::Kind(ObjectKind::Wire)
            ))]
        ),
        "{pressed:?}"
    );
    let pressed = messages_on_click(view(&ctx), WINDOW, "Project");
    assert!(
        matches!(
            pressed.as_slice(),
            [PanelMsg::ObjectList(ObjectListMsg::ScopePicked(
                ObjectScope::Project
            ))]
        ),
        "{pressed:?}"
    );
}

/// #3039, mockup row 57: a sheet name wider than the Sheet column stays on
/// one line inside it, cut with an ellipsis, and a hover names it in full.
#[test]
fn a_long_sheet_name_is_cut_inside_its_column_and_named_in_full_on_hover() {
    const LONG: &str = "linear-regulator-with-power-on-led";
    let ctx = context(ObjectListView::default());
    let window = iced::Size::new(400.0, 80.0);
    let clean = |s: &str| s.replace(['\u{2068}', '\u{2069}'], "");
    let bounds_in = |element: Element<'_, PanelMsg>, window: iced::Size| {
        lay_out_texts(element, window)
            .into_iter()
            .find(|t| clean(&t.text) == LONG)
            .expect("the sheet name is laid out")
            .bounds
    };
    let natural = bounds_in(
        iced::Widget::boxed(text(UserText::new(LONG)).size(TS.caption)),
        iced::Size::new(10_000.0, 80.0),
    );
    assert!(
        natural.width > SHEET_W,
        "the name must be wider than the column"
    );
    let shown = bounds_in(sheet_cell(&ctx, LONG, iced::Color::BLACK), window);
    assert!(shown.width <= SHEET_W + 0.5, "{shown:?}");
    assert!(shown.height <= natural.height + 0.5, "one line: {shown:?}");
    let probes = crate::layout_probe::probe_points(
        sheet_cell(&ctx, LONG, iced::Color::BLACK),
        window,
        &[shown.center()],
    );
    let tips: Vec<String> = probes[0].tips.iter().map(|t| clean(t)).collect();
    assert_eq!(tips, [LONG]);
}

/// #2926: a Name or Value cell narrower than its text is cut on one line
/// inside its column, and a hover names it in full; an empty cell has no
/// tooltip.
#[test]
fn a_long_name_or_value_is_cut_and_named_in_full_on_hover() {
    const LONG: &str = "VOUT_3V3_FROM_THE_LINEAR_REGULATOR";
    const COLUMN: f32 = 60.0;
    let ctx = context(ObjectListView::default());
    let window = iced::Size::new(400.0, 80.0);
    let clean = |s: &str| s.replace(['\u{2068}', '\u{2069}'], "");
    let cell = |full: &'static str| {
        let label: signex_widgets::Label<'static> = UserText::new(full).into();
        iced::Widget::boxed(
            container(cut_cell(&ctx, text(label.clone()).size(TS.body), label))
                .width(Length::Fixed(COLUMN))
                .clip(true),
        )
    };
    let shown = lay_out_texts(cell(LONG), window)
        .into_iter()
        .find(|t| clean(&t.text) == LONG)
        .expect("the value is laid out")
        .bounds;
    assert!(shown.width <= COLUMN + 0.5, "{shown:?}");
    let probes = crate::layout_probe::probe_points(cell(LONG), window, &[shown.center()]);
    let tips: Vec<String> = probes[0].tips.iter().map(|t| clean(t)).collect();
    assert_eq!(tips, [LONG]);
    let empty =
        crate::layout_probe::probe_points(cell(""), window, &[iced::Point::new(COLUMN / 2.0, 5.0)]);
    assert!(empty[0].tips.is_empty(), "{:?}", empty[0].tips);
}

/// Caner 2026-11-30 (#2822, mockup row 51): the kind chips add up to All,
/// Parts, Labels and Wires plus More ▾, which counts every other kind,
/// under any filter; as drawn, All 11 = 2 + 1 + 1 + More 7.
#[test]
fn the_kind_chips_add_up_to_all() {
    let rows = sheet_rows(
        &power_sheet(),
        &power_path(),
        &SheetLook::default(),
        &|_: uuid::Uuid| None,
    );
    for filter in ["", "u3", "vout", "no such object"] {
        let counts = super::model::kind_counts(&rows, filter, signex_i18n::I18n::en_us_ref());
        let main: usize = ObjectKind::MAIN.iter().map(|k| counts.of(*k)).sum();
        assert_eq!(main + counts.more(), counts.total(), "{filter:?}");
    }
    let shown = texts(&listed(&[]));
    for count in ["11", "2", "1", "7"] {
        assert!(shown.iter().any(|t| t == count), "{count} in {shown:?}");
    }
}

/// #3348: the status bar and the Object List count a mixed selection the
/// same way. A part's fields go with the part, and the objects the list
/// has no row for are named in its footer, so its selected and not listed
/// counts add up to the status bar's.
#[test]
fn the_status_bar_and_the_footer_count_a_mixed_selection_alike() {
    let id = uuid::Uuid::from_u128;
    let selected = [
        SelectedItem::new(id(1), SelectedKind::Symbol),
        SelectedItem::new(id(1), SelectedKind::SymbolRefField),
        SelectedItem::new(id(1), SelectedKind::SymbolValField),
        SelectedItem::new(id(2), SelectedKind::SymbolRefField),
        SelectedItem::new(id(4), SelectedKind::Label),
        SelectedItem::new(id(8), SelectedKind::Wire),
        SelectedItem::new(id(10), SelectedKind::Junction),
        SelectedItem::new(id(20), SelectedKind::NoConnect),
        SelectedItem::new(id(21), SelectedKind::BusEntry),
    ];
    let ctx = listed(&selected);
    assert_eq!(ctx.object_list.selected_count, 5);
    assert_eq!(ctx.object_list.selected_unlisted, 2);
    let status = crate::status_bar::selection_summary(&selected, None, &ctx.i18n)
        .map(|text| text.into_string().replace(['\u{2068}', '\u{2069}'], ""));
    assert_eq!(
        status.as_deref(),
        Some("Sel: 7 (1 component, 2 wires, 1 label, 3 other)")
    );
    let shown = texts(&ctx);
    assert!(
        shown
            .iter()
            .any(|t| t == "11 objects · 5 selected · 2 not listed"),
        "{shown:?}"
    );

    // With every selected object listed the footer reads as before.
    let listed_only = listed(&selected[..7]);
    assert_eq!(listed_only.object_list.selected_unlisted, 0);
    assert!(
        texts(&listed_only)
            .iter()
            .any(|t| t == "11 objects · 5 selected")
    );
}
