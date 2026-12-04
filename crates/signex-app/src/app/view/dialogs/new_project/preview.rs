//! The preview pane: the board rules drawing, the board line, the stack-up
//! on the board ground, the sheet and the note.

use iced::widget::{Space, column, container, row};
use iced::{Alignment, Color, Element, Length, Theme, Widget as _};
use signex_i18n::{I18n, Localized, ids, t};
use signex_types::theme::{CanvasColors, ThemeId, ThemeTokens, theme_tokens};
use signex_widgets::text;

use super::{PREVIEW_W, SP, TS, board_rules};
use crate::app::new_project::{NewProjectMsg, NewProjectState};
use crate::styles::{Radii, ti, tokens};

/// Width of a stack-up bar.
pub(super) const BAR_W: f32 = 120.0;
/// Tallest the stack-up shows before it scrolls.
const STACK_MAX_H: f32 = 300.0;

/// What a stack-up row is, which decides its colour and height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app::view) enum Layer {
    Silk,
    Mask,
    TopCopper,
    InnerCopper(u8),
    BottomCopper,
    Prepreg,
    Core,
    MaskBottom,
    SilkBottom,
}

/// The rows of the stack-up for `copper` copper layers, top to bottom: silk,
/// mask, the copper layers with a dielectric between each pair, mask, silk.
pub(in crate::app::view) fn stack_rows(copper: u8) -> Vec<Layer> {
    let copper = copper.max(1);
    let mut rows = vec![Layer::Silk, Layer::Mask];
    for i in 0..copper {
        rows.push(match i {
            0 => Layer::TopCopper,
            i if i == copper - 1 => Layer::BottomCopper,
            i => Layer::InnerCopper(i),
        });
        if i + 1 < copper {
            // Prepreg against the outer copper, core between the inner ones.
            let outer = i == 0 || i + 2 == copper;
            rows.push(if outer { Layer::Prepreg } else { Layer::Core });
        }
    }
    rows.push(Layer::MaskBottom);
    rows.push(Layer::SilkBottom);
    rows
}

/// Height of a dielectric bar: thinner as the board gets more layers.
fn dielectric_h(copper: u8) -> f32 {
    (30.0 / f32::from(copper.saturating_sub(1).max(1)))
        .round()
        .max(3.0)
}

/// Fabrication colours of the board materials; the ground is the board
/// canvas, the same in both Graphite themes.
struct Materials {
    silk: Color,
    mask: Color,
    copper: Color,
    dielectric: Color,
}

const MATERIALS: Materials = Materials {
    silk: Color::from_rgb(0.91, 0.91, 0.91),
    mask: Color::from_rgb(0.18, 0.48, 0.26),
    copper: Color::from_rgb(0.79, 0.54, 0.23),
    dielectric: Color::from_rgb(0.36, 0.35, 0.27),
};

/// The copper colour of the stack-up, which the card glyphs share.
pub(super) const fn copper() -> Color {
    MATERIALS.copper
}

fn bar<'a>(color: Color, height: f32) -> Element<'a, NewProjectMsg> {
    container(Space::new())
        .width(Length::Fixed(BAR_W))
        .height(Length::Fixed(height))
        .style(move |_: &Theme| container::Style {
            background: Some(color.into()),
            border: iced::Border {
                radius: 1.0.into(),
                ..iced::Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// A copper row's name by its stack place, as the board names it (#2569,
/// mockup rows 21 and 22): `L1 (Top)`, `L2` .. and `Ln (Bottom)`.
pub(in crate::app::view) fn copper_name(layer: Layer, copper: u8, i18n: &I18n) -> Localized {
    let (id, number) = match layer {
        Layer::TopCopper => (ids::PCB_LAYER_COPPER_TOP, 1),
        Layer::InnerCopper(n) => (ids::PCB_LAYER_COPPER_INNER, u32::from(n) + 1),
        _ => (ids::PCB_LAYER_COPPER_BOTTOM, u32::from(copper.max(1))),
    };
    i18n.name_plain(id, &[("number", number.into())])
}

fn layer_row<'a>(layer: Layer, copper: u8, i18n: &I18n, ink: Color) -> Element<'a, NewProjectMsg> {
    let (color, height, name): (Color, f32, Localized) = match layer {
        Layer::Silk => (
            MATERIALS.silk,
            3.0,
            t!(i18n, ids::DIALOG_NEW_PROJECT_STACK_SILK_TOP),
        ),
        Layer::Mask => (
            MATERIALS.mask,
            4.0,
            t!(i18n, ids::DIALOG_NEW_PROJECT_STACK_MASK_TOP),
        ),
        Layer::TopCopper | Layer::InnerCopper(_) | Layer::BottomCopper => {
            (MATERIALS.copper, 5.0, copper_name(layer, copper, i18n))
        }
        Layer::Prepreg => (
            MATERIALS.dielectric,
            dielectric_h(copper),
            t!(i18n, ids::DIALOG_NEW_PROJECT_STACK_PREPREG),
        ),
        Layer::Core => (
            MATERIALS.dielectric,
            dielectric_h(copper),
            t!(i18n, ids::DIALOG_NEW_PROJECT_STACK_CORE),
        ),
        Layer::MaskBottom => (
            MATERIALS.mask,
            4.0,
            t!(i18n, ids::DIALOG_NEW_PROJECT_STACK_MASK_BOTTOM),
        ),
        Layer::SilkBottom => (
            MATERIALS.silk,
            3.0,
            t!(i18n, ids::PCB_LAYER_SILKSCREEN_BOTTOM),
        ),
    };
    row![
        bar(color, height),
        text(name)
            .size(TS.caption)
            .color(ink)
            .wrapping(iced::widget::text::Wrapping::None)
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center)
    .boxed()
}

/// The stack-up on the board ground; a tall one scrolls.
pub(super) fn stack_card<'a>(state: &NewProjectState, i18n: &I18n) -> Element<'a, NewProjectMsg> {
    let ground = ti(crate::styles::board_canvas_colors().background);
    let ground_tokens = theme_tokens(ThemeId::GraphiteDark);
    let ink = tokens::resolve(&ground_tokens).ink3;
    let copper = state.setup.pcb.copper_layers;
    let rows = stack_rows(copper);
    // Rows are about a caption line high; a tall stack scrolls.
    let natural = rows.len() as f32 * (TS.caption * 1.4 + 3.0);
    let stack_h = if natural > STACK_MAX_H {
        Length::Fixed(STACK_MAX_H)
    } else {
        Length::Shrink
    };
    let mut stack = column![].spacing(3.0);
    for layer in rows {
        stack = stack.push(layer_row(layer, copper, i18n, ink));
    }
    // A tall stack's scrollbar sits beside the layer names, not over them.
    container(
        super::pane_scroll_room(&ground_tokens, stack.boxed())
            .width(Length::Fill)
            .height(stack_h),
    )
    .padding([SP.xl, SP.l])
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: Some(ground.into()),
        border: iced::Border {
            radius: Radii::GRAPHITE.card.into(),
            ..iced::Border::default()
        },
        ..container::Style::default()
    })
    .boxed()
}

/// The board line: the copper layer count in bold, then the thickness, in
/// `ink`.
fn board_line<'a>(state: &NewProjectState, i18n: &I18n, ink: Color) -> Element<'a, NewProjectMsg> {
    let copper = state.setup.pcb.copper_layers;
    let thickness = format!("{} mm", state.setup.pcb.thickness_mm);
    let bold = iced::Font {
        weight: iced::font::Weight::Semibold,
        ..crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT)
    };
    row![
        text(t!(i18n, ids::DIALOG_NEW_PROJECT_PREVIEW_LAYERS, "count" => u32::from(copper)))
            .size(TS.label)
            .font(bold)
            .color(ink),
        text(t!(i18n, ids::DIALOG_NEW_PROJECT_PREVIEW_BOARD, "thickness" => thickness))
            .size(TS.label)
            .color(ink),
    ]
    .spacing(SP.s)
    .boxed()
}

/// The Board rules preview of the Project tab's Project setup (mockup row
/// 37), on the board ground: the tracks and the via with their values
/// beside the board line and the stack-up. It draws the values shown in
/// the fields, so a card pick or a layer step redraws it; values are edited
/// in the fields, not on the drawing.
pub(crate) fn board_rules_preview<'a>(
    state: &NewProjectState,
    i18n: &I18n,
) -> Element<'a, NewProjectMsg> {
    let ground = ti(crate::styles::board_canvas_colors().background);
    let ink = ti(theme_tokens(ThemeId::GraphiteDark).text);
    let side = column![board_line(state, i18n, ink), stack_card(state, i18n)]
        .spacing(SP.s)
        .width(Length::Fill);
    let body = row![board_rules::values_drawing(&state.setup.pcb, i18n), side]
        .spacing(SP.l)
        .align_y(Alignment::Start);
    container(body)
        .width(Length::Fill)
        .padding(SP.m)
        .style(move |_: &Theme| container::Style {
            background: Some(ground.into()),
            border: iced::Border {
                radius: Radii::GRAPHITE.button.into(),
                ..iced::Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// The preview column: the board rules drawing, the board line, the
/// stack-up, the sheet when the dialog makes one, and the note.
pub(crate) fn pane<'a>(
    state: &'a NewProjectState,
    note: signex_i18n::MessageId,
    sheet: Option<&CanvasColors>,
    i18n: &'a I18n,
    tokens: &ThemeTokens,
) -> Element<'a, NewProjectMsg> {
    let fill = tokens::resolve(tokens).sunken;
    let line = ti(tokens.border);
    let mut parts = column![
        text(t!(i18n, ids::DIALOG_NEW_PROJECT_PREVIEW_HEADING))
            .size(TS.section)
            .color(tokens::resolve(tokens).ink4),
        board_rules::section(state, i18n, tokens),
        board_line(state, i18n, ti(tokens.text)),
        stack_card(state, i18n),
    ]
    .spacing(SP.l)
    .width(Length::Fill);
    if let Some(canvas_colors) = sheet {
        parts = parts.push(board_rules::sheet_section(
            state,
            canvas_colors,
            i18n,
            tokens,
        ));
    }
    let parts = parts.push(Space::new().height(SP.xl).boxed()).push(
        text(t!(i18n, note))
            .size(TS.body)
            .color(tokens::muted_text(tokens))
            .boxed(),
    );
    // The pane scrolls on a short window, so nothing in it is `Fill`.
    container(super::pane_scroll_room(tokens, parts.boxed()))
        .padding([SP.xl + SP.s, SP.xl])
        .width(Length::Fixed(PREVIEW_W))
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(fill.into()),
            border: iced::Border {
                width: 1.0,
                color: line,
                ..iced::Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}
