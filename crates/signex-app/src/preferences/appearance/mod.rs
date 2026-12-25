//! Appearance page (mockup row 144): Look, Canvas, Navigation and Window. Each control
//! sends the draft message it sent before the page was regrouped; the theme
//! cards and the grid preview show the drafts live. The fast grids moved to
//! the Editing page (mockup row 147).

pub(in crate::preferences) mod grid_preview;
mod hardware_acceleration;
mod text_size;

use super::pages_view::PreviewKind;
use super::pages_view::controls::{readout, segmented_choice, slider_style, toggle};
use super::setting_row::{
    SettingRow, help_text, help_text_marked, page, page_heading, section_header, setting_row,
    tone_pill,
};
use super::{PrefMsg, PrefsView};
use crate::active_bar::ActiveBarSize;
use crate::canvas::WheelMode;
use crate::canvas::grid::{GRID_SIZE_LABELS, GRID_SIZES_MM};
use crate::choice::{Choice, chosen};
use crate::chrome::controls::WindowControlsPlacement;
use crate::render_config::{GridStyle, PinSelectionMode};
use crate::styles::{PillTone, TextScale, tokens};
use iced::widget::{column, pick_list, row, slider};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{I18n, Localized, MessageId, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::dropdown_style::GraphiteDropdown as _;
use signex_widgets::text;

/// Width of the caption before each grid style picker (56 px at the
/// default size).
fn grid_caption_width(scale: TextScale) -> f32 {
    scale.type_scale.body * 14.0 / 3.0
}

pub(super) fn content_appearance<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    if v.pages_view.expanded_preview() == Some(PreviewKind::Grid) {
        return page(vec![grid_preview::grid_preview(v, true)]);
    }
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let mut items = vec![page_heading(
        t!(i18n, ids::PREFERENCES_APPEARANCE_HEADING),
        t!(i18n, ids::PREFERENCES_THEME_INTRO),
        t,
    )];
    let shown =
        |item: &PageItem| *item != PageItem::HardwareAcceleration || v.schematic_gpu.is_offered();
    items.extend(
        PAGE_LAYOUT
            .iter()
            .copied()
            .filter(shown)
            .map(|item| page_item(v, item)),
    );
    page(items)
}

/// One section heading of the Appearance page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Look,
    Canvas,
    Navigation,
    Window,
}

impl Section {
    fn label(self) -> MessageId {
        match self {
            Self::Look => ids::PREFERENCES_APPEARANCE_SECTION_LOOK,
            Self::Canvas => ids::PREFERENCES_APPEARANCE_SECTION_CANVAS,
            Self::Navigation => ids::PREFERENCES_APPEARANCE_SECTION_NAVIGATION,
            Self::Window => ids::PREFERENCES_APPEARANCE_SECTION_WINDOW,
        }
    }
}

/// One entry below the page heading: a section heading or a setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PageItem {
    Heading(Section),
    ThemeCards,
    Font,
    UiScale,
    TextSize,
    SelectedSegment,
    ActiveBarSize,
    GridStyle,
    GridPreview,
    SymbolGrid,
    PinSelection,
    LayerSwitcher,
    HardwareAcceleration,
    GpuRender,
    Antialiasing,
    WheelMode,
    TrackpadPan,
    ZoomSpeed,
    WindowButtons,
    RememberGeometry,
}

/// The page in mockup row 144 order. Layer switcher sits in Canvas, after
/// Pin selection and before Hardware acceleration and GPU Render.
const PAGE_LAYOUT: &[PageItem] = &[
    PageItem::Heading(Section::Look),
    PageItem::ThemeCards,
    PageItem::Font,
    PageItem::UiScale,
    PageItem::TextSize,
    PageItem::SelectedSegment,
    PageItem::ActiveBarSize,
    PageItem::Heading(Section::Canvas),
    PageItem::GridStyle,
    PageItem::GridPreview,
    PageItem::SymbolGrid,
    PageItem::PinSelection,
    PageItem::LayerSwitcher,
    PageItem::HardwareAcceleration,
    PageItem::GpuRender,
    PageItem::Antialiasing,
    PageItem::Heading(Section::Navigation),
    PageItem::WheelMode,
    PageItem::TrackpadPan,
    PageItem::ZoomSpeed,
    PageItem::Heading(Section::Window),
    PageItem::WindowButtons,
    PageItem::RememberGeometry,
];

fn page_item<'a>(v: PrefsView<'a>, item: PageItem) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    match item {
        PageItem::Heading(section) => section_header(t!(i18n, section.label()), None, t),
        PageItem::ThemeCards => {
            super::theme_cards::theme_cards(v.draft_theme, v.draft_selected_segment, t, i18n)
        }
        PageItem::Font => font_row(v),
        PageItem::UiScale => ui_scale_row(v),
        PageItem::TextSize => text_size::text_size_row(v),
        PageItem::SelectedSegment => selected_segment_row(v),
        PageItem::ActiveBarSize => active_bar_size_row(v),
        PageItem::GridStyle => grid_style_row(v),
        PageItem::GridPreview => grid_preview::grid_preview(v, false),
        PageItem::SymbolGrid => symbol_grid_row(v),
        PageItem::PinSelection => pin_selection_row(v),
        PageItem::LayerSwitcher => layer_switcher_row(v),
        PageItem::HardwareAcceleration => hardware_acceleration::row(v),
        PageItem::GpuRender => gpu_render_row(v),
        PageItem::Antialiasing => antialiasing_row(v),
        PageItem::WheelMode => wheel_mode_row(v),
        PageItem::TrackpadPan => trackpad_pan_row(v),
        PageItem::ZoomSpeed => zoom_speed_row(v),
        PageItem::WindowButtons => window_buttons_row(v),
        PageItem::RememberGeometry => remember_geometry_row(v),
    }
}

/// The catalog name of a grid style.
pub(super) fn grid_style_label(style: GridStyle) -> MessageId {
    match style {
        GridStyle::Dots => ids::PREFERENCES_GRID_STYLE_DOTS,
        GridStyle::Lines => ids::PREFERENCES_GRID_STYLE_LINES,
        GridStyle::SmallCrosses => ids::PREFERENCES_GRID_STYLE_SMALL_CROSSES,
    }
}

/// One setting row with a plain help text.
fn row_with<'a>(
    label: Localized,
    pills: Vec<Element<'a, PrefMsg>>,
    help: Localized,
    control: Element<'a, PrefMsg>,
    t: &ThemeTokens,
) -> Element<'a, PrefMsg> {
    setting_row(
        SettingRow {
            label,
            pills,
            help: Some(help_text(help, t)),
            control,
            error: None,
        },
        t,
    )
}

/// The pill of a setting that applies at the next start.
fn restart_pill<'a>(t: &ThemeTokens, i18n: &I18n) -> Element<'a, PrefMsg> {
    tone_pill(t!(i18n, ids::PREFERENCES_PILL_RESTART), PillTone::Warn, t)
}

fn font_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    // Never blocks: the bundled families until the startup scan lands.
    let families: &'static [String] = crate::fonts::catalog::installed_or_bundled().names();
    let picker = pick_list(Some(v.draft_font.to_string()), families, |s: &String| {
        s.clone()
    })
    .graphite()
    .on_select(PrefMsg::DraftFont)
    .padding([v.text_scale.spacing.s, v.text_scale.spacing.m])
    .width(Length::Fill);
    row_with(
        t!(i18n, ids::PREFERENCES_APPEARANCE_UI_FONT),
        vec![restart_pill(t, i18n)],
        t!(i18n, ids::PREFERENCES_APPEARANCE_UI_FONT_SHORT_HELP),
        picker.boxed(),
        t,
    )
}

fn ui_scale_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let percent = v.draft_ui_scale_percent;
    let control = row![
        slider(
            crate::ui_scale::UI_SCALE_MIN_PERCENT..=crate::ui_scale::UI_SCALE_MAX_PERCENT,
            percent,
            PrefMsg::DraftUiScalePercent,
        )
        .step(crate::ui_scale::UI_SCALE_STEP_PERCENT)
        .width(Length::Fill)
        .style(slider_style(t)),
        readout(
            t!(i18n, ids::PREFERENCES_APPEARANCE_UI_SCALE_VALUE, "percent" => u32::from(percent)),
            t,
        ),
    ]
    .spacing(v.text_scale.spacing.m)
    .align_y(Alignment::Center);
    row_with(
        t!(i18n, ids::PREFERENCES_APPEARANCE_UI_SCALE),
        Vec::new(),
        t!(i18n, ids::PREFERENCES_APPEARANCE_UI_SCALE_HELP),
        control.boxed(),
        t,
    )
}

/// Grid style: a captioned picker per editor, one above the other.
fn grid_style_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let choices = Choice::named(GridStyle::ALL, grid_style_label, i18n);
    let control = column![
        style_picker(
            t!(i18n, ids::PREFERENCES_APPEARANCE_GRID_STYLE_SCHEMATIC),
            v.draft_grid_style,
            choices.clone(),
            PrefMsg::DraftGridStyle,
            (t, v.text_scale),
        ),
        style_picker(
            t!(i18n, ids::PREFERENCES_APPEARANCE_GRID_STYLE_SYMBOL),
            v.draft_symbol_grid_style,
            choices,
            PrefMsg::DraftSymbolGridStyle,
            (t, v.text_scale),
        ),
    ]
    .spacing(v.text_scale.spacing.xs)
    .width(Length::Fill);
    row_with(
        t!(i18n, ids::PREFERENCES_APPEARANCE_GRID_STYLE_LABEL),
        Vec::new(),
        t!(i18n, ids::PREFERENCES_APPEARANCE_GRID_STYLE_HELP),
        control.boxed(),
        t,
    )
}

fn style_picker<'a>(
    caption: Localized,
    current: GridStyle,
    choices: Vec<Choice<GridStyle>>,
    on_select: fn(GridStyle) -> PrefMsg,
    (t, scale): (&ThemeTokens, TextScale),
) -> Element<'a, PrefMsg> {
    let ink4 = tokens::resolve(t).ink4;
    row![
        text(caption)
            .size(scale.type_scale.caption)
            .color(ink4)
            .width(Length::Fixed(grid_caption_width(scale))),
        pick_list(
            chosen(&choices, &current),
            choices,
            |choice: &Choice<GridStyle>| choice.label.clone(),
        )
        .graphite()
        .on_select(move |choice: Choice<GridStyle>| on_select(choice.value))
        .width(Length::Fill),
    ]
    .spacing(scale.spacing.m)
    .align_y(Alignment::Center)
    .boxed()
}

/// The symbol editor's default grid: the grid presets, picked by label.
fn symbol_grid_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let current = GRID_SIZES_MM
        .iter()
        .zip(GRID_SIZE_LABELS.iter())
        .find(|(mm, _)| (**mm - v.draft_symbol_grid_size_mm).abs() < 0.001)
        .map(|(_, label)| *label);
    let picker = pick_list(current, GRID_SIZE_LABELS, |label: &&'static str| {
        label.to_string()
    })
    .graphite()
    .on_select(|label: &'static str| {
        let mm = GRID_SIZES_MM
            .iter()
            .zip(GRID_SIZE_LABELS.iter())
            .find(|(_, l)| **l == label)
            .map(|(mm, _)| *mm)
            .unwrap_or(1.27);
        PrefMsg::DraftSymbolGridSize(mm)
    })
    .width(Length::Fill);
    row_with(
        t!(i18n, ids::PREFERENCES_APPEARANCE_SYMBOL_GRID_LABEL),
        Vec::new(),
        t!(i18n, ids::PREFERENCES_APPEARANCE_SYMBOL_GRID_HELP),
        picker.boxed(),
        t,
    )
}

fn pin_selection_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let control = segmented_choice(
        vec![
            (
                PinSelectionMode::PinOnly,
                t!(i18n, ids::PREFERENCES_PIN_SELECTION_PIN_ONLY),
            ),
            (
                PinSelectionMode::TextAndPin,
                t!(i18n, ids::PREFERENCES_PIN_SELECTION_TEXT_AND_PIN),
            ),
        ],
        v.draft_symbol_pin_selection,
        t,
        PrefMsg::DraftSymbolPinSelection,
    );
    row_with(
        t!(i18n, ids::PREFERENCES_APPEARANCE_PIN_SELECTION_LABEL),
        Vec::new(),
        t!(i18n, ids::PREFERENCES_APPEARANCE_PIN_SELECTION_SHORT_HELP),
        control,
        t,
    )
}

fn gpu_render_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    // "Experimental" stays while GPU parity is unconfirmed on hardware; the
    // known gaps are closed (see the `scene::order` parity tests).
    row_with(
        t!(i18n, ids::PREFERENCES_APPEARANCE_GPU_RENDER_LABEL),
        vec![tone_pill(
            t!(i18n, ids::PREFERENCES_PILL_EXPERIMENTAL),
            PillTone::Info,
            t,
        )],
        t!(i18n, ids::PREFERENCES_APPEARANCE_GPU_RENDER_HELP),
        toggle(v.draft_pcb_gpu_render, t, PrefMsg::DraftPcbGpuRender),
        t,
    )
}

fn antialiasing_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    row_with(
        t!(i18n, ids::PREFERENCES_APPEARANCE_ANTIALIASING),
        vec![restart_pill(t, i18n)],
        t!(i18n, ids::PREFERENCES_APPEARANCE_ANTIALIASING_SHORT_HELP),
        toggle(v.draft_antialiasing, t, PrefMsg::DraftAntialiasing),
        t,
    )
}

fn wheel_mode_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let control = segmented_choice(
        vec![
            (WheelMode::Zoom, t!(i18n, ids::PREFERENCES_WHEEL_MODE_ZOOM)),
            (
                WheelMode::Scroll,
                t!(i18n, ids::PREFERENCES_WHEEL_MODE_SCROLL),
            ),
        ],
        v.draft_wheel_mode,
        t,
        PrefMsg::DraftWheelMode,
    );
    row_with(
        t!(i18n, ids::PREFERENCES_WHEEL_MODE_LABEL),
        Vec::new(),
        t!(i18n, ids::PREFERENCES_WHEEL_MODE_SHORT_HELP),
        control,
        t,
    )
}

fn layer_switcher_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    use crate::layer_strip_prefs::LayerSwitcher;
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let control = segmented_choice(
        vec![
            (
                LayerSwitcher::Strip,
                t!(i18n, ids::PREFERENCES_LAYER_SWITCHER_STRIP),
            ),
            (
                LayerSwitcher::Dropdown,
                t!(i18n, ids::PREFERENCES_LAYER_SWITCHER_DROPDOWN),
            ),
        ],
        v.draft_layer_switcher,
        t,
        PrefMsg::DraftLayerSwitcher,
    );
    row_with(
        t!(i18n, ids::PREFERENCES_LAYER_SWITCHER_LABEL),
        Vec::new(),
        t!(i18n, ids::PREFERENCES_LAYER_SWITCHER_HELP),
        control,
        t,
    )
}

fn selected_segment_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    use signex_types::theme::SelectedSegmentLook;
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let control = segmented_choice(
        vec![
            (
                SelectedSegmentLook::Neutral,
                t!(i18n, ids::PREFERENCES_SELECTED_SEGMENT_NEUTRAL),
            ),
            (
                SelectedSegmentLook::Accent,
                t!(i18n, ids::PREFERENCES_SELECTED_SEGMENT_ACCENT),
            ),
        ],
        v.draft_selected_segment,
        t,
        PrefMsg::DraftSelectedSegment,
    );
    setting_row(
        SettingRow {
            label: t!(i18n, ids::PREFERENCES_SELECTED_SEGMENT_LABEL),
            pills: Vec::new(),
            help: Some(help_text_marked(selected_segment_help_runs(i18n), t)),
            control,
            error: None,
        },
        t,
    )
}

/// The Selected option help cut into runs with the two looks in bold, as the
/// segmented control names them (mockup row 144). A translation that words a
/// look differently keeps that part plain.
fn selected_segment_help_runs(i18n: &I18n) -> Vec<(Localized, bool)> {
    let neutral = t!(i18n, ids::PREFERENCES_SELECTED_SEGMENT_NEUTRAL);
    let accent = t!(i18n, ids::PREFERENCES_SELECTED_SEGMENT_ACCENT);
    t!(i18n, ids::PREFERENCES_SELECTED_SEGMENT_HELP).runs_marking(&[&neutral, &accent])
}

/// The catalog name of an Active bar size.
fn active_bar_size_label(size: ActiveBarSize) -> MessageId {
    match size {
        ActiveBarSize::Small => ids::PREFERENCES_ACTIVE_BAR_SIZE_SMALL,
        ActiveBarSize::Medium => ids::PREFERENCES_ACTIVE_BAR_SIZE_MEDIUM,
        ActiveBarSize::Large => ids::PREFERENCES_ACTIVE_BAR_SIZE_LARGE,
    }
}

/// Active bar size (#2710): Small, Medium or Large, applied on Save.
fn active_bar_size_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let choices = ActiveBarSize::ALL
        .into_iter()
        .map(|size| (size, t!(i18n, active_bar_size_label(size))))
        .collect();
    let control = segmented_choice(
        choices,
        v.draft_active_bar_size,
        t,
        PrefMsg::DraftActiveBarSize,
    );
    row_with(
        t!(i18n, ids::PREFERENCES_ACTIVE_BAR_SIZE_LABEL),
        Vec::new(),
        t!(i18n, ids::PREFERENCES_ACTIVE_BAR_SIZE_HELP),
        control,
        t,
    )
}

fn trackpad_pan_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    row_with(
        t!(i18n, ids::PREFERENCES_APPEARANCE_TRACKPAD_PAN),
        Vec::new(),
        t!(i18n, ids::PREFERENCES_APPEARANCE_TRACKPAD_PAN_SHORT_HELP),
        toggle(v.draft_trackpad_pan, t, PrefMsg::DraftTrackpadPan),
        t,
    )
}

fn zoom_speed_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let percent = v.draft_zoom_step_percent;
    let control = row![
        slider(
            crate::canvas::Camera::ZOOM_STEP_PERCENT_MIN
                ..=crate::canvas::Camera::ZOOM_STEP_PERCENT_MAX,
            percent,
            PrefMsg::DraftZoomStepPercent,
        )
        .width(Length::Fill)
        .style(slider_style(t)),
        readout(
            t!(
                i18n,
                ids::PREFERENCES_APPEARANCE_ZOOM_STEP_VALUE,
                "percent" => u32::from(percent)
            ),
            t,
        ),
    ]
    .spacing(v.text_scale.spacing.m)
    .align_y(Alignment::Center);
    row_with(
        t!(i18n, ids::PREFERENCES_APPEARANCE_ZOOM_SPEED),
        Vec::new(),
        t!(i18n, ids::PREFERENCES_APPEARANCE_ZOOM_SPEED_HELP),
        control.boxed(),
        t,
    )
}

/// Where the minimize / maximize / close buttons go, with the restart note
/// when the drafted choice changes how macOS creates the window.
fn window_buttons_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    let mut help = column![help_text(
        t!(i18n, ids::PREFERENCES_APPEARANCE_WINDOW_BUTTONS_HELP),
        t
    )]
    .spacing(v.text_scale.spacing.xs);
    if v.window_controls_restart_note {
        help = help.push(help_text(
            t!(i18n, ids::PREFERENCES_APPEARANCE_RESTART_NOTE),
            t,
        ));
    }
    let picker = pick_list(
        Some(v.draft_window_controls_placement),
        WindowControlsPlacement::ALL,
        |placement: &WindowControlsPlacement| placement.to_string(),
    )
    .graphite()
    .on_select(PrefMsg::DraftWindowControlsPlacement)
    .width(Length::Fill);
    setting_row(
        SettingRow {
            label: t!(i18n, ids::PREFERENCES_APPEARANCE_WINDOW_BUTTONS),
            pills: Vec::new(),
            help: Some(help.boxed()),
            control: picker.boxed(),
            error: None,
        },
        t,
    )
}

fn remember_geometry_row<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n) = (v.panel_tokens, v.i18n);
    row_with(
        t!(i18n, ids::PREFERENCES_APPEARANCE_REMEMBER_GEOMETRY),
        Vec::new(),
        t!(
            i18n,
            ids::PREFERENCES_APPEARANCE_REMEMBER_GEOMETRY_SHORT_HELP
        ),
        toggle(
            v.draft_remember_window_geometry,
            t,
            PrefMsg::DraftRememberWindowGeometry,
        ),
        t,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mockup row 144: the Selected option help states both looks
    /// (2026-11-21) and that it drives every selected chip, row, tab and
    /// cell in both themes, the segmented control in Graphite Dark only
    /// (#3245, 2026-11-28).
    #[test]
    fn the_selected_option_help_states_both_looks() {
        let help = I18n::en_us().message_plain(ids::PREFERENCES_SELECTED_SEGMENT_HELP, &[]);
        for needle in [
            "every selected chip, row, tab and cell",
            "#E9E6DF with dark text in Graphite Light",
            "#3D4047 with text #FFFFFF in Graphite Dark",
            "Accent: fill #C2552D, text #FFFFFF",
            "segmented control follows in Graphite Dark only",
            "Graphite Light keeps its own segmented chip",
        ] {
            assert!(help.contains(needle), "{needle:?} not in {help:?}");
        }
    }

    /// Mockup row 144: the Selected option help bolds the two looks it
    /// explains and keeps the whole sentence.
    #[test]
    fn the_selected_option_help_bolds_the_two_looks() {
        let i18n = I18n::en_us();
        let runs: Vec<(String, bool)> = selected_segment_help_runs(&i18n)
            .into_iter()
            .map(|(run, is_mark)| (run.into_string(), is_mark))
            .collect();
        let joined: String = runs.iter().map(|(run, _)| run.as_str()).collect();
        assert_eq!(
            joined,
            i18n.message_plain(ids::PREFERENCES_SELECTED_SEGMENT_HELP, &[])
        );
        let marked: Vec<&str> = runs
            .iter()
            .filter(|(_, is_mark)| *is_mark)
            .map(|(run, _)| run.as_str())
            .collect();
        assert!(marked.starts_with(&["Neutral", "Accent"]), "{marked:?}");
        assert!(
            marked.iter().all(|run| ["Neutral", "Accent"].contains(run)),
            "{marked:?}"
        );
    }

    /// The settings under one section heading, in page order.
    fn section_items(section: Section) -> Vec<PageItem> {
        PAGE_LAYOUT
            .iter()
            .skip_while(|&&item| item != PageItem::Heading(section))
            .skip(1)
            .take_while(|item| !matches!(item, PageItem::Heading(_)))
            .copied()
            .collect()
    }

    /// Mockup row 144: Layer switcher is a Canvas row, after Pin selection
    /// and before GPU Render; Navigation ends with Zoom speed.
    #[test]
    fn the_layer_switcher_sits_in_canvas_between_pin_selection_and_gpu_render() {
        assert_eq!(
            section_items(Section::Canvas),
            vec![
                PageItem::GridStyle,
                PageItem::GridPreview,
                PageItem::SymbolGrid,
                PageItem::PinSelection,
                PageItem::LayerSwitcher,
                PageItem::HardwareAcceleration,
                PageItem::GpuRender,
                PageItem::Antialiasing,
            ]
        );
        assert_eq!(
            section_items(Section::Navigation),
            vec![
                PageItem::WheelMode,
                PageItem::TrackpadPan,
                PageItem::ZoomSpeed,
            ]
        );
    }

    /// Mockup row 144: the sections read Look, Canvas, Navigation, Window and
    /// every setting appears once.
    #[test]
    fn the_appearance_sections_follow_the_mockup_order() {
        let headings: Vec<Section> = PAGE_LAYOUT
            .iter()
            .filter_map(|item| match item {
                PageItem::Heading(section) => Some(*section),
                _ => None,
            })
            .collect();
        assert_eq!(
            headings,
            vec![
                Section::Look,
                Section::Canvas,
                Section::Navigation,
                Section::Window,
            ]
        );
        for (i, item) in PAGE_LAYOUT.iter().enumerate() {
            assert!(
                !PAGE_LAYOUT[i + 1..].contains(item),
                "{item:?} appears twice"
            );
        }
        assert_eq!(
            section_items(Section::Look),
            vec![
                PageItem::ThemeCards,
                PageItem::Font,
                PageItem::UiScale,
                PageItem::TextSize,
                PageItem::SelectedSegment,
                PageItem::ActiveBarSize,
            ]
        );
        assert_eq!(
            section_items(Section::Window),
            vec![PageItem::WindowButtons, PageItem::RememberGeometry]
        );
    }

    /// #2710: the Active bar size control offers Small, Medium and Large in
    /// that order, each under its catalog name.
    #[test]
    fn the_active_bar_size_offers_small_medium_and_large() {
        let en = I18n::en_us();
        let names: Vec<String> = ActiveBarSize::ALL
            .iter()
            .map(|&size| en.message_plain(active_bar_size_label(size), &[]))
            .collect();
        assert_eq!(names, ["Small", "Medium", "Large"]);
        assert_eq!(
            en.message_plain(ids::PREFERENCES_ACTIVE_BAR_SIZE_LABEL, &[]),
            "Active bar size"
        );
    }

    /// The grid style names read as the `Display` names the pickers showed.
    #[test]
    fn grid_style_names_keep_their_english() {
        let en = I18n::en_us();
        let names: Vec<String> = GridStyle::ALL
            .iter()
            .map(|&style| en.message_plain(grid_style_label(style), &[]))
            .collect();
        let shown: Vec<String> = GridStyle::ALL.iter().map(|s| s.to_string()).collect();
        assert_eq!(names, shown);
    }
}
