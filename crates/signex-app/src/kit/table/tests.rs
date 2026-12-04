use super::*;
use crate::kit::EmptyState;
use crate::layout_probe::{find, lay_out_containers, lay_out_texts, messages_on_click};
use signex_i18n::UserText;
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::{Label, text};

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const WINDOW: iced::Size = iced::Size::new(300.0, 200.0);

fn u(s: &'static str) -> Label<'static> {
    UserText::new(s).into()
}

fn columns() -> Vec<TableColumn<'static>> {
    vec![
        TableColumn::new(u("Name"), Length::FillPortion(2)),
        TableColumn::new(u("Kind"), Length::FillPortion(1)),
    ]
}

fn empty<'a>() -> EmptyState<'a, u8> {
    EmptyState {
        title: u("Nothing here"),
        hint: None,
        actions: Vec::new(),
    }
}

/// Height of the laid-out row named `name`.
fn row_height_of(laid: &[(Id, iced::Rectangle)], name: &'static str) -> f32 {
    let found: Vec<_> = laid.iter().filter(|(i, _)| *i == Id::new(name)).collect();
    assert_eq!(found.len(), 1, "{name}");
    found[0].1.height
}

/// The header is upper-case, the rows sit under it, and a press on a row
/// sends its message.
#[test]
fn header_then_rows_and_a_row_press() {
    for id in THEMES {
        let t = theme_tokens(id);
        let rows = || vec![TableRow::text(vec![u("R1"), u("Resistor")]).on_press(7u8)];
        let laid = lay_out_texts(table(&t, &columns(), rows(), empty()), WINDOW);
        assert!(
            find(&laid, "R1").bounds.y > find(&laid, "NAME").bounds.y,
            "{id:?}"
        );
        assert!(laid.iter().all(|l| l.text != "Nothing here"), "{id:?}");
        let sent = messages_on_click(table(&t, &columns(), rows(), empty()), WINDOW, "R1");
        assert_eq!(sent, [7u8], "{id:?}");
    }
}

/// The header band, its rule and every row divider run from the table's
/// left x to its right x, even when the columns are narrower than the
/// table (Caner, 2026-12-03).
#[test]
fn the_band_and_the_rules_span_the_full_width() {
    let columns = || {
        vec![
            TableColumn::new(u("Part"), Length::Fixed(100.0)),
            TableColumn::new(u("Kind"), Length::Fixed(60.0)),
        ]
    };
    let rows = || {
        (0..3)
            .map(|_| TableRow::text(vec![u("R1"), u("Resistor")]).on_press(1u8))
            .collect::<Vec<_>>()
    };
    for id in THEMES {
        let t = theme_tokens(id);
        let laid = lay_out_containers(table(&t, &columns(), rows(), empty()), WINDOW);
        for (name, count) in [(HEADER_BAND_ID, 1), (HEADER_RULE_ID, 1), (ROW_RULE_ID, 2)] {
            let found: Vec<_> = laid.iter().filter(|(i, _)| *i == Id::new(name)).collect();
            assert_eq!(found.len(), count, "{id:?} {name}");
            for (_, b) in found {
                assert!(b.x.abs() <= 1.0, "{id:?} {name} starts at {}", b.x);
                assert!(
                    (b.x + b.width - WINDOW.width).abs() <= 1.0,
                    "{id:?} {name} ends at {}",
                    b.x + b.width
                );
            }
        }
    }
}

/// #3529: the sunken look is the `sunken` fill over the border colour,
/// not the chrome look, in Graphite Light and Dark; the band is drawn
/// in it from the table's left edge to its right.
#[test]
fn the_sunken_header_band_draws_the_sunken_fill_over_the_border_rule() {
    use crate::layout_probe::draw_pixels;
    const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
    let pixel = |pixels: &[u8], x: usize, y: usize| {
        let at = (y * WINDOW.width as usize + x) * 4;
        [pixels[at], pixels[at + 1], pixels[at + 2]]
    };
    let rgb = |c: Color| {
        let [r, g, b, _] = c.into_rgba8();
        [r, g, b]
    };
    for id in THEMES {
        let t = theme_tokens(id);
        let look = HeaderLook::sunken(&t);
        assert_eq!(look.band, resolve(&t).sunken, "{id:?}");
        assert_eq!(look.rule, theme_ext::border_color(&t), "{id:?}");
        assert_ne!(look, HeaderLook::chrome(&t), "{id:?}");
        let band = || {
            let cells = Row::<Element<'static, u8>>::new().push(
                text(u("Name"))
                    .size(TS.body)
                    .width(Length::Fixed(60.0))
                    .boxed(),
            );
            table_header_band_in(look, cells)
        };
        let laid = lay_out_texts(band(), WINDOW);
        let name = find(&laid, "Name").bounds;
        let y = (name.y + name.height / 2.0) as usize;
        let pixels = draw_pixels(band(), WINDOW);
        let want = rgb(look.band);
        // Clear of the 60 px cell, up to the table's right edge.
        for x in [100, WINDOW.width as usize - 2] {
            let got = pixel(&pixels, x, y);
            let near = got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 1);
            assert!(near, "{id:?} x {x}: {got:?}, want {want:?}");
        }
    }
}

/// With no rows the empty state shows under the header.
#[test]
fn no_rows_shows_the_empty_state() {
    for id in THEMES {
        let t = theme_tokens(id);
        let laid = lay_out_texts(table(&t, &columns(), Vec::new(), empty()), WINDOW);
        assert!(
            find(&laid, "Nothing here").bounds.y > find(&laid, "NAME").bounds.y,
            "{id:?}"
        );
    }
}

/// A text-only row is the default 24px high.
#[test]
fn a_text_only_row_keeps_the_default_height() {
    for id in THEMES {
        let t = theme_tokens(id);
        let rows = vec![TableRow::text(vec![u("R1"), u("Resistor")]).id(Id::new("row"))];
        let laid = lay_out_containers(table(&t, &columns(), rows, empty()), WINDOW);
        let h = row_height_of(&laid, "row");
        assert!((h - 24.0).abs() < 0.5, "{id:?} {h}");
    }
}

/// A cell can be any element, drawn in its column next to the text cells.
#[test]
fn an_element_cell_renders_in_its_column() {
    for id in THEMES {
        let t = theme_tokens(id);
        let rows = vec![TableRow::new(vec![
            u("R1").into(),
            TableCell::Element(text(u("Pill")).boxed()),
        ])];
        let laid = lay_out_texts(table(&t, &columns(), rows, empty()), WINDOW);
        assert!(
            find(&laid, "Pill").bounds.x > find(&laid, "R1").bounds.x,
            "{id:?}"
        );
    }
}

/// The row height is the table's option, and a row's own height wins.
#[test]
fn the_row_height_option_is_respected() {
    for id in THEMES {
        let t = theme_tokens(id);
        let rows = vec![
            TableRow::text(vec![u("A"), u("a")]).id(Id::new("plain")),
            TableRow::text(vec![u("B"), u("b")])
                .height(40.0)
                .id(Id::new("tall")),
        ];
        let spec = TableSpec::default().row_height(28.8);
        let laid = lay_out_containers(table_with(&t, &spec, &columns(), rows, empty()), WINDOW);
        assert!((row_height_of(&laid, "plain") - 28.8).abs() < 0.5, "{id:?}");
        assert!((row_height_of(&laid, "tall") - 40.0).abs() < 0.5, "{id:?}");
    }
}

/// A wrapping row grows to fit its text and is never shorter than the row
/// height; a row that does not wrap stays one line.
#[test]
fn a_wrapping_row_grows_and_a_plain_row_does_not() {
    let narrow = || vec![TableColumn::measured(u("Message"), 80.0)];
    let long = "A long finding message that needs several lines";
    for id in THEMES {
        let t = theme_tokens(id);
        let rows = vec![
            TableRow::text(vec![UserText::new(long).into()])
                .wrap(true)
                .id(Id::new("wrapped")),
            TableRow::text(vec![UserText::new(long).into()]).id(Id::new("one_line")),
            TableRow::text(vec![u("Short")])
                .wrap(true)
                .id(Id::new("short")),
        ];
        let laid = lay_out_containers(table(&t, &narrow(), rows, empty()), WINDOW);
        assert!(row_height_of(&laid, "wrapped") > 40.0, "{id:?}");
        assert!(
            (row_height_of(&laid, "one_line") - 24.0).abs() < 0.5,
            "{id:?}"
        );
        assert!(row_height_of(&laid, "short") >= 23.5, "{id:?}");
    }
}

/// Children draw only while the parent is expanded, indented under it.
#[test]
fn children_show_only_when_expanded_and_are_indented() {
    let parent = |expanded| {
        TableRow::text(vec![u("Parent"), u("p")])
            .children(vec![TableRow::text(vec![u("Child"), u("c")])])
            .expanded(expanded)
            .on_toggle(3u8)
    };
    let spec = TableSpec::default().child_indent(40.0);
    for id in THEMES {
        let t = theme_tokens(id);
        let shut = lay_out_texts(
            table_with(&t, &spec, &columns(), vec![parent(false)], empty()),
            WINDOW,
        );
        assert!(shut.iter().all(|l| l.text != "Child"), "{id:?}");
        let open = lay_out_texts(
            table_with(&t, &spec, &columns(), vec![parent(true)], empty()),
            WINDOW,
        );
        let (p, c) = (find(&open, "Parent").bounds, find(&open, "Child").bounds);
        assert!(c.y > p.y, "{id:?}");
        assert!(c.x > p.x, "{id:?}: child at {}, parent at {}", c.x, p.x);
    }
}

/// With the header hidden there is no band and the first row starts at
/// the top.
#[test]
fn the_header_can_be_hidden() {
    for id in THEMES {
        let t = theme_tokens(id);
        let rows = vec![TableRow::text(vec![u("R1"), u("Resistor")]).id(Id::new("row"))];
        let spec = TableSpec::default().show_header(false);
        let view = table_with(&t, &spec, &columns(), rows, empty());
        let laid = lay_out_containers(view, WINDOW);
        assert!(
            laid.iter().all(|(i, _)| *i != Id::new(HEADER_BAND_ID)),
            "{id:?}"
        );
        let top = laid.iter().find(|(i, _)| *i == Id::new("row")).unwrap().1.y;
        assert!(top.abs() < 0.5, "{id:?} {top}");
        let texts = lay_out_texts(
            table_with(
                &t,
                &spec,
                &columns(),
                vec![TableRow::text(vec![u("R1")])],
                empty(),
            ),
            WINDOW,
        );
        assert!(texts.iter().all(|l| l.text != "NAME"), "{id:?}");
    }
}

/// A row with a double-click message still sends its press message.
#[test]
fn a_double_click_row_still_presses() {
    for id in THEMES {
        let t = theme_tokens(id);
        let rows = vec![
            TableRow::text(vec![u("R1"), u("Resistor")])
                .on_press(7u8)
                .on_double_click(9u8),
        ];
        let sent = messages_on_click(table(&t, &columns(), rows, empty()), WINDOW, "R1");
        assert_eq!(sent, [7u8], "{id:?}");
    }
}
