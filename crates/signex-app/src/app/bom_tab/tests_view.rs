//! Mockup row 113 as the app draws it: the top bar's words, the chips' counts,
//! the default 13 columns, the pinned columns, a click on a heading, the
//! filter, a line's parts, the details of a line and of none, the empty
//! states, and both Graphite themes.

use iced::Size;
use signex_types::theme::{ThemeId, theme_tokens};

use super::msg::{BomStudioMsg, TabEvent};
use super::tests_data::{
    BOARDS, built, built_by_alternate, cached_at, send, shown, shown_with, tab,
};
use super::view::text::{money, stamps};
use crate::app::state::ProjectId;
use crate::app::{ExportMsg, Message, Signex};
use crate::layout_probe::{
    LaidOutText, find, lay_out_inputs, lay_out_scrollables, lay_out_texts, messages_on_click,
};
use crate::menu_bar::MenuMessage;

const WINDOW: Size = Size::new(1200.0, 800.0);

/// Every text of the tab laid out in `window`, isolation marks dropped.
fn texts_in(app: &Signex, id: ProjectId, window: Size) -> Vec<LaidOutText> {
    lay_out_texts(app.view_bom_studio_tab(id), window)
        .into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            bounds: t.bounds,
        })
        .collect()
}

fn texts(app: &Signex, id: ProjectId) -> Vec<LaidOutText> {
    texts_in(app, id, WINDOW)
}

fn has(texts: &[LaidOutText], label: &str) -> bool {
    texts.iter().any(|t| t.text == label)
}

/// The messages a click on the first text reading `label` publishes, applied
/// to the app.
fn click(app: &mut Signex, id: ProjectId, label: &str) {
    let sent = messages_on_click(app.view_bom_studio_tab(id), WINDOW, label);
    assert!(!sent.is_empty(), "a click on {label:?} sent nothing");
    for message in sent {
        let _ = app.update(message);
    }
}

#[test]
fn the_top_bar_has_the_words_of_the_mockup() {
    let (app, id) = shown();
    let t = texts(&app, id);
    let labels = [
        "Variant",
        "Base",
        "Build qty",
        "×",
        "Overage",
        "+",
        "%",
        "Lines",
        "Parts",
        "Per board",
        "Total for 100",
        "Export",
        "Group by",
        "Value + Footprint",
        "Columns",
        "13 / 19",
        "All",
        "Issues",
        "No price",
        "DNP",
    ];
    for label in labels {
        assert!(has(&t, label), "no {label:?} in {t:#?}");
    }
    let inputs = lay_out_inputs(app.view_bom_studio_tab(id), WINDOW);
    for value in ["100", "2", "Filter lines"] {
        assert!(inputs.iter().any(|i| i.text == value), "no {value:?}");
    }
    let (time, _) = stamps(&cached_at().with_timezone(&chrono::Local));
    assert!(has(&t, &format!("Prices cached {time}")), "{t:#?}");
}

#[test]
fn the_four_tiles_total_the_build() {
    let (app, id) = shown();
    let t = texts(&app, id);
    let model = &built().model;
    let stats = model.stats;
    let (lines, parts) = (stats.lines.expect("lines"), stats.parts.expect("parts"));
    assert!(has(&t, &lines.to_string()) && has(&t, &parts.to_string()));
    let per_board = money(stats.per_board.expect("per board"), 2, Some("EUR"));
    let total = money(stats.total.expect("total"), 2, Some("EUR"));
    assert!(has(&t, &per_board), "{per_board} in {t:#?}");
    assert!(has(&t, &total), "{total} in {t:#?}");
    assert_eq!(model.build_quantity, BOARDS);
}

/// #3758: no line's own part is priced, so the first offer, in EUR, sets
/// the currency; the total names it.
#[test]
fn the_total_names_the_currency_of_the_first_offer() {
    let built = built_by_alternate();
    let total = built
        .model
        .stats
        .total
        .expect("the alternate prices the line");
    let (app, id) = shown_with(built);
    let t = texts(&app, id);
    let shown = money(total, 2, Some("EUR"));
    assert!(has(&t, &shown), "{shown} in {t:#?}");
}

#[test]
fn the_chips_count_the_lines() {
    let (app, id) = shown();
    let t = texts(&app, id);
    let counts = built().model.counts();
    // The model's fixture: six lines, J2 and TP1/TP2 with issues, one DNP.
    assert_eq!(counts.all, 6);
    for count in [counts.all, counts.issues, counts.no_price, counts.dnp] {
        assert!(has(&t, &count.to_string()), "{count} in {t:#?}");
    }
    assert!(counts.issues >= 2 && counts.dnp == 1);
}

#[test]
fn the_default_columns_are_the_thirteen_of_the_mockup() {
    let (app, id) = shown();
    let t = texts(&app, id);
    let header_y = find(&t, "Designators").bounds.y;
    let on_header = |label: &str| {
        t.iter()
            .any(|x| x.text == label && (x.bounds.y - header_y).abs() < 1.0)
    };
    let shown = [
        "#",
        "Value",
        "Designators",
        "Qty",
        "Footprint",
        "MPN",
        "Manufacturer",
        "Supplier",
        "Supplier PN",
        "Unit price €",
        "Line total €",
        "Stock",
        "Status",
    ];
    for label in shown {
        assert!(on_header(label), "no heading {label:?} in {t:#?}");
    }
    for label in ["Description", "Buy qty", "Price age"] {
        assert!(!on_header(label), "heading {label:?} is not a default");
    }
    assert_eq!(tab(&app, id).shown_columns().len(), 13);
}

/// Value, `#` and the ticks stay at the table's left and Status at its
/// right while the columns between them scroll sideways inside what is
/// left.
#[test]
fn the_pinned_columns_stay_put_while_the_rest_scrolls() {
    let (app, id) = shown();
    let window = Size::new(900.0, 700.0);
    let t = texts_in(&app, id, window);
    let (index, value, status) = (find(&t, "#"), find(&t, "Value"), find(&t, "Status"));
    assert!(index.bounds.x < value.bounds.x, "# before Value");
    assert!(value.bounds.x < 180.0, "Value stays at the left: {value:?}");
    let details = window.width - super::view::DETAILS_WIDTH;
    assert!(
        status.bounds.x + status.bounds.width <= details,
        "Status stays inside the table: {status:?}"
    );
    let scrolled: Vec<_> = lay_out_scrollables(app.view_bom_studio_tab(id), window)
        .into_iter()
        .filter(|s| s.max_x() > 0.0)
        .collect();
    assert_eq!(scrolled.len(), 1, "only the middle columns scroll");
    let middle = &scrolled[0];
    assert!(middle.bounds.x >= value.bounds.x + value.bounds.width);
    assert!(middle.bounds.x + middle.bounds.width <= status.bounds.x + 0.5);
}

#[test]
fn a_click_on_a_heading_sorts_and_a_second_turns_it_around() {
    let (mut app, id) = shown();
    assert!(!tab(&app, id).query.sort.descending, "opens ascending");
    click(&mut app, id, "Value");
    let sort = &tab(&app, id).query.sort;
    assert_eq!(sort.column, signex_output::bom::studio::StudioColumn::Value);
    assert!(!sort.descending);
    let t = texts(&app, id);
    assert!(has(
        &t,
        "6 of 6 lines · filter All · grouped by Value + Footprint · sorted by Value ▲"
    ));
    // Natural order by value: 10k, 10uF, 22uF, B340A, Conn_01x04, TestPoint.
    let order = tab(&app, id)
        .visible_lines()
        .iter()
        .map(|line| line.value.clone())
        .collect::<Vec<_>>();
    assert_eq!(order.first().map(String::as_str), Some("10k"));
    click(&mut app, id, "Value");
    assert!(tab(&app, id).query.sort.descending);
    let t = texts(&app, id);
    assert!(has(
        &t,
        "6 of 6 lines · filter All · grouped by Value + Footprint · sorted by Value ▼"
    ));
    assert_eq!(
        tab(&app, id)
            .visible_lines()
            .first()
            .map(|l| l.value.as_str()),
        Some("TestPoint")
    );
}

#[test]
fn the_filter_narrows_the_lines_and_the_status_line_says_so() {
    let (mut app, id) = shown();
    send(&mut app, id, TabEvent::FilterEdited("10k".into()));
    let t = texts(&app, id);
    assert!(
        has(
            &t,
            "1 of 6 lines · filter All · grouped by Value + Footprint · sorted by Designators ▲"
        ),
        "{t:#?}"
    );
    // The chips count every line, whatever the box says.
    assert!(has(&t, "6"));
    send(&mut app, id, TabEvent::FilterEdited(String::new()));
    click(&mut app, id, "Issues");
    assert_eq!(
        tab(&app, id).query.filter,
        signex_output::bom::studio::StudioFilter::Issues
    );
    let t = texts(&app, id);
    assert!(t.iter().any(|x| x.text.contains("filter Issues")), "{t:#?}");
}

#[test]
fn a_line_with_several_parts_opens_into_designator_and_sheet() {
    let (mut app, id) = shown();
    let first = built().model.lines[0].id.clone();
    assert!(!has(&texts(&app, id), "C1 · power_in"));
    send(&mut app, id, TabEvent::LineToggled(first.clone()));
    let t = texts(&app, id);
    for kid in ["C1 · power_in", "C2 · power_in", "C5 · dcdc"] {
        assert!(has(&t, kid), "no {kid:?} in {t:#?}");
    }
    send(&mut app, id, TabEvent::LineToggled(first));
    assert!(!has(&texts(&app, id), "C1 · power_in"));
}

#[test]
fn an_issue_line_has_its_pill_and_the_others_read_ok() {
    let (app, id) = shown();
    let t = texts(&app, id);
    assert!(has(&t, "No MPN"), "{t:#?}");
    assert!(has(&t, "OK"), "{t:#?}");
    // A "+2" follows the MPN of the line with two alternates.
    assert!(has(&t, "+2"), "{t:#?}");
}

#[test]
fn the_details_follow_the_selected_line() {
    let (mut app, id) = shown();
    // Nothing selected yet: the first line shown, 10uF.
    let t = texts(&app, id);
    let ten = &built().model.lines[0];
    let line = format!(
        "Line {} · {} per board · {} for ×{BOARDS}",
        ten.index, ten.per_board, ten.need
    );
    for label in [
        line.as_str(),
        "Cross-probe to schematic",
        "Parameters",
        "GRM21BR71E106KA73L",
        "Murata",
        "power_in, dcdc",
    ] {
        assert!(has(&t, label), "no {label:?} in {t:#?}");
    }
    assert!(!has(&t, "Search suppliers…"));
    // The header with no MPN.
    let j2 = built()
        .model
        .lines
        .iter()
        .find(|l| l.value == "Conn_01x04")
        .expect("J2's line")
        .clone();
    send(&mut app, id, TabEvent::LineSelected(j2.id.clone()));
    let t = texts(&app, id);
    let line = format!(
        "Line {} · {} per board · {} for ×{BOARDS}",
        j2.index, j2.per_board, j2.need
    );
    for label in [
        line.as_str(),
        "Missing",
        "Search suppliers…",
        "This line has no MPN, so it has no price or stock. Type one in the MPN cell, or search the suppliers.",
    ] {
        assert!(has(&t, label), "no {label:?} in {t:#?}");
    }
}

#[test]
fn cross_probe_asks_for_the_line_it_names() {
    let (mut app, id) = shown();
    let sent = messages_on_click(
        app.view_bom_studio_tab(id),
        WINDOW,
        "Cross-probe to schematic",
    );
    let first = built().model.lines[0].id.clone();
    assert!(
        sent.iter().any(|m| matches!(
            m,
            Message::Export(ExportMsg::BomStudio(BomStudioMsg::Tab {
                event: TabEvent::CrossProbeRequested(line),
                ..
            })) if *line == first
        )),
        "{} messages",
        sent.len()
    );
    // Pressing it opens the sheet of the line's first part.
    for message in sent {
        let _ = app.update(message);
    }
    assert!(
        app.ui_state
            .pending_sheet_opens
            .keys()
            .any(|path| path.ends_with("power_in.snxsch")),
        "the sheet of C1 is being opened"
    );
}

#[test]
fn with_no_line_to_show_the_details_say_so() {
    let (mut app, id) = shown();
    send(&mut app, id, TabEvent::FilterEdited("no such part".into()));
    let t = texts(&app, id);
    for label in [
        "No line selected",
        "Pick a line to see its parameters.",
        "No lines match the filter.",
    ] {
        assert!(has(&t, label), "no {label:?} in {t:#?}");
    }
}

#[test]
fn a_dnp_chip_with_no_dnp_lines_says_what_a_dnp_line_is() {
    let mut without = built();
    without.model.lines.retain(|line| !line.dnp);
    let (mut app, id) = shown_with(without);
    send(
        &mut app,
        id,
        TabEvent::FilterPicked(signex_output::bom::studio::StudioFilter::Dnp),
    );
    let t = texts(&app, id);
    let said = "No DNP lines in variant Base. Parts marked Do Not Populate in a variant are listed here and left out of the totals.";
    assert!(has(&t, said), "{t:#?}");
}

#[test]
fn with_no_project_the_tab_offers_to_open_one() {
    let (mut app, id) = shown();
    app.document_state.projects.clear();
    let t = texts(&app, id);
    for label in [
        "No project open",
        "BOM Studio builds the bill of materials from the open project's schematics. Open a project, or open a saved .snxbom.",
        "Open Project…",
        "Open .snxbom…",
        "Nothing to show",
    ] {
        assert!(has(&t, label), "no {label:?} in {t:#?}");
    }
    let sent = messages_on_click(app.view_bom_studio_tab(id), WINDOW, "Open Project…");
    assert!(
        sent.iter()
            .any(|m| matches!(m, Message::Menu(MenuMessage::OpenProject)))
    );
}

#[test]
fn both_graphite_themes_build_the_tab() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let (mut app, id) = shown();
        app.document_view.panel_ctx.tokens = theme_tokens(theme);
        let t = texts(&app, id);
        assert!(
            has(&t, "Designators") && has(&t, "Cross-probe to schematic"),
            "{theme:?}"
        );
        app.document_state.projects.clear();
        assert!(has(&texts(&app, id), "No project open"), "{theme:?}");
    }
}
