//! Custom Iced widgets for Signex EDA.
//!
//! Reusable, theme-aware widgets built on stock Iced 0.15 primitives.
//! No Iced fork — composition only.

pub mod active_bar;
pub mod board_palette;
pub mod branch_switcher;
pub mod callout;
pub mod cards;
pub mod chevron;
pub mod chips;
pub mod command_press;
pub mod command_wheel;
pub mod compact_group;
pub mod composing_watch;
pub mod constraint_grid;
pub mod dashed_frame;
pub mod data_table;
pub mod dimension_label;
pub mod doc_tab_shell;
pub mod dropdown_style;
pub mod enable_section;
pub mod fit_bar;
pub mod fit_row;
pub mod flow_progress;
pub mod focused_escape;
pub mod history_graph;
pub mod history_pane;
mod house;
mod house_extra;
pub mod icon_button;
pub mod inert;
mod label;
pub mod length_format;
pub mod measured_width;
pub mod min_width;
pub mod numpad_point;
pub mod passive_calculator;
mod pen_glyph;
pub mod press_outside;
pub mod property_illustration;
pub mod segmented;
pub mod stat_tiles;
pub mod status_bar;
pub mod tab_pill;
pub mod target_band;
#[cfg(test)]
mod test_renderer;
pub mod text_scale;
pub mod theme_ext;
pub mod toggle_switch;
pub mod translate;
pub mod tree_view;
pub mod ui_font;
mod widest_face;

// The dropdown widget now lives at `active_bar::dropdown`; keep the
// flat `active_bar_dropdown` path so external
// `signex_widgets::active_bar_dropdown::…` consumers resolve unchanged.
pub use active_bar::dropdown as active_bar_dropdown;

pub use fit_bar::FitBar;
pub use fit_row::FitRow;
pub use history_graph::{HistoryGraph, HistoryGraphStyle};
pub use history_pane::{HistoryEntry, history_pane};
pub use house::{CheckboxLabel, Content, button, checkbox, text, text_input, tooltip};
pub use house_extra::{
    PickListPlaceholder, TextEditorPlaceholder, TogglerLabel, combo_box, radio, rich_text, span,
    toggler,
};
pub use label::{Label, raw};
pub use length_format::LengthFormat;
pub use measured_width::MeasuredWidth;
pub use min_width::MinWidth;
pub use segmented::{SegmentedStyle, segmented};
pub use tab_pill::{AccentPosition, TabPill, TabPillStyle};
pub use toggle_switch::{ToggleSwitchStyle, toggle_switch};
pub use tree_view::TreeStyle;

// The iced modules behind the house functions of the same name, so
// `use signex_widgets::button;` brings `button(..)` and `button::Style`.
pub mod button {
    pub use iced::widget::button::*;
}
pub mod checkbox {
    pub use iced::widget::checkbox::*;
}
pub mod text {
    pub use iced::widget::text::*;
}
pub mod text_input {
    pub use iced::widget::text_input::*;
}
pub mod tooltip {
    pub use iced::widget::tooltip::*;
}
pub use translate::Translate;

// ─── Extension Traits (Ludusavi pattern) ─────────────────────

use iced::Element;
use iced::widget::{Column, Row};

/// Conditional push — append an element only when a condition is true.
///
/// ```rust,ignore
/// col.push_if(has_badge, || text(badge).size(10))
/// ```
pub trait PushIf<'a, M> {
    fn push_if<E: Into<Element<'a, M>>>(self, cond: bool, f: impl FnOnce() -> E) -> Self;
}

impl<'a, M: 'a> PushIf<'a, M> for Column<Element<'a, M>> {
    fn push_if<E: Into<Element<'a, M>>>(self, cond: bool, f: impl FnOnce() -> E) -> Self {
        if cond { self.push(f().into()) } else { self }
    }
}

impl<'a, M: 'a> PushIf<'a, M> for Row<Element<'a, M>> {
    fn push_if<E: Into<Element<'a, M>>>(self, cond: bool, f: impl FnOnce() -> E) -> Self {
        if cond { self.push(f().into()) } else { self }
    }
}
