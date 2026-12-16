use super::*;
use crate::external_tools::ExternalTool;
use crate::menu_bar::model::{ItemState, MenuEntry, menu_bar_model};
use crate::menu_bar::{MenuContext, MenuMessage};

fn logged(needle: &str) -> usize {
    let _ = crate::diagnostics::init_logging();
    crate::diagnostics::recent_entries()
        .iter()
        .filter(|e| e.message.contains(needle))
        .count()
}

fn tools_menu(ctx: &MenuContext) -> Vec<MenuEntry> {
    let model = menu_bar_model(ctx);
    let tools = model
        .menus
        .iter()
        .find(|m| m.title == "Tools")
        .expect("Tools");
    tools.entries.clone()
}

/// The labels and actions of Tools ▸ External Tools, or `None` when the
/// submenu is not drawn.
fn external_rows(ctx: &MenuContext) -> Option<Vec<(String, MenuMessage)>> {
    tools_menu(ctx).into_iter().find_map(|entry| match entry {
        MenuEntry::Submenu(menu) if menu.title == "External Tools" => Some(
            menu.entries
                .into_iter()
                .filter_map(|row| match row {
                    MenuEntry::Item(item) => match item.state {
                        ItemState::Live { action, is_enabled } => {
                            assert!(is_enabled, "{}", item.label);
                            Some((item.label, action))
                        }
                        _ => None,
                    },
                    _ => None,
                })
                .collect(),
        ),
        _ => None,
    })
}

/// With no tool listed, Tools is exactly what it was: no submenu, no
/// separator (the golden menu stays as it is).
#[test]
fn no_tools_draw_no_submenu() {
    let ctx = MenuContext::default();
    assert!(external_rows(&ctx).is_none());
    assert!(matches!(tools_menu(&ctx).last(), Some(MenuEntry::Item(_))));
}

#[test]
fn each_listed_tool_is_a_row_that_runs_it() {
    let ctx = MenuContext {
        external_tools: vec!["Autoroute".into(), "Report".into()],
        ..MenuContext::default()
    };
    let rows = external_rows(&ctx).expect("External Tools is drawn");
    let rows: Vec<(String, Option<usize>)> = rows
        .into_iter()
        .map(|(label, action)| match action {
            MenuMessage::RunExternalTool(index) => (label, Some(index)),
            _ => (label, None),
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("Autoroute".to_string(), Some(0)),
            ("Report".to_string(), Some(1))
        ]
    );
    let entries = tools_menu(&ctx);
    assert!(
        matches!(&entries[entries.len() - 2], MenuEntry::Separator),
        "the submenu ends Tools, below one separator"
    );
}

#[test]
fn the_names_come_from_the_prefs_list_in_order() {
    let (mut app, _boot) = Signex::new();
    app.ui_state.external_tools = vec![
        ExternalTool {
            name: "B".into(),
            command: vec!["b".into()],
        },
        ExternalTool {
            name: "A".into(),
            command: vec!["a".into()],
        },
    ];
    assert_eq!(app.external_tool_names(), ["B", "A"]);
}

/// A tool that needs `{project}` with nothing open is refused in Messages
/// and starts nothing.
#[test]
fn a_tool_whose_placeholder_has_no_value_is_refused() {
    let (mut app, _boot) = Signex::new();
    let name = "ext-tool-3951-needs-project";
    app.ui_state.external_tools = vec![ExternalTool {
        name: name.into(),
        command: vec!["run".into(), "{project}".into()],
    }];
    let before = logged(name);

    let _ = app.update(Message::Menu(MenuMessage::RunExternalTool(0)));

    assert_eq!(logged(&format!("\"{name}\" needs {{project}}")), before + 1);
    assert_eq!(logged(&format!("\"{name}\" started")), 0);
}

/// A stale index (the list changed under a native menu) does nothing.
#[test]
fn a_stale_index_does_nothing() {
    let (mut app, _boot) = Signex::new();
    let _ = app.update(Message::Menu(MenuMessage::RunExternalTool(7)));
}

#[test]
fn how_the_tool_ended_reaches_messages() {
    let (mut app, _boot) = Signex::new();
    let ok = "ext-tool-3951-ok-line";
    let failed = "ext-tool-3951-failed-line";
    let before = (logged(ok), logged(failed));
    let outcome = |code, out: &str, err: &str| ToolOutcome {
        name: "T".into(),
        code,
        stdout: out.into(),
        stderr: err.into(),
    };

    let _ = app.update(Message::File(FileMsg::ExternalToolFinished(Ok(outcome(
        Some(0),
        ok,
        "",
    )))));
    let _ = app.update(Message::File(FileMsg::ExternalToolFinished(Ok(outcome(
        Some(1),
        "",
        failed,
    )))));
    let _ = app.update(Message::File(FileMsg::ExternalToolFinished(Err(
        "ext-tool-3951-could-not-start".into(),
    ))));

    assert_eq!((logged(ok), logged(failed)), (before.0 + 1, before.1 + 1));
    assert_eq!(logged("ext-tool-3951-could-not-start"), 1);
}
