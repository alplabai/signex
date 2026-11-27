//! The toolbar pilot of stable widget ids (#2426): the schematic Active Bar
//! drawn in an `iced_test::Simulator`, a button found by its id and clicked.
//!
//! Debug builds only: the headless renderer tests are gated the same way
//! (`docs/architecture/schematic-render-bench.md`).

use std::collections::HashSet;

use iced::Rectangle;
use iced::advanced::widget::{Id, Operation};
use iced_test::Simulator;
use signex_types::corner::CornerMode;
use signex_types::theme::{ThemeId, theme_tokens};

use super::bar::{GROUP_COMMANDS, test_items};
use super::{ActiveBarAction, ActiveBarMsg, view_bar};
use crate::app::{Message, Signex, TabInfo, TabKind, Tool};
use crate::keymap::AppCommandId;
use crate::widget_ids::{ChromeSurface, command_widget_id};

fn id_of(command: &str) -> Id {
    let command = AppCommandId::new(command).expect("a catalog command id");
    command_widget_id(ChromeSurface::ActiveBar, &command)
}

/// Every container id in a widget tree, in tree order.
struct ContainerIds(Vec<Id>);

impl Operation for ContainerIds {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, _bounds: Rectangle, _viewport: &Rectangle) {
        self.0.extend(id.cloned());
    }
}

/// An app showing an empty sheet, the Select tool armed.
fn app_with_sheet() -> Signex {
    let path = std::path::PathBuf::from("/w/toolbar.snxsch");
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let sheet = signex_types::schematic::SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    app.document_state.engines.insert(
        path.clone(),
        signex_engine::Engine::new(sheet).expect("engine"),
    );
    app.document_state.tabs.push(TabInfo {
        title: "toolbar".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_state.active_path = Some(path);
    app
}

/// The drawn bar's ids are the bar's command ids, one per group button,
/// none twice; a click on the Wiring button, found by its id, arms Wire.
#[test]
fn a_bar_button_found_by_its_id_arms_its_tool() {
    let tokens = theme_tokens(ThemeId::DEFAULT);
    let last_tool = std::collections::HashMap::new();
    let i18n = signex_i18n::I18n::en_us();
    let bar = view_bar(
        Tool::Select,
        CornerMode::Ortho90,
        &last_tool,
        &tokens,
        ThemeId::DEFAULT,
        false,
        false,
        &i18n,
    );
    let mut ui: Simulator<'_, ActiveBarMsg> = Simulator::new(bar);

    let mut drawn = ContainerIds(Vec::new());
    ui.operate(&mut drawn);
    let unique: HashSet<Id> = drawn.0.iter().cloned().collect();
    assert_eq!(unique.len(), drawn.0.len(), "an id is used twice");
    let expected: HashSet<Id> = GROUP_COMMANDS.iter().map(|(_, c)| id_of(c)).collect();
    assert_eq!(unique, expected);

    ui.click(id_of("draw_wire"))
        .expect("the Wiring button is found and clicked");
    let messages: Vec<ActiveBarMsg> = ui.into_messages().collect();
    assert!(
        matches!(
            messages.as_slice(),
            [ActiveBarMsg::Action(ActiveBarAction::DrawWire)]
        ),
        "{messages:?}"
    );

    let mut app = app_with_sheet();
    for message in messages {
        let _ = app.update(Message::ActiveBar(message));
    }
    assert_eq!(app.interaction_state.current_tool, Tool::Wire);
}

/// A group button is named by the command its default left click runs,
/// where that click has a command id; Net Color, whose left click is the
/// Select tool's, is named by its palette instead.
#[test]
fn each_group_is_named_by_its_default_clicks_command() {
    use signex_widgets::active_bar::ActiveBarItem;
    let tokens = theme_tokens(ThemeId::DEFAULT);
    let mut named = 0;
    for item in test_items(Tool::Select, &tokens, ThemeId::DEFAULT) {
        let ActiveBarItem::Button(button) = item else {
            continue;
        };
        let Some(ActiveBarMsg::ToggleMenu(menu)) = button.on_right_press else {
            panic!("a group button opens its menu");
        };
        let (_, command) = GROUP_COMMANDS
            .iter()
            .find(|(group, _)| *group == menu)
            .unwrap_or_else(|| panic!("{menu:?} has no command"));
        AppCommandId::new(*command).expect("a catalog command id");
        if menu == super::ActiveBarMenu::NetColor {
            continue;
        }
        if let Some(ActiveBarMsg::Action(action)) = &button.on_press
            && let Some(id) = crate::app::command::active_bar::id_for_action(action)
        {
            assert_eq!(id, *command, "{menu:?}");
            named += 1;
        }
    }
    assert!(named >= 9, "most groups name their click: {named}");
}
