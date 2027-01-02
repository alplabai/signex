//! #86: the Messages panel's level chips, verbosity rule, filters and Clear.

use std::path::PathBuf;

use signex_types::schematic::{SelectedItem, SelectedKind};

use super::*;
use crate::layout_probe::{lay_out_texts, messages_on_click};

fn entry(id: u64, level: DiagnosticLevel, code: &str, message: &str) -> DiagnosticEntry {
    DiagnosticEntry {
        id,
        level,
        code: code.into(),
        message: message.into(),
        at: chrono::Utc::now(),
        link: None,
        document: None,
        object: None,
    }
}

/// An entry about `object` on the sheet `document`.
fn entry_at(
    id: u64,
    message: &str,
    document: &str,
    object: Option<SelectedItem>,
) -> DiagnosticEntry {
    DiagnosticEntry {
        document: Some(PathBuf::from(document)),
        object,
        ..entry(id, DiagnosticLevel::Info, "SIGNEX-FIND_SIMILAR", message)
    }
}

fn plain(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

/// Mockup row 86: the Document filter keeps the rows that name its sheet;
/// a row that names none is kept only by All documents.
#[test]
fn the_document_filter_keeps_the_rows_that_name_its_sheet() {
    let mut entries = log();
    entries.push(entry_at(7, "R3 on power", "/w/p/power.snxsch", None));
    entries.push(entry_at(8, "R4 on mcu", "/w/p/mcu.snxsch", None));
    let i18n = I18n::en_us();
    let mut view = MessagesView::default();
    let all = shown(&entries, &view, false, &i18n).len();
    assert_eq!(all, 6, "All documents keeps every row");
    view.apply(
        MessagesPanelMsg::DocumentPicked(Some(PathBuf::from("/w/p/power.snxsch"))),
        None,
    );
    let ids: Vec<u64> = shown(&entries, &view, false, &i18n)
        .iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(ids, [7]);
    let visible = visible(&entries, &MessagesView::default(), false);
    assert_eq!(
        super::named_documents(&visible),
        [
            PathBuf::from("/w/p/mcu.snxsch"),
            PathBuf::from("/w/p/power.snxsch")
        ],
        "the dropdown lists each named sheet once, by name"
    );
}

/// Mockup row 86: a row that names a sheet shows it in the Document cell
/// and offers Show, which sends the sheet and the object; a plain click on
/// the row's text sends nothing.
#[test]
fn a_row_that_names_a_sheet_shows_it_and_offers_show() {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    let item = SelectedItem::new(uuid::Uuid::now_v7(), SelectedKind::Symbol);
    ctx.diagnostics = vec![
        entry(1, DiagnosticLevel::Info, "SIGNEX-PROJECT", "no sheet here"),
        entry_at(2, "Symbol R3 elsewhere", "/w/p/power.snxsch", Some(item)),
    ];
    ctx.diagnostics_level = "info".into();
    let window = iced::Size::new(1400.0, 600.0);
    let shown: Vec<String> = lay_out_texts(view_messages(&ctx), window)
        .into_iter()
        .map(|t| plain(&t.text))
        .collect();
    assert!(shown.iter().any(|t| t == "power.snxsch"), "{shown:?}");
    assert_eq!(
        shown.iter().filter(|t| *t == "Show").count(),
        1,
        "only the row that names a sheet offers Show: {shown:?}"
    );
    let pressed = messages_on_click(view_messages(&ctx), window, "Show");
    assert!(
        matches!(
            pressed.as_slice(),
            [PanelMsg::MessagesView(MessagesPanelMsg::ShowPressed { document, object })]
                if document == &PathBuf::from("/w/p/power.snxsch") && *object == Some(item)
        ),
        "{pressed:?}"
    );
    let clicked = messages_on_click(view_messages(&ctx), window, "Symbol R3 elsewhere");
    assert!(clicked.is_empty(), "{clicked:?}");
}

fn log() -> Vec<DiagnosticEntry> {
    vec![
        entry(
            1,
            DiagnosticLevel::Info,
            "SIGNEX-PROJECT",
            "Update PCB: 21 changes",
        ),
        entry(
            2,
            DiagnosticLevel::Warning,
            "SIGNEX-LIBRARY",
            "library not opened",
        ),
        entry(
            3,
            DiagnosticLevel::Error,
            "SIGNEX-PROJECT",
            "report not written",
        ),
        entry(4, DiagnosticLevel::Debug, "SIGNEX-GFX", "frame took 3 ms"),
        entry(5, DiagnosticLevel::Trace, "SIGNEX-GFX", "glyph cache hit"),
        entry(6, DiagnosticLevel::Info, "SIGNEX-ERC", "ERC: 3 errors"),
    ]
}

#[test]
fn the_chips_count_each_level_and_debug_rows_are_hidden_by_default() {
    let entries = log();
    let view = MessagesView::default();
    let quiet = visible(&entries, &view, false);
    assert_eq!(level_counts(&quiet), [4, 1, 1, 2]);
    assert!(
        quiet
            .iter()
            .all(|e| !matches!(e.level, DiagnosticLevel::Debug | DiagnosticLevel::Trace))
    );
    assert_eq!(quiet[0].id, 6, "newest first");
    let verbose = visible(&entries, &view, true);
    assert_eq!(level_counts(&verbose), [6, 1, 1, 2]);
    assert!(is_verbose("debug") && is_verbose("trace"));
    assert!(!is_verbose("info") && !is_verbose("warn"));
}

#[test]
fn a_level_chip_source_and_text_filter_narrow_the_rows() {
    let entries = log();
    let i18n = I18n::en_us();
    let mut view = MessagesView::default();
    view.apply(MessagesPanelMsg::LevelPicked(MessageLevel::Info), None);
    let ids: Vec<u64> = shown(&entries, &view, false, &i18n)
        .iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(ids, [6, 1]);
    view.apply(
        MessagesPanelMsg::SourcePicked(Some(MessageSource::Erc)),
        None,
    );
    let ids: Vec<u64> = shown(&entries, &view, false, &i18n)
        .iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(ids, [6]);
    view = MessagesView::default();
    view.apply(MessagesPanelMsg::QueryEdited("REPORT".into()), None);
    let ids: Vec<u64> = shown(&entries, &view, false, &i18n)
        .iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(ids, [3], "the filter text matches any case");
}

/// #2612: the Gerber Viewer's rows are a Source of their own, named in
/// the Source cell and kept apart by the Source filter.
#[test]
fn the_source_filter_keeps_the_gerber_viewer_rows_apart() {
    let mut entries = log();
    let code = crate::diagnostics::diagnostic_code_from_target(crate::app::gerber_read::TARGET);
    entries.push(entry(
        7,
        DiagnosticLevel::Error,
        &code,
        "Gerber Viewer: fab.zip: the package could not be read (gone).",
    ));
    let i18n = I18n::en_us();
    assert_eq!(
        t!(i18n, MessageSource::of_code(&code).id()).into_string(),
        "Gerber Viewer"
    );
    let mut view = MessagesView::default();
    view.apply(
        MessagesPanelMsg::SourcePicked(Some(MessageSource::GerberViewer)),
        None,
    );
    let ids: Vec<u64> = shown(&entries, &view, false, &i18n)
        .iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(ids, [7]);
    view.apply(MessagesPanelMsg::SourcePicked(None), None);
    // The four other rows a quiet panel shows, and this one.
    assert_eq!(shown(&entries, &view, false, &i18n).len(), 5);
}

#[test]
fn clear_hides_what_was_logged_so_far_and_keeps_new_lines() {
    let mut entries = log();
    let mut view = MessagesView::default();
    view.apply(MessagesPanelMsg::Cleared, Some(6));
    assert!(visible(&entries, &view, true).is_empty());
    entries.push(entry(
        7,
        DiagnosticLevel::Warning,
        "SIGNEX-DRC",
        "after the clear",
    ));
    let ids: Vec<u64> = visible(&entries, &view, false)
        .iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(ids, [7]);
}

#[test]
fn copy_writes_the_shown_rows_as_tab_separated_lines() {
    let entries = log();
    let i18n = I18n::en_us();
    let view = MessagesView {
        level: MessageLevel::Error,
        ..MessagesView::default()
    };
    let text = copy_text(&shown(&entries, &view, false, &i18n), &i18n)
        .replace(['\u{2068}', '\u{2069}'], "");
    let cells: Vec<&str> = text.split('\t').collect();
    assert_eq!(cells.len(), 4, "{text}");
    assert_eq!(cells[0], "ERROR");
    assert_eq!(cells[1], "Project");
    assert_eq!(cells[3], "report not written");
}

#[test]
fn the_panel_draws_the_chips_and_an_error_row_and_a_chip_picks_its_level() {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.diagnostics = log();
    ctx.diagnostics_level = "info".into();
    let window = iced::Size::new(1200.0, 2000.0);
    let shown: Vec<String> = lay_out_texts(view_messages(&ctx), window)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    assert!(shown.iter().any(|t| t == "report not written"), "{shown:?}");
    assert!(!shown.iter().any(|t| t == "frame took 3 ms"), "{shown:?}");
    assert!(shown.iter().any(|t| t == "MESSAGE"), "{shown:?}");
    let pressed = messages_on_click(view_messages(&ctx), window, "WARN");
    assert!(
        matches!(
            pressed.as_slice(),
            [PanelMsg::MessagesView(MessagesPanelMsg::LevelPicked(
                MessageLevel::Warning
            ))]
        ),
        "{pressed:?}"
    );
}

/// A row with a link shows its command as a button; pressing it sends the
/// link with the sheet the row names.
#[test]
fn a_linked_row_shows_its_command_and_pressing_it_sends_the_link() {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    let named = std::path::PathBuf::from("/w/a.snxsch");
    let mut linked = entry(
        1,
        DiagnosticLevel::Warning,
        "SIGNEX-SCHEMATIC",
        "a.snxsch: 1 pin touches a wire without a junction",
    );
    linked.link = Some(crate::diagnostics::MessageLink::RepairPinJunctions(
        named.clone(),
    ));
    ctx.diagnostics = vec![linked];
    ctx.diagnostics_level = "info".into();
    let window = iced::Size::new(1200.0, 600.0);
    let shown: Vec<String> = lay_out_texts(view_messages(&ctx), window)
        .into_iter()
        .map(|t| t.text)
        .collect();
    assert!(
        shown.iter().any(|t| t == "Repair Pin Junctions"),
        "{shown:?}"
    );
    let pressed = messages_on_click(view_messages(&ctx), window, "Repair Pin Junctions");
    assert!(
        matches!(
            pressed.as_slice(),
            [PanelMsg::MessageLinkPressed(
                crate::diagnostics::MessageLink::RepairPinJunctions(path)
            )] if *path == named
        ),
        "{pressed:?}"
    );
}

#[test]
fn a_row_without_a_link_shows_no_command() {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.diagnostics = log();
    ctx.diagnostics_level = "info".into();
    let shown: Vec<String> = lay_out_texts(view_messages(&ctx), iced::Size::new(1200.0, 2000.0))
        .into_iter()
        .map(|t| t.text)
        .collect();
    assert!(
        !shown.iter().any(|t| t == "Repair Pin Junctions"),
        "{shown:?}"
    );
}

#[test]
fn an_empty_log_shows_the_centred_empty_state() {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.diagnostics = Vec::new();
    for id in [
        signex_types::theme::ThemeId::GraphiteLight,
        signex_types::theme::ThemeId::GraphiteDark,
    ] {
        ctx.tokens = signex_types::theme::theme_tokens(id);
        let laid = lay_out_texts(view_messages(&ctx), iced::Size::new(560.0, 150.0));
        let shown: Vec<String> = laid.iter().map(|t| t.text.clone()).collect();
        assert!(
            shown.iter().any(|t| t == "No runtime messages yet"),
            "{id:?} {shown:?}"
        );
        // One line (mockup row 86): the five parts of the hint share a baseline.
        let parts = [
            "Set",
            "RUST_LOG=debug",
            "or",
            "SIGNEX_LOG=debug",
            "for verbose output",
        ];
        let ys: Vec<f32> = parts
            .iter()
            .map(|p| crate::layout_probe::find(&laid, p).bounds.y)
            .collect();
        assert!(ys.iter().all(|y| (y - ys[0]).abs() < 1.0), "{id:?} {ys:?}");
    }
}

/// Mockup row 86: ERROR, WARN and INFO are tags in their level's tone (the
/// row pill's colours), not the neutral chip ink.
#[test]
fn each_level_chip_tag_takes_its_level_tone() {
    let (app, _boot) = crate::app::Signex::new();
    let tokens = &app.document_view.panel_ctx.tokens;
    for (level, tone) in [
        (DiagnosticLevel::Error, PillTone::Err),
        (DiagnosticLevel::Warning, PillTone::Warn),
        (DiagnosticLevel::Info, PillTone::Info),
    ] {
        let (fill, ink) = crate::styles::pill_colors(tokens, tone);
        assert_eq!(level_tag_tone(tokens, level), ChipTone { fill, ink });
        assert_ne!(ink, chip_style(tokens).ink, "{level:?}");
    }
    let ink = |level| level_tag_tone(tokens, level).ink;
    assert_ne!(ink(DiagnosticLevel::Error), ink(DiagnosticLevel::Warning));
    assert_ne!(ink(DiagnosticLevel::Warning), ink(DiagnosticLevel::Info));
}

/// Mockup row 86: a level chip is its tag and its count, the tag drawn at
/// the smaller badge size, on one line with the count.
#[test]
fn the_level_chips_draw_a_tag_and_a_count_each() {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.diagnostics = log();
    ctx.diagnostics_level = "info".into();
    let entries = ctx.diagnostics.clone();
    let shown = visible(&entries, &ctx.validation.messages, false);
    let texts = lay_out_texts(level_chips(&ctx, &shown), iced::Size::new(1200.0, 200.0));
    let words: Vec<String> = texts.iter().map(|t| plain(&t.text)).collect();
    assert_eq!(
        words,
        ["All", "4", "ERROR", "1", "WARN", "1", "INFO", "2"],
        "{texts:#?}"
    );
    let (all, error, count) = (&texts[0].bounds, &texts[2].bounds, &texts[3].bounds);
    assert!(error.height < all.height, "{error:?} vs {all:?}");
    assert!(
        count.x >= error.x + error.width,
        "{count:?} after {error:?}"
    );
    let centre = |b: &iced::Rectangle| b.y + b.height / 2.0;
    assert!((centre(error) - centre(count)).abs() < 2.0, "{texts:#?}");
}

/// Mockup row 86: the filter field leads with the search glyph, so its
/// input starts after the field padding and one glyph.
#[test]
fn the_filter_field_leads_with_the_search_glyph() {
    let (app, _boot) = crate::app::Signex::new();
    let ctx = app.document_view.panel_ctx.clone();
    let inputs =
        crate::layout_probe::lay_out_inputs(filter_field(&ctx), iced::Size::new(600.0, 100.0));
    let input = inputs
        .iter()
        .find(|i| plain(&i.text) == "Filter messages")
        .unwrap_or_else(|| panic!("{inputs:#?}"));
    assert!(input.bounds.x >= SP.m + TS.body, "{input:#?}");
}

/// A context with a few entries naming a sheet, in Graphite Light.
fn toolbar_ctx() -> PanelContext {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
    ctx.diagnostics = vec![
        entry(
            1,
            DiagnosticLevel::Info,
            "SIGNEX-PROJECT",
            "Update PCB: 21 changes",
        ),
        entry(
            2,
            DiagnosticLevel::Warning,
            "SIGNEX-LIBRARY",
            "library not opened",
        ),
        entry_at(3, "Symbol R3 elsewhere", "/w/p/power.snxsch", None),
    ];
    ctx.diagnostics_level = "info".into();
    ctx
}

/// The toolbar's level chips, dropdowns and filter share one row in a wide
/// dock, and take two rows when one cannot hold them (a side dock).
#[test]
fn the_toolbar_is_one_row_when_wide_and_two_when_narrow() {
    let ctx = toolbar_ctx();
    let visible: Vec<&DiagnosticEntry> = ctx.diagnostics.iter().collect();
    let y_of = |width: f32| {
        let window = iced::Size::new(width, 300.0);
        let texts = lay_out_texts(toolbar(&ctx, &visible), window);
        let inputs = crate::layout_probe::lay_out_inputs(toolbar(&ctx, &visible), window);
        let at = |label: &str| {
            texts
                .iter()
                .find(|t| plain(&t.text) == label)
                .unwrap_or_else(|| panic!("no {label:?}: {texts:#?}"))
                .bounds
                .center_y()
        };
        let filter = inputs
            .iter()
            .find(|i| plain(&i.text) == "Filter messages")
            .unwrap_or_else(|| panic!("{inputs:#?}"))
            .bounds
            .center_y();
        (at("All"), at("All documents"), filter)
    };
    let (chips, documents, filter) = y_of(900.0);
    assert!(
        (chips - documents).abs() < 1.0 && (chips - filter).abs() < 1.0,
        "one row at 900 px: chips {chips} documents {documents} filter {filter}"
    );
    let (chips, documents, filter) = y_of(320.0);
    assert!(chips < documents, "chips above the dropdowns at 320 px");
    assert!(
        (documents - filter).abs() < 1.0,
        "dropdowns and filter share the second row at 320 px"
    );
}

/// #3995, mockup row 86: CLASS, DOCUMENT, SOURCE and TIME are as wide as
/// their longest value and MESSAGE takes the rest; in a narrow dock the row
/// still ends inside the pane.
#[test]
fn the_fixed_columns_fit_their_values_and_message_takes_the_rest() {
    let ctx = toolbar_ctx();
    let i18n = I18n::en_us();
    let rows = shown(&ctx.diagnostics, &ctx.validation.messages, false, &i18n);
    let [class_w, document_w, source_w, _] = column_widths(&i18n, &rows);
    let window = iced::Size::new(1400.0, 400.0);
    let laid = lay_out_texts(view_messages(&ctx), window);
    let x = |label: &str| crate::layout_probe::find(&laid, label).bounds.x;
    assert!(
        (x("DOCUMENT") - x("CLASS") - class_w).abs() < 1.0,
        "{laid:#?}"
    );
    assert!(
        (x("SOURCE") - x("DOCUMENT") - document_w).abs() < 1.0,
        "DOCUMENT is {} px, measured {document_w}",
        x("SOURCE") - x("DOCUMENT")
    );
    assert!(
        (x("MESSAGE") - x("SOURCE") - source_w).abs() < 1.0,
        "SOURCE is {} px, measured {source_w}",
        x("MESSAGE") - x("SOURCE")
    );
    assert!(
        x("TIME") - x("MESSAGE") > window.width / 2.0,
        "MESSAGE takes the rest: {laid:#?}"
    );
    let narrow = iced::Size::new(360.0, 400.0);
    let laid = lay_out_texts(view_messages(&ctx), narrow);
    let time = crate::layout_probe::find(&laid, "TIME").bounds;
    assert!(time.x + time.width <= narrow.width + 1.0, "{time:?}");
}

/// The missing-junction warning of #4108 with its Repair Pin Junctions link.
fn linked_warning_ctx() -> PanelContext {
    let mut ctx = toolbar_ctx();
    let mut linked = entry(
        1,
        DiagnosticLevel::Warning,
        "SIGNEX-PIN_JUNCTIONS",
        "sensor-node.snxsch: 1 pin touches a wire without a junction; \
         Repair Pin Junctions adds the dots",
    );
    linked.link = Some(crate::diagnostics::MessageLink::RepairPinJunctions(
        PathBuf::from("/w/p/sensor-node.snxsch"),
    ));
    ctx.diagnostics = vec![linked];
    ctx
}

/// #4108: in a narrow dock the Message text keeps the cell's whole width
/// and the row's link goes on its own line under it, inside the cell; in a
/// wide dock the link stays beside the text.
#[test]
fn a_narrow_message_cell_puts_the_link_under_the_text() {
    let ctx = linked_warning_ctx();
    let message = ctx.diagnostics[0].message.clone();
    let narrow = iced::Size::new(450.0, 1200.0);
    let laid = lay_out_texts(view_messages(&ctx), narrow);
    let at = |label: &str| crate::layout_probe::find(&laid, label).bounds;
    let (line, link, time) = (at(&message), at("Repair Pin Junctions"), at("TIME"));
    assert!(
        link.y >= line.y + line.height - 1.0,
        "the link is under the text: line {line:?} link {link:?}"
    );
    assert!(
        link.x + link.width <= time.x + 1.0,
        "the link ends inside the Message cell: link {link:?} TIME {time:?}"
    );
    assert!(
        line.width + 1.0 >= link.width,
        "the text takes the cell's width, not what the link leaves: {line:?}"
    );

    let wide = iced::Size::new(1440.0, 600.0);
    let laid = lay_out_texts(view_messages(&ctx), wide);
    let at = |label: &str| crate::layout_probe::find(&laid, label).bounds;
    let (line, link, time) = (at(&message), at("Repair Pin Junctions"), at("TIME"));
    assert!(
        link.x >= line.x + line.width - 1.0 && link.y < line.y + line.height,
        "the link sits beside the text when it fits: line {line:?} link {link:?}"
    );
    assert!(link.x + link.width <= time.x + 1.0, "{link:?} {time:?}");
}

/// #4108: in a narrow dock a long sheet name is cut at the Document
/// column's edge, and hovering it shows the whole name.
#[test]
fn a_cut_document_name_shows_in_full_on_hover() {
    let name = "sensor-node-power-stage-and-battery-charger.snxsch";
    let mut ctx = toolbar_ctx();
    ctx.diagnostics = vec![entry_at(
        1,
        "Symbol R3 elsewhere",
        &format!("/w/p/{name}"),
        None,
    )];
    let narrow = iced::Size::new(450.0, 600.0);
    let laid = lay_out_texts(view_messages(&ctx), narrow);
    let at = |label: &str| crate::layout_probe::find(&laid, label).bounds;
    let (drawn, source) = (at(name), at("SOURCE"));
    let whole = crate::layout_probe::natural::<PanelMsg>(
        text(UserText::new(name))
            .size(TS.body)
            .font(crate::fonts::iced_font_for_family(
                crate::fonts::CHROME_MONO_FONT,
            ))
            .boxed(),
        name,
    );
    assert!(
        drawn.x + whole.width > source.x,
        "the name is cut at the column's edge: {drawn:?} whole {whole:?} SOURCE {source:?}"
    );
    let mut capture = crate::layout_probe::Capture::new(view_messages(&ctx), narrow);
    let _moved = capture.move_to(iced::Point::new(drawn.x + 4.0, drawn.center_y()));
    let hint: Vec<String> = capture
        .overlay_texts()
        .into_iter()
        .map(|t| plain(&t.text))
        .collect();
    assert!(hint.iter().any(|t| t == name), "{hint:#?}");
}

/// #3995, mockup row 86: the sheet name is mono at full ink, the source in
/// muted ink.
#[test]
fn the_document_is_mono_and_the_source_muted() {
    let mut ctx = toolbar_ctx();
    for id in [
        signex_types::theme::ThemeId::GraphiteLight,
        signex_types::theme::ThemeId::GraphiteDark,
    ] {
        ctx.tokens = signex_types::theme::theme_tokens(id);
        let look = cell_look(&ctx.tokens);
        let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
        assert_eq!(look.document_font, mono, "{id:?}");
        assert_eq!(
            look.document_ink,
            theme_ext::text_primary(&ctx.tokens),
            "{id:?}"
        );
        assert_eq!(look.source_ink, resolve(&ctx.tokens).ink3, "{id:?}");
        assert_ne!(look.source_ink, look.document_ink, "{id:?}");
        assert_eq!(look.time_ink, resolve(&ctx.tokens).ink4, "{id:?}");
        assert_ne!(look.time_ink, look.source_ink, "{id:?}");
    }
    let laid = lay_out_texts(view_messages(&ctx), iced::Size::new(1400.0, 400.0));
    let drawn = crate::layout_probe::find(&laid, "power.snxsch").bounds;
    let in_mono = crate::layout_probe::natural::<PanelMsg>(
        text(UserText::new("power.snxsch"))
            .size(TS.body)
            .font(crate::fonts::iced_font_for_family(
                crate::fonts::CHROME_MONO_FONT,
            ))
            .boxed(),
        "power.snxsch",
    );
    assert!(
        (drawn.width - in_mono.width).abs() < 0.5,
        "drawn {drawn:?}, mono {in_mono:?}"
    );
}

/// #3995, mockup row 86: the header labels are caption size, weight 500,
/// in the faint ink.
#[test]
fn the_header_labels_are_caption_medium_and_faint() {
    let mut ctx = toolbar_ctx();
    for id in [
        signex_types::theme::ThemeId::GraphiteLight,
        signex_types::theme::ThemeId::GraphiteDark,
    ] {
        ctx.tokens = signex_types::theme::theme_tokens(id);
        let heading = heading_style(&ctx.tokens);
        assert_eq!(heading.text_size, TS.caption, "{id:?}");
        assert!(heading.medium, "{id:?}");
        assert_eq!(heading.ink, resolve(&ctx.tokens).ink4, "{id:?}");
        assert_eq!(heading.band, None, "{id:?}");
        assert!(heading.rule, "{id:?}");
    }
    let laid = lay_out_texts(view_messages(&ctx), iced::Size::new(1400.0, 400.0));
    let drawn = crate::layout_probe::find(&laid, "MESSAGE").bounds;
    let caption_medium = crate::layout_probe::natural::<PanelMsg>(
        text(UserText::new("MESSAGE"))
            .size(TS.caption)
            .font(iced::Font {
                weight: iced::font::Weight::Medium,
                ..signex_widgets::ui_font::regular()
            })
            .boxed(),
        "MESSAGE",
    );
    assert!(
        (drawn.width - caption_medium.width).abs() < 0.5
            && (drawn.height - caption_medium.height).abs() < 0.5,
        "drawn {drawn:?}, caption medium {caption_medium:?}"
    );
}

/// #3995, mockup row 86: the header sits on the panel colour, no band,
/// with the hairline under it.
#[test]
fn the_header_has_no_band_and_a_rule_under_it() {
    use crate::kit::table::{HEADER_BAND_ID, HEADER_RULE_ID};
    use crate::panels::section_header_tests::pixel;
    use iced::advanced::widget::Id;
    let mut ctx = toolbar_ctx();
    for id in [
        signex_types::theme::ThemeId::GraphiteLight,
        signex_types::theme::ThemeId::GraphiteDark,
    ] {
        ctx.tokens = signex_types::theme::theme_tokens(id);
        let window = iced::Size::new(900.0, 300.0);
        let laid = lay_out_texts(view_messages(&ctx), window);
        let at = |label: &str| crate::layout_probe::find(&laid, label).bounds;
        let x = (at("TIME").x - 8.0) as usize;
        let header_y = at("MESSAGE").center_y() as usize;
        let row_y = at("library not opened").center_y() as usize;
        let pixels = crate::layout_probe::draw_pixels(view_messages(&ctx), window);
        let width = window.width as usize;
        let header = pixel(&pixels, width, x, header_y);
        let ground = pixel(&pixels, width, x, row_y);
        assert!(
            header.iter().zip(ground).all(|(h, g)| h.abs_diff(g) <= 2),
            "{id:?}: header {header:?}, row ground {ground:?}"
        );
        let [sr, sg, sb, _] = resolve(&ctx.tokens).sunken.into_rgba8();
        assert_ne!(header, [sr, sg, sb], "{id:?}: no sunken band");
        let boxes = crate::layout_probe::lay_out_containers(view_messages(&ctx), window);
        let count = |name: &'static str| boxes.iter().filter(|(i, _)| *i == Id::new(name)).count();
        assert_eq!(count(HEADER_BAND_ID), 1, "{id:?}");
        assert_eq!(count(HEADER_RULE_ID), 1, "{id:?}");
    }
}

mod screens {
    use super::*;

    /// Renders the Messages panel at 320 and 900 px in Graphite Light into
    /// `SIGNEX_SCREEN_DIR` as PNGs; skipped when the variable is unset.
    #[test]
    #[ignore = "writes screenshots; set SIGNEX_SCREEN_DIR"]
    fn write_the_320px_toolbar_png() {
        let Some(dir) = std::env::var_os("SIGNEX_SCREEN_DIR") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("the screenshot directory");
        let ctx = toolbar_ctx();
        for width in [320_u32, 900] {
            let window = iced::Size::new(width as f32, 200.0);
            let pixels = crate::layout_probe::draw_pixels(view_messages(&ctx), window);
            let image = image::RgbaImage::from_raw(width, 200, pixels).expect("RGBA pixels");
            image
                .save(dir.join(format!("messages-{width}x200.png")))
                .expect("write the png");
        }
    }
}
