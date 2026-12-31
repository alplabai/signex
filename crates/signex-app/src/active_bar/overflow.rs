//! The schematic Active Bar fitted to the canvas between the docks (#4183):
//! the slots at its end that do not fit move, in their order, into the menu
//! behind a "more" button (`signex_widgets::active_bar::overflow`). The view,
//! the dropdown anchor and the canvas right-click hit-test all read [`Fit`].
//! A hidden tool's dropdown opens under the more button.

use std::collections::HashMap;

use iced::Element;
use signex_i18n::{I18n, ids};
use signex_types::corner::CornerMode;
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::active_bar::{
    ActiveBarIcon, ActiveBarItem, Metrics, offsets_for_widths, overflow,
};
use signex_widgets::active_bar_dropdown::DropdownEntry;

use super::bar::{BarState, bar_items, slot_ids};
use super::layout::{BarSlot, bar_slots};
use super::{ActiveBarAction, ActiveBarMenu, ActiveBarMsg, ActiveBarSize, BarSpan};
use crate::app::Tool;

/// The app state the schematic bar is drawn from.
pub(crate) struct BarFacts<'a> {
    pub(crate) current_tool: Tool,
    pub(crate) corner_mode: CornerMode,
    pub(crate) last_tool: &'a HashMap<String, ActiveBarAction>,
    pub(crate) tid: ThemeId,
    pub(crate) has_selection: bool,
    pub(crate) has_net_colors: bool,
    pub(crate) size: ActiveBarSize,
}

impl<'a> BarFacts<'a> {
    fn state(&self) -> BarState<'a> {
        BarState {
            current_tool: self.current_tool,
            corner_mode: self.corner_mode,
            last_tool: self.last_tool,
            tid: self.tid,
            has_selection: self.has_selection,
            has_net_colors: self.has_net_colors,
            metrics: self.size.metrics(),
        }
    }
}

/// The schematic bar drawn for one tool on one canvas.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Fit {
    /// Every slot of the bar, as `layout::bar_slots` lists them.
    slots: Vec<BarSlot>,
    /// How many leading slots stay on the bar when the rest moved into the
    /// overflow menu; `None` when every slot fits.
    kept: Option<usize>,
}

impl Fit {
    /// The bar drawn for `tool` on the canvas `span` covers, under `m`.
    pub(crate) fn of(tool: Tool, span: BarSpan, m: &Metrics) -> Self {
        let slots = bar_slots(tool);
        let widths: Vec<f32> = slots.iter().map(|slot| slot.width(m)).collect();
        let is_separator = |i: usize| slots[i] == BarSlot::Separator;
        let kept = overflow::kept_for_widths(&widths, &is_separator, span.max_bar_width(), m);
        Self { slots, kept }
    }

    /// How many leading slots stay on the bar; `None` when every slot fits.
    pub(crate) fn kept(&self) -> Option<usize> {
        self.kept
    }

    /// The menu the more button opens; `None` when every slot fits.
    pub(crate) fn more_menu(&self) -> Option<ActiveBarMenu> {
        self.kept.map(ActiveBarMenu::More)
    }

    /// Whether the button that opens `menu` moved into the overflow menu.
    pub(crate) fn hides(&self, menu: ActiveBarMenu) -> bool {
        self.kept
            .is_some_and(|kept| self.slots[kept..].contains(&BarSlot::Trigger(menu)))
    }

    /// The menu each drawn slot opens (the more button last), with the
    /// slot's left edge from the bar's left edge and its width; and the
    /// bar's width.
    fn drawn(&self, m: &Metrics) -> (Vec<(Option<ActiveBarMenu>, f32, f32)>, f32) {
        let shown = &self.slots[..self.kept.unwrap_or(self.slots.len())];
        let mut slots: Vec<(Option<ActiveBarMenu>, f32)> = shown
            .iter()
            .map(|slot| match slot {
                BarSlot::Trigger(menu) => (Some(*menu), slot.width(m)),
                _ => (None, slot.width(m)),
            })
            .collect();
        if let Some(more) = self.more_menu() {
            slots.push((Some(more), m.btn));
        }
        let widths: Vec<f32> = slots.iter().map(|(_, width)| *width).collect();
        let (offsets, total) = offsets_for_widths(&widths, m);
        let drawn = slots
            .into_iter()
            .zip(offsets)
            .map(|((menu, width), left)| (menu, left, width))
            .collect();
        (drawn, total)
    }

    /// The drawn bar's width.
    pub(crate) fn width(&self, m: &Metrics) -> f32 {
        self.drawn(m).1
    }

    /// Left edge, from the bar's left edge, of the button `menu` opens
    /// under: its own, or the more button when it moved into the menu.
    pub(crate) fn trigger_left(&self, menu: ActiveBarMenu, m: &Metrics) -> f32 {
        let shown = if self.hides(menu) {
            self.more_menu()
        } else {
            Some(menu)
        };
        self.drawn(m)
            .0
            .into_iter()
            .find_map(|(drawn, left, _)| (drawn.is_some() && drawn == shown).then_some(left))
            .unwrap_or(m.padding)
    }

    /// The menu whose button is drawn under `x` (bar-relative), if any.
    pub(crate) fn menu_at(&self, x: f32, m: &Metrics) -> Option<ActiveBarMenu> {
        self.drawn(m).0.into_iter().find_map(|(menu, left, width)| {
            if x >= left && x < left + width {
                menu
            } else {
                None
            }
        })
    }
}

/// Width of the bar drawn for `tool` on the canvas `span` covers.
pub(crate) fn bar_width_in(tool: Tool, span: BarSpan, m: &Metrics) -> f32 {
    Fit::of(tool, span, m).width(m)
}

/// Window x of the left edge of the button `menu` opens under, on the bar
/// drawn for `tool` on the canvas `span` covers.
pub(crate) fn trigger_x_in(menu: ActiveBarMenu, tool: Tool, span: BarSpan, m: &Metrics) -> f32 {
    let fit = Fit::of(tool, span, m);
    span.bar_left(fit.width(m)) + fit.trigger_left(menu, m)
}

/// The menu whose button is drawn under `x` (bar-relative) on the bar drawn
/// for `tool` on the canvas `span` covers.
pub(crate) fn menu_at_in(tool: Tool, span: BarSpan, x: f32, m: &Metrics) -> Option<ActiveBarMenu> {
    Fit::of(tool, span, m).menu_at(x, m)
}

/// The schematic bar drawn for `facts` on the canvas `span` covers: the
/// slots that fit, then the more button when some do not.
pub(crate) fn view_bar_in<'a>(
    facts: &BarFacts<'_>,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
    span: BarSpan,
) -> Element<'a, ActiveBarMsg> {
    let state = facts.state();
    let items = bar_items(&state, tokens, i18n);
    let ids = slot_ids(&items);
    let mut slots: Vec<_> = items.into_iter().zip(ids).collect();
    if let Some(kept) = Fit::of(facts.current_tool, span, &state.metrics).kept {
        let hidden: Vec<ActiveBarItem<ActiveBarMsg>> = slots
            .split_off(kept)
            .into_iter()
            .map(|(item, _)| item)
            .collect();
        slots.push((more_button(&hidden, kept, facts.tid, i18n), None));
    }
    super::view_slots(slots, tokens, &state.metrics)
}

/// The rows of the schematic bar's overflow menu on the canvas `span`
/// covers: one per tool that does not fit, in its order. `hint` names a
/// command's key. Empty when every tool fits.
pub(crate) fn overflow_entries(
    facts: &BarFacts<'_>,
    tokens: &ThemeTokens,
    i18n: &I18n,
    span: BarSpan,
    hint: &dyn Fn(&str) -> String,
) -> Vec<DropdownEntry<ActiveBarMsg>> {
    let state = facts.state();
    let Some(kept) = Fit::of(facts.current_tool, span, &state.metrics).kept else {
        return Vec::new();
    };
    let (_, hidden) = overflow::split_kept(bar_items(&state, tokens, i18n), kept);
    overflow::hidden_entries(hidden, &|message| action_hint(message, hint))
}

/// The key hint of a bar button's click: its action's command's key.
fn action_hint(message: &ActiveBarMsg, hint: &dyn Fn(&str) -> String) -> String {
    match message {
        ActiveBarMsg::Action(action) => crate::app::command::active_bar::id_for_action(action)
            .map(hint)
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// The more button of a bar that keeps `kept` slots, the slots `hidden`
/// moved into its menu.
fn more_button(
    hidden: &[ActiveBarItem<ActiveBarMsg>],
    kept: usize,
    tid: ThemeId,
    i18n: &I18n,
) -> ActiveBarItem<ActiveBarMsg> {
    let open = ActiveBarMsg::ToggleMenu(ActiveBarMenu::More(kept));
    overflow::more_button(
        hidden,
        ActiveBarIcon::Svg(crate::icons::icon_chrome_more(tid)),
        |armed| more_tooltip(i18n, armed),
        open.clone(),
        open,
    )
}

/// Hover text of a more button: it names the armed tool when that tool is
/// in the menu.
pub(crate) fn more_tooltip(i18n: &I18n, armed: Option<&str>) -> String {
    match armed {
        Some(name) => i18n.message_plain(
            ids::CHROME_ACTIVE_BAR_MORE_ARMED,
            &[("name", name.to_owned().into())],
        ),
        None => i18n.message_plain(ids::CHROME_ACTIVE_BAR_MORE, &[]),
    }
}
