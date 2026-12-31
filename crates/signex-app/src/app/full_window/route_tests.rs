//! Every edit route under a full-window surface (#3175): a menu row, a
//! palette row, a command from a detached panel, a detached ERC dialog or a
//! Component Preview, an agent request that names no document and a Command
//! Log Replay refuse to edit the hidden document, and say why. Reads stay
//! live, and so do an undocked document window and the ERC dialog's Undo.
//! Keys typed in the main window are `key_tests`.

use signex_i18n::{RenderTranslatable, Translatable, ids};

use super::key_tests::{app_with_selected_symbol, symbol_count};
use super::tests::{FOCUS, surface};
use crate::app::command::enablement;
use crate::app::command::{
    CommandArgs, CommandContext, CommandGate, CommandOutcome, Ran, disabled_reason, is_enabled,
    steps_the_erc_rule_history,
};
use crate::app::command_palette::{CommandAction, build_catalog};
use crate::app::state::command_registry::CommandRegistryBuilder;
use crate::app::state::{ModalId, WindowKind};
use crate::app::{Message, Signex, Tool};
use crate::command::catalog::{CommandFlags, CommandMetadata, InstalledCatalog, built_in_rows};
use crate::extension::points::FullWindowSurfaceKind;
use crate::keymap::AppCommandId;
use crate::menu_bar::model::{ItemState, Menu, MenuEntry, menu_bar_model};
use crate::menu_bar::{MenuContext, MenuMessage};
use crate::panels::command_log::{CommandLogMsg, LogOutcome};

/// The refusal, in en-US.
const HIDDEN: &str = "A full-window view hides the documents; leave it to edit them.";

fn id(command: &str) -> AppCommandId {
    AppCommandId::new(command).expect("a catalog id")
}

/// By the built-in rows.
fn edits_documents(command: &AppCommandId) -> bool {
    enablement::edits_documents(built_in_rows(), command)
}

fn enter(app: &mut Signex) {
    let kind = surface(app, FOCUS);
    let _ = app.update(kind.enter_message());
}

fn leave(app: &mut Signex) {
    let _ = app.update(FullWindowSurfaceKind::leave_message());
}

/// Every live-kind row of the main window's bar: its message and whether it
/// is enabled.
fn menu_rows(app: &Signex) -> Vec<(MenuMessage, bool)> {
    rows_of(&MenuContext {
        commands: app.command_context(app.ui_state.main_window_id),
        installed: Some(app.commands.catalog()),
        ..MenuContext::default()
    })
}

fn rows_of(ctx: &MenuContext<'_>) -> Vec<(MenuMessage, bool)> {
    fn walk(menu: &Menu, out: &mut Vec<(MenuMessage, bool)>) {
        for entry in &menu.entries {
            match entry {
                MenuEntry::Item(item) => {
                    if let ItemState::Live { action, is_enabled } = &item.state {
                        out.push((action.clone(), *is_enabled));
                    }
                }
                MenuEntry::Submenu(sub) => walk(sub, out),
                MenuEntry::Separator => {}
            }
        }
    }
    let mut out = Vec::new();
    for menu in &menu_bar_model(ctx).menus {
        walk(menu, &mut out);
    }
    out
}

/// Whether the bar has a row running `command` that is enabled.
fn command_row_live(rows: &[(MenuMessage, bool)], command: &str) -> bool {
    rows.iter()
        .any(|(row, live)| *live && matches!(row, MenuMessage::Command(c) if c.as_str() == command))
}

/// Whether the bar has a row running `command` at all.
fn has_command_row(rows: &[(MenuMessage, bool)], command: &str) -> bool {
    rows.iter()
        .any(|(row, _)| matches!(row, MenuMessage::Command(c) if c.as_str() == command))
}

/// The Messages lines logged after entry `since`.
fn said_since(since: u64) -> Vec<String> {
    crate::diagnostics::recent_entries()
        .into_iter()
        .filter(|entry| entry.id > since)
        .map(|entry| entry.message)
        .collect()
}

fn refusal_text(outcome: &CommandOutcome) -> Option<String> {
    match outcome {
        CommandOutcome::Disabled { reason } => Some(reason.render_en_us()),
        _ => None,
    }
}

/// Whether the palette offers `command`.
fn palette_offers(app: &Signex, command: &str) -> bool {
    build_catalog(app)
        .iter()
        .any(|entry| matches!(&entry.action, CommandAction::Command(c) if c.as_str() == command))
}

#[test]
fn no_menu_row_that_edits_a_document_is_live_under_a_surface() {
    let mut app = app_with_selected_symbol();
    assert!(command_row_live(&menu_rows(&app), "delete_selection"));

    enter(&mut app);
    let rows = menu_rows(&app);
    for (row, live) in &rows {
        if !live {
            continue;
        }
        match row {
            MenuMessage::Command(command) => {
                assert!(!edits_documents(command), "{command:?} is live");
            }
            other => assert!(!other.edits_the_active_document(), "{other:?} is live"),
        }
    }
    assert!(has_command_row(&rows, "delete_selection"));
    assert!(!command_row_live(&rows, "delete_selection"));
    // A read stays live.
    assert!(command_row_live(&rows, "copy"));

    leave(&mut app);
    assert!(command_row_live(&menu_rows(&app), "delete_selection"));
}

#[test]
fn a_menu_row_command_does_not_edit_the_hidden_sheet_and_says_why() {
    let _ = crate::diagnostics::init_logging();
    let mut app = app_with_selected_symbol();
    enter(&mut app);

    let since = crate::diagnostics::newest_entry_id().unwrap_or(0);
    let _ = app.run_menu_command(&id("delete_selection"), None);
    assert_eq!(symbol_count(&app), 1, "the hidden sheet is unchanged");
    let line = format!("Menu: delete_selection did nothing: {HIDDEN}");
    let said = said_since(since);
    assert!(said.contains(&line), "{said:?}");

    leave(&mut app);
    let _ = app.run_menu_command(&id("delete_selection"), None);
    assert_eq!(symbol_count(&app), 0);
}

#[test]
fn a_menu_row_with_no_command_is_greyed_and_refused_under_a_surface() {
    fn place_text(rows: &[(MenuMessage, bool)]) -> Option<bool> {
        rows.iter()
            .find(|(row, _)| matches!(row, MenuMessage::PlaceText))
            .map(|(_, live)| *live)
    }
    let _ = crate::diagnostics::init_logging();
    let mut app = app_with_selected_symbol();
    assert_eq!(place_text(&menu_rows(&app)), Some(true));
    let before = app.interaction_state.current_tool;
    assert_ne!(before, Tool::Text);

    enter(&mut app);
    assert_eq!(place_text(&menu_rows(&app)), Some(false));
    let since = crate::diagnostics::newest_entry_id().unwrap_or(0);
    let _ = app.update(Message::Menu(MenuMessage::PlaceText));
    assert_eq!(app.interaction_state.current_tool, before, "no tool armed");
    let said = said_since(since);
    assert!(said.contains(&HIDDEN.to_string()), "{said:?}");

    leave(&mut app);
    let _ = app.update(Message::Menu(MenuMessage::PlaceText));
    assert_eq!(app.interaction_state.current_tool, Tool::Text);
}

#[test]
fn the_palette_offers_no_document_edit_under_a_surface() {
    let mut app = app_with_selected_symbol();
    let _ = app.dispatch_command(&id("delete_selection"), CommandArgs::none(), None);
    assert_eq!(symbol_count(&app), 0);
    assert!(palette_offers(&app, "undo"), "Undo is a global command");

    enter(&mut app);
    for entry in build_catalog(&app) {
        if let CommandAction::Command(command) = &entry.action {
            assert!(!edits_documents(command), "the palette offers {command:?}");
        }
    }
    let (outcome, _task) = app.dispatch_command_reporting(&id("undo"), CommandArgs::none(), None);
    assert_eq!(refusal_text(&outcome).as_deref(), Some(HIDDEN));
    assert_eq!(symbol_count(&app), 0, "the hidden sheet is unchanged");

    leave(&mut app);
    assert!(palette_offers(&app, "undo"));
}

#[test]
fn a_command_from_a_detached_panel_does_not_edit_the_hidden_sheet() {
    let mut app = app_with_selected_symbol();
    let panel = iced::window::Id::unique();
    app.ui_state.windows.insert(
        panel,
        WindowKind::DetachedPanel(crate::panels::PanelKind::Properties),
    );
    enter(&mut app);
    assert!(app.surface_hides_documents_of_commands_from(Some(panel)));

    let (outcome, _task) =
        app.dispatch_command_reporting(&id("delete_selection"), CommandArgs::none(), Some(panel));
    assert_eq!(refusal_text(&outcome).as_deref(), Some(HIDDEN));
    assert_eq!(symbol_count(&app), 1, "the hidden sheet is unchanged");
}

#[test]
fn an_undocked_document_window_stays_live_under_a_surface() {
    let mut app = app_with_selected_symbol();
    let window = iced::window::Id::unique();
    app.ui_state.windows.insert(
        window,
        WindowKind::UndockedTab {
            path: std::path::PathBuf::from("hidden.snxsch"),
            title: "hidden".to_string(),
        },
    );
    enter(&mut app);
    assert!(!app.surface_hides_documents_of_commands_from(Some(window)));
    assert!(app.surface_hides_documents_of_commands_from(None));
    assert!(app.command_context(None).documents_hidden);
}

/// What `run_operands` reads before it runs an agent request that names no
/// document, so acts on the active (hidden) tab.
#[test]
fn the_gate_of_an_active_tab_request_refuses_an_edit_under_a_surface() {
    let mut app = app_with_selected_symbol();
    let delete = id("delete_selection");
    let reason =
        |app: &Signex| disabled_reason(app.commands.catalog(), &delete, &app.command_context(None));
    assert_eq!(reason(&app), None);
    enter(&mut app);
    assert_eq!(
        reason(&app).map(|r| Translatable::new(r).render_en_us()),
        Some(HIDDEN.to_string())
    );
    leave(&mut app);
    assert_eq!(reason(&app), None);
}

/// The gate reads the registry the app holds: an edit only its own rows name
/// is refused, and one it has no row for is not taken for an edit.
#[test]
fn an_edit_installed_only_at_construction_is_refused_under_a_surface() {
    static ROW: CommandMetadata = CommandMetadata {
        id: "edit_from_outside",
        flags: CommandFlags::MUTATES,
        ..CommandMetadata::DEFAULT
    };
    let mut app = app_with_selected_symbol();
    enter(&mut app);
    let edit = id(ROW.id);
    assert_eq!(app.surface_refusal(&edit, None), None);
    let catalog = InstalledCatalog::new([&ROW]).expect("one row");
    app.commands = CommandRegistryBuilder::new(catalog)
        .build()
        .expect("no route");
    assert_eq!(
        app.surface_refusal(&edit, None),
        Some(CommandOutcome::Disabled {
            reason: ids::COMMAND_NEEDS_DOCUMENTS_SHOWN.into(),
        })
    );
    // The agent's window-layout runner asks the same gate.
    let (layout, _task) = app.run_agent_window_layout(&edit, &CommandArgs::none());
    assert_eq!(refusal_text(&layout).as_deref(), Some(HIDDEN));
    let gate = disabled_reason(app.commands.catalog(), &edit, &app.command_context(None));
    assert_eq!(gate, Some(ids::COMMAND_NEEDS_DOCUMENTS_SHOWN));
}

/// What greys a row reads that registry too (ADR-0006, "The registry is open
/// at construction").
#[test]
fn an_edit_installed_only_at_construction_is_greyed_under_a_surface() {
    static ROW: CommandMetadata = CommandMetadata {
        id: "edit_from_outside",
        flags: CommandFlags::MUTATES,
        ..CommandMetadata::DEFAULT
    };
    let mut app = app_with_selected_symbol();
    let catalog = InstalledCatalog::new([&ROW]).expect("one row");
    app.commands = CommandRegistryBuilder::new(catalog)
        .build()
        .expect("no route");
    let edit = id(ROW.id);
    let live = |app: &Signex| CommandGate::of(app, &app.command_context(None)).allows(&edit);
    assert!(live(&app), "no surface hides the sheet");
    enter(&mut app);
    assert!(!live(&app));
    assert!(
        is_enabled(&edit, &app.command_context(None)),
        "the built-in table does not know the edit"
    );
    leave(&mut app);
    assert!(live(&app));
}

/// The menus and the palette take the rows from the app: with an installed row
/// that does not call Undo an edit it is offered, and with the app's own one it
/// is not.
#[test]
fn the_menus_and_the_palette_judge_a_row_by_the_installed_catalog() {
    static NO_EDIT: CommandMetadata = CommandMetadata {
        id: "undo",
        ..CommandMetadata::DEFAULT
    };
    let mut app = app_with_selected_symbol();
    let _ = app.dispatch_command(&id("delete_selection"), CommandArgs::none(), None);
    enter(&mut app);
    assert!(!command_row_live(&menu_rows(&app), "undo"));
    assert!(!palette_offers(&app, "undo"));

    let catalog = InstalledCatalog::new([&NO_EDIT]).expect("one row");
    app.commands = CommandRegistryBuilder::new(catalog)
        .build()
        .expect("no route");
    assert!(command_row_live(&menu_rows(&app), "undo"));
    assert!(palette_offers(&app, "undo"));
}

/// A menu context made with no app has no rows to ask, so under a surface it
/// offers nothing rather than an edit of the hidden document.
#[test]
fn a_menu_context_without_a_catalog_offers_no_command_of_a_hidden_document() {
    let ctx = |documents_hidden| MenuContext {
        commands: CommandContext {
            has_schematic: true,
            has_selection: true,
            documents_hidden,
            ..CommandContext::default()
        },
        ..MenuContext::default()
    };
    assert!(command_row_live(&rows_of(&ctx(false)), "delete_selection"));
    let hidden = rows_of(&ctx(true));
    assert!(!command_row_live(&hidden, "delete_selection"));
    assert!(!command_row_live(&hidden, "copy"));
}

/// The operand route asks the same gate by the installed row: under a surface
/// the handler of such an edit is not reached.
#[test]
fn an_installed_edit_run_by_its_operands_is_refused_under_a_surface() {
    static ROW: CommandMetadata = CommandMetadata {
        id: "edit_from_outside",
        flags: CommandFlags::MUTATES,
        ..CommandMetadata::DEFAULT
    };
    fn runs(_: &mut Signex, _: &CommandArgs) -> Ran {
        (CommandOutcome::Ran, iced::Task::none())
    }
    let mut app = app_with_selected_symbol();
    let catalog = InstalledCatalog::new([&ROW]).expect("one row");
    app.commands = CommandRegistryBuilder::new(catalog)
        .handlers([(ROW.id, runs as fn(&mut Signex, &CommandArgs) -> Ran)])
        .build()
        .expect("one id");
    let run = |app: &mut Signex| app.run_operands(&id(ROW.id), &CommandArgs::none()).0;
    assert_eq!(run(&mut app), CommandOutcome::Ran);
    enter(&mut app);
    assert_eq!(
        run(&mut app),
        CommandOutcome::Disabled {
            reason: ids::COMMAND_NEEDS_DOCUMENTS_SHOWN.into(),
        }
    );
}

/// Over the whole catalog: hiding the documents turns off exactly the
/// commands that edit one, with the surface's reason, and nothing else.
#[test]
fn hiding_the_documents_turns_off_exactly_the_document_edits() {
    let shown = CommandContext {
        has_schematic: true,
        document_is_schematic: true,
        has_selection: true,
        can_undo: true,
        can_redo: true,
        has_document: true,
        has_sheets: true,
        ..CommandContext::default()
    };
    let hidden = CommandContext {
        documents_hidden: true,
        ..shown
    };
    let mut edits = 0;
    for name in crate::command::catalog::all_command_ids() {
        let command = id(name);
        if edits_documents(&command) {
            edits += 1;
            assert!(!is_enabled(&command, &hidden), "{name}");
            let reason = disabled_reason(built_in_rows(), &command, &hidden)
                .map(|r| Translatable::new(r).render_en_us());
            assert_eq!(reason.as_deref(), Some(HIDDEN), "{name}");
        } else {
            assert_eq!(
                is_enabled(&command, &hidden),
                is_enabled(&command, &shown),
                "{name}"
            );
        }
    }
    assert!(edits > 100, "only {edits} document edits in the catalog");
    assert!(is_enabled(&id("copy"), &hidden));
}

/// A detached ERC dialog, the dialog open.
fn detached_erc_dialog(app: &mut Signex) -> iced::window::Id {
    let window = iced::window::Id::unique();
    app.ui_state
        .windows
        .insert(window, WindowKind::DetachedModal(ModalId::ErcDialog));
    app.ui_state.erc_dialog_open = true;
    window
}

/// Delete and Paste resolve in the ERC dialog and reach the main window's
/// active tab; only its Undo / Redo step the rule history (review finding).
#[test]
fn an_edit_from_a_detached_erc_dialog_does_not_reach_the_hidden_sheet() {
    let mut app = app_with_selected_symbol();
    let erc = detached_erc_dialog(&mut app);
    enter(&mut app);

    for command in ["delete_selection", "paste"] {
        let (outcome, _task) =
            app.dispatch_command_reporting(&id(command), CommandArgs::none(), Some(erc));
        assert_eq!(refusal_text(&outcome).as_deref(), Some(HIDDEN), "{command}");
    }
    assert_eq!(symbol_count(&app), 1, "the hidden sheet is unchanged");

    app.ui_state.command_palette.window = Some(erc);
    for entry in build_catalog(&app) {
        if let CommandAction::Command(command) = &entry.action {
            assert!(
                !edits_documents(command) || steps_the_erc_rule_history(command),
                "the ERC dialog's palette offers {command:?}"
            );
        }
    }
}

#[test]
fn undo_in_a_detached_erc_dialog_is_not_refused_and_leaves_the_sheet() {
    let mut app = app_with_selected_symbol();
    let _ = app.dispatch_command(&id("delete_selection"), CommandArgs::none(), None);
    assert_eq!(symbol_count(&app), 0);
    let erc = detached_erc_dialog(&mut app);
    enter(&mut app);
    assert!(!app.surface_hides_documents_of_commands_from(Some(erc)));

    let (outcome, _task) =
        app.dispatch_command_reporting(&id("undo"), CommandArgs::none(), Some(erc));
    assert_ne!(refusal_text(&outcome).as_deref(), Some(HIDDEN));
    assert_eq!(symbol_count(&app), 0, "the hidden sheet is not stepped");
}

#[test]
fn a_command_from_a_component_preview_does_not_edit_the_hidden_sheet() {
    let mut app = app_with_selected_symbol();
    let preview = iced::window::Id::unique();
    app.ui_state.windows.insert(
        preview,
        WindowKind::ComponentEditor {
            library_path: std::path::PathBuf::from("parts.snxlib"),
            table: "Resistors".to_string(),
            row_id: signex_library::RowId::new(),
        },
    );
    enter(&mut app);
    assert!(app.surface_hides_documents_of_commands_from(Some(preview)));

    let (outcome, _task) =
        app.dispatch_command_reporting(&id("delete_selection"), CommandArgs::none(), Some(preview));
    assert_eq!(refusal_text(&outcome).as_deref(), Some(HIDDEN));
    assert_eq!(symbol_count(&app), 1, "the hidden sheet is unchanged");
}

/// `run_operands` itself, as an agent request reaches it: one that names no
/// document and one that picks its own project (review finding).
#[test]
fn an_agent_request_that_names_no_document_is_refused_under_a_surface() {
    let mut app = app_with_selected_symbol();
    enter(&mut app);
    for command in ["annotate_schematic_quietly", "update_pcb_from_schematic"] {
        let (outcome, _task) = app.run_operands(&id(command), &CommandArgs::none());
        assert_eq!(refusal_text(&outcome).as_deref(), Some(HIDDEN), "{command}");
    }
    assert_eq!(symbol_count(&app), 1, "the hidden sheet is unchanged");

    leave(&mut app);
    for command in ["annotate_schematic_quietly", "update_pcb_from_schematic"] {
        let (outcome, _task) = app.run_operands(&id(command), &CommandArgs::none());
        assert_ne!(refusal_text(&outcome).as_deref(), Some(HIDDEN), "{command}");
    }
}

/// Replay from a Command Log panel still on screen (detached) under a
/// surface (review finding): refused, and the row replays once it is left.
#[test]
fn a_command_log_replay_does_not_edit_the_hidden_sheet() {
    let mut app = app_with_selected_symbol();
    let _ = app.dispatch_command_reporting(&id("delete_selection"), CommandArgs::none(), None);
    assert_eq!(symbol_count(&app), 0);
    let newest = |app: &Signex| {
        let log = &app.ui_state.command_log.log;
        log.rows().next_back().expect("a row").clone()
    };
    let seq = newest(&app).seq;
    let engine = app.document_state.active_engine_mut().expect("engine");
    engine.undo().expect("an undo step");
    assert_eq!(symbol_count(&app), 1);

    enter(&mut app);
    let _ = app.handle_command_log_message(CommandLogMsg::ReplayRequested(seq));
    assert_eq!(symbol_count(&app), 1, "the hidden sheet is unchanged");
    let refused = newest(&app);
    assert!(refused.seq > seq);
    assert_eq!(refused.outcome, LogOutcome::Failed(HIDDEN.to_string()));

    leave(&mut app);
    let _ = app.handle_command_log_message(CommandLogMsg::ReplayRequested(seq));
    assert_eq!(
        symbol_count(&app),
        0,
        "the row replays once the surface is left"
    );
}

/// A detached Properties that follows an undocked window's pause runs only
/// `placement_properties` in that window (`command_window`), which edits no
/// document, so the gate never refuses it there (review finding).
#[test]
fn the_only_command_a_detached_properties_hands_on_edits_no_document() {
    assert!(!edits_documents(&id("placement_properties")));
}
