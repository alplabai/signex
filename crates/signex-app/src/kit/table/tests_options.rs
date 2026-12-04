//! The table options a panel keeps its look through: rules, row height,
//! header styles, column alignment, row ground, full rows, chevrons, hooks,
//! padding, gaps and insets.

use super::*;
use crate::kit::{EmptyState, table_header};
use crate::layout_probe::{
    find, lay_out_containers, lay_out_texts, messages_for_moves, messages_on_click_at,
};
use iced::alignment::Horizontal;
use iced::{Alignment, Padding, Point, Rectangle};
use signex_i18n::UserText;
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::{Label, text};

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const WINDOW: iced::Size = iced::Size::new(300.0, 300.0);

fn u(s: &'static str) -> Label<'static> {
    UserText::new(s).into()
}

fn one() -> Vec<TableColumn<'static>> {
    vec![TableColumn::new(u("Name"), Length::Fill)]
}

fn two() -> Vec<TableColumn<'static>> {
    vec![
        TableColumn::new(u("A col"), Length::Fixed(100.0)),
        TableColumn::new(u("B col"), Length::Fixed(100.0)),
    ]
}

fn none<'a>() -> EmptyState<'a, u8> {
    EmptyState {
        title: u("Nothing here"),
        hint: None,
        actions: Vec::new(),
    }
}

fn boxes(laid: &[(Id, Rectangle)], name: &'static str) -> Vec<Rectangle> {
    laid.iter()
        .filter(|(i, _)| *i == Id::new(name))
        .map(|(_, b)| *b)
        .collect()
}

fn hidden() -> TableSpec {
    TableSpec::default().show_header(false)
}

/// A parent with two children, open, then a second top-level row.
fn block() -> Vec<TableRow<'static, u8>> {
    vec![
        TableRow::text(vec![u("A")])
            .children(vec![
                TableRow::text(vec![u("A1")]),
                TableRow::text(vec![u("A2")]),
            ])
            .expanded(true),
        TableRow::text(vec![u("B")]),
    ]
}

/// Between rules every drawn row, None draws no rule, TopLevel rules only
/// between top-level rows, and a trailing rule follows the last row.
#[test]
fn the_rules_follow_the_rule_option() {
    let t = theme_tokens(ThemeId::GraphiteLight);
    for (spec, count) in [
        (TableSpec::default(), 3),
        (TableSpec::default().rules(RowRules::None), 0),
        (TableSpec::default().rules(RowRules::TopLevel), 1),
        (
            TableSpec::default()
                .rules(RowRules::TopLevel)
                .trailing_rule(true),
            2,
        ),
    ] {
        let laid = lay_out_containers(table_with(&t, &spec, &one(), block(), none()), WINDOW);
        assert_eq!(boxes(&laid, ROW_RULE_ID).len(), count, "{:?}", spec.rules);
    }
}

/// A content-height row is as tall as its text, under the 24px row; the
/// table-wide option and the per-row one agree.
#[test]
fn a_content_height_row_shrinks_to_its_text() {
    let t = theme_tokens(ThemeId::GraphiteDark);
    let row = || vec![TableRow::text(vec![u("R1")]).id(Id::new("row"))];
    let spec = TableSpec::default().content_height();
    let laid = lay_out_containers(table_with(&t, &spec, &one(), row(), none()), WINDOW);
    let h = boxes(&laid, "row")[0].height;
    assert!(h > 5.0 && h < 20.0, "{h}");
    let own = vec![
        TableRow::text(vec![u("R1")])
            .content_height()
            .id(Id::new("row")),
    ];
    let laid = lay_out_containers(table(&t, &one(), own, none()), WINDOW);
    assert!((boxes(&laid, "row")[0].height - h).abs() < 0.5);
}

/// A styled header keeps its case, leads its first heading past the
/// chevron column, and draws no rule when asked for none.
#[test]
fn a_styled_header_with_a_lead() {
    for id in THEMES {
        let t = theme_tokens(id);
        let style = HeaderStyle {
            band: None,
            upper: false,
            padding: Padding::ZERO,
            height: None,
            rule: false,
            lead: 30.0,
            ..HeaderStyle::kit(&t)
        };
        let spec = TableSpec::default().header(TableHeader::Styled(style));
        let rows = || vec![TableRow::text(vec![u("a"), u("b")])];
        let laid = lay_out_texts(table_with(&t, &spec, &two(), rows(), none()), WINDOW);
        assert!((find(&laid, "A col").bounds.x - 30.0).abs() < 0.5, "{id:?}");
        assert!(
            (find(&laid, "B col").bounds.x - 100.0).abs() < 0.5,
            "{id:?}"
        );
        let boxes_laid = lay_out_containers(table_with(&t, &spec, &two(), rows(), none()), WINDOW);
        assert!(boxes(&boxes_laid, HEADER_RULE_ID).is_empty(), "{id:?}");
        assert_eq!(boxes(&boxes_laid, HEADER_BAND_ID).len(), 1, "{id:?}");
    }
}

/// A right-aligned column ends its heading and its text cells at the
/// cell's right padding.
#[test]
fn a_right_aligned_column_ends_at_its_padding() {
    let columns =
        || vec![TableColumn::new(u("Count"), Length::Fixed(200.0)).align(Horizontal::Right)];
    let end = 200.0 - table_header::padding().right;
    for id in THEMES {
        let t = theme_tokens(id);
        let rows = vec![TableRow::text(vec![u("42")])];
        let laid = lay_out_texts(table(&t, &columns(), rows, none()), WINDOW);
        for label in ["COUNT", "42"] {
            let b = find(&laid, label).bounds;
            assert!((b.x + b.width - end).abs() < 1.5, "{id:?} {label} {b:?}");
        }
    }
}

/// A row with its own fill draws a ground under its face across the full
/// width; a row without one draws none.
#[test]
fn a_row_fill_lies_under_the_row() {
    let t = theme_tokens(ThemeId::GraphiteLight);
    let red = resolve(&t).err_soft;
    let rows = vec![
        TableRow::text(vec![u("E")]).fill(red),
        TableRow::text(vec![u("F")]),
    ];
    let laid = lay_out_containers(table_with(&t, &hidden(), &one(), rows, none()), WINDOW);
    let ground = boxes(&laid, ROW_FILL_ID);
    assert_eq!(ground.len(), 1);
    assert!(ground[0].y.abs() < 0.5 && (ground[0].height - 24.0).abs() < 0.5);
    assert!((ground[0].width - WINDOW.width).abs() < 0.5);
}

/// A full row spans the table's width, at the top level and as a child.
#[test]
fn a_full_row_spans_the_width() {
    let t = theme_tokens(ThemeId::GraphiteDark);
    let full = |name: &'static str| {
        TableRow::full(
            container(Space::new())
                .id(Id::new(name))
                .width(Length::Fill)
                .height(Length::Fixed(10.0))
                .boxed(),
        )
    };
    let rows = vec![
        full("top"),
        TableRow::text(vec![u("P"), u("p")])
            .children(vec![full("child")])
            .expanded(true),
    ];
    let spec = hidden().child_indent(20.0);
    let laid = lay_out_containers(table_with(&t, &spec, &two(), rows, none()), WINDOW);
    // A sibling of a parent row starts after the chevron gutter, so its
    // content lines up with the parent's; it still reaches the right edge.
    let top = boxes(&laid, "top")[0];
    let gutter = spec.chevron.width();
    assert!((top.x - gutter).abs() < 0.5, "{top:?} gutter {gutter}");
    assert!((top.x + top.width - WINDOW.width).abs() < 0.5, "{top:?}");
    let child = boxes(&laid, "child")[0];
    assert!(child.x >= 20.0 - 0.5, "{child:?}");
    assert!(
        (child.x + child.width - WINDOW.width).abs() < 0.5,
        "{child:?}"
    );
}

/// A row with no children can still draw a chevron; its press sends the
/// toggle, and its siblings keep the chevron's room.
#[test]
fn a_chevron_without_children() {
    let rows = || {
        vec![
            TableRow::text(vec![u("A")]).chevron(false).on_toggle(5u8),
            TableRow::text(vec![u("B")]),
        ]
    };
    let lead = table_header::padding().left + ChevronSpec::default().width();
    for id in THEMES {
        let t = theme_tokens(id);
        let laid = lay_out_texts(table_with(&t, &hidden(), &one(), rows(), none()), WINDOW);
        for label in ["A", "B"] {
            let x = find(&laid, label).bounds.x;
            assert!((x - lead).abs() < 0.5, "{id:?} {label} at {x}");
        }
        let view = table_with(&t, &hidden(), &one(), rows(), none());
        let at = Point::new(table_header::padding().left + 3.0, 12.0);
        assert_eq!(
            messages_on_click_at(view, WINDOW, None, at),
            [5u8],
            "{id:?}"
        );
    }
}

/// The wrap hook gets the finished row.
#[test]
fn wrap_with_wraps_the_row() {
    let t = theme_tokens(ThemeId::GraphiteLight);
    let rows = vec![
        TableRow::text(vec![u("R")]).wrap_with(|row| container(row).id(Id::new("wrapped")).boxed()),
    ];
    let laid = lay_out_containers(table_with(&t, &hidden(), &one(), rows, none()), WINDOW);
    let wrapped = boxes(&laid, "wrapped");
    assert_eq!(wrapped.len(), 1);
    assert!((wrapped[0].height - 24.0).abs() < 0.5);
}

/// Cell padding, the gap between columns and the row inset place the cell
/// text, and the kit header lines its headings up with it.
#[test]
fn padding_gap_and_inset_place_the_cells() {
    let spec = TableSpec::default()
        .cell_padding(Padding {
            left: 10.0,
            right: 10.0,
            ..Padding::ZERO
        })
        .column_gap(20.0)
        .row_inset(Padding {
            left: 7.0,
            ..Padding::ZERO
        });
    for id in THEMES {
        let t = theme_tokens(id);
        let rows = vec![TableRow::text(vec![u("a"), u("b")])];
        let laid = lay_out_texts(table_with(&t, &spec, &two(), rows, none()), WINDOW);
        for (label, x) in [("a", 17.0), ("b", 137.0), ("A COL", 17.0), ("B COL", 137.0)] {
            let at = find(&laid, label).bounds.x;
            assert!((at - x).abs() < 0.5, "{id:?} {label} at {at}");
        }
    }
}

/// The pointer coming onto a row and leaving it sends the row's messages.
#[test]
fn a_row_reports_the_pointer() {
    let t = theme_tokens(ThemeId::GraphiteDark);
    let rows = vec![TableRow::text(vec![u("R")]).on_enter(1u8).on_exit(2u8)];
    let view = table_with(&t, &hidden(), &one(), rows, none());
    let moves = [Point::new(150.0, 12.0), Point::new(150.0, 250.0)];
    assert_eq!(messages_for_moves(view, WINDOW, &moves), [1u8, 2u8]);
}

/// Cells sit at the top of a tall row when aligned to the start.
#[test]
fn cells_can_sit_at_the_top() {
    let t = theme_tokens(ThemeId::GraphiteLight);
    let y = |align| {
        let spec = hidden().row_height(60.0).align_y(align);
        let rows = vec![TableRow::text(vec![u("T")])];
        find(
            &lay_out_texts(table_with(&t, &spec, &one(), rows, none()), WINDOW),
            "T",
        )
        .bounds
        .y
    };
    assert!(y(Alignment::Start) < 1.0);
    assert!(y(Alignment::Center) > 15.0);
}

/// An edge face draws its accent edge on the selected row as tall as the
/// row, and moves the cells past it; `keep_room` gives every row the room.
#[test]
fn the_edge_face_draws_its_edge() {
    let t = theme_tokens(ThemeId::GraphiteDark);
    let rows = || {
        vec![
            TableRow::text(vec![u("A")]).selected(true),
            TableRow::text(vec![u("B")]),
        ]
    };
    let edge = |keep_room| {
        hidden().face(RowFace::Edge {
            width: 3.0,
            hover: false,
            keep_room,
        })
    };
    let laid = lay_out_containers(table_with(&t, &edge(false), &one(), rows(), none()), WINDOW);
    let edges = boxes(&laid, ROW_EDGE_ID);
    assert_eq!(edges.len(), 1);
    assert!(edges[0].x.abs() < 0.5 && (edges[0].width - 3.0).abs() < 0.5);
    assert!((edges[0].height - 24.0).abs() < 0.5, "{:?}", edges[0]);
    let texts = lay_out_texts(table_with(&t, &edge(false), &one(), rows(), none()), WINDOW);
    let pad = table_header::padding().left;
    assert!((find(&texts, "A").bounds.x - (3.0 + pad)).abs() < 0.5);
    assert!((find(&texts, "B").bounds.x - pad).abs() < 0.5);
    let kept = lay_out_containers(table_with(&t, &edge(true), &one(), rows(), none()), WINDOW);
    assert_eq!(boxes(&kept, ROW_EDGE_ID).len(), 2);
}

/// With no rows a caller's note can stand in for the empty state.
#[test]
fn a_note_can_replace_the_empty_state() {
    let t = theme_tokens(ThemeId::GraphiteLight);
    let note = TableEmpty::Note(text(u("No match")).boxed());
    let laid = lay_out_texts(
        table_with(
            &t,
            &TableSpec::default(),
            &one(),
            Vec::<TableRow<u8>>::new(),
            note,
        ),
        WINDOW,
    );
    assert!(find(&laid, "No match").bounds.y > find(&laid, "NAME").bounds.y);
    assert!(laid.iter().all(|l| l.text != "Nothing here"));
}

/// A header's `column_gap` overrides the table's for the heading row only;
/// `None` uses the table's.
#[test]
fn a_header_can_set_its_own_column_gap() {
    let t = theme_tokens(ThemeId::GraphiteLight);
    let head = |gap| HeaderStyle {
        band: None,
        upper: false,
        padding: Padding::ZERO,
        height: None,
        inset: Some(Padding::ZERO),
        column_gap: gap,
        ..HeaderStyle::kit(&t)
    };
    let at = |gap| {
        let spec = TableSpec::default()
            .column_gap(10.0)
            .header(TableHeader::Styled(head(gap)));
        let rows = vec![TableRow::text(vec![u("a"), u("b")])];
        let laid = lay_out_texts(table_with(&t, &spec, &two(), rows, none()), WINDOW);
        find(&laid, "B col").bounds.x
    };
    assert!((at(None) - 110.0).abs() < 0.5);
    assert!((at(Some(0.0)) - 100.0).abs() < 0.5);
}

/// Heading text stays on one line unless the header asks to wrap.
#[test]
fn a_header_wraps_only_when_asked() {
    let t = theme_tokens(ThemeId::GraphiteLight);
    let columns = || {
        vec![TableColumn::new(
            u("Long heading words"),
            Length::Fixed(50.0),
        )]
    };
    let band_height = |wrap| {
        let head = HeaderStyle {
            band: None,
            upper: false,
            padding: Padding::ZERO,
            height: None,
            wrap,
            ..HeaderStyle::kit(&t)
        };
        let spec = TableSpec::default().header(TableHeader::Styled(head));
        let laid = lay_out_containers(
            table_with(&t, &spec, &columns(), Vec::<TableRow<u8>>::new(), none()),
            WINDOW,
        );
        boxes(&laid, HEADER_BAND_ID)[0].height
    };
    assert!(band_height(true) > band_height(false) + 4.0);
}
