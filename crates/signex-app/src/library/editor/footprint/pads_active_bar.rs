//! Pads-mode Active Bar — floating tool row for the footprint editor
//! when the editor is in [`EditorMode::Normal`].
//!
//! The Pads-mode tools: Select ([`selection_items`], at the end of the
//! bar's selection group) and Place Pad / Place Via / Place String
//! ([`placement_items`], at the start of its placement group). The mode
//! switch (Sketch / Pads / 3D) is the floating overlay
//! [`mode_switcher_overlay`].

use iced::widget::{container, row};
use iced::{Border, Length, Theme, Widget};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use crate::styles::{Spacing, TypeScale};
use signex_widgets::active_bar::{ActiveBarButton, ActiveBarIcon, ActiveBarItem};
use signex_widgets::theme_ext;

use crate::app::FootprintDocument;
use crate::icons;
use crate::library::editor::footprint::state::{EditorMode, PadsTool};
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};

/// Height of one control of an editor bar: a mode segment, and the
/// caption bar's buttons (mockup rows 187 and 179, `.seg > span` and
/// `.btn.sm`: 22 px).
pub(crate) const EDITOR_BAR_CONTROL_HEIGHT: f32 = crate::styles::chrome_px(22.0 * 11.0 / 12.0);

/// The footprint editor bar (Graphite mockup row 187): the two-state
/// Footprint / Sketch switch at its left, the 3D toggle beside it, then
/// `trailing` (the sketch info caption and Parameters in Sketch mode), alone
/// at the canvas's top right just under the Active Bar's band, so the two
/// never overlap at any width (the 3D view, which has no DOF chips). Beside
/// the chips the bar goes into their row instead (`standalone::dof_chip`).
/// The band is that of an Active Bar drawn at `bar_size`.
pub fn mode_switcher_overlay<'a>(
    editor: &'a FootprintDocument,
    tokens: &'a ThemeTokens,
    i18n: &signex_i18n::I18n,
    trailing: Option<iced::Element<'a, LibraryMessage>>,
    bar_size: crate::active_bar::ActiveBarSize,
) -> iced::Element<'a, LibraryMessage> {
    let band = crate::active_bar::bar_band_bottom(&bar_size.metrics());
    container(iced::widget::column![
        iced::widget::Space::new().height(band),
        mode_switcher_bar(editor, tokens, i18n, trailing)
    ])
    .padding([0.0, Spacing::default().m])
    .align_x(iced::alignment::Horizontal::Right)
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

/// The framed footprint editor bar of [`mode_switcher_overlay`], unplaced.
pub fn mode_switcher_bar<'a>(
    editor: &'a FootprintDocument,
    tokens: &'a ThemeTokens,
    i18n: &signex_i18n::I18n,
    trailing: Option<iced::Element<'a, LibraryMessage>>,
) -> iced::Element<'a, LibraryMessage> {
    use crate::library::editor::footprint::state::mode::ModeSwitch;
    use crate::styles::Radii;
    use iced::widget::{button as button_style, container as container_style};
    use iced::{Alignment, Background, Shadow, Vector};

    const SEGMENT_H: f32 = EDITOR_BAR_CONTROL_HEIGHT;

    // One segment: the lit one on the field fill with ink, a small shadow
    // and medium weight, the other in ink3 on the sunken track.
    fn segment<'b>(
        mode: EditorMode,
        on: bool,
        msg: LibraryMessage,
        tokens: &ThemeTokens,
        i18n: &signex_i18n::I18n,
    ) -> iced::Element<'b, LibraryMessage> {
        let r = crate::styles::tokens::resolve(tokens);
        let hover = crate::styles::tokens::hover_overlay(tokens);
        let ink = if on {
            theme_ext::text_primary(tokens)
        } else {
            r.ink3
        };
        let mut label = text(signex_i18n::t!(i18n, mode.switch_label()))
            .size(TypeScale::default().body)
            .color(ink);
        if on {
            label = label.font(iced::Font {
                weight: iced::font::Weight::Medium,
                ..signex_widgets::ui_font::regular()
            });
        }
        button(container(label).center_y(Length::Fixed(SEGMENT_H)))
            .padding([0.0, Spacing::default().m])
            .on_press(msg)
            .style(move |_: &Theme, status| button_style::Style {
                background: if on {
                    Some(Background::Color(r.field))
                } else if status == button_style::Status::Hovered {
                    Some(Background::Color(hover))
                } else {
                    None
                },
                border: Border {
                    radius: Radii::GRAPHITE.small.into(),
                    ..Border::default()
                },
                shadow: if on {
                    Shadow {
                        color: r.shadow,
                        offset: Vector::new(0.0, 1.0),
                        blur_radius: 2.0,
                    }
                } else {
                    Shadow::default()
                },
                ..button_style::Style::default()
            })
            .boxed()
    }

    // The 3D toggle, as tall as the segment track: accent while on.
    fn toggle_3d<'b>(
        on: bool,
        msg: LibraryMessage,
        tokens: &ThemeTokens,
        i18n: &signex_i18n::I18n,
    ) -> iced::Element<'b, LibraryMessage> {
        let (ts, sp) = (TypeScale::default(), Spacing::default());
        let r = crate::styles::tokens::resolve(tokens);
        let ink = theme_ext::text_primary(tokens);
        let label_ink = if on {
            crate::styles::tokens::on_accent(tokens)
        } else {
            ink
        };
        let label = text(signex_i18n::t!(i18n, EditorMode::View3d.switch_label()))
            .size(ts.body)
            .color(label_ink);
        let toggle = button(container(label).center_y(Length::Fixed(SEGMENT_H + 2.0 * sp.xs)))
            .padding([0.0, sp.m])
            .on_press(msg)
            .style(chip_style(tokens, on))
            .boxed();
        let tip = text(signex_i18n::t!(
            i18n,
            signex_i18n::ids::EDITORS_MODE_3D_TOOLTIP
        ))
        .size(ts.caption)
        .color(ink);
        let tip = container(tip).padding([sp.xs, sp.s]).style(
            signex_widgets::active_bar_dropdown::tooltip_style(r.raised, r.line_strong),
        );
        signex_widgets::tooltip(toggle, tip, signex_widgets::tooltip::Position::Bottom).boxed()
    }

    let sp = Spacing::default();
    let switch = ModeSwitch::of(editor.gui.state.mode, editor.gui.state.mode_before_3d);
    let send = |mode: EditorMode| LibraryMessage::PrimitiveEditorEvent {
        path: editor.path.clone(),
        msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SetMode(mode)),
    };
    let mut segments = row![].spacing(sp.xs).align_y(Alignment::Center);
    for mode in ModeSwitch::SEGMENTS {
        segments = segments.push(segment(mode, switch.is_lit(mode), send(mode), tokens, i18n));
    }
    let sunken = crate::styles::tokens::resolve(tokens).sunken;
    let segments =
        container(segments)
            .padding(sp.xs)
            .style(move |_: &Theme| container_style::Style {
                background: Some(Background::Color(sunken)),
                border: Border {
                    radius: Radii::GRAPHITE.control.into(),
                    ..Border::default()
                },
                ..container_style::Style::default()
            });
    // A click on the toggle goes back to the mode 3D was entered from.
    let toggle = toggle_3d(switch.is_3d_on, send(switch.toggle_target), tokens, i18n);

    let mut bar = row![segments, toggle]
        .spacing(sp.m)
        .align_y(Alignment::Center);
    if let Some(trailing) = trailing {
        bar = bar.push(trailing);
    }
    let fill = theme_ext::to_color(&tokens.panel_bg);
    let line = theme_ext::border_color(tokens);
    container(bar)
        .padding([sp.xs, sp.s])
        .style(move |_: &Theme| container_style::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                width: 1.0,
                radius: Radii::GRAPHITE.card.into(),
                color: line,
                ..Border::default()
            },
            ..container_style::Style::default()
        })
        .boxed()
}

/// One Pads-mode tool button, selected while `tool` is the armed tool.
fn tool_button(
    editor: &FootprintDocument,
    icon: ActiveBarIcon,
    tooltip: &str,
    tool: PadsTool,
) -> ActiveBarItem<LibraryMessage> {
    ActiveBarItem::Button(ActiveBarButton {
        icon,
        tooltip: tooltip.to_string(),
        enabled: true,
        selected: editor.gui.state.pads_tool == tool,
        on_press: Some(LibraryMessage::PrimitiveEditorEvent {
            path: editor.path.clone(),
            msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SetPadsTool(tool)),
        }),
        ..ActiveBarButton::default()
    })
}

/// The Pads-mode Select tool, the default tool.
pub fn selection_items(
    editor: &FootprintDocument,
    theme_id: signex_types::theme::ThemeId,
) -> Vec<ActiveBarItem<LibraryMessage>> {
    vec![tool_button(
        editor,
        ActiveBarIcon::Svg(icons::icon_select(theme_id)),
        "Select",
        PadsTool::Select,
    )]
}

/// The Pads-mode place tools: arm one, then click empty canvas to drop a
/// pad, a through-hole via or silk-layer text. Pure graphics live in
/// Sketch mode; a hole is a pad `kind` set in the Properties panel.
pub fn placement_items(
    editor: &FootprintDocument,
    _theme_id: signex_types::theme::ThemeId,
) -> Vec<ActiveBarItem<LibraryMessage>> {
    vec![
        tool_button(
            editor,
            ActiveBarIcon::Glyph("\u{25CF}"), // ●
            "Place Pad — click empty canvas to drop pads",
            PadsTool::PlacePad,
        ),
        tool_button(
            editor,
            ActiveBarIcon::Glyph("\u{25CE}"), // ◎ — annular ring glyph
            "Place Via — click empty canvas to drop a through-hole via",
            PadsTool::PlaceVia,
        ),
        tool_button(
            editor,
            ActiveBarIcon::Glyph("T"),
            "Place String — click empty canvas to drop text on the draw layer",
            PadsTool::PlaceString,
        ),
    ]
}

/// Declared width of the draw layer indicator slot. Stated, not measured:
/// the bar measures itself without a layout pass (see
/// [`ActiveBarItem::Custom`]); the name is clipped to it.
pub(crate) const DRAW_LAYER_W: f32 = TypeScale::DEFAULT.body * 14.0;

/// The read-only indicator of the layer the drawing tools draw on (#3205):
/// its colour swatch and name. The layer is changed by clicking a row of the
/// Layers panel, so this slot takes no press.
pub fn draw_layer_item(
    editor: &FootprintDocument,
    tokens: &ThemeTokens,
    i18n: &signex_i18n::I18n,
) -> ActiveBarItem<LibraryMessage> {
    let (ts, sp) = (TypeScale::DEFAULT, Spacing::DEFAULT);
    let layer = editor.gui.state.draw_layer;
    let name = crate::library::editor::footprint::layers::draw_layer_name(i18n, layer);
    let name_text = name.clone().into_string();
    let colour = crate::pcb_canvas::layer_style::board_layer_colour(layer);
    let ink = theme_ext::text_primary(tokens);
    let swatch = container(iced::widget::Space::new())
        .width(Length::Fixed(ts.body))
        .height(Length::Fixed(ts.body))
        .style(move |_: &Theme| container::Style {
            background: Some(iced::Background::Color(colour)),
            border: Border {
                radius: 2.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let tip = i18n.message(
        signex_i18n::ids::EDITORS_FOOTPRINT_DRAW_LAYER_TIP,
        &[("layer", name_text.as_str().into())],
    );
    let chip = container(
        row![swatch, text(name).size(ts.body).color(ink)]
            .spacing(sp.s)
            .align_y(iced::Alignment::Center),
    )
    .padding([sp.xs, sp.s])
    .width(Length::Fixed(DRAW_LAYER_W))
    .clip(true);
    let r = crate::styles::tokens::resolve(tokens);
    let tip = container(text(tip).size(ts.caption).color(ink))
        .padding([sp.xs, sp.s])
        .style(signex_widgets::active_bar_dropdown::tooltip_style(
            r.raised,
            r.line_strong,
        ));
    ActiveBarItem::custom(
        container(signex_widgets::tooltip(
            chip,
            tip,
            signex_widgets::tooltip::Position::Bottom,
        ))
        .width(Length::Fixed(DRAW_LAYER_W))
        .boxed(),
        DRAW_LAYER_W,
    )
}

/// The Pads-mode tools alone (Select, a divider, the place tools) through
/// [`signex_widgets::active_bar::view`], at the Active bar `size`.
pub fn view<'a>(
    editor: &'a FootprintDocument,
    theme_id: signex_types::theme::ThemeId,
    tokens: &'a ThemeTokens,
    size: crate::active_bar::ActiveBarSize,
) -> iced::Element<'a, LibraryMessage> {
    let mut items = selection_items(editor, theme_id);
    items.push(ActiveBarItem::Separator);
    items.extend(placement_items(editor, theme_id));
    signex_widgets::active_bar::view(items, tokens, &size.metrics())
}

type ChipStyle = Box<dyn Fn(&Theme, iced::widget::button::Status) -> iced::widget::button::Style>;

/// Mode / tab chip: accent fill when `active`, outline otherwise.
fn chip_style(tokens: &ThemeTokens, active: bool) -> ChipStyle {
    if active {
        Box::new(crate::styles::accent_button(tokens))
    } else {
        Box::new(crate::styles::outline_button(tokens))
    }
}
