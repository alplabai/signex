//! The PCB Active Bar (#2352, mockup row 108): selection filter, move, align |
//! components | route, tune, via and pad, copper areas, copper drawing |
//! dimensions, text, graphics | board sketch | view.
//!
//! Every live button runs its command through the menu bar's own message, so
//! a click is the menu row. The tool groups (#2392, `groups.rs`) show the row
//! their group used last and open their rows on a right-click; a tool the
//! board editor cannot run yet is greyed with why, from the table Place on a
//! board greys by (`app/pcb_tools.rs`). Move and View open a dropdown on
//! right-click; dropdown rows are greyed by the same gate as their menu rows.
//! The Selection Filter opens its dropdown of object kinds on a click
//! (`filter.rs`) and carries a badge with the number of kinds that are off
//! (`badge.rs`).

use iced::widget::{Space, column, row, stack, svg};
use iced::{Element, Widget as _};
use signex_i18n::{I18n, ids, t};
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::active_bar::{ActiveBarButton, ActiveBarIcon, ActiveBarItem};
use signex_widgets::active_bar_dropdown::{DropdownEntry, DropdownItem};

use crate::active_bar::CustomFilterPreset;
use crate::app::command::CommandGate;
use crate::app::pcb_bar_groups::{PcbBarGroup, PcbBarLastTools};
use crate::app::pcb_tools::BoardPlaceTool;
use crate::app::{Message, PcbBarMenu, PcbBarMsg, PcbMsg, Signex};
use crate::icons as ic;
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;

mod badge;
mod dimension_icon;
mod filter;
mod groups;
pub(in crate::app::view) mod overflow;

use dimension_icon::dimension_icon;

#[cfg(test)]
mod extension_row_tests;
#[cfg(test)]
mod filter_anchor_tests;
#[cfg(test)]
mod group_tests;
#[cfg(test)]
mod size_tests;
#[cfg(test)]
mod tests;

/// The PCB Active Bar in its own frame: the bar, and under it the open
/// dropdown.
pub(in crate::app::view) struct PcbBarStrip<'a> {
    pub(in crate::app::view) element: Element<'a, Message>,
    /// The drawn bar's width, which the strip is placed by.
    pub(in crate::app::view) bar_width: f32,
    /// A dropdown is open, so a click-outside layer goes under the strip.
    pub(in crate::app::view) open: bool,
}

impl Signex {
    /// The PCB Active Bar over the board the main window shows, at the
    /// window's overlay layer as the other editors' bars are (#2854). Nothing
    /// in an undocked window, in the board's sketch mode or in its 3D view.
    pub(in crate::app::view) fn pcb_active_bar_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Option<Element<'_, Message>> {
        pcb_active_bar_overlay(self, window_id)
    }

    /// The main window's PCB Active Bar in window coordinates: fitted to the
    /// canvas between the docks and centred on it (#4183), with
    /// its open dropdown under its button and a click-outside layer that
    /// closes it.
    pub(in crate::app::view) fn pcb_active_bar(&self) -> Element<'_, Message> {
        pcb_active_bar(self)
    }

    /// The bar and its open dropdown, its left edge at x = 0.
    pub(in crate::app::view) fn pcb_bar_strip(&self) -> PcbBarStrip<'_> {
        pcb_bar_strip(self)
    }

    /// The tool armed on the board the main window shows, whose group button
    /// the bar draws selected.
    fn main_window_board_tool(&self) -> Option<BoardPlaceTool> {
        main_window_board_tool(self)
    }
}

fn pcb_active_bar_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Option<Element<'_, Message>> {
    let shown = app.ui_state.main_window_id == Some(window_id)
        && app.has_active_pcb()
        && !app.has_active_schematic()
        && app.board_sketch_in_view().is_none()
        && app.board_3d_in_view().is_none();
    shown.then(|| app.pcb_active_bar())
}

fn pcb_active_bar(app: &Signex) -> Element<'_, Message> {
    let strip = app.pcb_bar_strip();
    let span = app.active_bar_span_in(None);
    let at = (
        span.bar_left(strip.bar_width),
        app.canvas_bounds().y + crate::active_bar::bar_top_margin(),
    );
    // Translated, not centred in a `Fill` row, so a strip wider than the
    // bar (an open dropdown of a fitted bar) does not move the bar.
    let placed =
        signex_widgets::Translate::new(super::overlays::scroll_guard(strip.element), at).boxed();
    if !strip.open {
        return placed;
    }
    let dismiss = Signex::flyout_dismiss_layer(
        bar_message(PcbBarMsg::MenuDismissed),
        bar_message(PcbBarMsg::FlyoutRightPressed),
        crate::app::view::menu_scrim(),
    );
    stack![dismiss, placed].boxed()
}

fn pcb_bar_strip(app: &Signex) -> PcbBarStrip<'_> {
    let tid = app.ui_state.effective_theme_id();
    let tokens = &app.document_view.panel_ctx.tokens;
    let open = app.interaction_state.pcb_bar_menu;
    let items = pcb_bar_items(
        tid,
        &app.ui_state.i18n,
        open,
        &app.ui_state.pcb_bar_last_tools,
        app.main_window_board_tool(),
        &app.extensions,
    );
    let size = app.ui_state.active_bar_size;
    let metrics = size.metrics();
    // Fitted to the canvas, the tools that do not fit in its overflow menu
    // (#4183).
    let span = app.active_bar_span_in(None);
    let (items, hidden) = overflow::fit(items, span, &metrics, tid, &app.ui_state.i18n);
    let (offsets, bar_width) = signex_widgets::active_bar::slot_offsets(&items, &metrics);
    let anchor = open.and_then(|menu| {
        let shown = overflow::anchor_menu(menu, &items, &hidden);
        let slot = items.iter().position(|item| opens(item, shown))?;
        Some((menu, offsets[slot]))
    });
    let filter_x = items
        .iter()
        .position(|item| opens(item, PcbBarMenu::Filter))
        .map(|slot| offsets[slot]);
    let bar = badge::with_filter_badge(
        signex_widgets::active_bar::view(holding_right_release(items), tokens, &metrics),
        filter_x,
        badge::off_count(&app.ui_state.pcb_pick_filter),
        tokens,
        &app.ui_state.i18n,
        &app.document_view.panel_ctx.ui_font_name,
        size,
    );
    // Buttons take their own right press first. The rest of the bar
    // holds the release; with a dropdown open it counts as outside it.
    let bar_right_press = if open.is_some() {
        PcbBarMsg::FlyoutRightPressed
    } else {
        PcbBarMsg::RightPressTaken
    };
    let bar = iced::widget::mouse_area(bar)
        .on_right_press(bar_message(bar_right_press))
        .boxed();
    let Some((menu, trigger_x)) = anchor else {
        return PcbBarStrip {
            element: bar,
            bar_width,
            open: false,
        };
    };
    let ctx = app.command_context(None);
    let sources = MenuSources {
        gate: CommandGate::of(app, &ctx),
        filter: &app.ui_state.pcb_pick_filter,
        presets: &app.ui_state.pcb_filter_presets,
        editing: app.ui_state.pcb_filter_preset_editing,
        last: &app.ui_state.pcb_bar_last_tools,
        extensions: &app.extensions,
    };
    // A bar that overflows is narrower than its dropdowns: they fit the
    // canvas instead, and the strip grows to hold them.
    let overflows = !hidden.is_empty();
    let entries = if let PcbBarMenu::More(_) = menu {
        overflow::entries(app, hidden)
    } else {
        pcb_bar_menu_entries(menu, &app.ui_state.i18n, tokens, tid, &sources)
    };
    // The Selection Filter's chip grid sizes itself, as on the schematic.
    let menu_metrics = size.menu_metrics();
    let panel_max = if overflows {
        span.window_width
    } else {
        bar_width
    };
    let panel_width = (menu != PcbBarMenu::Filter).then(|| {
        menu_metrics.fitted_width(
            &entries,
            panel_max,
            &app.document_view.panel_ctx.ui_font_name,
        )
    });
    let strip_width = if overflows {
        bar_width.max(panel_width.unwrap_or(panel_max))
    } else {
        bar_width
    };
    let panel = iced::widget::mouse_area(signex_widgets::active_bar_dropdown::view_sized(
        entries,
        tokens,
        panel_width,
        &menu_metrics,
    ))
    .on_right_press(bar_message(PcbBarMsg::RightPressTaken));
    // The panel stays inside the bar's width, so the centred bar does not
    // move while its dropdown is open.
    let panel_x = trigger_x
        .min(strip_width - panel_width.unwrap_or(0.0))
        .max(0.0);
    let bar_and_panel = column![
        bar,
        Space::new().height(size.px(crate::active_bar::BAR_DROPDOWN_GAP_PX)),
        row![Space::new().width(panel_x), panel],
    ]
    .width(strip_width);
    PcbBarStrip {
        element: bar_and_panel.boxed(),
        bar_width,
        open: true,
    }
}

fn main_window_board_tool(app: &Signex) -> Option<BoardPlaceTool> {
    let path = app.active_tab_path();
    app.interaction_state
        .pcb_tool
        .as_ref()
        .filter(|session| session.is_for(path.as_deref(), None))
        .map(|session| session.tool)
}

fn bar_message(event: PcbBarMsg) -> Message {
    Message::Pcb(PcbMsg::Bar(event))
}

/// The message a button or row sends to run `command` as its menu row does.
fn run(command: &str) -> Option<Message> {
    AppCommandId::new(command)
        .ok()
        .map(|id| Message::Menu(MenuMessage::Command(id)))
}

/// Whether `item` is the button whose right-click opens `menu`.
fn opens(item: &ActiveBarItem<Message>, menu: PcbBarMenu) -> bool {
    let ActiveBarItem::Button(button) = item else {
        return false;
    };
    matches!(
        &button.on_right_press,
        Some(Message::Pcb(PcbMsg::Bar(PcbBarMsg::MenuToggled(m)))) if *m == menu
    )
}

/// `items` as drawn: a right press on a dropdown button also holds its
/// release off the canvas.
fn holding_right_release(mut items: Vec<ActiveBarItem<Message>>) -> Vec<ActiveBarItem<Message>> {
    for item in &mut items {
        if let ActiveBarItem::Button(button) = item
            && let Some(Message::Pcb(PcbMsg::Bar(PcbBarMsg::MenuToggled(menu)))) =
                button.on_right_press
        {
            button.on_right_press = Some(bar_message(PcbBarMsg::MenuRightPressed(menu)));
        }
    }
    items
}

/// A button that runs `command`.
fn command_button(command: &str, icon: ActiveBarIcon, tooltip: String) -> ActiveBarItem<Message> {
    let on_press = run(command);
    ActiveBarItem::Button(ActiveBarButton {
        icon,
        tooltip,
        enabled: on_press.is_some(),
        on_press,
        ..ActiveBarButton::default()
    })
}

/// A button that runs `command` on a click and opens `menu` on a
/// right-click or a click on its chevron (mockup row 108).
fn menu_button(
    command: &str,
    menu: PcbBarMenu,
    open: Option<PcbBarMenu>,
    icon: ActiveBarIcon,
    tooltip: String,
    tid: ThemeId,
) -> ActiveBarItem<Message> {
    let on_press = run(command);
    let toggle = bar_message(PcbBarMsg::MenuToggled(menu));
    ActiveBarItem::Button(ActiveBarButton {
        icon,
        tooltip,
        enabled: on_press.is_some(),
        selected: open == Some(menu),
        on_press,
        on_right_press: Some(toggle.clone()),
        dropdown_indicator: Some(ActiveBarIcon::Svg(ic::icon_chevron_45(tid))),
        on_chevron_press: Some(toggle),
    })
}

/// A button whose click, like its right-click, opens `menu`.
fn dropdown_button(
    menu: PcbBarMenu,
    open: Option<PcbBarMenu>,
    icon: ActiveBarIcon,
    tooltip: String,
    tid: ThemeId,
) -> ActiveBarItem<Message> {
    let toggle = bar_message(PcbBarMsg::MenuToggled(menu));
    ActiveBarItem::Button(ActiveBarButton {
        icon,
        tooltip,
        enabled: true,
        selected: open == Some(menu),
        on_press: Some(toggle.clone()),
        on_right_press: Some(toggle),
        dropdown_indicator: Some(ActiveBarIcon::Svg(ic::icon_chevron_45(tid))),
        on_chevron_press: None,
    })
}

/// The PCB Active Bar's slots in order. `open` is the open dropdown, whose
/// button is drawn selected; `last` is the row each tool group shows;
/// `armed` is the tool armed on the board, whose group is drawn selected;
/// `extensions` adds its rows to the group dropdowns, so a group with one
/// row of its own still gets a dropdown for them.
pub(in crate::app::view) fn pcb_bar_items(
    tid: ThemeId,
    i18n: &I18n,
    open: Option<PcbBarMenu>,
    last: &PcbBarLastTools,
    armed: Option<BoardPlaceTool>,
    extensions: &crate::extension::ExtensionHost,
) -> Vec<ActiveBarItem<Message>> {
    let svg = ActiveBarIcon::Svg;
    let group = |group: PcbBarGroup| {
        let state = groups::GroupState {
            open,
            last,
            armed,
            extensions,
        };
        groups::group_button(group, &state, tid, i18n)
    };
    let mut items = vec![
        filter::filter_button(open, tid, i18n),
        menu_button(
            "move_object",
            PcbBarMenu::Move,
            open,
            svg(ic::icon_move(tid)),
            t!(i18n, ids::PCB_BAR_MOVE_TOOLTIP).into_string(),
            tid,
        ),
        dropdown_button(
            PcbBarMenu::Align,
            open,
            svg(ic::icon_align(tid)),
            t!(i18n, ids::PCB_BAR_ALIGN_TOOLTIP).into_string(),
            tid,
        ),
        ActiveBarItem::Separator,
    ];
    for (index, slots) in BAR_GROUPS.iter().enumerate() {
        if index > 0 {
            items.push(ActiveBarItem::Separator);
        }
        items.extend(slots.iter().map(|&slot| group(slot)));
    }
    items.extend([
        ActiveBarItem::Separator,
        command_button(
            "board_sketch",
            svg(ic::icon_board_sketch(tid)),
            t!(i18n, ids::BOARD_SKETCH_TOOLTIP).into_string(),
        ),
        ActiveBarItem::Separator,
        menu_button(
            "view_rotate",
            PcbBarMenu::View,
            open,
            svg(ic::icon_dd_rotate_cw(tid)),
            t!(i18n, ids::PCB_VIEW_ROTATE_TOOLTIP).into_string(),
            tid,
        ),
    ]);
    items
}

/// The tool groups between the Align button and Board Sketch, a separator
/// between each run: what goes on the board, the copper (routing, tuning,
/// vias and pads, areas), then what annotates it (mockup row 108). Copper
/// lines and arcs are drawn with the Graphics tools (#2869).
const BAR_GROUPS: [&[PcbBarGroup]; 3] = [
    &[PcbBarGroup::Components],
    &[
        PcbBarGroup::Route,
        PcbBarGroup::Tune,
        PcbBarGroup::ViaPad,
        PcbBarGroup::CopperAreas,
    ],
    &[
        PcbBarGroup::Dimensions,
        PcbBarGroup::Text,
        PcbBarGroup::Graphics,
    ],
];

/// The bar icon of `tool`: the footprint editor's where one fits, the board
/// tool glyphs for pad, via, dimension and keepout, the hatched area for the
/// copper-area tools (mockup row 108), the mockup's route glyph for
/// Interactive Routing (#3264).
fn tool_icon(tool: BoardPlaceTool, tid: ThemeId) -> ActiveBarIcon {
    use BoardPlaceTool as T;
    let svg = ActiveBarIcon::Svg;
    match tool {
        T::Component => svg(ic::icon_component(tid)),
        T::Pad => svg(ic::icon_pcb_pad(tid)),
        T::Via => svg(ic::icon_pcb_via(tid)),
        T::InteractiveRouting => svg(ic::icon_pcb_route(tid)),
        T::DiffPairRouting => svg(ic::icon_pcb_diff_pair_route(tid)),
        T::QuickRoute => svg(ic::icon_pcb_quick_route(tid)),
        T::MultiRoute => svg(ic::icon_pcb_multi_route(tid)),
        T::Track => svg(ic::icon_shape_line(tid)),
        T::Arc => svg(ic::icon_shape_arc(tid)),
        T::Fill | T::SolidRegion | T::PolygonPour | T::PourCutout | T::SlicePour => {
            svg(ic::icon_pcb_copper_area(tid))
        }
        T::TextString => svg(ic::icon_text(tid)),
        T::Dimension(kind) => svg(dimension_icon(kind, tid)),
        T::Keepout => svg(ic::icon_pcb_keepout(tid)),
        T::Room => ActiveBarIcon::Glyph("\u{2B1A}"),
        T::Line => svg(ic::icon_shape_line(tid)),
        T::GraphicArc => svg(ic::icon_shape_arc(tid)),
        T::FullCircle => svg(ic::icon_shape_circle(tid)),
        T::Rectangle => svg(ic::icon_shape_rect(tid)),
        T::TextFrame => svg(ic::icon_dd_text_frame(tid)),
    }
}

/// A dropdown row: the command it runs and its icon, if it has one.
type MenuRow = (&'static str, Option<fn(ThemeId) -> svg::Handle>);

/// The Move dropdown: the board placement commands of Edit ▸ Move.
const MOVE_ROWS: &[MenuRow] = &[
    ("move_object", Some(ic::icon_dd_move)),
    ("move_selection", Some(ic::icon_dd_move_sel)),
    ("rotate_counterclockwise", Some(ic::icon_dd_rotate)),
    ("rotate_clockwise", Some(ic::icon_dd_rotate_cw)),
    ("flip_selection", Some(ic::icon_dd_flip_x)),
];

/// The Align dropdown: the Align rows, which line footprints up on a board.
const ALIGN_ROWS: &[MenuRow] = &[
    ("align_left", Some(ic::icon_dd_align_left)),
    ("align_right", Some(ic::icon_dd_align_right)),
    ("align_horizontal_centers", Some(ic::icon_dd_align_hcenter)),
    ("distribute_horizontally", Some(ic::icon_dd_dist_horiz)),
    ("align_top", Some(ic::icon_dd_align_top)),
    ("align_bottom", Some(ic::icon_dd_align_bottom)),
    ("align_vertical_centers", Some(ic::icon_dd_align_vcenter)),
    ("distribute_vertically", Some(ic::icon_dd_dist_vert)),
    ("align_to_grid", Some(ic::icon_dd_align_grid)),
];

/// The View dropdown: the board view turns of the View menu. Each turn's
/// arrow points the way the row turns (mockup row 108); a half turn is drawn
/// clockwise, and Reset has no icon.
const VIEW_ROWS: &[MenuRow] = &[
    ("view_rotate", Some(ic::icon_dd_rotate_cw)),
    ("view_rotate_ccw", Some(ic::icon_dd_rotate)),
    ("view_rotate_180", Some(ic::icon_dd_rotate_cw)),
    ("view_rotate_reset", None),
];

fn menu_commands(menu: PcbBarMenu) -> &'static [MenuRow] {
    match menu {
        PcbBarMenu::Move => MOVE_ROWS,
        PcbBarMenu::View => VIEW_ROWS,
        PcbBarMenu::Align => ALIGN_ROWS,
        PcbBarMenu::Filter | PcbBarMenu::Group(_) | PcbBarMenu::More(_) => &[],
    }
}

/// What the bar's dropdowns are built from, besides the theme.
pub(in crate::app::view) struct MenuSources<'a> {
    /// The menu bar's gate, which greys a command row.
    pub gate: CommandGate<'a>,
    /// The Selection Filter the filter dropdown edits.
    pub filter: &'a pcb_geom::PickFilter,
    /// The saved filter presets.
    pub presets: &'a [CustomFilterPreset<pcb_geom::PickKind>],
    /// The preset selected for editing (#2873).
    pub editing: Option<usize>,
    /// The row each tool group used last, drawn current in its dropdown.
    pub last: &'a PcbBarLastTools,
    /// The installed extensions, whose rows end a tool group's dropdown.
    pub extensions: &'a crate::extension::ExtensionHost,
}

/// The rows of `menu`: each runs its command, labelled and greyed as its
/// menu row is by `src.gate`. The Selection Filter's rows toggle the kinds of
/// `src.filter` instead, and a tool group's rows come from its table.
pub(in crate::app::view) fn pcb_bar_menu_entries(
    menu: PcbBarMenu,
    i18n: &I18n,
    tokens: &ThemeTokens,
    tid: ThemeId,
    src: &MenuSources<'_>,
) -> Vec<DropdownEntry<Message>> {
    match menu {
        PcbBarMenu::Filter => {
            return filter::entries(i18n, tokens, src.filter, src.presets, src.editing);
        }
        PcbBarMenu::Group(group) => {
            let mut entries = groups::entries(group, i18n, tid, src.gate, src.last);
            let extension_rows = src.extensions.active_bar_rows_of(group);
            entries.extend(groups::extension_entries(extension_rows, i18n, src.gate));
            return entries;
        }
        // Built from the bar's hidden buttons (`overflow::entries`).
        PcbBarMenu::More(_) => return Vec::new(),
        PcbBarMenu::Align | PcbBarMenu::Move | PcbBarMenu::View => {}
    }
    menu_commands(menu)
        .iter()
        .filter_map(|&(id, icon)| {
            let command = AppCommandId::new(id).ok()?;
            let enabled = src.gate.allows(&command);
            let label = crate::menu_bar::cmd_label(i18n, id, id);
            let pick = bar_message(PcbBarMsg::CommandPicked(command));
            let mut row = DropdownItem::new(label, pick)
                .command(id)
                .disabled(!enabled);
            if let Some(icon) = icon {
                row = row.icon(icon(tid));
            }
            Some(DropdownEntry::Item(row))
        })
        .collect()
}
