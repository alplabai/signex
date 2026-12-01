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
use super::{ActiveBarAction, ActiveBarMsg, ActiveBarSize, view_bar};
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
        ActiveBarSize::Small,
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

/// The id wrappers leave the layout alone: a click at the centre the slot
/// maths gives the Wiring button (`drawn_trigger_centres_with`, from the
/// unwrapped items) lands on that button in the bar drawn with ids.
#[test]
fn the_id_wrappers_leave_each_button_where_the_slot_maths_puts_it() {
    use crate::layout_probe::{messages_on_click_at, root_size};
    let tokens = theme_tokens(ThemeId::DEFAULT);
    let last_tool = std::collections::HashMap::new();
    let i18n = signex_i18n::I18n::en_us();
    let bar = || {
        view_bar(
            Tool::Select,
            CornerMode::Ortho90,
            &last_tool,
            &tokens,
            ThemeId::DEFAULT,
            false,
            false,
            &i18n,
            ActiveBarSize::Small,
        )
    };
    let window = iced::Size::new(2000.0, 200.0);
    // The bar laid out alone at the origin is a window exactly its width.
    let size = root_size(bar(), window);
    let (_, x) =
        super::drawn_trigger_centres_with(Tool::Select, size.width, &tokens, ThemeId::DEFAULT)
            .into_iter()
            .find(|(menu, _)| *menu == super::ActiveBarMenu::Wiring)
            .expect("the Wiring button");
    let messages =
        messages_on_click_at(bar(), window, None, iced::Point::new(x, size.height / 2.0));
    assert!(
        matches!(
            messages.as_slice(),
            [ActiveBarMsg::Action(ActiveBarAction::DrawWire)]
        ),
        "{messages:?}"
    );
}

/// A group button is named by the command its default left click runs,
/// where that click has a command id; Net Color, whose left click is the
/// Select tool's, is named by its palette instead. The groups whose click
/// has no command id are listed, so every other group's name is checked.
#[test]
fn each_group_is_named_by_its_default_clicks_command() {
    use super::ActiveBarMenu;
    use signex_widgets::active_bar::ActiveBarItem;
    // Filter's click opens its menu; the power ports have no command id
    // yet (they wait for command arguments).
    const CLICK_HAS_NO_COMMAND: [ActiveBarMenu; 2] = [ActiveBarMenu::Filter, ActiveBarMenu::Power];
    let tokens = theme_tokens(ThemeId::DEFAULT);
    let mut named = 0;
    let mut unnamed = Vec::new();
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
        } else {
            unnamed.push(menu);
        }
    }
    assert_eq!(
        unnamed, CLICK_HAS_NO_COMMAND,
        "groups whose click has no id"
    );
    assert_eq!(
        named,
        GROUP_COMMANDS.len() - 1 - CLICK_HAS_NO_COMMAND.len(),
        "every other group but Net Color names its click"
    );
}
