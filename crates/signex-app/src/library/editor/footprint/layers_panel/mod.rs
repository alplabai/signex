//! Footprint Layers panel: the layers grouped by board side, an eye toggle
//! and a colour swatch per layer, and the "Show all" / "Top side only"
//! shortcuts. Each board layer the footprint's graphics on other layers use
//! gets a row of its own in its side's group, shown only while used (#3133),
//! and the panel also lists Mechanical 1 to 4 and Notes as draw layers
//! (#3205). A click on a row's name makes it the layer the drawing tools draw
//! on; the eye keeps its own press. A pure view over the panel context; every
//! press is a `PanelMsg` that the dock handler forwards to the editor.

use iced::widget::{Column, container, row};
use iced::{Background, Border, Color, Element, Length, Theme, Widget as _};
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_types::pcb_layer::PcbLayer;
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, text};

use super::layers::{FpLayer, FpSide, OtherLayerRow};
use crate::panels::{PanelContext, PanelMsg};
use crate::styles::{Radii, Spacing, TypeScale, ti, tokens::resolve};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Side of a layer colour swatch.
const SWATCH: f32 = TS.body;
/// Width of the eye button.
const EYE_WIDTH: f32 = TS.title * 1.6;

/// Render the panel for the active footprint editor.
pub fn view<'a>(ctx: &'a PanelContext) -> Element<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let i18n = &*ctx.i18n;
    let ink = ti(tokens.text);
    let muted = ti(tokens.text_secondary);
    let Some(fp) = ctx.footprint_editor.as_ref() else {
        return container(
            text(t!(i18n, ids::EDITORS_LAYERS_NO_FOOTPRINT))
                .size(TS.caption)
                .color(muted),
        )
        .padding([6.0, SP.m])
        .width(Length::Fill)
        .boxed();
    };
    let radius = Radii::GRAPHITE.control;

    let actions = row![
        action_button(
            t!(i18n, ids::EDITORS_LAYERS_SHOW_ALL),
            PanelMsg::FpEditorLayersShowAllClicked,
            ink,
            radius,
        ),
        action_button(
            t!(i18n, ids::EDITORS_LAYERS_TOP_SIDE_ONLY),
            PanelMsg::FpEditorLayersTopSideOnlyClicked,
            ink,
            radius,
        ),
    ]
    .spacing(SP.s);

    let mut col: Column<Element<'a, PanelMsg>> = Column::new().spacing(SP.s).width(Length::Fill);
    col = col.push(
        container(actions)
            .padding([SP.m, SP.m])
            .width(Length::Fill)
            .boxed(),
    );
    for side in FpSide::ORDER {
        col = col.push(
            container(text(t!(i18n, side.heading())).size(TS.section).color(muted))
                .padding([SP.s, SP.m])
                .width(Length::Fill)
                .boxed(),
        );
        for layer in FpLayer::ORDER.iter().filter(|l| l.side() == *side) {
            let face = RowFace {
                eye: layer.standard_name().to_string(),
                colour: layer.color(),
                name: t!(i18n, layer.message()).into(),
                id: layer.standard_name().to_string(),
                pick: Some(layer.board_layer()),
            };
            col = col.push(layer_row(
                face,
                fp.layer_visibility.get(*layer),
                fp.draw_layer,
                tokens,
                i18n,
            ));
        }
        for other in fp.other_layers.iter().filter(|r| r.side == *side) {
            col = col.push(layer_row(
                other_face(other, i18n),
                other.visible,
                fp.draw_layer,
                tokens,
                i18n,
            ));
        }
    }
    col.boxed()
}

/// What a layer row shows: the eye's message payload, the swatch colour,
/// the display name and the layer's id in the file.
struct RowFace {
    eye: String,
    colour: Color,
    name: Label<'static>,
    id: String,
    /// The board layer a click on the row makes the draw layer; `None` for
    /// a layer id this build does not know.
    pick: Option<PcbLayer>,
}

/// The row of a board layer the graphics on other layers use: the board's
/// name for a layer this build knows, else the id as written.
fn other_face(row: &OtherLayerRow, i18n: &I18n) -> RowFace {
    let name: Label<'static> = match row.layer {
        Some(layer) => crate::pcb_canvas::layer_style::role_layer_name(i18n, layer).into(),
        None => UserText::new(row.id.clone()).into(),
    };
    RowFace {
        eye: row.id.clone(),
        colour: row.colour,
        name,
        id: row.id.clone(),
        pick: row.layer,
    }
}

/// One layer: eye, swatch, display name and the id in the file.
fn layer_row<'a>(
    face: RowFace,
    visible: bool,
    draw_layer: PcbLayer,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, PanelMsg> {
    let ink = ti(tokens.text);
    let muted = resolve(tokens).ink3;
    let swatch_colour = face.colour;
    let label_ink = if visible { ink } else { muted };
    let radius = Radii::GRAPHITE.control;

    let eye = button(
        text(t!(
            i18n,
            if visible {
                ids::EDITORS_LAYERS_EYE_SHOWN
            } else {
                ids::EDITORS_LAYERS_EYE_HIDDEN
            }
        ))
        .size(TS.label)
        .color(label_ink)
        .align_x(iced::alignment::Horizontal::Center),
    )
    .width(Length::Fixed(EYE_WIDTH))
    .padding([SP.xs, 0.0])
    .on_press(PanelMsg::FpEditorLayerEyeClicked(face.eye))
    .style(move |_: &Theme, status| button::Style {
        background: match status {
            button::Status::Hovered => Some(Background::Color(Color { a: 0.08, ..ink })),
            _ => None,
        },
        text_color: label_ink,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    });

    let swatch = container(iced::widget::Space::new())
        .width(Length::Fixed(SWATCH))
        .height(Length::Fixed(SWATCH))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(if visible {
                swatch_colour
            } else {
                Color {
                    a: 0.35,
                    ..swatch_colour
                }
            })),
            border: Border {
                width: 1.0,
                color: Color {
                    a: 0.5,
                    ..swatch_colour
                },
                radius: 2.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });

    // A click on the rest of the row makes it the draw layer (#3205); the
    // draw layer's row is tinted.
    let active = face.pick.is_some() && face.pick == Some(draw_layer);
    let name = row![
        swatch.boxed(),
        text(face.name).size(TS.body).color(label_ink).boxed(),
        text(UserText::new(face.id))
            .size(TS.caption)
            .font(crate::fonts::iced_font_for_family(
                crate::fonts::CHROME_MONO_FONT,
            ))
            .color(muted)
            .boxed(),
    ]
    .spacing(SP.m)
    .align_y(iced::Alignment::Center);
    let mut pick = button(name)
        .width(Length::Fill)
        .padding([SP.xs, 0.0])
        .style(move |_: &Theme, status| button::Style {
            background: match (active, status) {
                (true, _) => Some(Background::Color(Color { a: 0.16, ..ink })),
                (false, button::Status::Hovered) => {
                    Some(Background::Color(Color { a: 0.08, ..ink }))
                }
                _ => None,
            },
            text_color: label_ink,
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        });
    if let Some(layer) = face.pick {
        pick = pick.on_press(PanelMsg::FpEditorDrawLayerPicked(layer));
    }

    container(
        row![eye.boxed(), pick.boxed()]
            .spacing(SP.m)
            .align_y(iced::Alignment::Center),
    )
    .padding([0.0, SP.m])
    .width(Length::Fill)
    .boxed()
}

/// A bordered text button of the panel's action row.
fn action_button<'a>(
    label: Localized,
    msg: PanelMsg,
    ink: Color,
    radius: f32,
) -> Element<'a, PanelMsg> {
    button(text(label).size(TS.body).color(ink))
        .padding([SP.s, SP.l])
        .on_press(msg)
        .style(move |_: &Theme, status| button::Style {
            background: Some(Background::Color(Color {
                a: if status == button::Status::Hovered {
                    0.10
                } else {
                    0.03
                },
                ..ink
            })),
            text_color: ink,
            border: Border {
                width: 1.0,
                color: Color { a: 0.2, ..ink },
                radius: radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        })
        .boxed()
}
