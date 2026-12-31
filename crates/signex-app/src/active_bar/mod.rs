//! Active Bar — floating toolbar centred at the top of the canvas.
//!
//! 13 group buttons in four groups (Select / Place / Annotate), each with a
//! dropdown menu behind its corner triangle.

use iced::{Element, Widget as _};
use signex_i18n::I18n;
use signex_types::theme::{ThemeId, ThemeTokens};

mod action;
mod bar;
mod dropdown;
mod filter;
#[cfg(test)]
mod glyph_tests;
mod glyphs;
mod layout;
mod overflow;
#[cfg(test)]
mod overflow_tests;
mod planned;
pub mod presets;
mod size;
mod span;

pub use action::{ActiveBarAction, requires_net_color, requires_selection};
pub(crate) use action::{DIRECTIVES_DEFAULT_ACTION, action_enabled};
use bar::{bar_items, slot_ids};
#[cfg(test)]
pub(crate) use bar::{
    drawn_trigger_centres_for, drawn_trigger_centres_in, drawn_trigger_centres_sized,
    drawn_trigger_centres_with,
};
pub use filter::SelectionFilter;

// Re-exported so `crate::active_bar::view_dropdown` / `dropdown_x_offset`
// paths (overlays/mod.rs) resolve unchanged after the folder split.
#[cfg(test)]
pub(crate) use dropdown::filter_card_width;
pub(crate) use dropdown::{
    FilterChip, FilterMenu, editing_line, filter_menu_entry, net_color_rgb, preset_chips,
    preset_editing_line, preset_label,
};
pub use dropdown::{SchematicFilterState, dropdown_x_offset, view_dropdown};
pub(crate) use layout::{
    BAR_DROPDOWN_GAP_PX, bar_band_bottom, bar_height_for, bar_left_in, bar_top_margin,
    bar_zone_height_for, shows_draw_mode_pill, symbol_editor_bar_drop,
};
#[cfg(test)]
pub(crate) use layout::{bar_width_for, menu_at};
pub(crate) use overflow::{
    BarFacts, Fit, bar_width_in, menu_at_in, more_tooltip, overflow_entries, trigger_x_in,
    view_bar_in,
};
pub use planned::{PLANNED_TOOLS, is_planned, planned_name, refusal_line};
pub use size::ActiveBarSize;
#[cfg(test)]
pub(crate) use span::PANEL_EDGE_MARGIN;
pub use span::{BarSpan, PlacedBar};

// ─── Messages ────────────────────────────────────────────────

/// Which Active Bar dropdown menu is open (by button index).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveBarMenu {
    Filter,
    SelectMode, // Lasso, Inside Area, etc.
    Select,     // Move/transform
    Align,
    Wiring,
    Power,
    Harness,
    SheetSymbol, // Sheet Symbol, Sheet Entry, Device Sheet Symbol
    Port,
    Directives,
    TextTools,
    Shapes,
    NetColor, // 10
    /// The overflow menu of a bar that keeps its first `n` slots (#4183):
    /// it lists the tools that do not fit. A bar that keeps another number
    /// draws no menu for it, so the menu closes when the hidden tools change.
    More(usize),
}

#[derive(Debug, Clone)]
pub enum ActiveBarMsg {
    ToggleMenu(ActiveBarMenu),
    CloseMenus,
    /// A bar button took a right press and opens `menu`; the release of that
    /// press stays off the canvas.
    MenuRightPressed(ActiveBarMenu),
    /// A right press outside the open flyout closed it; its release stays
    /// off the canvas.
    FlyoutRightPressed,
    /// A part of the bar or of its open flyout that opens no menu took a
    /// right press: nothing changes, and its release stays off the canvas.
    RightPressTaken,
    /// A canvas saw the held-back right release, or a new right press after
    /// that release was lost.
    RightReleaseSwallowed,
    Action(ActiveBarAction),
    ToggleFilter(SelectionFilter),
    ToggleAllFilters,
    /// The All cell of the Graphite filter's All / None control was picked:
    /// every category on.
    AllFiltersPicked,
    /// The None cell was picked: every category off.
    NoFiltersPicked,
    /// A preset chip of the Filter dropdown was clicked: the preset at
    /// `index` becomes the filter and the edited preset, or, if it already
    /// was the edited one, editing ends (#2873). No-op past the end.
    ApplyCustomFilter(usize),
    /// "Save current" in the Filter dropdown was picked: the active filter
    /// set becomes a new preset, while there is room for one.
    FilterPresetSavePicked,
    /// A cell of the corner-mode pill was picked: wires and buses bend by
    /// this mode from now on.
    CornerModePicked(signex_types::corner::CornerMode),
    /// `message` came from an overlay painted in the undocked window
    /// `window`: it acts on the sheet that window shows, not on the main
    /// window's (#1910).
    ScopedToWindow(iced::window::Id, Box<ActiveBarMsg>),
}

pub use presets::{CUSTOM_FILTER_PRESET_LIMIT, CustomFilterPreset, PresetKind};

/// A footprint-editor selection-filter preset. Parallel to
/// `CustomFilterPreset` but keyed on `SelectionFilterKind` (footprint
/// categories) instead of the schematic `SelectionFilter`. Persisted to
/// `prefs.json` under `footprint_filter_presets` (Task 6).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FootprintFilterPreset {
    pub name: String,
    pub kinds: Vec<crate::library::editor::footprint::state::selection_filter::SelectionFilterKind>,
}

// ─── View: Active Bar ────────────────────────────────────────

/// Render the Active Bar (the floating toolbar strip) at `size`.
#[expect(
    clippy::too_many_arguments,
    reason = "9 arguments: the bar reads independent slices of app state and owns none of them"
)]
pub fn view_bar<'a>(
    current_tool: crate::app::Tool,
    corner_mode: signex_types::corner::CornerMode,
    last_tool: &std::collections::HashMap<String, ActiveBarAction>,
    tokens: &'a ThemeTokens,
    tid: ThemeId,
    has_selection: bool,
    has_net_colors: bool,
    i18n: &I18n,
    size: ActiveBarSize,
) -> Element<'a, ActiveBarMsg> {
    let metrics = size.metrics();
    let state = bar::BarState {
        current_tool,
        corner_mode,
        last_tool,
        tid,
        has_selection,
        has_net_colors,
        metrics,
    };
    let items = bar_items(&state, tokens, i18n);
    let ids = slot_ids(&items);
    view_slots(items.into_iter().zip(ids).collect(), tokens, &metrics)
}

/// The bar's `slots`, each with its widget id, drawn under `metrics`. The
/// ids are named before the right press is remapped here: they key on it.
fn view_slots<'a>(
    mut slots: Vec<(
        signex_widgets::active_bar::ActiveBarItem<ActiveBarMsg>,
        Option<iced::widget::Id>,
    )>,
    tokens: &'a ThemeTokens,
    metrics: &signex_widgets::active_bar::Metrics,
) -> Element<'a, ActiveBarMsg> {
    for (item, _) in &mut slots {
        if let signex_widgets::active_bar::ActiveBarItem::Button(button) = item
            && let Some(ActiveBarMsg::ToggleMenu(menu)) = button.on_right_press
        {
            button.on_right_press = Some(ActiveBarMsg::MenuRightPressed(menu));
        }
    }
    // Buttons take their own right press first; this takes the rest of the
    // bar (the corner pill, separators, padding).
    let bar = signex_widgets::active_bar::view_with_ids(slots, tokens, metrics);
    iced::widget::mouse_area(bar)
        .on_right_press(ActiveBarMsg::RightPressTaken)
        .boxed()
}

#[cfg(test)]
mod layout_tests;
#[cfg(all(test, debug_assertions))]
mod toolbar_simulator_tests;
