//! #3238, mockup rows 32 and 59: Settings... in the Variant Manager's top
//! bar opens the not-fitted style picker in place of the cards and the
//! matrix, and Close brings them back; nothing in the project changes. The
//! Value · Footprint column ends long text in an ellipsis inside the column
//! and names it in full on hover.

use iced::Size;
use signex_types::schematic::{SchematicSheet, Symbol};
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
        // Grey + cross is what the drawing does; the other styles say they
        // are not built yet.
        let drawn = find(&texts, "Grey + cross");
        assert!(tips_on(&app, id, WINDOW, drawn).is_empty(), "{theme:?}");
        for name in STYLES.iter().filter(|name| **name != "Grey + cross") {
            let card = find(&texts, name);
            assert_eq!(
                tips_on(&app, id, WINDOW, card),
                ["Not built yet"],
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
