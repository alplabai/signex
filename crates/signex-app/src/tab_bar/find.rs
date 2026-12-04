//! The Find a tab row, the last row of the "+N" overflow menu (mockup row
//! 5, ruling D7): what is typed filters the strip to the open tabs whose
//! title or kind code holds it, ignoring case. Enter makes the first match
//! active and empties the field; the cross in the field empties it too.

use iced::widget::{Widget, container, row};
use iced::{Background, Border, Color, Element, Length};
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::{button, text, text_input, tooltip};

use super::TabMessage;
use super::graphite::{self, CLOSE_CROSS_SVG};
use crate::app::{LoadedProject, TabInfo, page_tab};
use crate::styles::tokens::resolve;
use crate::styles::{self, ChromeMetrics, Radii, Spacing, TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Id of the field's input, so opening the menu can focus it.
pub(crate) const FIND_INPUT_ID: &str = "document-tab-find";
/// The shortcut the row's key cap shows.
const FIND_KEY: &str = "Ctrl+Tab";
/// Height of the field: the chrome's field height.
const FIELD_H: f32 = ChromeMetrics::DEFAULT.field;
/// Side of the search glyph and of the clear cross.
const GLYPH: f32 = TS.body;

/// The Find a tab text, kept while the field is used. Boxed in `UiState`.
#[derive(Debug, Clone, Default)]
pub struct TabFindState {
    /// What is typed in the field; empty shows every tab.
    pub query: String,
}

/// Whether `tab` matches `query`: its full title (a page tab's
/// "<project> — <page>" read from `projects`) or its kind code holds the
/// query, ignoring case. A blank query matches every tab.
pub(crate) fn tab_matches(
    tab: &TabInfo,
    query: &str,
    projects: &[LoadedProject],
    i18n: &signex_i18n::I18n,
) -> bool {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    let title = page_tab::tab_title(&tab.kind, projects, i18n)
        .unwrap_or_else(|| super::overflow::display_name(tab).to_owned());
    let code = signex_i18n::t!(i18n, graphite::kind_glyph(&tab.kind)).into_string();
    [title, code].iter().any(|hay| {
        hay.replace(['\u{2068}', '\u{2069}'], "")
            .to_lowercase()
            .contains(&needle)
    })
}

/// The tabs of `visible` (indices into `tabs`, strip order) that match
/// `query`, in the same order.
pub(crate) fn filter_tabs(
    tabs: &[TabInfo],
    visible: &[usize],
    query: &str,
    projects: &[LoadedProject],
    i18n: &signex_i18n::I18n,
) -> Vec<usize> {
    visible
        .iter()
        .copied()
        .filter(|&i| {
            tabs.get(i)
                .is_some_and(|tab| tab_matches(tab, query, projects, i18n))
        })
        .collect()
}

/// The menu row: a search glyph, the input with its "Find a tab…"
/// placeholder, while something is typed a cross that empties it, and the
/// shortcut's key cap. The `field` fill and hairline of the title-bar
/// search, with the accent border while a filter is on.
pub(crate) fn find_row(
    query: &str,
    theme: ThemeId,
    tokens: &ThemeTokens,
    i18n: &signex_i18n::I18n,
) -> Element<'static, TabMessage> {
    let r = resolve(tokens);
    let (ink, ink4) = (ti(tokens.text), r.ink4);
    let glyph = graphite::glyph::<TabMessage>(crate::icons::icon_chrome_search(theme), GLYPH, ink4);
    let input = text_input(
        signex_i18n::t!(i18n, signex_i18n::ids::CHROME_TAB_FIND_PLACEHOLDER),
        query.to_owned(),
    )
    .id(FIND_INPUT_ID)
    .on_input(TabMessage::FindQueryChanged)
    .on_submit(TabMessage::FindSubmitted)
    .padding(iced::Padding::ZERO)
    .size(TS.body)
    .width(Length::Fill)
    .style(
        move |_: &iced::Theme, _| signex_widgets::text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            placeholder: ink4,
            value: ink,
            selection: Color { a: 0.4, ..ink },
        },
    );
    let mut content = row![glyph, input.boxed()]
        .spacing(SP.m)
        .align_y(iced::Alignment::Center);
    let filtering = !query.trim().is_empty();
    if !query.is_empty() {
        content = content.push(clear_button(tokens, i18n, ink4));
    }
    content = content.push(crate::kit::key_cap(
        tokens,
        signex_i18n::UserText::new(FIND_KEY),
    ));
    container(content)
        .padding([0.0, SP.m])
        .width(Length::Fill)
        .height(FIELD_H)
        .align_y(iced::alignment::Vertical::Center)
        .style(styles::field(tokens, filtering))
        .boxed()
}

/// The cross that empties the field, with its "Clear the filter" tooltip.
fn clear_button(
    tokens: &ThemeTokens,
    i18n: &signex_i18n::I18n,
    ink: Color,
) -> Element<'static, TabMessage> {
    let hover = ti(tokens.hover);
    let cross = graphite::glyph::<TabMessage>(
        iced::widget::svg::Handle::from_memory(CLOSE_CROSS_SVG),
        GLYPH,
        ink,
    );
    let btn = button(container(cross))
        .padding(0)
        .on_press(TabMessage::FindCleared)
        .style(move |_: &iced::Theme, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then_some(Background::Color(hover)),
            border: Border {
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..button::Style::default()
        });
    let tip = signex_i18n::t!(i18n, signex_i18n::ids::CHROME_TAB_FIND_CLEAR);
    tooltip(
        btn.boxed(),
        container(text(tip).size(TS.caption))
            .padding([SP.xs, 6.0])
            .style(styles::context_menu(tokens)),
        tooltip::Position::Bottom,
    )
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::super::TabMarks;
    use super::*;
    use crate::app::TabKind;

    fn tab(name: &str, kind: TabKind) -> TabInfo {
        crate::test_adapter::boardless_tab(name, name, kind)
    }

    /// A query matches a tab's title or its kind code, ignoring case; a
    /// blank one matches every tab.
    #[test]
    fn a_query_matches_the_title_or_the_kind_code_ignoring_case() {
        let i18n = signex_i18n::I18n::en_us();
        let power = tab("power.snxsch", TabKind::Schematic);
        let board = tab("carrier.snxpcb", TabKind::Pcb);
        assert!(tab_matches(&power, "POWER", &[], &i18n));
        assert!(!tab_matches(&board, "power", &[], &i18n));
        assert!(tab_matches(&board, "pcb", &[], &i18n));
        assert!(!tab_matches(&power, "pcb", &[], &i18n));
        for blank in ["", "   "] {
            assert!(tab_matches(&power, blank, &[], &i18n));
            assert!(tab_matches(&board, blank, &[], &i18n));
        }
    }

    /// Filtering keeps the strip order and leaves out what does not match.
    #[test]
    fn filtering_keeps_the_matching_tabs_in_strip_order() {
        let i18n = signex_i18n::I18n::en_us();
        let tabs = [
            tab("usb-c.snxsch", TabKind::Schematic),
            tab("carrier.snxpcb", TabKind::Pcb),
            tab("power.snxsch", TabKind::Schematic),
        ];
        let all = [0, 1, 2];
        assert_eq!(filter_tabs(&tabs, &all, "snxsch", &[], &i18n), [0, 2]);
        assert_eq!(filter_tabs(&tabs, &[2, 0], "snxsch", &[], &i18n), [2, 0]);
        assert_eq!(filter_tabs(&tabs, &all, "", &[], &i18n), all);
        assert!(filter_tabs(&tabs, &all, "nothing", &[], &i18n).is_empty());
    }

    fn marks<'p>(
        none: &'p std::collections::HashSet<std::path::PathBuf>,
        i18n: &'p signex_i18n::I18n,
        find_query: Option<&'p str>,
    ) -> TabMarks<'p> {
        TabMarks {
            dirty_paths: none,
            read_only_paths: none,
            tooltips_enabled: false,
            project_name: None,
            i18n,
            projects: &[],
            ui_font: iced::Font::DEFAULT,
            theme_id: ThemeId::GraphiteLight,
            strip_width: 1200.0,
            overflow_open: false,
            find_query,
            pinned_tabs: Vec::new(),
        }
    }

    /// The tab titles and the inputs the strip of `tabs` lays out with the
    /// Find a tab text `find_query`.
    fn strip_texts(tabs: &[TabInfo], find_query: Option<&str>) -> (Vec<String>, Vec<String>) {
        use crate::layout_probe::{lay_out_inputs, lay_out_texts};
        let none = std::collections::HashSet::new();
        let i18n = signex_i18n::I18n::en_us();
        let tokens = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let marks = marks(&none, &i18n, find_query);
        let visible: std::collections::HashSet<std::path::PathBuf> =
            tabs.iter().map(|t| t.path.clone()).collect();
        let window = iced::Size::new(1200.0, 34.0);
        let strip = || super::super::view(tabs, 0, None, &visible, true, &marks, &tokens);
        let texts = lay_out_texts(strip(), window).into_iter().map(|t| t.text);
        let inputs = lay_out_inputs(strip(), window).into_iter().map(|t| t.text);
        (texts.collect(), inputs.collect())
    }

    /// Ruling D7: the strip draws no Find a tab field; what is typed in the
    /// menu row leaves only the matching tabs on the strip.
    #[test]
    fn the_query_filters_the_tabs_and_the_strip_has_no_field() {
        let tabs = [
            tab("power.snxsch", TabKind::Schematic),
            tab("carrier.snxpcb", TabKind::Pcb),
        ];
        let (texts, inputs) = strip_texts(&tabs, None);
        assert!(texts.iter().any(|t| t == "power.snxsch"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "carrier.snxpcb"), "{texts:?}");
        assert!(inputs.is_empty(), "{inputs:?}");
        let (texts, inputs) = strip_texts(&tabs, Some("carrier"));
        assert!(!texts.iter().any(|t| t == "power.snxsch"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "carrier.snxpcb"), "{texts:?}");
        assert!(inputs.is_empty(), "{inputs:?}");
    }

    /// The menu row shows the "Find a tab…" placeholder and the shortcut's
    /// key cap, fills the menu width, and is the field height, in both
    /// Graphite themes.
    #[test]
    fn the_menu_row_shows_the_placeholder_and_the_key_cap() {
        use crate::layout_probe::{lay_out_inputs, lay_out_texts};
        use iced::advanced::Widget as _;
        const {
            assert!(GLYPH < FIELD_H);
        }
        let i18n = signex_i18n::I18n::en_us();
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = signex_types::theme::theme_tokens(id);
            let el = find_row("", id, &tokens, &i18n);
            assert_eq!(el.size().height, Length::Fixed(FIELD_H), "{id:?}");
            let window = iced::Size::new(240.0, 40.0);
            let inputs = lay_out_inputs(find_row("", id, &tokens, &i18n), window);
            assert!(
                inputs.iter().any(|t| t.text == "Find a tab…"),
                "{id:?} {inputs:?}"
            );
            let texts = lay_out_texts(find_row("", id, &tokens, &i18n), window);
            assert!(texts.iter().any(|t| t.text == FIND_KEY), "{id:?}");
        }
    }
}
