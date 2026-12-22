//! Dock rendering: region tab strips, collapsed rails, and floating panels.

use iced::widget::{Column, Widget, canvas, container, mouse_area, row};
use iced::{Color, Element, Length, Rectangle, Renderer, Theme};
use signex_i18n::{ids, t};
use signex_widgets::{button, raw, text};

use super::graphite;
use super::measure;
use super::tab_fit;
use super::types::*;
use crate::extension::points::{PanelBodyMode, PanelChrome, PanelTabStrip};
use crate::icons;
use crate::kit::{Panel, PanelBody, PanelTabs, TabsEdge, inset};
use crate::panels::components_panel::details::symbol_canvas::SheetGrid;
use crate::panels::{self, PanelKind};
use crate::styles::{self, Spacing, TypeScale};

/// Default type / spacing scales; equal to the old literals at the default size.
const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// The body `kit::panel` draws for `kind`: the Library and Components panels,
/// an extension's panel and the rest, each with the scroller it needs. The
/// docked region, the floating card and the detached window share it.
pub(crate) fn panel_body<'a>(
    kind: PanelKind,
    ctx: &'a panels::PanelContext,
    library: &'a crate::library::LibraryState,
    extensions: &'a crate::extension::ExtensionHost,
    grid: SheetGrid,
) -> PanelBody<'a, DockMessage> {
    match kind {
        // The Library panel, and its alias rows should one ever be docked,
        // are drawn by the library subsystem.
        PanelKind::Library | PanelKind::SchLibrary | PanelKind::FootprintLibrary => {
            PanelBody::Own(crate::library::panel::view(library, ctx))
        }
        // Three mount sources (Project / Installed / Global) read through
        // `library_state` directly, not through the legacy `PanelContext`.
        PanelKind::Components => PanelBody::Own(
            panels::components_panel::view(library, ctx, &ctx.tokens, grid)
                .map(DockMessage::Library)
                .boxed(),
        ),
        // Favorites (#3504) scrolls its own list under a fixed search, as
        // Components does.
        PanelKind::Favorites => PanelBody::Own(
            panels::favorites::view(library, ctx)
                .map(DockMessage::Library)
                .boxed(),
        ),
        // The kit scrolls an extension's body, so rows below the fold are
        // reachable docked, floating and in its own window; a body
        // registered as `Fill` gets the panel's height, clipped (#4039).
        PanelKind::Extension(_) => panel_body_with(kind, ctx, library, extensions, grid).0,
        _ => panels::panel_body(kind, ctx).map(DockMessage::Panel),
    }
}

/// [`panel_body`], and the header content of an extension panel that draws
/// its own (`PanelChrome::OwnHeader`) and gave one: the caller lays it out
/// in the bar with the controls of its place. `None` for every other panel,
/// and for one that gave no header, which gets the title row.
pub(crate) fn panel_body_with<'a>(
    kind: PanelKind,
    ctx: &'a panels::PanelContext,
    library: &'a crate::library::LibraryState,
    extensions: &'a crate::extension::ExtensionHost,
    grid: SheetGrid,
) -> (PanelBody<'a, DockMessage>, Option<Element<'a, DockMessage>>) {
    let PanelKind::Extension(panel) = kind else {
        return (panel_body(kind, ctx, library, extensions, grid), None);
    };
    let now = extensions.agent_connections();
    let cx = crate::extension::ViewContext::new(&ctx.tokens, &ctx.i18n, now)
        .with_text_scale(ctx.text_scale);
    let (header, content) = if has_own_header(extensions, kind) {
        extensions.view_panel_header(panel, cx)
    } else {
        (None, extensions.view_panel(panel, cx))
    };
    let content = content.map(DockMessage::Extension).boxed();
    let body = match extension_body_mode(extensions, panel) {
        PanelBodyMode::Fill => PanelBody::Own(content),
        PanelBodyMode::Scrolled => PanelBody::Scrolled {
            content,
            scroll_id: None,
        },
    };
    let header = header.map(|h| h.into_content().map(DockMessage::Extension).boxed());
    (body, header)
}

/// The collapse icon of the region at `position`.
fn collapse_icon(
    position: PanelPosition,
    tid: signex_types::theme::ThemeId,
) -> iced::widget::svg::Handle {
    match position {
        PanelPosition::Left => icons::icon_collapse_left(tid),
        PanelPosition::Right => icons::icon_collapse_right(tid),
        PanelPosition::Bottom => icons::icon_collapse_down(tid),
    }
}

/// The icon actions the active panel puts in its title bar, each with its
/// tooltip; one with no message is drawn disabled. A detached panel window
/// draws the same ones, but not the ⋯ menu (`with_menu`): the menu opens
/// in the main window only, as the document pane ⋯ menu does.
pub(crate) fn title_actions<'a>(
    kind: PanelKind,
    ctx: &panels::PanelContext,
    with_menu: bool,
) -> Vec<Element<'a, DockMessage>> {
    let mut actions: Vec<_> = panels::title_actions(kind, ctx)
        .into_iter()
        .map(|action| {
            let on_press = action.on_press.map(DockMessage::Panel);
            (action.icon, action.tip, on_press)
        })
        .collect();
    if with_menu && panels::has_title_menu(kind, ctx) {
        actions.push((
            icons::icon_log_more(ctx.theme_id),
            t!(ctx.i18n, ids::PANELS_TITLE_MORE),
            Some(DockMessage::TitleMenuRequested(kind)),
        ));
    }
    actions
        .into_iter()
        .map(|(icon, tip, on_press)| {
            crate::kit::tooltip(
                crate::kit::icon_button(&ctx.tokens, icon, on_press),
                tip,
                &ctx.tokens,
                iced::widget::tooltip::Position::Bottom,
            )
        })
        .collect()
}

/// Boxed button style of a rail tab.
type TabStyleFn = Box<dyn Fn(&Theme, button::Status) -> button::Style>;

impl DockArea {
    pub(crate) fn view_region<'a>(
        &'a self,
        position: PanelPosition,
        ctx: &'a panels::PanelContext,
        library: &'a crate::library::LibraryState,
        extensions: &'a crate::extension::ExtensionHost,
        grid: SheetGrid,
    ) -> Element<'a, DockMessage> {
        let region = match position {
            PanelPosition::Left => &self.left,
            PanelPosition::Right => &self.right,
            PanelPosition::Bottom => &self.bottom,
        };

        if region.panels.is_empty() {
            // raw: an empty spacer, no text.
            return container(text(raw(""))).width(0).boxed();
        }

        if region.collapsed {
            return self.view_rail(position, region, ctx);
        }

        // ── Flat tabs with an accent underline ──
        // Every tab is shown: when the natural widths do not fit the strip,
        // the wider tabs shrink and their labels end in an ellipsis
        // (`tab_fit::fit_widths`), so no tab is cut at the strip edge.
        let tab_strip = iced::widget::responsive(move |size| {
            let font = crate::fonts::iced_font_for_family(&ctx.ui_font_name);
            let natural: Vec<f32> = region
                .panels
                .iter()
                .map(|panel| tab_natural_width(*panel, ctx, font))
                .collect();
            let widths = tab_fit::fit_widths(&natural, size.width);
            let mut tab_row = row![].align_y(iced::Alignment::End).height(Length::Fill);

            // Last visible panel index drives the `is_last` flag so
            // adjacent tabs share their L/R borders and the rightmost
            // tab actually closes off with a right edge.
            let last_panel_idx = region.panels.len().saturating_sub(1);
            let (tab_size, tab_pad) = (TS.body, graphite::TAB_PAD);
            for (i, panel) in region.panels.iter().enumerate() {
                let squeezed = (widths[i] < natural[i]).then_some(widths[i]);
                let label = t!(ctx.i18n, panel.message());
                let is_active = i == region.active;
                let is_last = i == last_panel_idx;

                // Visual feedback while dragging: the source tab takes the
                // `selected` fill and ink so the user sees which tab they
                // grabbed.
                let is_dragging_this =
                    matches!(self.tab_drag, Some((p, src)) if p == position && src == i);
                let text_c = if is_dragging_this {
                    styles::tokens::resolve(&ctx.tokens).selected_ink
                } else if is_active {
                    styles::ti(ctx.tokens.text)
                } else {
                    styles::ti(ctx.tokens.text_secondary)
                };
                let is_hovered =
                    matches!(self.hovered_tab, Some((p, idx)) if p == position && idx == i);
                // No manual width — Iced's layout engine measures the text.
                // The accent underline is done via bottom-padding on an outer
                // container whose background is the accent color, avoiding
                // Length::Fill which would expand the tab to the panel width.
                // Shared `signex_widgets::TabPill` custom widget — same
                // rounded-top + 3-sided border + accent underline that the
                // document tab bar uses. Panel tabs and document tabs stay
                // visually in lockstep — the accent line is drawn by
                // `TabPill` itself from `accent` + `is_active` below.
                // Ink marker, not the copper accent.
                let accent = graphite::tab_marker(&ctx.tokens);
                let fill = if is_dragging_this {
                    styles::tokens::resolve(&ctx.tokens).selected
                } else {
                    // The active tab merges into the panel fill.
                    let panel = styles::ti(ctx.tokens.panel_bg);
                    if is_active {
                        panel
                    } else if is_hovered {
                        styles::tokens::hover_overlay(&ctx.tokens)
                    } else {
                        iced::Color { a: 0.0, ..panel }
                    }
                };
                let pill_style = signex_widgets::tab_pill::TabPillStyle {
                    fill,
                    border: styles::ti(ctx.tokens.border),
                    accent,
                    is_active,
                    is_last,
                    // Panel tabs sit at the top of each dock region but
                    // visually hang from the strip baseline that runs
                    // ABOVE the panel content — so the accent stripe
                    // belongs at the top of the pill and the rounded
                    // corners flip to the bottom. Inverse of doc tabs.
                    accent_position: signex_widgets::tab_pill::AccentPosition::Top,
                };
                // F27 — pin the panel-tab label to a single line. Without
                // `Wrapping::None` iced word-wraps "SCH Library" onto two
                // lines whenever the dock area squeezes the tab — which
                // happens any time the panel column is in its default
                // ~240 px width with several panels in the strip.
                let mut label_text = text(label)
                    .size(tab_size)
                    .color(text_c)
                    .wrapping(iced::widget::text::Wrapping::None);
                if squeezed.is_some() {
                    label_text = label_text
                        .width(Length::Fill)
                        .ellipsis(iced::widget::text::Ellipsis::End);
                }
                let tab_content: Element<'_, DockMessage> = match graphite::tab_badge(*panel, ctx) {
                    Some((count, tone)) => row![
                        label_text.boxed(),
                        container(
                            text(t!(ctx.i18n, ids::PANELS_DOCK_TAB_COUNT, "count" => count))
                                .size(TS.caption)
                                .boxed(),
                        )
                        .padding(inset::horizontal(SP.s))
                        .style(styles::pill(&ctx.tokens, tone))
                        .boxed(),
                    ]
                    .spacing(SP.s)
                    .align_y(iced::Alignment::Center)
                    .boxed(),
                    None => label_text.boxed(),
                };
                let mut inner = container(tab_content)
                    .padding([SP.s, tab_pad])
                    .height(Length::Fill)
                    .align_y(iced::Alignment::Center);
                if let Some(width) = squeezed {
                    inner = inner.width(width).clip(true);
                }
                let tab = mouse_area(
                    signex_widgets::tab_pill::TabPill::new(inner.boxed(), pill_style).square(true),
                )
                .on_enter(DockMessage::TabHoverEnter(position, i))
                .on_exit(DockMessage::TabHoverExit(position, i))
                .on_press(DockMessage::TabDragStart(position, i))
                .on_release(DockMessage::TabClick(position, i))
                .on_right_press(DockMessage::TabContextMenuRequested(position, i));

                // A squeezed tab ends its label in an ellipsis; the whole
                // name shows in a tooltip (#2468).
                if squeezed.is_some() {
                    let tip = container(text(t!(ctx.i18n, panel.message())).size(tab_size))
                        .padding([SP.xs, SP.s])
                        .style(styles::context_menu(&ctx.tokens));
                    tab_row = tab_row.push(
                        signex_widgets::tooltip(tab, tip, iced::widget::tooltip::Position::Bottom)
                            .boxed(),
                    );
                } else {
                    tab_row = tab_row.push(tab.boxed());
                }
            }
            tab_row.boxed()
        })
        .boxed();

        // Collapse and close, after the panel's own actions in the title bar.
        let tid = ctx.theme_id;
        let collapse_icon = collapse_icon(position, tid);
        let close_btn = crate::kit::icon_button(
            &ctx.tokens,
            icons::icon_close(tid),
            Some(DockMessage::ClosePanel(position, region.active)),
        );
        let collapse_btn = crate::kit::icon_button(
            &ctx.tokens,
            collapse_icon,
            Some(DockMessage::ToggleCollapse(position)),
        );

        // Title of the currently active panel — drawn in the top bar
        // so the user can see the panel name without scanning the tab
        // row.
        let active_title: signex_widgets::Label<'_> = match region.panels.get(region.active) {
            Some(p) => t!(ctx.i18n, p.message()).into(),
            None => signex_i18n::UserText::new(String::new()).into(),
        };
        let mut actions: Vec<Element<'a, DockMessage>> = Vec::new();
        if let Some(panel) = region.panels.get(region.active) {
            actions.extend(open_library_button(*panel, ctx));
            actions.extend(title_actions(*panel, ctx, true));
        }
        actions.push(collapse_btn);
        actions.push(close_btn);

        let (body, header) = match region.panels.get(region.active) {
            Some(panel) => panel_body_with(*panel, ctx, library, extensions, grid),
            // raw: an empty spacer, no text.
            None => (PanelBody::Own(text(raw("")).boxed()), None),
        };

        // Projects panel foot: the one-line last commit caption.
        let footer = shows_last_commit(position, region.panels.get(region.active))
            .then(|| panels::graphite::last_commit_line(ctx))
            .flatten()
            .map(|line| line.map(DockMessage::Panel).boxed());
        // A panel with its own header gets one row: its content, then the
        // host's controls. Without a header the title row is the host's.
        // A lone panel registered `HiddenWhenAlone` drops the strip (#4151).
        let tabs = if shows_tab_strip(&region.panels, extensions) {
            PanelTabs::Strip(tab_strip)
        } else {
            PanelTabs::None
        };
        let mut panel = match header {
            Some(content) => Panel::untitled(actions, body).header(content),
            None => Panel::new(active_title, body).actions(actions),
        }
        .tabs(tabs, TabsEdge::Bottom);
        if let Some(active) = region.panels.get(region.active) {
            panel = with_pointer(panel, *active);
        }
        if let Some(footer) = footer {
            panel = panel.footer(footer);
        }
        crate::kit::panel(&ctx.tokens, panel)
    }

    fn view_rail<'a>(
        &'a self,
        position: PanelPosition,
        region: &'a DockRegion,
        ctx: &'a panels::PanelContext,
    ) -> Element<'a, DockMessage> {
        // Collapsed panel: vertical tabs with full panel names
        // Each tab is a button with the panel name, stacked vertically
        let is_vertical = matches!(position, PanelPosition::Left | PanelPosition::Right);

        if is_vertical {
            let mut rail: Column<Element<'a, DockMessage>> = Column::new().spacing(SP.xs);

            // Expand button with SVG arrow
            let tid = ctx.theme_id;
            let expand_icon = match position {
                PanelPosition::Right => icons::icon_expand_right(tid),
                _ => icons::icon_expand_left(tid),
            };
            rail = rail.push(crate::kit::icon_button(
                &ctx.tokens,
                expand_icon,
                Some(DockMessage::ToggleCollapse(position)),
            ));

            for (i, panel) in region.panels.iter().enumerate() {
                let label = rail_label(*panel, &ctx.i18n);
                let is_active = i == region.active;
                let text_c = if is_active {
                    // The active tab is on the `selected` fill.
                    signex_widgets::theme_ext::selected_ink(&ctx.tokens)
                } else {
                    styles::ti(ctx.tokens.text_secondary)
                };

                // Canvas height = text pixel width (measured with the real
                // font) + 1× font size padding.
                let label_w = measure::text_width(&label, RAIL_FONT_SIZE);
                let tab_h = label_w + RAIL_FONT_SIZE;
                let tab_style: TabStyleFn =
                    Box::new(graphite::rail_tab(&ctx.tokens, position, is_active));

                rail = rail.push(
                    button(
                        canvas(RotatedLabel {
                            label,
                            color: text_c,
                        })
                        .width(Length::Fill)
                        .height(tab_h),
                    )
                    .padding(iced::Padding::ZERO)
                    .width(Length::Fill)
                    .on_press(DockMessage::SelectTab(position, i))
                    .style(tab_style)
                    .boxed(),
                );
            }

            container(rail)
                .width(graphite::RAIL_W)
                .height(Length::Fill)
                .padding([SP.s, SP.xs])
                .style(graphite::rail(&ctx.tokens, position))
                .boxed()
        } else {
            // Bottom panel collapsed: horizontal thin strip with tab labels
            let mut rail = row![].spacing(SP.xs);

            for (i, panel) in region.panels.iter().enumerate() {
                let label = t!(ctx.i18n, panel.message());
                let is_active = i == region.active;
                let text_c = if is_active {
                    // The active tab is on the `selected` fill.
                    signex_widgets::theme_ext::selected_ink(&ctx.tokens)
                } else {
                    styles::ti(ctx.tokens.text_secondary)
                };

                let tab_style: TabStyleFn =
                    Box::new(graphite::rail_tab(&ctx.tokens, position, is_active));
                rail = rail.push(
                    button(text(label).size(TS.caption).color(text_c))
                        .padding([SP.xs, SP.m])
                        .on_press(DockMessage::SelectTab(position, i))
                        .style(tab_style)
                        .boxed(),
                );
            }

            container(rail)
                .width(Length::Fill)
                .height(graphite::TAB_STRIP_H)
                .padding(inset::horizontal(SP.s))
                .center_y(graphite::TAB_STRIP_H)
                .style(graphite::rail(&ctx.tokens, position))
                .boxed()
        }
    }

    /// Render a single floating panel as an overlay element.
    pub(crate) fn view_floating_panel<'a>(
        &'a self,
        idx: usize,
        ctx: &'a panels::PanelContext,
        library: &'a crate::library::LibraryState,
        extensions: &'a crate::extension::ExtensionHost,
        grid: SheetGrid,
    ) -> Option<Element<'a, DockMessage>> {
        let fp = self.floating.get(idx)?;
        let kind = fp.kind;
        let label = t!(ctx.i18n, kind.message());

        // One radius-10 card around the same `kit::panel` the dock draws;
        // the title bar is the drag handle.
        let mut actions: Vec<Element<'a, DockMessage>> = Vec::new();
        actions.extend(open_library_button(kind, ctx));
        actions.extend(title_actions(kind, ctx, true));
        actions.push(crate::kit::icon_button(
            &ctx.tokens,
            icons::icon_close(ctx.theme_id),
            Some(DockMessage::DockFloating(idx)),
        ));
        let (body, header) = panel_body_with(kind, ctx, library, extensions, grid);
        // A panel with its own header gets one row: its content, then the
        // close. The row is the drag handle, as the title bar is, and the
        // content's own buttons keep their presses.
        let panel = match header {
            Some(content) => Panel::untitled(actions, body).header(content),
            None => Panel::new(label.into(), body).actions(actions),
        }
        // A release ends a drag only while one runs: a press on a control
        // starts none, and after the close `idx` may name another card.
        .on_title_drag(
            DockMessage::StartDragFloating(idx),
            fp.dragging.then_some(DockMessage::FloatingDragEnd(idx)),
        );
        let panel = with_pointer(panel, kind);
        let card = container(crate::kit::panel(&ctx.tokens, panel))
            .width(fp.width)
            .height(fp.height + graphite::TITLE_H)
            .clip(true)
            .style(graphite::floating_card(&ctx.tokens));
        Some(card.boxed())
    }
}

/// The Library panel's folder button in its title bar: Open Library…
/// (mockup row 119). `None` for every other panel.
fn open_library_button<'a>(
    panel: PanelKind,
    ctx: &panels::PanelContext,
) -> Option<Element<'a, DockMessage>> {
    if !matches!(
        panel,
        PanelKind::Library | PanelKind::SchLibrary | PanelKind::FootprintLibrary
    ) {
        return None;
    }
    let open = crate::kit::icon_button_of(
        &ctx.tokens,
        crate::library::panel::open_library_glyph(&ctx.tokens),
        Some(DockMessage::Library(
            crate::library::messages::LibraryMessage::OpenLibraryDialog,
        )),
    );
    Some(crate::kit::tooltip(
        open,
        t!(ctx.i18n, ids::LIBRARY_PANEL_OPEN_LIBRARY_ACTION),
        &ctx.tokens,
        iced::widget::tooltip::Position::Bottom,
    ))
}

/// How `panel`'s body is mounted: as its extension registered it, whichever
/// copy of the kind the dock holds (#4039).
fn extension_body_mode(
    extensions: &crate::extension::ExtensionHost,
    panel: crate::extension::points::ExtensionPanelKind,
) -> PanelBodyMode {
    extensions
        .panel(panel.key())
        .map_or(panel.body(), |registered| registered.body())
}

/// Whether `kind` is an extension panel that draws its own header, as its
/// extension registered it, whichever copy of the kind the dock holds. The
/// dock and the panel window both ask this.
pub(crate) fn has_own_header(
    extensions: &crate::extension::ExtensionHost,
    kind: PanelKind,
) -> bool {
    let PanelKind::Extension(panel) = kind else {
        return false;
    };
    let chrome = extensions
        .panel(panel.key())
        .map_or(panel.chrome(), |registered| registered.chrome());
    chrome == PanelChrome::OwnHeader
}

/// `panel` with its body reporting the pointer when `kind` is an extension
/// panel (#4151): the panel under the pointer is the one keys go to.
fn with_pointer(panel: Panel<'_, DockMessage>, kind: PanelKind) -> Panel<'_, DockMessage> {
    let PanelKind::Extension(extension) = kind else {
        return panel;
    };
    panel.on_body_hover(
        DockMessage::ExtensionPanelPointerEntered(extension.key()),
        DockMessage::ExtensionPanelPointerLeft(extension.key()),
    )
}

/// Whether an expanded region holding `panels` draws its tab strip: always,
/// unless its one panel is an extension panel registered
/// `PanelTabStrip::HiddenWhenAlone`, whichever copy of the kind the dock
/// holds (#4151).
fn shows_tab_strip(panels: &[PanelKind], extensions: &crate::extension::ExtensionHost) -> bool {
    let [PanelKind::Extension(panel)] = panels else {
        return true;
    };
    let tab_strip = extensions
        .panel(panel.key())
        .map_or(panel.tab_strip(), |registered| registered.tab_strip());
    tab_strip != PanelTabStrip::HiddenWhenAlone
}

/// The name of a collapsed panel on the side rail, in `i18n`'s language.
/// Drawn rotated on a canvas, so it is plain text, measured as drawn.
fn rail_label(panel: PanelKind, i18n: &signex_i18n::I18n) -> String {
    i18n.message_plain(panel.message(), &[])
}

/// Width a dock tab takes when nothing squeezes it: label, count chip and
/// side padding, measured in the UI font. One `SP.xs` of slack covers the
/// shaping difference between this measurement and the drawn text.
fn tab_natural_width(panel: PanelKind, ctx: &panels::PanelContext, font: iced::Font) -> f32 {
    let label = t!(ctx.i18n, panel.message()).to_string();
    let mut width = measure::text_width_in(&label, TS.body, font) + 2.0 * graphite::TAB_PAD;
    if let Some((count, _)) = graphite::tab_badge(panel, ctx) {
        let chip = t!(ctx.i18n, ids::PANELS_DOCK_TAB_COUNT, "count" => count).to_string();
        width += SP.s + measure::text_width_in(&chip, TS.caption, font) + 2.0 * SP.s;
    }
    width + SP.xs
}

/// Whether a dock region draws the last commit caption: only under the left
/// dock's Projects tab.
fn shows_last_commit(position: PanelPosition, active: Option<&PanelKind>) -> bool {
    position == PanelPosition::Left && active == Some(&PanelKind::Projects)
}

/// Font size for collapsed rail labels — every other dimension derives from this.
const RAIL_FONT_SIZE: f32 = TS.label;

/// Canvas program that draws rotated text (90° CW) for collapsed panel tabs.
struct RotatedLabel {
    label: String,
    color: Color,
}

impl canvas::Program<DockMessage> for RotatedLabel {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let cx = bounds.width / 2.0;
        let cy = bounds.height / 2.0;
        frame.translate(iced::Vector::new(cx, cy));
        frame.rotate(std::f32::consts::FRAC_PI_2); // 90° CW
        // After rotation, origin is at canvas center. Use center alignment
        // so the text is perfectly centered regardless of label length.
        frame.fill_text(canvas::Text {
            content: self.label.clone(),
            position: iced::Point::ORIGIN,
            color: self.color,
            size: iced::Pixels(RAIL_FONT_SIZE),
            font: signex_widgets::ui_font::regular(),
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..canvas::Text::default()
        });
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2059: a collapsed panel's rail name reads as `PanelKind::label` in
    /// en-US and follows the interface language.
    #[test]
    fn the_rail_names_follow_the_language() {
        let en = signex_i18n::I18n::en_us();
        let xa = signex_i18n::I18n::new(&signex_i18n::LanguagePref::Locale("en-XA".into()));
        for panel in [
            PanelKind::Projects,
            PanelKind::Properties,
            PanelKind::Messages,
            PanelKind::NetInspector,
        ] {
            assert_eq!(rail_label(panel, &en), panel.label());
            assert_ne!(rail_label(panel, &xa), panel.label());
        }
    }

    #[test]
    fn the_last_commit_caption_shows_under_the_left_projects_tab_only() {
        let projects = Some(&PanelKind::Projects);
        assert!(shows_last_commit(PanelPosition::Left, projects));
        assert!(!shows_last_commit(PanelPosition::Right, projects));
        assert!(!shows_last_commit(
            PanelPosition::Left,
            Some(&PanelKind::Navigator)
        ));
        assert!(!shows_last_commit(PanelPosition::Left, None));
    }
}
