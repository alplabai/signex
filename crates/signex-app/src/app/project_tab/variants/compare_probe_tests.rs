//! #3136, mockup row 59 (d): Compare variants' footer says what a board of
//! each side costs (amount and currency, "mixed" for several currencies,
//! the parts with no price), and a line's click selects and zooms to its
//! part, a channel's copy on a channel tab.

use std::path::PathBuf;

use signex_output::{RowChannel, VariantComparison, VariantCost};
use signex_types::pcb::SymbolLink;
use signex_types::project::PartRef;
use signex_types::schematic::{
    ChildSheet, FillType, InstancePath, Point, SchematicSheet, SelectedKind, Symbol,
};
use uuid::Uuid;

use super::compare::{SideCosts, footer_words, probe_message};
use super::manager::VariantManagerMsg;
use super::manager_tests::{app, manage, open_manager};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::dock::DockMessage;
use crate::panels::{PanelMsg, VariantsPanelMsg};

fn plain(text: String) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

/// The footer's words for `compared` with `costs`, as the view says them.
fn footer(app: &Signex, id: ProjectId, compared: &VariantComparison, costs: SideCosts) -> String {
    let project = app.document_state.project_by_id(id).expect("the project");
    let m = super::Manager::new(
        project,
        app.document_view.project_tabs.get(&id),
        app.variant_manager_sources(),
        app.ui_state.i18n.as_ref(),
        &app.document_view.panel_ctx.tokens,
    );
    plain(footer_words(&m, compared, &costs))
}

fn priced(per_board: f64, currency: &str, unpriced: usize) -> Option<VariantCost> {
    Some(VariantCost::Priced {
        per_board,
        currency: currency.into(),
        unpriced,
    })
}

/// The comparison the fixture shows: Base against Lite, R2 left out of
/// Lite.
fn base_against_lite(app: &Signex, id: ProjectId) -> VariantComparison {
    let read = app.document_view.project_tabs[&id]
        .variant_parts
        .as_deref()
        .expect("the parts were read")
        .as_ref()
        .expect("the parts were read without a problem");
    let settings = &app.document_state.projects[0].data.variant_settings;
    read.compare(settings, None, Some("Lite"))
        .expect("both sides are read")
}

#[test]
fn the_footer_says_the_cost_of_a_board_on_each_side() {
    let (mut app, id, _dir) = app();
    open_manager(&mut app, id);
    let compared = base_against_lite(&app, id);
    let costs = SideCosts {
        boards: 1,
        from: priced(4.86, "EUR", 0),
        to: priced(3.71, "EUR", 0),
    };
    assert_eq!(
        footer(&app, id, &compared, costs),
        "1 difference · parts 2 → 1 · cost 4.86 EUR → 3.71 EUR"
    );
    let costs = SideCosts {
        boards: 100,
        from: Some(VariantCost::Mixed { unpriced: 0 }),
        to: priced(0.5, "USD", 2),
    };
    assert_eq!(
        footer(&app, id, &compared, costs),
        "1 difference · parts 2 → 1 · cost per board at 100 boards mixed → 0.50 USD + 2 parts \
         unpriced"
    );
    let costs = SideCosts {
        boards: 1,
        from: Some(VariantCost::Unpriced { unpriced: 2 }),
        to: None,
    };
    assert_eq!(
        footer(&app, id, &compared, costs),
        "1 difference · parts 2 → 1 · cost no prices → —"
    );
}

/// With no library open nothing is priced: the tab says so in the footer.
#[test]
fn the_shown_footer_says_when_no_price_is_cached() {
    let (mut app, id, _dir) = app();
    open_manager(&mut app, id);
    let _ = manage(&mut app, id, VariantManagerMsg::CompareOpened);
    let texts: Vec<String> = crate::layout_probe::lay_out_texts(
        app.view_variant_manager_tab(id),
        iced::Size::new(1600.0, 900.0),
    )
    .into_iter()
    .map(|laid| plain(laid.text))
    .collect();
    assert!(
        texts.contains(&"1 difference · parts 2 → 1 · cost no prices → no prices".to_string()),
        "{texts:?}"
    );
}

/// Give the sheet at `path` a tab, as an opened sheet has.
fn give_tab(app: &mut Signex, id: ProjectId, path: &std::path::Path) {
    app.document_state.tabs.push(TabInfo {
        title: "a".to_string(),
        path: path.to_path_buf(),
        project_id: Some(id),
        kind: TabKind::Schematic,
    });
}

fn selected_symbols(app: &Signex) -> Vec<Uuid> {
    app.interaction_state
        .active_canvas()
        .selected
        .iter()
        .filter(|item| item.kind == SelectedKind::Symbol)
        .map(|item| item.uuid)
        .collect()
}

/// A line's click goes to its part: its sheet is shown, the part selected.
#[test]
fn a_line_click_selects_its_part_on_its_sheet() {
    let (mut app, id, dir) = app();
    open_manager(&mut app, id);
    let _ = manage(&mut app, id, VariantManagerMsg::CompareOpened);
    let sheet = dir.path().join("a.snxsch");
    give_tab(&mut app, id, &sheet);
    let (r2, click) = {
        let project = app.document_state.project_by_id(id).expect("the project");
        let m = super::Manager::new(
            project,
            app.document_view.project_tabs.get(&id),
            app.variant_manager_sources(),
            app.ui_state.i18n.as_ref(),
            &app.document_view.panel_ctx.tokens,
        );
        let r2 = m
            .matrix()
            .and_then(|matrix| matrix.rows.iter().find(|row| row.designator == "R2"))
            .and_then(|row| row.link.as_ref())
            .and_then(|link| link.units.first().copied())
            .expect("R2 was read with its placed part");
        let compared = base_against_lite(&app, id);
        let line = compared
            .parts
            .iter()
            .find(|part| part.designator == "R2")
            .expect("R2 differs");
        (r2, probe_message(&m, line))
    };
    let _ = app.update(click);
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(sheet.as_path())
    );
    assert_eq!(selected_symbols(&app), [r2]);
}

#[test]
fn a_line_whose_part_is_not_placed_selects_nothing() {
    let (mut app, id, _dir) = app();
    open_manager(&mut app, id);
    let tab = app.document_state.active_tab;
    let _ = manage(
        &mut app,
        id,
        VariantManagerMsg::ComparedPartClicked {
            designator: "R9".into(),
            link: None,
            channel: None,
        },
    );
    assert_eq!(app.document_state.active_tab, tab, "the tab stays");
    assert!(selected_symbols(&app).is_empty());
}

const SHEET_SYMBOL: u128 = 0x3136_0000;

fn unit() -> Uuid {
    Uuid::from_u128(0x3136_00ff)
}

/// A project whose top sheet repeats a.snxsch as CH1 to CH3; a.snxsch
/// holds R5 and has a tab. Returns the path of a.snxsch.
fn channel_app() -> (Signex, ProjectId, PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["top.snxsch", "a.snxsch"]);
    let repeat = ChildSheet {
        uuid: Uuid::from_u128(SHEET_SYMBOL),
        name: "Repeat(CH, 1, 3)".to_string(),
        filename: "a.snxsch".to_string(),
        position: Point::new(20.0, 20.0),
        size: (40.64, 43.18),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    };
    let top = SchematicSheet {
        child_sheets: vec![repeat],
        ..Default::default()
    };
    let r5 = Symbol {
        uuid: unit(),
        lib_id: "Device:R".to_string(),
        reference: "R5".to_string(),
        value: "47k".to_string(),
        position: Point::new(30.0, 40.0),
        ..Default::default()
    };
    let a = dir.path().join("a.snxsch");
    open_with(&mut app.document_state, &dir.path().join("top.snxsch"), top);
    let sheet = SchematicSheet {
        symbols: vec![r5],
        ..Default::default()
    };
    open_with(&mut app.document_state, &a, sheet);
    app.document_state.projects[0].data.variant_definitions = vec!["Lite".to_string()];
    let id = app.document_state.projects[0].id;
    open_manager(&mut app, id);
    give_tab(&mut app, id, &a);
    (app, id, a, dir)
}

/// The click of channel `name`'s copy of R5.
fn copy_clicked(name: &str, n: u128) -> VariantManagerMsg {
    let logical = InstancePath::from_chain(vec![Uuid::from_u128(SHEET_SYMBOL)]);
    let channel = InstancePath::from_chain(vec![
        Uuid::from_u128(SHEET_SYMBOL),
        Uuid::from_u128(SHEET_SYMBOL + n),
    ]);
    VariantManagerMsg::ComparedPartClicked {
        designator: format!("{name}_R5"),
        link: Some(SymbolLink::new(channel, [unit()])),
        channel: Some(RowChannel {
            name: name.to_string(),
            part: SymbolLink::new(logical, [unit()]),
            designator: "R5".into(),
        }),
    }
}

/// A channel's copy opens on a channel tab, its own, and is selected there
/// (Caner, 2026-11-30: a channel tab, not Editor).
#[test]
fn a_channel_copy_opens_on_its_channel_tab_selected() {
    let (mut app, id, a, _dir) = channel_app();
    let _ = manage(&mut app, id, copy_clicked("CH2", 2));
    assert_eq!(app.document_state.active_path.as_deref(), Some(a.as_path()));
    assert_eq!(app.shown_channel(&a), Some(2));
    assert_eq!(selected_symbols(&app), [unit()]);
}

/// A copy whose channel the sheet no longer has opens on the first channel.
#[test]
fn a_copy_of_an_unknown_channel_opens_on_the_first_channel_tab() {
    let (mut app, id, a, _dir) = channel_app();
    let _ = manage(&mut app, id, copy_clicked("CH9", 9));
    assert_eq!(app.shown_channel(&a), Some(1));
    assert_eq!(selected_symbols(&app), [unit()]);
}

/// The Variants panel's change row (#3153) for the part a compared line
/// `clicked` names: the panel goes to a part through the same routine.
fn panel_row_pressed(clicked: VariantManagerMsg) -> Message {
    let VariantManagerMsg::ComparedPartClicked {
        designator,
        link,
        channel,
    } = clicked
    else {
        panic!("a compared line's click");
    };
    let pressed = VariantsPanelMsg::ChangePressed {
        part: PartRef::new(designator, link),
        channel,
    };
    Message::Dock(DockMessage::Panel(PanelMsg::Variants(pressed)))
}

/// Laptop call (2026-11-30), #3153: a Variants panel row of a channel's copy
/// opens that copy's own channel tab with the part selected.
#[test]
fn a_variants_panel_row_of_a_channel_copy_opens_its_channel_tab_selected() {
    let (mut app, _id, a, _dir) = channel_app();
    let _ = app.update(panel_row_pressed(copy_clicked("CH3", 3)));
    assert_eq!(app.document_state.active_path.as_deref(), Some(a.as_path()));
    assert_eq!(app.shown_channel(&a), Some(3));
    assert_eq!(selected_symbols(&app), [unit()]);
}

/// A Variants panel row of a part on a plain sheet opens the sheet with the
/// part selected.
#[test]
fn a_variants_panel_row_selects_its_part_on_its_sheet() {
    let (mut app, id, dir) = app();
    open_manager(&mut app, id);
    let sheet = dir.path().join("a.snxsch");
    give_tab(&mut app, id, &sheet);
    let link = app.document_view.project_tabs[&id]
        .variant_parts
        .as_deref()
        .expect("the parts were read")
        .as_ref()
        .expect("the parts were read without a problem")
        .rows
        .iter()
        .find(|row| row.designator == "R2")
        .and_then(|row| row.link.clone())
        .expect("R2 was read with its placed part");
    let r2 = link.units.first().copied().expect("a placed unit");
    let clicked = VariantManagerMsg::ComparedPartClicked {
        designator: "R2".into(),
        link: Some(link),
        channel: None,
    };
    let _ = app.update(panel_row_pressed(clicked));
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(sheet.as_path())
    );
    assert_eq!(selected_symbols(&app), [r2]);
}
