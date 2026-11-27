# Stable widget ids

A test or an agent finds a piece of the app chrome by a stable name, not by
its position on the screen: "find the Wire button on the Active Bar and click
it". The name is an iced `widget::Id` on the widget, and iced's selectors
(`iced_test::selector`, `Simulator::find` / `click`) look it up through the
widget tree (#2426).

## The naming rule

| Widget | Id | Example |
|---|---|---|
| A button that runs a catalog command | `<surface>.<command id>` | `active_bar.draw_wire` |
| A panel | `<surface>.<panel id>` | (with the rollout) |

- `<surface>` is the piece of chrome the widget sits on, in `snake_case`
  (`active_bar`). The surfaces are the variants of
  `widget_ids::ChromeSurface`; a surface joins it when its widgets get ids.
- `<command id>` is the button's catalog `AppCommandId`, as listed in
  `scripts/catalog-ids.txt` and [COMMANDS.md](COMMANDS.md). Command ids are
  public API and never renamed, so a widget id built from one stays stable.
- One helper builds every command button id: `widget_ids::command_widget_id(
  surface, &command)` in `crates/signex-app/src/widget_ids.rs`. Panel ids get
  a sibling helper there with the rollout. Never write an id as a string
  literal at the widget.
- A widget that takes no id is wrapped in a shrink `container` that carries
  it; the wrapper does not change the layout (pinned for the Active Bar by
  `the_id_wrappers_leave_each_button_where_the_slot_maths_puts_it`).
- Two widgets of one surface never share an id.

## The Active Bar

The schematic Active Bar is the first surface (the toolbar pilot). Each group
button carries the id of its group's command: the command of the group's
default left click, since a group button's click follows the last tool used
in the group and an id must not. The Net Color button, whose left click is
the Select tool's, is named by its palette.

| Group | Id |
|---|---|
| Filter | `active_bar.open_selection_filter` |
| Move | `active_bar.move_object` |
| Select | `active_bar.tool_select` |
| Align | `active_bar.align_to_grid` |
| Wiring | `active_bar.draw_wire` |
| Power | `active_bar.place_power_symbol` |
| Harness | `active_bar.place_signal_harness` |
| Sheet Symbol | `active_bar.place_sheet_symbol` |
| Port | `active_bar.place_port` |
| Directives | `active_bar.place_no_erc` |
| Text | `active_bar.place_text_string` |
| Drawing | `active_bar.draw_line` |
| Net Color | `active_bar.open_net_color_palette` |

The table is `GROUP_COMMANDS` in `crates/signex-app/src/active_bar/bar.rs`.
`active_bar::toolbar_simulator_tests` draws the bar in an
`iced_test::Simulator`, checks that its ids are exactly these, finds the
Wiring button by its id, clicks it and checks that the click arms the Wire
tool. It also checks each group's id against its default click's command,
except Filter (its click opens its menu), Power (the power ports have no
command id yet) and Net Color. The tests run in debug builds only, like the
other headless renderer tests.

## The rollout

The rest of the chrome follows the same rule after the Community Release:
the menu bar, the footprint and symbol editor bars, the panels and dock tabs,
the status bar and the dialog buttons. Custom widgets that do not implement
`Widget::operate` hide themselves and their children from a selector, and get
it in the same rollout. Canvas contents (schematic and board objects) are not
widgets; they are found by a hit-test query, not by an id.
