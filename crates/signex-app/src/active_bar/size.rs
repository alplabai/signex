//! The Active bar size preference (#2710): Preferences ▸ Appearance ▸
//! Active bar size, saved in `prefs.json` as `active_bar_size`. One size
//! draws every editor's Active Bar, its flyout menus and the chrome placed
//! under it.
//!
//! Small is the bar as it always was. Each step up is one step of the UI
//! type scale, body to heading, so the bar grows in proportion to the text
//! around it rather than by pixel numbers of its own.

use signex_widgets::active_bar::Metrics;
use signex_widgets::active_bar_dropdown::MenuMetrics;

use crate::styles::TypeScale;

/// How large the Active Bar draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveBarSize {
    /// The Graphite metrics: 30 px buttons, 16 px icons.
    #[default]
    Small,
    Medium,
    Large,
}

impl ActiveBarSize {
    /// Smallest first, as the Preferences control lists them.
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    /// The value stored in `prefs.json`.
    pub fn as_pref(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
        }
    }

    /// Parse a stored value; anything unknown is [`Self::Small`].
    pub fn from_pref(value: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|size| size.as_pref() == value)
            .unwrap_or_default()
    }

    /// How many times larger than Small this size draws: one heading-to-body
    /// ratio of the type scale per step up.
    pub fn scale(self) -> f32 {
        let ts = TypeScale::DEFAULT;
        let step = ts.heading / ts.body;
        match self {
            Self::Small => 1.0,
            Self::Medium => step,
            Self::Large => step * step,
        }
    }

    /// The bar's row metrics at this size.
    pub fn metrics(self) -> Metrics {
        Metrics::GRAPHITE.scaled(self.scale())
    }

    /// The metrics of the bar's flyout menus at this size.
    pub fn menu_metrics(self) -> MenuMetrics {
        MenuMetrics::GRAPHITE.scaled(self.scale())
    }

    /// `small_px`, a length authored for the Small bar, at this size, in
    /// whole pixels.
    pub fn px(self, small_px: f32) -> f32 {
        (small_px * self.scale()).round()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_is_the_graphite_bar_and_the_default() {
        assert_eq!(ActiveBarSize::default(), ActiveBarSize::Small);
        assert_eq!(ActiveBarSize::Small.metrics(), Metrics::GRAPHITE);
        assert_eq!(ActiveBarSize::Small.menu_metrics(), MenuMetrics::GRAPHITE);
        assert_eq!(ActiveBarSize::Small.px(296.0), 296.0);
    }

    #[test]
    fn every_size_round_trips_through_its_pref_value() {
        for size in ActiveBarSize::ALL {
            assert_eq!(ActiveBarSize::from_pref(size.as_pref()), size);
        }
        assert_eq!(ActiveBarSize::from_pref("huge"), ActiveBarSize::Small);
    }

    /// Each step up is one heading-to-body step of the type scale, so the
    /// bar's buttons and icons follow the UI font scale.
    #[test]
    fn each_size_is_one_type_scale_step_larger() {
        let ts = TypeScale::DEFAULT;
        let step = ts.heading / ts.body;
        let small = Metrics::GRAPHITE;
        let medium = ActiveBarSize::Medium.metrics();
        let large = ActiveBarSize::Large.metrics();
        assert_eq!(medium.btn, (small.btn * step).round());
        assert_eq!(large.btn, (small.btn * step * step).round());
        assert_eq!(medium.icon, (small.icon * step).round());
        assert_eq!(large.icon, (small.icon * step * step).round());
        assert!(small.btn < medium.btn && medium.btn < large.btn);
        assert!(small.icon < medium.icon && medium.icon < large.icon);
        assert!(small.padding < large.padding);
        assert!(small.chevron < medium.chevron);
        assert!(medium.chevron < large.chevron);
    }

    /// The schematic Active Bar for the Select tool, laid out at `size`.
    fn laid_out_bar(size: ActiveBarSize) -> iced::Size {
        let tid = signex_types::theme::ThemeId::GraphiteDark;
        let tokens = signex_types::theme::theme_tokens(tid);
        let last = std::collections::HashMap::new();
        let i18n = signex_i18n::I18n::en_us();
        let bar = super::super::view_bar(
            crate::app::Tool::Select,
            signex_types::corner::CornerMode::Ortho90,
            &last,
            &tokens,
            tid,
            false,
            false,
            &i18n,
            size,
        );
        crate::layout_probe::root_size(bar, iced::Size::new(1600.0, 200.0))
    }

    /// The texts of the Drawing Tools flyout laid out at `size`.
    fn laid_out_flyout(size: ActiveBarSize) -> Vec<crate::layout_probe::LaidOutText> {
        let tid = signex_types::theme::ThemeId::GraphiteDark;
        let tokens = signex_types::theme::theme_tokens(tid);
        let filters = std::collections::HashSet::new();
        let filter = super::super::SchematicFilterState {
            filters: &filters,
            presets: &[],
            editing: None,
        };
        let i18n = signex_i18n::I18n::en_us();
        let flyout = super::super::view_dropdown(
            &i18n,
            super::super::ActiveBarMenu::Shapes,
            &tokens,
            &filter,
            tid,
            false,
            false,
            &|_| String::new(),
            size,
        );
        crate::layout_probe::lay_out_texts(flyout, iced::Size::new(1600.0, 1200.0))
    }

    /// #2710: the drawn bar is exactly as tall and as wide as the metrics of
    /// its size say, the numbers the hit-test and the dropdown anchors read.
    #[test]
    fn the_drawn_bar_has_the_size_of_its_metrics() {
        let mut heights = Vec::new();
        for size in ActiveBarSize::ALL {
            let m = size.metrics();
            let drawn = laid_out_bar(size);
            let width = super::super::bar_width_for(crate::app::Tool::Select, &m);
            assert!(
                (drawn.height - m.bar_height()).abs() < 0.5,
                "{size:?}: {drawn:?}"
            );
            assert!((drawn.width - width).abs() < 0.5, "{size:?}: {drawn:?}");
            heights.push(drawn.height);
        }
        assert!(
            heights[0] < heights[1] && heights[1] < heights[2],
            "{heights:?}"
        );
    }

    /// #2710: a flyout's text and rows grow with the bar: the labels are
    /// taller and the card reaches lower at each size up.
    #[test]
    fn the_drawn_flyout_grows_with_the_size() {
        let extent = |size: ActiveBarSize| {
            let texts = laid_out_flyout(size);
            let line = |label: &str| {
                texts
                    .iter()
                    .find(|t| t.text.replace(['\u{2068}', '\u{2069}'], "") == label)
                    .unwrap_or_else(|| panic!("{size:?}: no {label:?} in {texts:#?}"))
                    .bounds
            };
            let (arc, line_row) = (line("Arc"), line("Line"));
            (arc.height, line_row.y - arc.y)
        };
        let (small, medium, large) = (
            extent(ActiveBarSize::Small),
            extent(ActiveBarSize::Medium),
            extent(ActiveBarSize::Large),
        );
        assert!(small.0 < medium.0 && medium.0 < large.0, "label heights");
        assert!(small.1 < medium.1 && medium.1 < large.1, "row spacing");
    }

    #[test]
    fn the_flyout_rows_grow_with_the_bar() {
        let rows = |size: ActiveBarSize| {
            let m = size.menu_metrics();
            (m.item_height(true), m.label_size, m.icon_size)
        };
        let (small, medium, large) = (
            rows(ActiveBarSize::Small),
            rows(ActiveBarSize::Medium),
            rows(ActiveBarSize::Large),
        );
        assert!(small.0 < medium.0 && medium.0 < large.0);
        assert!(small.1 < medium.1 && medium.1 < large.1);
        assert!(small.2 < medium.2 && medium.2 < large.2);
        let step = ActiveBarSize::Medium.scale();
        assert!((medium.1 - small.1 * step).abs() < 1e-4);
    }
}
