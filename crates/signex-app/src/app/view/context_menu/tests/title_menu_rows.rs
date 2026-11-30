//! Caner 2026-11-30, mockup rows 154 and 158: the title-bar ⋯ menu of
//! Compiled Design and Unions. Its rows, how they grey, and that each live
//! row sends its own pick.

use signex_widgets::active_bar_dropdown::{DropdownEntry, DropdownItem};

use super::TID;
use crate::app::Message;
use crate::app::view::context_menu::dock_tab::{TitleMenuFacts, title_menu_entries};
use crate::dock::{DockMessage, PanelTitleRow};
use crate::panels::PanelKind;

const SEP: &str = "---";

fn rows(kind: PanelKind, facts: &TitleMenuFacts) -> Vec<DropdownEntry<Message>> {
    title_menu_entries(signex_i18n::I18n::en_us_ref(), TID, kind, facts)
}

fn layout(rows: &[DropdownEntry<Message>]) -> Vec<String> {
    rows.iter()
        .filter_map(|row| match row {
            DropdownEntry::Item(item) => Some(item.label.clone()),
            DropdownEntry::Separator => Some(SEP.to_string()),
            _ => None,
        })
        .collect()
}

fn items(rows: &[DropdownEntry<Message>]) -> Vec<&DropdownItem<Message>> {
    rows.iter()
        .filter_map(|row| match row {
            DropdownEntry::Item(item) => Some(item),
            _ => None,
        })
        .collect()
}

fn live() -> TitleMenuFacts {
    TitleMenuFacts {
        command_live: true,
        can_fold: true,
        hint: String::new(),
    }
}

/// The command row reads the catalog's menu text, then Expand All and
/// Collapse All after a separator.
#[test]
fn each_menu_lists_its_command_then_expand_and_collapse_all() {
    assert_eq!(
        layout(&rows(PanelKind::CompiledDesign, &live())),
        ["Compile Project", SEP, "Expand All", "Collapse All"]
    );
    assert_eq!(
        layout(&rows(PanelKind::Unions, &live())),
        ["Create Union…", SEP, "Expand All", "Collapse All"]
    );
    assert!(rows(PanelKind::Projects, &live()).is_empty());
}

/// Every live row sends its own pick, in order.
#[test]
fn each_live_row_sends_its_pick() {
    for (kind, command) in [
        (PanelKind::CompiledDesign, PanelTitleRow::CompileProject),
        (PanelKind::Unions, PanelTitleRow::CreateUnion),
    ] {
        let rows = rows(kind, &live());
        let picks: Vec<Option<PanelTitleRow>> = items(&rows)
            .iter()
            .map(|item| match &item.on_press {
                Some(Message::Dock(DockMessage::TitleMenuRowPicked(row))) => Some(*row),
                _ => None,
            })
            .collect();
        assert_eq!(
            picks,
            [
                Some(command),
                Some(PanelTitleRow::ExpandAll),
                Some(PanelTitleRow::CollapseAll),
            ],
            "{kind:?}"
        );
    }
}

/// With nothing to run or fold, every row is greyed and sends nothing.
#[test]
fn a_row_with_nothing_to_do_is_greyed() {
    for kind in [PanelKind::CompiledDesign, PanelKind::Unions] {
        let rows = rows(kind, &TitleMenuFacts::default());
        for item in items(&rows) {
            assert!(
                item.disabled && item.on_press.is_none(),
                "{:?} is greyed",
                item.label
            );
        }
    }
}

/// Unions: Create Union… follows the +, and the fold rows need sheet groups.
#[test]
fn the_unions_facts_follow_the_plus_and_the_groups() {
    let (mut app, _boot) = crate::app::Signex::new();
    let unions = &mut app.document_view.panel_ctx.unions;
    unions.has_sheet = true;
    unions.can_create = false;
    let facts = app.title_menu_facts(PanelKind::Unions, None);
    assert!(!facts.command_live && !facts.can_fold);
    app.document_view.panel_ctx.unions.groups = vec![crate::app::unions::UnionGroup {
        sheet: "/p/a.snxsch".into(),
        title: Some("a.snxsch".into()),
        rows: Vec::new(),
        folded: false,
    }];
    assert!(app.title_menu_facts(PanelKind::Unions, None).can_fold);
}

/// Compiled Design: the fold rows need a compile on screen.
#[test]
fn the_compiled_design_fold_rows_need_a_compile() {
    use crate::panels::compiled_design::CompiledStatus;
    let (mut app, _boot) = crate::app::Signex::new();
    let facts = app.title_menu_facts(PanelKind::CompiledDesign, None);
    assert!(!facts.command_live, "no project is open");
    assert!(!facts.can_fold);
    app.document_view.panel_ctx.compiled_design.panel.status = CompiledStatus::Ready;
    let facts = app.title_menu_facts(PanelKind::CompiledDesign, None);
    assert!(facts.can_fold);
}
