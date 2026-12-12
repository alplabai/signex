//! The Power tree view of a rail whose loads are not all known (#3183) and
//! of a converter between two rails (#3184), mockup row 171, in Light and
//! Dark: the rail never shows a plain total or headroom, its problems are
//! listed, and the converter is drawn once between its rails. At the
//! default window the whole chain shows beside the Rails pane (#3466).

use std::path::{Path, PathBuf};

use iced::{Rectangle, Size};
use signex_types::format::SnxSchematic;
use signex_types::schematic::Symbol;
use signex_types::theme::{ThemeId, theme_tokens};
use uuid::Uuid;

use super::state::DiagramView;
use super::{BlockDiagramMsg, TabEvent};
use crate::app::command::project_name_tests::{child, project_app};
use crate::app::{Message, Signex};
use crate::layout_probe::{lay_out_scrollables, lay_out_texts};
use crate::task_driver::TaskDriver;

const WINDOW: Size = Size::new(1600.0, 900.0);
/// The tab at the default window (1400 px), between the 240 px left dock
/// and the 320 px right dock.
const DEFAULT_TAB: Size = Size::new(840.0, 600.0);

fn part(reference: &str, fields: &[(&str, &str)]) -> Symbol {
    Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:U".into(),
        reference: reference.into(),
        value: reference.into(),
        unit: 1,
        fields: fields
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
        ..Symbol::default()
    }
}

/// The child sheet: J1 supplies VIN_12V, U1 turns it into +3V3 at 88 %
/// (its own draw unread), U2 draws 0.21 A and U3's draw is unread;
/// `extra` joins them.
fn write_child_not_all_known(dir: &tempfile::TempDir, extra: Vec<Symbol>) {
    let mut sheet = child();
    sheet.symbols.extend(extra);
    sheet.symbols.extend([
        part("J1", &[("Rail Supply VIN_12V", "1.5A")]),
        part(
            "U1",
            &[
                ("Rail Load VIN_12V", "tbd"),
                ("Rail Supply +3V3", "3A"),
                ("Efficiency", "88 %"),
            ],
        ),
        part("U2", &[("Rail Load +3V3", "210mA")]),
        part("U3", &[("Rail Load +3V3", "tbd")]),
    ]);
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(dir.path().join("child.snxsch"), text).expect("write sheet");
}

fn send(app: &mut Signex, path: &Path, event: TabEvent) {
    let task = app.update(Message::from(BlockDiagramMsg::Tab {
        path: path.to_path_buf(),
        event,
    }));
    TaskDriver::new().settle(app, task).expect("settles");
}

fn texts(app: &Signex, path: &Path) -> Vec<String> {
    lay_out_texts(app.view_block_diagram_tab(path.to_path_buf()), WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

/// How many cards name `part` with `kind` right under it, as a source or
/// converter card does; the side panel's Source fact names a part too, with
/// no kind line under it.
fn cards_of(app: &Signex, path: &Path, part: &str, kind: &str) -> usize {
    let laid: Vec<_> = lay_out_texts(app.view_block_diagram_tab(path.to_path_buf()), WINDOW)
        .into_iter()
        .map(|t| (t.text.replace(['\u{2068}', '\u{2069}'], ""), t.bounds))
        .collect();
    laid.iter()
        .filter(|(text, at)| {
            text == part
                && laid.iter().any(|(under, below)| {
                    under == kind
                        && (below.x - at.x).abs() < 1.0
                        && below.y > at.y
                        && below.y < at.y + at.height * 3.0
                })
        })
        .count()
}

fn power_tree_open(dir: &tempfile::TempDir, extra: Vec<Symbol>) -> (Signex, PathBuf) {
    let mut app = project_app(dir);
    app.document_state.active_project = Some(app.document_state.projects[0].id);
    let _ = app.update(Message::from(BlockDiagramMsg::NewRequested));
    let path = dir.path().join("ProjectA.snxblk");
    write_child_not_all_known(dir, extra);
    send(
        &mut app,
        &path,
        TabEvent::ViewPicked(DiagramView::PowerTree),
    );
    send(&mut app, &path, TabEvent::RailPicked("+3V3".into()));
    (app, path)
}

#[test]
fn a_rail_not_all_known_says_at_least_and_lists_its_problems_in_both_themes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = power_tree_open(&dir, Vec::new());
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        app.document_view.panel_ctx.tokens = theme_tokens(theme);
        let shown = texts(&app, &path);
        let has = |expected: &str| shown.iter().any(|t| t == expected);
        for expected in [
            "at least 0.21 A · 1 load not known",
            "at least 0.21 A of 3.00 A · 7 % or more",
            "U3: Rail Load +3V3 reads “tbd”, which is no current or efficiency",
            "U1: Rail Load VIN_12V reads “tbd”, which is no current or efficiency",
            "Problems",
            "at most 93 % free",
        ] {
            assert!(has(expected), "{theme:?}: {expected}: {shown:?}");
        }
        for plain in ["0.21 A max", "93 % free", "0.21 A of 3.00 A · 7 %"] {
            assert!(!has(plain), "{theme:?}: a plain {plain}: {shown:?}");
        }
    }
}

#[test]
fn the_converter_is_drawn_once_between_its_rails_in_both_themes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = power_tree_open(&dir, Vec::new());
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        app.document_view.panel_ctx.tokens = theme_tokens(theme);
        let shown = texts(&app, &path);
        let count = |expected: &str| shown.iter().filter(|t| *t == expected).count();
        // The side panel's Source fact of the picked +3V3 names U1 too.
        let cards = cards_of(&app, &path, "U1 U1", "Converter · η 88 %");
        assert_eq!(cards, 1, "{theme:?}: one converter card: {shown:?}");
        assert_eq!(count("U1 U1"), 2, "{theme:?}: the card and the fact");
        assert_eq!(count("Converter · η 88 %"), 1, "{theme:?}: {shown:?}");
        assert_eq!(count("12.00 V → 3.30 V"), 1, "{theme:?}: {shown:?}");
        assert_eq!(count("Load not known"), 2, "{theme:?}: U1's input and U3");
        assert_eq!(count("3 rails · 1 converter"), 1, "{theme:?}: {shown:?}");
    }
}

#[test]
fn a_rail_under_its_converter_shows_its_other_source_in_both_themes() {
    let dir = tempfile::tempdir().unwrap();
    let j2 = part("J2", &[("Rail Supply +3V3", "0.5A")]);
    let (mut app, path) = power_tree_open(&dir, vec![j2]);
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        app.document_view.panel_ctx.tokens = theme_tokens(theme);
        let shown = texts(&app, &path);
        let count = |expected: &str| shown.iter().filter(|t| *t == expected).count();
        assert_eq!(count("J2 J2"), 1, "{theme:?}: J2 beside +3V3: {shown:?}");
        assert_eq!(count("U1 U1"), 1, "{theme:?}: U1 still once: {shown:?}");
    }
}

/// #3466: at the default window the chain J1 → VIN_12V → U1 → +3V3 → its
/// loads shows whole beside the Rails pane: the chains do not scroll
/// sideways and the last column's load cards end left of the pane.
#[test]
fn the_whole_chain_shows_beside_the_rails_pane_at_the_default_window() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = power_tree_open(&dir, Vec::new());
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        app.document_view.panel_ctx.tokens = theme_tokens(theme);
        let laid: Vec<(String, Rectangle)> =
            lay_out_texts(app.view_block_diagram_tab(path.clone()), DEFAULT_TAB)
                .into_iter()
                .map(|t| (t.text.replace(['\u{2068}', '\u{2069}'], ""), t.bounds))
                .collect();
        let at = |label: &str| {
            (laid.iter())
                .find(|(text, _)| text == label)
                .map(|(_, bounds)| *bounds)
                .unwrap_or_else(|| panic!("{theme:?}: no {label}: {laid:?}"))
        };
        let pane = at("Rails").x;
        // The chains' scrollable, left of the Rails pane.
        let scrolls = lay_out_scrollables(app.view_block_diagram_tab(path.clone()), DEFAULT_TAB);
        let sideways: Vec<f32> = (scrolls.iter())
            .filter(|s| s.bounds.x < pane)
            .map(|s| s.max_x())
            .collect();
        assert!(!sideways.is_empty(), "{theme:?}: the chains scroll");
        assert!(
            sideways.iter().all(|x| *x < 0.5),
            "{theme:?}: the chains scroll sideways by {sideways:?}"
        );
        for load in ["U2 U2", "U3 U3"] {
            let card = at(load);
            assert!(
                card.x + card.width <= pane,
                "{theme:?}: {load} ends at {} past the Rails pane at {pane}",
                card.x + card.width
            );
        }
    }
}
