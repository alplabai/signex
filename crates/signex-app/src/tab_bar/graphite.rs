//! Graphite look of the document tab strip (mockup row 5): square tabs with a mono
//! kind code, an accent dirty dot, a read-only pill, an 18 px close button
//! and the project name on the right. Legacy themes never reach these
//! helpers.

#[cfg(test)]
use iced::Background;
use iced::widget::{Widget, container, row, space, stack, svg};
use iced::{Color, Element, Length, Padding};
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::tab_pill::{AccentPosition, TabPillStyle};
use signex_widgets::{button, text};

use super::TabMessage;
use crate::app::TabKind;
use crate::kit::{button_faces, inset, surface, svg_glyph};
use crate::styles::tokens::resolve;
use crate::styles::{ChromeMetrics, Radii, TypeScale, chrome_px, ti};

const TS: TypeScale = TypeScale::DEFAULT;

/// Side of the close button (18 px at the default base).
pub const CLOSE_SIZE: f32 = chrome_px(18.0 * 11.0 / 12.0);
/// Side of the cross drawn inside the close button (12 of 18 px, mockup row 5).
const CLOSE_CROSS: f32 = CLOSE_SIZE * 2.0 / 3.0;
/// Dirty dot diameter.
pub(super) const DIRTY_DOT: f32 = TS.body * 0.6;
/// Space between the parts of a tab.
pub(super) const TAB_GAP: f32 = TS.body * 0.5;
/// Padding before the kind code and after the close button (mockup row 5: 12 and 6).
pub(super) const TAB_PAD_LEFT: f32 = 12.0;
pub(super) const TAB_PAD_RIGHT: f32 = 6.0;
/// Space around the project name at the strip's right end.
pub(super) const NAME_PAD_X: f32 = 12.0;
/// Side padding and height of the read-only pill.
pub(super) const PILL_PAD_X: f32 = 6.0;
const PILL_H: f32 = 16.0;

pub(super) const CLOSE_CROSS_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.4" stroke-linecap="round"><path d="M4.5 4.5l7 7M11.5 4.5l-7 7"/></svg>"##;

/// Height of the strip.
pub fn strip_height() -> f32 {
    ChromeMetrics::DEFAULT.tab_strip
}

/// Short mono label of a document kind.
pub fn kind_glyph(kind: &TabKind) -> signex_i18n::MessageId {
    use signex_i18n::ids;
    match kind {
        TabKind::Schematic => ids::PANELS_TAB_KIND_SCHEMATIC,
        TabKind::Pcb => ids::PANELS_TAB_KIND_PCB,
        TabKind::PolygonManager => ids::POLYGON_MANAGER_TAB_KIND,
        TabKind::LengthMatching => ids::LENGTH_MATCHING_TAB_KIND,
        TabKind::SymbolEditor(_) => ids::PANELS_TAB_KIND_SYMBOL,
        TabKind::FootprintEditor(_) => ids::PANELS_TAB_KIND_FOOTPRINT,
        TabKind::GerberViewer => ids::GERBER_VIEWER_TAB_KIND,
        TabKind::LibraryBrowser(_) => ids::PANELS_TAB_KIND_LIBRARY,
        TabKind::ComponentEditor(_) => ids::PANELS_TAB_KIND_COMPONENT,
        TabKind::Project(_) => ids::PANELS_TAB_KIND_PROJECT,
        TabKind::Rules(_) => ids::RULES_TAB_KIND,
        TabKind::LayerStack => ids::PCB_STACK_TAB_KIND,
        TabKind::PinTable => ids::EDITORS_PIN_TABLE_TAB_KIND,
        TabKind::VariantManager(_) => ids::VARIANT_MANAGER_TAB_KIND,
        TabKind::OutputJob => ids::PANELS_TAB_KIND_OUTPUT_JOB,
        TabKind::DesignChecklist(_) => ids::CHECKLIST_TAB_KIND,
        TabKind::BlockDiagram(_) => ids::BLOCK_DIAGRAM_TAB_KIND,
        TabKind::Notebook(_) | TabKind::DesignReport(_) => ids::NOTEBOOK_TAB_KIND,
        TabKind::BomStudio(_) => ids::PANELS_TAB_KIND_BOM_STUDIO,
    }
}

/// Side of a kind glyph (the body size).
pub(super) const KIND_GLYPH: f32 = TS.body;

/// The glyph a document page tab shows in place of its text kind code (mockup
/// rows 105, 107, 114): layers for the Layer Stack, tune for Length Matching,
/// a file for an Output Job. Other kinds keep their code.
pub(super) fn kind_icon(kind: &TabKind) -> Option<&'static [u8]> {
    match kind {
        TabKind::LayerStack => Some(include_bytes!("../../assets/icons/status/layers.svg")),
        TabKind::LengthMatching => Some(include_bytes!("../../assets/icons/chrome/sliders.svg")),
        TabKind::OutputJob => Some(include_bytes!("../../assets/icons/chrome/file.svg")),
        _ => None,
    }
}

/// A `side` px glyph tinted `ink`: the one place the tab strip tints an icon.
pub(super) fn glyph<M: 'static>(handle: svg::Handle, side: f32, ink: Color) -> Element<'static, M> {
    svg(handle)
        .width(side)
        .height(side)
        .style(svg_glyph::glyph_ink(ink))
        .boxed()
}

/// The kind mark of a tab: its glyph where it has one, else the mono code,
/// both in `ink`.
fn kind_mark(kind: &TabKind, ink: Color, i18n: &signex_i18n::I18n) -> Element<'static, TabMessage> {
    match kind_icon(kind) {
        Some(bytes) => glyph(svg::Handle::from_memory(bytes), KIND_GLYPH, ink),
        None => text(signex_i18n::t!(i18n, kind_glyph(kind)))
            .size(TS.caption)
            .color(ink)
            .font(mono())
            .boxed(),
    }
}

/// The mono family of the kind code.
pub(super) fn mono() -> iced::Font {
    crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
}

/// Pill colours: the active tab is the `panel` fill, the others are clear
/// so the strip shows through. A dragged tab takes the `selected` fill.
pub fn pill_style(
    tokens: &ThemeTokens,
    is_active: bool,
    is_dragging: bool,
    is_last: bool,
) -> TabPillStyle {
    // The 2 px active marker is the ink, not the copper accent.
    let accent = ti(tokens.text);
    let fill = if is_dragging {
        resolve(tokens).selected
    } else if is_active {
        ti(tokens.panel_bg)
    } else {
        Color::TRANSPARENT
    };
    TabPillStyle {
        fill,
        border: ti(tokens.border),
        accent,
        is_active,
        is_last,
        accent_position: AccentPosition::Top,
    }
}

/// The 18 px close button: a cross that gets a `hover` fill.
fn close_button(tokens: &ThemeTokens, index: usize, ink: Color) -> Element<'static, TabMessage> {
    let hover = ti(tokens.hover);
    let cross = glyph::<TabMessage>(svg::Handle::from_memory(CLOSE_CROSS_SVG), CLOSE_CROSS, ink);
    button(
        container(cross)
            .width(CLOSE_SIZE)
            .height(CLOSE_SIZE)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding(Padding::ZERO)
    .style(close_style(hover))
    .on_press(TabMessage::CloseClicked(index))
    .boxed()
}

/// The close button's fill: none at rest, `hover` while hovered or pressed.
/// The shared tab close face (#4125), the one extensions take.
fn close_style(hover: Color) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    button_faces::tab_close_with_hover(hover)
}

fn dirty_dot(tokens: &ThemeTokens) -> Element<'static, TabMessage> {
    let accent = ti(tokens.accent);
    container(space::horizontal())
        .width(DIRTY_DOT)
        .height(DIRTY_DOT)
        .style(surface::rounded_fill(Some(accent), DIRTY_DOT / 2.0))
        .boxed()
}

/// The "read-only" pill (`panels-tab-read-only`): caption text in `ink3` on
/// the `sunken` fill, fully rounded.
fn read_only_pill(tokens: &ThemeTokens, i18n: &signex_i18n::I18n) -> Element<'static, TabMessage> {
    let r = resolve(tokens);
    let fill = r.sunken;
    container(
        text(signex_i18n::t!(
            i18n,
            signex_i18n::ids::PANELS_TAB_READ_ONLY
        ))
        .size(TS.caption)
        .color(r.ink3),
    )
    .padding(inset::horizontal(PILL_PAD_X))
    .height(PILL_H)
    .align_y(iced::alignment::Vertical::Center)
    .style(surface::rounded_fill(Some(fill), Radii::GRAPHITE.pill))
    .boxed()
}

/// What a tab shows besides its title.
pub struct TabFace<'t> {
    pub index: usize,
    pub kind: &'t TabKind,
    pub title: String,
    pub is_active: bool,
    /// The tab in flight: its text takes the `selected` inks.
    pub is_dragging: bool,
    pub is_dirty: bool,
    pub read_only: bool,
    /// A pinned Project tab: a pin stands where the close button would.
    pub pinned: bool,
    /// The theme, for the pin glyph.
    pub theme: ThemeId,
}

/// The pin a pinned tab shows in the close button's square, so the tab
/// keeps its width; it takes no press, the tab menu unpins and closes.
fn pin_mark(theme: ThemeId, ink: Color) -> Element<'static, TabMessage> {
    let pin = glyph::<TabMessage>(crate::icons::icon_start_pin(theme), CLOSE_CROSS, ink);
    container(pin)
        .width(CLOSE_SIZE)
        .height(CLOSE_SIZE)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .boxed()
}

/// The inks of a tab (mockup row 5): the title in `ink2`, `ink` when active; the kind
/// code and the close cross in `ink4`.
pub(super) fn tab_inks(tokens: &ThemeTokens, is_active: bool) -> (Color, Color) {
    let title = if is_active {
        ti(tokens.text)
    } else {
        ti(tokens.text_secondary)
    };
    (title, resolve(tokens).ink4)
}

/// The inside of one tab: kind code, title, accent dirty dot, the read-only
/// pill, close button (a pin on a pinned tab).
pub fn tab_inner(
    face: TabFace<'_>,
    tokens: &ThemeTokens,
    i18n: &signex_i18n::I18n,
) -> Element<'static, TabMessage> {
    let (title_ink, quiet_ink) = if face.is_dragging {
        let r = resolve(tokens);
        (r.selected_ink, r.selected_ink_muted)
    } else {
        tab_inks(tokens, face.is_active)
    };
    let mut content = row![
        kind_mark(face.kind, quiet_ink, i18n),
        text(signex_i18n::UserText::new(face.title))
            .size(TS.body)
            .color(title_ink)
            .boxed(),
    ]
    .spacing(TAB_GAP)
    .align_y(iced::Alignment::Center);
    if face.is_dirty {
        content = content.push(dirty_dot(tokens));
    }
    if face.read_only {
        content = content.push(read_only_pill(tokens, i18n));
    }
    content = content.push(if face.pinned {
        pin_mark(face.theme, quiet_ink)
    } else {
        close_button(tokens, face.index, quiet_ink)
    });
    container(content)
        .padding(iced::Padding {
            left: TAB_PAD_LEFT,
            right: TAB_PAD_RIGHT,
            ..iced::Padding::ZERO
        })
        .height(strip_height())
        .align_y(iced::alignment::Vertical::Center)
        .boxed()
}

/// Wrap the tab row `tabs` into the strip: the `bg` band with a 1 px
/// baseline under the tabs (the active tab's fill covers it, so it joins the
/// panel below), then `trailing` (the Find a tab field and the "+N" button,
/// each when shown) and the project name in caption `ink4` at the right.
pub fn strip<'a>(
    tabs: Element<'a, TabMessage>,
    trailing: Option<Element<'a, TabMessage>>,
    project_name: Option<&str>,
    tokens: &ThemeTokens,
) -> Element<'a, TabMessage> {
    let line = ti(tokens.border);
    let baseline = container(space::horizontal())
        .width(Length::Fill)
        .height(1)
        .style(surface::fill(Some(line)));
    let baseline_layer = container(baseline)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(iced::alignment::Vertical::Bottom);

    let mut top =
        row![container(tabs).width(Length::Fill).boxed()].align_y(iced::Alignment::Center);
    if let Some(more) = trailing {
        top = top.push(more);
    }
    if let Some(name) = project_name {
        top = top.push(
            container(
                text(signex_i18n::UserText::new(name.to_owned()))
                    .size(TS.caption)
                    .color(resolve(tokens).ink4),
            )
            .padding(inset::horizontal(NAME_PAD_X))
            .boxed(),
        );
    }
    let bg = ti(tokens.bg);
    container(stack![baseline_layer, top])
        .width(Length::Fill)
        .height(strip_height())
        .style(surface::fill(Some(bg)))
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::TabKind;
    use signex_types::theme::{ThemeId, theme_tokens};
    use std::path::PathBuf;

    #[test]
    fn every_tab_kind_has_a_three_letter_glyph() {
        let kinds = [
            (TabKind::Schematic, "SCH"),
            (TabKind::Pcb, "PCB"),
            (TabKind::SymbolEditor(PathBuf::new()), "SYM"),
            (TabKind::FootprintEditor(PathBuf::new()), "FPT"),
            (TabKind::LibraryBrowser(PathBuf::new()), "LIB"),
        ];
        let en = signex_i18n::I18n::en_us();
        for (kind, want) in kinds {
            assert_eq!(signex_i18n::t!(en, kind_glyph(&kind)).into_string(), want);
        }
    }

    #[test]
    fn only_the_active_tab_is_filled() {
        let t = theme_tokens(ThemeId::GraphiteLight);
        let active = pill_style(&t, true, false, false);
        let idle = pill_style(&t, false, false, false);
        assert_eq!(active.fill, ti(t.panel_bg));
        assert_eq!(idle.fill, Color::TRANSPARENT);
        assert_eq!(strip_height(), 34.0);
    }

    /// Mockup row 5: an idle title in `ink2`, the active one in `ink`; the kind code
    /// stays `ink4` on both, in Graphite Light and Dark.
    #[test]
    fn tab_inks_follow_the_mock() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            assert_eq!(tab_inks(&t, true), (ti(t.text), resolve(&t).ink4));
            assert_eq!(
                tab_inks(&t, false),
                (ti(t.text_secondary), resolve(&t).ink4)
            );
        }
    }

    #[test]
    fn the_strip_is_exactly_the_strip_height() {
        use iced::advanced::Widget as _;
        let t = theme_tokens(ThemeId::GraphiteDark);
        let el = strip(
            space::horizontal().boxed(),
            None,
            Some("Sensor node rev B"),
            &t,
        );
        assert_eq!(el.size().height, Length::Fixed(34.0));
    }

    /// The close cross fills only on hover and press, in every built-in
    /// theme; Graphite gives hover and press the same fill.
    #[test]
    fn close_button_hover_and_pressed_differ_from_rest() {
        use iced::widget::button::Status;
        for &id in ThemeId::BUILTINS {
            let tokens = theme_tokens(id);
            let style = close_style(ti(tokens.hover));
            let theme = iced::Theme::Dark;
            let active = style(&theme, Status::Active);
            let hovered = style(&theme, Status::Hovered);
            let pressed = style(&theme, Status::Pressed);
            assert!(active.background.is_none(), "{id:?}");
            assert_eq!(
                hovered.background,
                Some(Background::Color(ti(tokens.hover))),
                "{id:?}"
            );
            assert_ne!(hovered.background, active.background, "{id:?}");
            assert_ne!(pressed.background, active.background, "{id:?}");
        }
    }

    /// #4125: the tab close face extensions take is the one the tab bar
    /// draws its cross with, every style value in every state and theme.
    #[test]
    fn the_extension_tab_close_face_is_the_tab_bars() {
        use crate::extension::kit::button_faces::tab_close;
        use iced::widget::button::Status;
        let states = [
            Status::Active,
            Status::Hovered,
            Status::Pressed,
            Status::Disabled,
        ];
        for &id in ThemeId::BUILTINS {
            let tokens = theme_tokens(id);
            let (public, bar) = (tab_close(&tokens), close_style(ti(tokens.hover)));
            for status in states {
                let theme = iced::Theme::Dark;
                assert_eq!(
                    public(&theme, status),
                    bar(&theme, status),
                    "{id:?} {status:?}"
                );
            }
        }
    }

    /// The 2 px active marker is the ink, not the copper accent, in Graphite
    /// Light and Dark (T1).
    #[test]
    fn the_active_marker_is_ink_not_accent() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let style = pill_style(&t, true, false, false);
            assert_eq!(style.accent, ti(t.text), "{id:?}");
            assert_ne!(style.accent, ti(t.accent), "{id:?}");
        }
    }

    /// The Layer Stack, Length Matching and Output Job tabs draw a glyph in
    /// place of their text code (T16); the others keep the code.
    #[test]
    fn page_tabs_draw_a_glyph_in_place_of_the_kind_code() {
        use crate::layout_probe::lay_out_texts;
        let t = theme_tokens(ThemeId::GraphiteLight);
        let i18n = signex_i18n::I18n::en_us();
        let texts = |kind: &TabKind| -> Vec<String> {
            let face = TabFace {
                index: 0,
                kind,
                title: "x".into(),
                is_active: false,
                is_dirty: false,
                read_only: false,
                pinned: false,
                theme: ThemeId::GraphiteLight,
                is_dragging: false,
            };
            lay_out_texts(tab_inner(face, &t, &i18n), iced::Size::new(400.0, 34.0))
                .into_iter()
                .map(|t| t.text)
                .collect()
        };
        for (kind, code) in [
            (TabKind::LayerStack, "STK"),
            (TabKind::LengthMatching, "LEN"),
            (TabKind::OutputJob, "OUT"),
        ] {
            assert!(kind_icon(&kind).is_some(), "{kind:?}");
            assert!(!texts(&kind).iter().any(|s| s == code), "{code}");
        }
        assert!(kind_icon(&TabKind::Schematic).is_none());
        assert!(texts(&TabKind::Schematic).iter().any(|s| s == "SCH"));
    }

    /// Mockup row 5: a pinned tab shows a pin where the close button is. The
    /// tab keeps its width and a click on the pin closes nothing.
    #[test]
    fn a_pinned_tab_has_a_pin_in_place_of_the_close_button() {
        use crate::layout_probe::{messages_on_click_at, root_size};
        let t = theme_tokens(ThemeId::GraphiteLight);
        let i18n = signex_i18n::I18n::en_us();
        let kind = TabKind::Schematic;
        let face = |pinned| TabFace {
            index: 0,
            kind: &kind,
            title: "power.snxsch".into(),
            is_active: true,
            is_dirty: false,
            read_only: false,
            pinned,
            theme: ThemeId::GraphiteLight,
            is_dragging: false,
        };
        let window = iced::Size::new(800.0, 34.0);
        let open = root_size(tab_inner(face(false), &t, &i18n), window);
        let pinned = root_size(tab_inner(face(true), &t, &i18n), window);
        assert_eq!(open, pinned);
        let close_at = iced::Point::new(
            open.width - TAB_PAD_RIGHT - CLOSE_SIZE / 2.0,
            open.height / 2.0,
        );
        let clicked = |pinned| {
            messages_on_click_at(tab_inner(face(pinned), &t, &i18n), window, None, close_at)
        };
        let closes = |sent: Vec<TabMessage>| {
            sent.iter()
                .any(|m| matches!(m, TabMessage::CloseClicked(_)))
        };
        assert!(closes(clicked(false)), "the open tab's cross closes it");
        assert!(!closes(clicked(true)), "the pin closes nothing");
    }

    /// The dirty dot is smaller than the label it sits beside, the close
    /// button and the label's line box fit the strip, and the strip is a
    /// whole number of pixels so the chrome below starts on a pixel boundary.
    #[test]
    fn the_tab_parts_fit_the_strip_and_the_strip_is_whole_pixels() {
        const {
            assert!(DIRTY_DOT > 0.0 && DIRTY_DOT < TS.body);
            assert!(CLOSE_CROSS <= CLOSE_SIZE);
            assert!(PILL_H <= CLOSE_SIZE);
        }
        assert!(CLOSE_SIZE <= strip_height());
        assert!(TS.body * 1.3 <= strip_height());
        assert_eq!(strip_height(), strip_height().round());
    }
}
