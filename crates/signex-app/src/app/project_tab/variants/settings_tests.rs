//! #3238, mockup rows 32 and 59: Settings... in the Variant Manager's top
//! bar opens the not-fitted style picker in place of the cards and the
//! matrix, and Close brings them back; opening and closing it changes
//! nothing in the project, a click on a card chooses the project's style
//! (#3393). The Value · Footprint column ends long text in an ellipsis
//! inside the column and names it in full on hover.

use std::sync::Arc;

use iced::Size;
use signex_output::{RowChannel, VariantMatrix, VariantRow};
use signex_types::pcb::SymbolLink;
use signex_types::schematic::{InstancePath, SchematicSheet, Symbol};
use signex_types::theme::{ThemeId, theme_tokens};
use uuid::Uuid;

use super::manager::VariantManagerMsg;
use super::manager_tests::{app, data, manage, open_manager};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, ProjectTabMsg, Signex};
use crate::layout_probe::{LaidOutText, find, lay_out_texts, messages_on_click, probe_points};
use crate::styles::TypeScale;

const TS: TypeScale = TypeScale::DEFAULT;
/// The tab's room in the audit capture (see `layout_tests`).
const ROOM: Size = Size::new(890.0, 580.0);
const WINDOW: Size = Size::new(1600.0, 900.0);
/// The style names of mockup row 59, card 1 to 7.
const STYLES: [&str; 7] = [
    "Hidden",
    "Greyed",
    "Cross",
    "Grey + cross",
    "Outline only",
    "Fitted, marked",
    "Normal + Δ",
];
const LONG_FOOTPRINT: &str = "C_0805_2012Metric_Pad1.18x1.45mm_HandSolder";
const LONG_VALUE: &str = "LDO_3V3_TLV1117LV33DCYR_SOT-223";

fn plain(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

/// Every text of the tab laid out in `room`, isolation marks dropped.
fn laid_out(app: &Signex, id: ProjectId, room: Size) -> Vec<LaidOutText> {
    lay_out_texts(app.view_variant_manager_tab(id), room)
        .into_iter()
        .map(|t| LaidOutText {
            text: plain(&t.text),
            bounds: t.bounds,
        })
        .collect()
}

/// The tooltip texts a hover on the centre of `t` opens.
fn tips_on(app: &Signex, id: ProjectId, room: Size, t: &LaidOutText) -> Vec<String> {
    let probes = probe_points(app.view_variant_manager_tab(id), room, &[t.bounds.center()]);
    probes[0].tips.iter().map(|tip| plain(tip)).collect()
}

fn is_manager_msg(msg: &Message, wanted: fn(&VariantManagerMsg) -> bool) -> bool {
    matches!(
        msg,
        Message::Project(ProjectMsg::Tab(ProjectTabMsg::VariantManager { msg, .. })) if wanted(msg)
    )
}

#[test]
fn settings_opens_the_not_fitted_style_picker_and_close_brings_the_matrix_back() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let (mut app, id, _dir) = app();
        open_manager(&mut app, id);
        app.document_view.panel_ctx.tokens = theme_tokens(theme);
        let before = serde_json::to_value(data(&app)).expect("the project serialises");

        let clicked = messages_on_click(app.view_variant_manager_tab(id), WINDOW, "Settings...");
        assert!(
            matches!(clicked.as_slice(), [msg] if is_manager_msg(msg, |msg| matches!(msg, VariantManagerMsg::SettingsOpened))),
            "{theme:?}: Settings... sends {clicked:?}"
        );
        for msg in clicked {
            let _ = app.update(msg);
        }
        assert!(app.document_view.project_tabs[&id].variant_manager.settings);

        let texts = laid_out(&app, id, WINDOW);
        find(&texts, "Not-fitted parts on the canvas");
        for name in STYLES {
            find(&texts, name);
        }
        assert!(
            !texts.iter().any(|t| t.text == "R2"),
            "{theme:?}: the picker shows in place of the matrix"
        );
        // Every style is drawn (#3393): no card says it is not built yet.
        for name in STYLES {
            let card = find(&texts, name);
            assert!(
                tips_on(&app, id, WINDOW, card).is_empty(),
                "{theme:?}: {name}"
            );
        }

        let closed = messages_on_click(app.view_variant_manager_tab(id), WINDOW, "Close");
        assert!(
            matches!(closed.as_slice(), [msg] if is_manager_msg(msg, |msg| matches!(msg, VariantManagerMsg::SettingsClosed))),
            "{theme:?}: Close sends {closed:?}"
        );
        for msg in closed {
            let _ = app.update(msg);
        }
        let texts = laid_out(&app, id, WINDOW);
        find(&texts, "R2");
        assert!(
            !texts
                .iter()
                .any(|t| t.text == "Not-fitted parts on the canvas")
        );
        assert_eq!(
            serde_json::to_value(data(&app)).expect("the project serialises"),
            before,
            "{theme:?}: the picker changes nothing"
        );
        assert!(!app.project_tab_history_available(id).0);
    }
}

/// Every preview but Hidden names its sample part R5 over the body, and
/// every one but Hidden and Outline only gives its value 47k under it, as
/// mockup row 59 draws them.
#[test]
fn the_previews_label_their_sample_part() {
    let (mut app, id, _dir) = app();
    open_manager(&mut app, id);
    let _ = manage(&mut app, id, VariantManagerMsg::SettingsOpened);
    let texts = laid_out(&app, id, WINDOW);
    let count = |label: &str| texts.iter().filter(|t| t.text == label).count();
    assert_eq!(count("R5"), 6, "{texts:#?}");
    assert_eq!(count("47k"), 5, "{texts:#?}");
    // Outline only's R5 sits in its own preview, just above the card's name.
    let outline = find(&texts, "Outline only");
    let in_its_preview = texts
        .iter()
        .filter(|t| t.text == "R5")
        .filter(|t| (t.bounds.center_x() - outline.bounds.center_x()).abs() < TS.body * 6.0)
        .filter(|t| {
            let gap = outline.bounds.y - (t.bounds.y + t.bounds.height);
            (0.0..TS.body * 5.0).contains(&gap)
        })
        .count();
    assert_eq!(in_its_preview, 1, "{texts:#?}");
}

/// #3245 on #3238: the chosen style's card is a selected card, its padding
/// in the `selected` fill; a not-built card keeps the panel colour.
#[test]
fn the_chosen_style_card_takes_the_selected_fill() {
    crate::layout_probe::load_app_fonts();
    let (mut app, id, _dir) = app();
    open_manager(&mut app, id);
    let _ = manage(&mut app, id, VariantManagerMsg::SettingsOpened);
    let texts = laid_out(&app, id, WINDOW);
    let tokens = app.document_view.panel_ctx.tokens;
    let r = crate::styles::tokens::resolve(&tokens);
    let pixels = crate::layout_probe::draw_pixels(app.view_variant_manager_tab(id), WINDOW);
    // Inside the card's padding, just left of its name.
    let fill_at = |name: &str| {
        let t = find(&texts, name);
        let (x, y) = ((t.bounds.x - 2.0) as usize, t.bounds.center_y() as usize);
        let i = (y * WINDOW.width as usize + x) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    };
    let rgb = |c: iced::Color| {
        let [r, g, b, _] = c.into_rgba8();
        [r, g, b]
    };
    let near = |got: [u8; 3], want: [u8; 3]| got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 2);
    let chosen = fill_at("Grey + cross");
    assert!(near(chosen, rgb(r.selected)), "chosen card: {chosen:?}");
    let other = fill_at("Hidden");
    assert!(
        near(other, rgb(crate::styles::ti(tokens.panel_bg))),
        "other card: {other:?}"
    );
}

/// #3393: a click on a card chooses the project's not-fitted style, one
/// undo step; the chosen card takes the selected fill, and a click on it
/// again sends nothing.
#[test]
fn a_click_on_a_card_chooses_the_projects_style() {
    use signex_types::schematic::NotFittedStyle;
    crate::layout_probe::load_app_fonts();
    let (mut app, id, _dir) = app();
    open_manager(&mut app, id);
    let _ = manage(&mut app, id, VariantManagerMsg::SettingsOpened);
    assert_eq!(data(&app).not_fitted_style(), NotFittedStyle::GreyCross);

    let clicked = messages_on_click(app.view_variant_manager_tab(id), WINDOW, "Outline only");
    assert!(
        matches!(clicked.as_slice(), [msg] if is_manager_msg(msg, |msg| matches!(
            msg,
            VariantManagerMsg::NotFittedStylePicked { style: NotFittedStyle::Outline }
        ))),
        "the card sends {clicked:?}"
    );
    for msg in clicked {
        let _ = app.update(msg);
    }
    assert_eq!(data(&app).not_fitted_style(), NotFittedStyle::Outline);
    assert!(app.project_tab_history_available(id).0, "one undo step");
    assert!(
        messages_on_click(app.view_variant_manager_tab(id), WINDOW, "Outline only").is_empty(),
        "the chosen card sends nothing"
    );

    let texts = laid_out(&app, id, WINDOW);
    let tokens = app.document_view.panel_ctx.tokens;
    let r = crate::styles::tokens::resolve(&tokens);
    let pixels = crate::layout_probe::draw_pixels(app.view_variant_manager_tab(id), WINDOW);
    let t = find(&texts, "Outline only");
    let (x, y) = ((t.bounds.x - 2.0) as usize, t.bounds.center_y() as usize);
    let i = (y * WINDOW.width as usize + x) * 4;
    let [sr, sg, sb, _] = r.selected.into_rgba8();
    let got = [pixels[i], pixels[i + 1], pixels[i + 2]];
    assert!(
        got.iter()
            .zip([sr, sg, sb])
            .all(|(g, w)| g.abs_diff(w) <= 2),
        "the chosen card: {got:?}"
    );

    assert!(app.step_project_tab_history(id, true));
    assert_eq!(data(&app).not_fitted_style(), NotFittedStyle::GreyCross);
}

/// Opening one of Settings and Compare variants closes the other: one
/// shows in place of the cards and the matrix at a time.
#[test]
fn settings_and_compare_take_the_centre_in_turn() {
    let (mut app, id, _dir) = app();
    open_manager(&mut app, id);
    let _ = manage(&mut app, id, VariantManagerMsg::CompareOpened);
    let _ = manage(&mut app, id, VariantManagerMsg::SettingsOpened);
    let ui = &app.document_view.project_tabs[&id].variant_manager;
    assert!(ui.settings);
    assert_eq!(ui.compare, None);
    let _ = manage(&mut app, id, VariantManagerMsg::CompareOpened);
    let ui = &app.document_view.project_tabs[&id].variant_manager;
    assert!(!ui.settings);
    assert!(ui.compare.is_some());
}

fn symbol(reference: &str, value: &str, footprint: &str) -> Symbol {
    Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:R".to_string(),
        reference: reference.to_string(),
        value: value.to_string(),
        footprint: footprint.to_string(),
        ..Default::default()
    }
}

/// C1 has a short value and a long footprint, U1 a long value; Lite is
/// defined. The Variant Manager is open.
fn long_texts() -> (Signex, ProjectId, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    let sheet = SchematicSheet {
        symbols: vec![
            symbol("C1", "10uF", LONG_FOOTPRINT),
            symbol("U1", LONG_VALUE, "SOT-223"),
        ],
        ..Default::default()
    };
    open_with(&mut app.document_state, &dir.path().join("a.snxsch"), sheet);
    app.document_state.projects[0].data.variant_definitions = vec!["Lite".to_string()];
    let id = app.document_state.projects[0].id;
    open_manager(&mut app, id);
    (app, id, dir)
}

/// `t` ends before `edge` and keeps one line at `size`.
fn assert_inside(t: &LaidOutText, edge: f32, size: f32) {
    assert!(
        t.bounds.x + t.bounds.width <= edge + 0.5,
        "{:?} at {:?} runs past the column's end at {edge}",
        t.text,
        t.bounds
    );
    assert!(
        t.bounds.height < 2.0 * size,
        "{:?} wraps: {:?}",
        t.text,
        t.bounds
    );
}

#[test]
fn long_value_and_footprint_text_ends_inside_its_column_and_shows_in_full_on_hover() {
    let (app, id, _dir) = long_texts();
    let texts = laid_out(&app, id, ROOM);
    // The Base column's heading starts where Value · Footprint ends.
    let edge = find(&texts, "BASE").bounds.x;

    let footprint = find(&texts, &format!("· {LONG_FOOTPRINT}"));
    assert_inside(footprint, edge, TS.body);
    assert_eq!(
        tips_on(&app, id, ROOM, footprint),
        ["10uF".to_string(), format!("· {LONG_FOOTPRINT}")]
    );

    let value = find(&texts, LONG_VALUE);
    assert_inside(value, edge, TS.body);
    assert_eq!(
        tips_on(&app, id, ROOM, value),
        [LONG_VALUE.to_string(), "· SOT-223".to_string()]
    );

    let heading = find(&texts, "VALUE · FOOTPRINT");
    assert_inside(heading, edge, TS.section);
    assert_eq!(tips_on(&app, id, ROOM, heading), ["Value · Footprint"]);
}

/// Channel `n`'s copy of U5 on a sheet repeated as CH1 to CH3, with a long
/// value.
fn channel_copy(n: u128) -> VariantRow {
    const SHEET_SYMBOL: u128 = 0x3238_0000;
    let unit = Uuid::from_u128(0x3238_00ff);
    let path = InstancePath::from_chain(vec![
        Uuid::from_u128(SHEET_SYMBOL),
        Uuid::from_u128(SHEET_SYMBOL + n),
    ]);
    VariantRow {
        designator: format!("CH{n}_U5"),
        link: Some(SymbolLink::new(path, [unit])),
        value: LONG_VALUE.into(),
        source_value: LONG_VALUE.into(),
        footprint: "SOT-223".into(),
        fitted: vec![true, true],
        parameters: Vec::new(),
        overridden: vec![false, false],
        channel: Some(RowChannel {
            name: format!("CH{n}"),
            part: SymbolLink::new(
                InstancePath::from_chain(vec![Uuid::from_u128(SHEET_SYMBOL)]),
                [unit],
            ),
            designator: "U5".into(),
        }),
        library_row: None,
    }
}

/// A repeated-sheet row (#2662) puts the channel count after the value in
/// place of the footprint; a long value still ends inside the column, and
/// hovering names the value and the count in full.
#[test]
fn a_repeated_sheet_rows_long_value_ends_inside_its_column_and_shows_in_full_on_hover() {
    let (mut app, id, _dir) = long_texts();
    let read = VariantMatrix {
        variants: vec!["Lite".into()],
        rows: (1..=3).map(channel_copy).collect(),
    };
    let tab = app.document_view.project_tabs.get_mut(&id).expect("a tab");
    tab.variant_parts = Some(Arc::new(Ok(read)));
    let texts = laid_out(&app, id, ROOM);
    find(&texts, "U5");
    let edge = find(&texts, "BASE").bounds.x;

    let value = find(&texts, LONG_VALUE);
    assert_inside(value, edge, TS.body);
    assert_eq!(
        tips_on(&app, id, ROOM, value),
        [LONG_VALUE.to_string(), "3 channels".to_string()]
    );
}
