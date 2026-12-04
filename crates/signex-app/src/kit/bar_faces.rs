//! The faces and lengths of the bars: the status bar and its popovers, the
//! tab strip, the menu bar, the Active Bar and the start screen. Each face
//! takes ready colours, so a bar names what it draws (`hover_row`,
//! `flat_swap`) instead of building a style by hand.

use iced::border::Radius;
use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Padding, Shadow, Theme, Vector};

use super::inset;
use crate::styles::tokens::composite_over;
use crate::styles::{HAIRLINE, Spacing, TypeScale};

const SP: Spacing = Spacing::DEFAULT;

// ---- Lengths ----------------------------------------------------------

/// One pixel of the board status mock at the default type scale.
pub const PX: f32 = TypeScale::DEFAULT.body / 12.0;
/// The gap inside a popover row (4 mock px).
pub const POP_GAP: f32 = 4.0 * PX;
/// The wide gap inside a popover row (8 mock px).
pub const POP_GAP_WIDE: f32 = 8.0 * PX;
/// The gap between the two lines of a two-line row (1 mock px).
pub const POP_LINE_GAP: f32 = PX;
/// The vertical padding of a popover row (2 mock px).
pub const POP_ROW_PAD_Y: f32 = 2.0 * PX;
/// A popover button's side padding (8 mock px).
pub const POP_BUTTON_PAD_X: f32 = 8.0 * PX;
/// A popover button's top and bottom padding (3 mock px).
pub const POP_BUTTON_PAD_Y: f32 = 3.0 * PX;
/// The side padding of a popover group heading (6 mock px).
pub const POP_HEAD_PAD_X: f32 = 6.0 * PX;
/// Small step plus half the hairline step.
pub const STEP_S_HALF: f32 = SP.s + SP.xs / 2.0;
/// Medium step plus half the hairline step.
pub const STEP_M_HALF: f32 = SP.m + SP.xs / 2.0;
/// Large step plus half the hairline step.
pub const STEP_L_HALF: f32 = SP.l + SP.xs / 2.0;
/// Twice the hairline step.
pub const STEP_XS_DOUBLE: f32 = SP.xs * 2.0;
/// A key cap's side padding in the grid popover.
pub const KEY_CAP_SIDE: f32 = SP.s + 1.0;
/// The top and bottom padding of a status readout.
pub const READOUT_PAD_Y: f32 = 1.0;
/// The top and bottom padding of a status pill.
pub const PILL_PAD_Y: f32 = 1.5;
/// The side padding of a status pill.
pub const PILL_PAD_X: f32 = 6.0;
/// The side padding of the Panels button.
pub const PANELS_PAD_X: f32 = 10.0;
/// The top and bottom padding of a start screen page.
pub const PAGE_PAD_Y: f32 = 40.0;
/// A hint's side padding.
pub const HINT_PAD_X: f32 = 8.0;
/// A hint's top and bottom padding.
pub const HINT_PAD_Y: f32 = 3.0;
/// The gap between the menu bar's roots.
pub const MENU_ROOT_GAP: f32 = 1.0;
/// The padding and gap of a tile preview's cell.
pub const TILE_CELL_PAD: f32 = 4.0;
/// The gap between the lines of a tile preview's cell.
pub const TILE_LINE_GAP: f32 = 2.0;
/// The radius of a tile preview's cell.
pub const TILE_CELL_RADIUS: f32 = 3.0;
/// The padding of a tile preview's card.
pub const TILE_CARD_PAD: f32 = 8.0;
/// The gap between a tile preview's parts.
pub const TILE_CARD_GAP: f32 = 6.0;
/// The radius of a tile preview's card.
pub const TILE_CARD_RADIUS: f32 = 6.0;
/// The radius of a layer colour swatch in a footprint editor's bar.
pub const LAYER_SWATCH_RADIUS: f32 = 2.0;
/// The radius of the sketch dimension field.
pub const DIMENSION_FIELD_RADIUS: f32 = 2.0;
/// The line space of a menu root bar.
pub const MENU_BAR_PAD_Y: f32 = 1.0;

/// `[1.5, 6.0]`: a status pill.
pub fn pill_pad() -> Padding {
    inset::xy(PILL_PAD_X, PILL_PAD_Y)
}

/// `[1.5, 10.0]`: the Panels button.
pub fn panels_pad() -> Padding {
    inset::xy(PANELS_PAD_X, PILL_PAD_Y)
}

/// A status readout `x` wide on each side, one px above and below.
pub fn readout_pad(x: f32) -> Padding {
    inset::xy(x, READOUT_PAD_Y)
}

/// A status pill padded `x` on each side.
pub fn pill_pad_x(x: f32) -> Padding {
    inset::xy(x, PILL_PAD_Y)
}

/// A hint's padding (3 by 8).
pub fn hint_pad() -> Padding {
    inset::xy(HINT_PAD_X, HINT_PAD_Y)
}

/// A popover row padded `x` on each side.
pub fn pop_row_pad(x: f32) -> Padding {
    inset::xy(x, POP_ROW_PAD_Y)
}

/// A popover button's padding.
pub fn pop_button_pad() -> Padding {
    inset::xy(POP_BUTTON_PAD_X, POP_BUTTON_PAD_Y)
}

/// A popover text field's padding.
pub fn pop_field_pad() -> Padding {
    inset::xy(POP_GAP, POP_LINE_GAP)
}

/// A popover group heading's padding.
pub fn pop_head_pad() -> Padding {
    inset::horizontal(POP_HEAD_PAD_X)
}

/// A key cap's padding in the grid popover.
pub fn key_cap_pad() -> Padding {
    inset::xy(KEY_CAP_SIDE, READOUT_PAD_Y)
}

/// A start screen page's padding, `x` on each side.
pub fn page_pad(x: f32) -> Padding {
    inset::xy(x, PAGE_PAD_Y)
}

/// The menu bar's padding.
pub fn menu_bar_pad() -> Padding {
    inset::xy(SP.s, MENU_BAR_PAD_Y)
}

/// A tile preview cell's padding.
pub fn tile_cell_pad() -> Padding {
    Padding::new(TILE_CELL_PAD)
}

/// A tile preview card's padding.
pub fn tile_card_pad() -> Padding {
    Padding::new(TILE_CARD_PAD)
}

// ---- Colours ----------------------------------------------------------

/// The Active Bar's net colour Blue.
pub const NET_BLUE: Color = Color::from_rgb8(0x3B, 0x6F, 0xE0);
/// The Active Bar's net colour Light Green.
pub const NET_LIGHT_GREEN: Color = Color::from_rgb8(0x7C, 0xD2, 0x7C);
/// The Active Bar's net colour Light Blue.
pub const NET_LIGHT_BLUE: Color = Color::from_rgb8(0x7C, 0xC4, 0xF0);
/// The Active Bar's net colour Red.
pub const NET_RED: Color = Color::from_rgb8(0xE0, 0x54, 0x54);
/// The Active Bar's net colour Fuchsia.
pub const NET_FUCHSIA: Color = Color::from_rgb8(0xD9, 0x46, 0xEF);
/// The Active Bar's net colour Yellow.
pub const NET_YELLOW: Color = Color::from_rgb8(0xE8, 0xC8, 0x40);
/// The Active Bar's net colour Dark Green.
pub const NET_DARK_GREEN: Color = Color::from_rgb8(0x2E, 0x8B, 0x3E);
/// The colour the custom net colour picker opens on when no pen is armed.
pub const NET_PICKER_SEED: Color = Color {
    r: 0.40,
    g: 0.40,
    b: 0.93,
    a: 1.0,
};
/// The edge of a selection filter chip in an editor's Active Bar.
pub const FILTER_CHIP_EDGE: Color = Color::from_rgb8(0xE7, 0x8B, 0x2A);

// ---- Button faces -----------------------------------------------------

type ButtonFace = dyn Fn(&Theme, button::Status) -> button::Style;

fn lit(status: button::Status) -> bool {
    matches!(status, button::Status::Hovered | button::Status::Pressed)
}

/// Flat; `hover` under the pointer, `ink` text, `radius` corners.
pub fn hover_row(
    hover: Color,
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: lit(status).then_some(Background::Color(hover)),
        text_color: ink,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// [`hover_row`] that leaves the text colour alone (a cross, a close).
pub fn hover_fill(
    hover: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: lit(status).then_some(Background::Color(hover)),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A navigation row: `selected` while `active`, else `hover` under the
/// pointer.
pub fn nav_row(
    hover: Color,
    selected: Color,
    ink: Color,
    active: bool,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: if active {
            Some(Background::Color(selected))
        } else if lit(status) {
            Some(Background::Color(hover))
        } else {
            None
        },
        text_color: ink,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A card as a button: `fill`, a hairline of `line` (`strong` under the
/// pointer).
pub fn card_button(
    fill: Color,
    ink: Color,
    (line, strong): (Color, Color),
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: Some(Background::Color(fill)),
        text_color: ink,
        border: Border {
            width: HAIRLINE,
            color: if lit(status) { strong } else { line },
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A card drawn by `card` as a button: its ground, the `hover` veil over
/// it under the pointer.
pub fn card_hover_button(
    card: impl Fn(&Theme) -> container::Style + 'static,
    hover: Color,
    ink: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme, status| {
        let base = card(theme);
        button::Style {
            background: if lit(status) {
                Some(Background::Color(composite_over(
                    hover,
                    match base.background {
                        Some(Background::Color(c)) => c,
                        _ => Color::TRANSPARENT,
                    },
                )))
            } else {
                base.background
            },
            text_color: ink,
            border: base.border,
            ..button::Style::default()
        }
    }
}

/// A bordered button: `rest` fill, `over` under the pointer, a hairline of
/// `edge`.
pub fn bordered_swap(
    (rest, over): (Color, Color),
    edge: Color,
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: Some(Background::Color(if lit(status) { over } else { rest })),
        text_color: ink,
        border: Border {
            width: HAIRLINE,
            color: edge,
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A borderless button: `rest` fill, `over` under the pointer.
pub fn flat_swap(
    (rest, over): (Color, Color),
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: Some(Background::Color(if lit(status) { over } else { rest })),
        text_color: ink,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A link: no fill, `hover` under the pointer, `muted` when greyed.
pub fn ghost_link(
    ink: Color,
    hover: Color,
    muted: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: lit(status).then_some(Background::Color(hover)),
        text_color: if matches!(status, button::Status::Disabled) {
            muted
        } else {
            ink
        },
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// The snap toggle: `fill` (none: free) with `hover` under the pointer
/// when it has none.
pub fn snap_pill(
    fill: Option<Color>,
    ink: Color,
    hover: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let fill = fill.map(Background::Color);
    move |_, status| button::Style {
        background: match (status, fill) {
            (button::Status::Hovered, None) => Some(Background::Color(hover)),
            _ => fill,
        },
        text_color: ink,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// One fill whatever the pointer does.
pub fn solid_face(
    fill: Color,
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, _| button::Style {
        background: Some(Background::Color(fill)),
        text_color: ink,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// `fill` (none: nothing) whatever the pointer does, the text colour left
/// to the button.
pub fn lit_cell(
    fill: Option<Color>,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, _| button::Style {
        background: fill.map(Background::Color),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A counter of the board bar: the `selected` fill while its popover is
/// open, else `hover` under the pointer.
pub fn counter_face(
    hover: Color,
    selected: Color,
    ink: Color,
    open: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: match (open, status) {
            (true, _) => Some(Background::Color(selected)),
            (false, button::Status::Hovered | button::Status::Pressed) => {
                Some(Background::Color(hover))
            }
            _ => None,
        },
        text_color: ink,
        ..button::Style::default()
    }
}

/// A segment of a mode switch: `field` while `on`, else `hover` under the
/// pointer, with a soft shadow of `shadow` while on.
pub fn mode_segment(
    on: bool,
    (field, hover, shadow): (Color, Color, Color),
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: if on {
            Some(Background::Color(field))
        } else if status == button::Status::Hovered {
            Some(Background::Color(hover))
        } else {
            None
        },
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        shadow: if on {
            Shadow {
                color: shadow,
                offset: Vector::new(0.0, 1.0),
                blur_radius: 2.0,
            }
        } else {
            Shadow::default()
        },
        ..button::Style::default()
    }
}

/// The tab overflow button: lit while `open` or hovered, a `line` on its
/// left edge.
pub fn overflow_button(
    hover: Color,
    line: Color,
    open: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: (open || lit(status)).then_some(Background::Color(hover)),
        border: Border {
            left: iced::border::Side::default().color(line).width(HAIRLINE),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A menu row: `hover` under the pointer while `enabled`, its ink from
/// `ink_of(hovered)`.
pub fn menu_row(
    hover: Color,
    enabled: bool,
    radius: f32,
    ink_of: impl Fn(bool) -> Color + 'static,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| {
        let hovered = enabled && lit(status);
        button::Style {
            background: hovered.then_some(Background::Color(hover)),
            text_color: ink_of(hovered),
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// `look` with its corners at `radius`, or nothing but a clear ink while
/// `visible` is false (a button that only reserves room).
pub fn sized_face(
    look: Box<ButtonFace>,
    visible: bool,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        if !visible {
            return button::Style {
                text_color: Color::TRANSPARENT,
                ..button::Style::default()
            };
        }
        let mut face = look(theme, status);
        face.border.radius = radius.into();
        face
    }
}

// ---- Container faces --------------------------------------------------

/// `fill` with a hairline of `line` on its right edge.
pub fn side_rule(
    fill: Color,
    line: Color,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| {
        let mut border = Border::default();
        border.right = iced::border::Side::default().width(HAIRLINE).color(line);
        container::Style {
            background: Some(Background::Color(fill)),
            border,
            ..container::Style::default()
        }
    }
}

/// `fill` with its top corners rounded by `corner`.
pub fn top_rounded(
    fill: Color,
    corner: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            radius: Radius {
                top_left: corner,
                top_right: corner,
                bottom_right: 0.0,
                bottom_left: 0.0,
            },
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A popover: `fill`, `ink` text, a hairline `edge`, `shadow`.
pub fn popover(
    fill: Color,
    ink: Color,
    edge: Color,
    (radius, shadow): (f32, Shadow),
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: Some(Background::Color(fill)),
        text_color: Some(ink),
        border: Border {
            width: HAIRLINE,
            color: edge,
            radius: radius.into(),
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    }
}

/// A label with no fill: `ink` text, corners at `radius`.
pub fn label_frame(
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: None,
        text_color: Some(ink),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// `fill` inside a hairline `edge` at `radius`, with a `shadow`.
pub fn framed_shadow(
    fill: Color,
    edge: Color,
    (radius, shadow): (f32, Shadow),
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: edge,
            width: HAIRLINE,
            radius: radius.into(),
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    }
}

// ---- Text input faces -------------------------------------------------

/// The inks of a text field.
#[derive(Debug, Clone, Copy)]
pub struct InputInk {
    /// The placeholder.
    pub placeholder: Color,
    /// The typed value.
    pub value: Color,
    /// The selection highlight.
    pub selection: Color,
}

/// A field with no fill and no edge, drawn into a frame.
pub fn borderless_input(
    ink: InputInk,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |_, _| text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        placeholder: ink.placeholder,
        value: ink.value,
        selection: ink.selection,
    }
}

/// A field on `fill` inside a hairline: `focus` while focused, else `edge`.
pub fn outlined_input(
    fill: Color,
    (edge, focus): (Color, Color),
    radius: f32,
    ink: InputInk,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |_, status| text_input::Style {
        background: Background::Color(fill),
        border: Border {
            width: HAIRLINE,
            color: match status {
                text_input::Status::Focused { .. } => focus,
                _ => edge,
            },
            radius: radius.into(),
            ..Border::default()
        },
        placeholder: ink.placeholder,
        value: ink.value,
        selection: ink.selection,
    }
}

// ---- Menu bar frame ---------------------------------------------------

/// The colours and radii of the menu bar's frame.
#[derive(Debug, Clone, Copy)]
pub struct MenuFrame {
    /// The bar's fill.
    pub bar: Color,
    /// A dropdown's fill.
    pub panel: Color,
    /// A dropdown's edge.
    pub edge: Color,
    /// The fill behind the open root.
    pub hover: Color,
    /// A dropdown's shadow.
    pub shadow: Shadow,
    /// A dropdown's radius.
    pub dropdown_radius: f32,
    /// The open root's radius.
    pub item_radius: f32,
}

/// The menu bar's frame: a plain bar, a dropdown with a hairline and a
/// shadow, a rounded highlight behind the open root.
pub fn menu_frame(
    frame: MenuFrame,
) -> impl Fn(&Theme, iced_aw::style::Status) -> iced_aw::style::menu_bar::Style + 'static {
    move |_, _| iced_aw::style::menu_bar::Style {
        bar_background: Background::Color(frame.bar),
        bar_border: Border::default(),
        bar_shadow: Shadow::default(),
        menu_background: Background::Color(frame.panel),
        menu_border: Border {
            width: HAIRLINE,
            radius: frame.dropdown_radius.into(),
            color: frame.edge,
            ..Border::default()
        },
        menu_shadow: frame.shadow,
        path: Background::Color(frame.hover),
        path_border: Border {
            radius: frame.item_radius.into(),
            ..Border::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Color = Color::from_rgb(0.1, 0.2, 0.3);
    const B: Color = Color::from_rgb(0.4, 0.5, 0.6);
    const C: Color = Color::from_rgb(0.7, 0.8, 0.9);

    #[test]
    fn the_paddings_keep_their_values() {
        assert_eq!(pill_pad(), Padding::from([1.5, 6.0]));
        assert_eq!(panels_pad(), Padding::from([1.5, 10.0]));
        assert_eq!(readout_pad(SP.s), Padding::from([1.0, SP.s]));
        assert_eq!(hint_pad(), Padding::from([3.0, 8.0]));
        assert_eq!(pop_row_pad(5.0), Padding::from([2.0 * PX, 5.0]));
        assert_eq!(pop_button_pad(), Padding::from([3.0 * PX, 8.0 * PX]));
        assert_eq!(pop_field_pad(), Padding::from([PX, 4.0 * PX]));
        assert_eq!(pop_head_pad(), Padding::from([0.0, 6.0 * PX]));
        assert_eq!(key_cap_pad(), Padding::from([1.0, SP.s + 1.0]));
        assert_eq!(page_pad(7.0), Padding::from([40.0, 7.0]));
        assert_eq!(menu_bar_pad(), Padding::from([1.0, SP.s]));
        assert_eq!(tile_cell_pad(), Padding::from(4.0));
        assert_eq!(tile_card_pad(), Padding::from(8.0));
    }

    #[test]
    fn the_steps_keep_their_values() {
        assert_eq!(STEP_S_HALF, SP.s + SP.xs / 2.0);
        assert_eq!(STEP_M_HALF, SP.m + SP.xs / 2.0);
        assert_eq!(STEP_L_HALF, SP.l + SP.xs / 2.0);
        assert_eq!(STEP_XS_DOUBLE, SP.xs * 2.0);
        assert_eq!(POP_GAP, 4.0 * PX);
        assert_eq!(POP_GAP_WIDE, 8.0 * PX);
    }

    #[test]
    fn the_net_colours_keep_their_values() {
        assert_eq!(NET_BLUE, Color::from_rgb8(0x3B, 0x6F, 0xE0));
        assert_eq!(NET_DARK_GREEN, Color::from_rgb8(0x2E, 0x8B, 0x3E));
        assert_eq!(FILTER_CHIP_EDGE, Color::from_rgba8(0xE7, 0x8B, 0x2A, 1.0));
        assert_eq!(NET_PICKER_SEED, Color::from_rgb(0.40, 0.40, 0.93));
    }

    #[test]
    fn a_hover_row_lights_only_under_the_pointer() {
        let face = hover_row(A, B, 3.0);
        let theme = Theme::Light;
        assert_eq!(face(&theme, button::Status::Active).background, None);
        assert_eq!(
            face(&theme, button::Status::Hovered).background,
            Some(Background::Color(A))
        );
        assert_eq!(face(&theme, button::Status::Pressed).text_color, B);
        assert_eq!(
            hover_fill(A, 3.0)(&theme, button::Status::Hovered).background,
            Some(Background::Color(A))
        );
    }

    #[test]
    fn a_nav_row_prefers_the_selected_fill() {
        let theme = Theme::Light;
        let on = nav_row(A, B, C, true, 2.0)(&theme, button::Status::Hovered);
        assert_eq!(on.background, Some(Background::Color(B)));
        let off = nav_row(A, B, C, false, 2.0)(&theme, button::Status::Hovered);
        assert_eq!(off.background, Some(Background::Color(A)));
        let idle = nav_row(A, B, C, false, 2.0)(&theme, button::Status::Active);
        assert_eq!(idle.background, None);
    }

    #[test]
    fn the_swap_faces_change_fill_under_the_pointer() {
        let theme = Theme::Light;
        let flat = flat_swap((A, B), C, 2.0);
        assert_eq!(
            flat(&theme, button::Status::Active).background,
            Some(Background::Color(A))
        );
        assert_eq!(
            flat(&theme, button::Status::Hovered).background,
            Some(Background::Color(B))
        );
        let edged = bordered_swap((A, B), C, C, 2.0)(&theme, button::Status::Active);
        assert_eq!((edged.border.width, edged.border.color), (HAIRLINE, C));
        let card = card_button(A, B, (B, C), 4.0);
        assert_eq!(card(&theme, button::Status::Hovered).border.color, C);
        assert_eq!(card(&theme, button::Status::Active).border.color, B);
    }

    #[test]
    fn the_snap_pill_lights_a_free_toggle_on_hover() {
        let theme = Theme::Light;
        let free = snap_pill(None, A, B, 2.0);
        assert_eq!(free(&theme, button::Status::Active).background, None);
        assert_eq!(
            free(&theme, button::Status::Hovered).background,
            Some(Background::Color(B))
        );
        let on = snap_pill(Some(C), A, B, 2.0);
        assert_eq!(
            on(&theme, button::Status::Hovered).background,
            Some(Background::Color(C))
        );
    }

    #[test]
    fn a_counter_shows_its_open_fill_first() {
        let theme = Theme::Light;
        let open = counter_face(A, B, C, true)(&theme, button::Status::Active);
        assert_eq!(open.background, Some(Background::Color(B)));
        let shut = counter_face(A, B, C, false)(&theme, button::Status::Hovered);
        assert_eq!(shut.background, Some(Background::Color(A)));
    }

    #[test]
    fn a_hidden_sized_face_draws_nothing_but_a_clear_ink() {
        let theme = Theme::Light;
        let look: Box<ButtonFace> = Box::new(hover_row(A, B, 1.0));
        let hidden = sized_face(look, false, 9.0)(&theme, button::Status::Hovered);
        assert_eq!(hidden.text_color, Color::TRANSPARENT);
        assert_eq!(hidden.background, None);
        let look: Box<ButtonFace> = Box::new(hover_row(A, B, 1.0));
        let shown = sized_face(look, true, 9.0)(&theme, button::Status::Hovered);
        assert_eq!(shown.border.radius, Radius::from(9.0));
    }

    #[test]
    fn the_menu_row_greys_without_a_message() {
        let theme = Theme::Light;
        let row = menu_row(A, false, 2.0, |hovered| if hovered { B } else { C });
        let face = row(&theme, button::Status::Hovered);
        assert_eq!((face.background, face.text_color), (None, C));
        let row = menu_row(A, true, 2.0, |hovered| if hovered { B } else { C });
        let face = row(&theme, button::Status::Hovered);
        assert_eq!((face.background, face.text_color), (Some(Background::Color(A)), B));
    }

    #[test]
    fn the_container_faces_paint_their_fill() {
        let theme = Theme::Light;
        let rule = side_rule(A, B)(&theme);
        assert_eq!(rule.background, Some(Background::Color(A)));
        assert_eq!(rule.border.right.color, B);
        let band = top_rounded(A, 5.0)(&theme);
        assert_eq!(band.border.radius.top_left, 5.0);
        assert_eq!(band.border.radius.bottom_left, 0.0);
        let pop = popover(A, B, C, (4.0, Shadow::default()))(&theme);
        assert_eq!(pop.text_color, Some(B));
        let label = label_frame(B, 2.0)(&theme);
        assert_eq!((label.background, label.text_color), (None, Some(B)));
        let tile = framed_shadow(A, B, (6.0, Shadow::default()))(&theme);
        assert_eq!(tile.border.color, B);
    }

    #[test]
    fn the_input_faces_follow_the_focus() {
        let theme = Theme::Light;
        let ink = InputInk {
            placeholder: A,
            value: B,
            selection: C,
        };
        let bare = borderless_input(ink)(&theme, text_input::Status::Active);
        assert_eq!(bare.border.width, 0.0);
        let face = outlined_input(A, (B, C), 2.0, ink);
        assert_eq!(face(&theme, text_input::Status::Active).border.color, B);
        assert_eq!(
            face(&theme, text_input::Status::Focused { is_hovered: false })
                .border
                .color,
            C
        );
    }

    #[test]
    fn the_menu_frame_holds_its_colours() {
        let frame = MenuFrame {
            bar: A,
            panel: B,
            edge: C,
            hover: A,
            shadow: Shadow::default(),
            dropdown_radius: 10.0,
            item_radius: 6.0,
        };
        let style = menu_frame(frame)(&Theme::Light, iced_aw::style::Status::Active);
        assert_eq!(style.menu_border.color, C);
        assert_eq!(style.path, Background::Color(A));
    }
}
