//! Caner 2026-11-30, mockup rows 154 and 158: the title-bar ⋯ menu opens at
//! the cursor in the dock menu slot, a pick closes it and runs its row, and
//! the Unions fold rows fold every sheet group.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::app::unions::UnionGroup;
use crate::app::{Message, Signex};
use crate::dock::{DockMenuRows, DockMessage, DockTabMenu, PanelPosition, PanelTitleRow};
use crate::panels::PanelKind;

fn app() -> Signex {
    let (mut app, _boot) = Signex::new();
    app.interaction_state.last_mouse_pos = (300.0, 40.0);
    app
}

fn open(app: &mut Signex, kind: PanelKind) {
    let _ = app.update(Message::Dock(DockMessage::TitleMenuRequested(kind)));
}

fn pick(app: &mut Signex, row: PanelTitleRow) {
    let _ = app.update(Message::Dock(DockMessage::TitleMenuRowPicked(row)));
}

fn group(sheet: &str) -> UnionGroup {
    UnionGroup {
        sheet: PathBuf::from(sheet),
        title: Some(sheet.to_string()),
        rows: Vec::new(),
        folded: false,
    }
}

/// The ⋯ opens its panel's menu at the cursor, in place of an open dock tab
/// menu; a pick closes it.
#[test]
fn the_menu_opens_at_the_cursor_and_a_pick_closes_it() {
    let mut app = app();
    app.document_view.dock.tab_menu = Some(DockTabMenu {
        kind: PanelKind::Projects,
        x: 0.0,
        y: 0.0,
        rows: DockMenuRows::Tab(PanelPosition::Left),
        window: None,
    });
    open(&mut app, PanelKind::CompiledDesign);
    assert_eq!(
        app.document_view.dock.tab_menu,
        Some(DockTabMenu {
            kind: PanelKind::CompiledDesign,
            x: 300.0,
            y: 40.0,
            rows: DockMenuRows::Title,
            window: None,
        })
    );
    pick(&mut app, PanelTitleRow::CollapseAll);
    assert!(app.document_view.dock.tab_menu.is_none());
}

/// A pick with no ⋯ menu open, or with a tab menu open, runs nothing.
#[test]
fn a_pick_runs_only_from_an_open_title_menu() {
    let mut app = app();
    app.document_view.panel_ctx.unions.groups = vec![group("/p/a.snxsch"), group("/p/b.snxsch")];
    pick(&mut app, PanelTitleRow::CollapseAll);
    assert!(app.ui_state.unions.folded.is_empty());
    app.document_view.dock.tab_menu = Some(DockTabMenu {
        kind: PanelKind::Unions,
        x: 0.0,
        y: 0.0,
        rows: DockMenuRows::Tab(PanelPosition::Right),
        window: None,
    });
    pick(&mut app, PanelTitleRow::CollapseAll);
    assert!(app.ui_state.unions.folded.is_empty());
}

/// Unions: Collapse All folds every titled sheet group the panel lists, and
/// Expand All unfolds them.
#[test]
fn unions_collapse_all_folds_every_sheet_group_and_expand_all_unfolds_them() {
    let mut app = app();
    let (a, b) = ("/p/a.snxsch", "/p/b.snxsch");
    open(&mut app, PanelKind::Unions);
    app.document_view.panel_ctx.unions.groups = vec![group(a), group(b)];
    pick(&mut app, PanelTitleRow::CollapseAll);
    let both: BTreeSet<PathBuf> = [a, b].into_iter().map(PathBuf::from).collect();
    assert_eq!(app.ui_state.unions.folded, both);
    open(&mut app, PanelKind::Unions);
    pick(&mut app, PanelTitleRow::ExpandAll);
    assert!(app.ui_state.unions.folded.is_empty());
}

/// Unions: a group's chevron folds that group alone, and a second press
/// unfolds it.
#[test]
fn a_group_chevron_folds_its_sheet_alone() {
    use crate::app::unions::UnionsMsg;
    let mut app = app();
    let toggle = |app: &mut Signex| {
        let msg = UnionsMsg::GroupToggled(PathBuf::from("/p/b.snxsch"));
        let _ = app.update(Message::Dock(DockMessage::Panel(
            crate::panels::PanelMsg::Unions(msg),
        )));
    };
    toggle(&mut app);
    let folded: Vec<&PathBuf> = app.ui_state.unions.folded.iter().collect();
    assert_eq!(folded, [&PathBuf::from("/p/b.snxsch")]);
    toggle(&mut app);
    assert!(app.ui_state.unions.folded.is_empty());
}
