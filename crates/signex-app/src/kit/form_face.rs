//! The faces of the Properties form controls: the read-only value, a text
//! input, a checkbox, a segmented control, the anchor grid, a ghost and a
//! value-field button. Each reads the Graphite form look from the theme at
//! draw time ([`FormLook`]); `panels::form_look` hands them on under its
//! panel-facing names.

use iced::widget::{button, checkbox, container, text_input};
use iced::{Background, Border, Color, Theme};

use crate::panels::form_look::FormLook;
use crate::panels::graphite::PROPERTY_FIELD_RADIUS;
use crate::styles::tokens::resolve;
use signex_types::theme::theme_tokens;

/// Corner radius of a segmented-control cell.
const SEGMENT_RADIUS: f32 = 6.0;
/// Corner radius of the frame around a segmented control.
const SEGMENT_FRAME_RADIUS: f32 = 8.0;
/// Alpha of the ink wash under a hovered, inactive segment: a neutral grey,
/// not the tinted accent pill.
const SEGMENT_HOVER_ALPHA: f32 = 0.08;
/// Corner radius of a checkbox box.
const CHECKBOX_RADIUS: f32 = 4.0;

/// A value the panel only reports: the sunken fill with no border.
pub fn read_only_value(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(FormLook::of(theme).sunken)),
        border: Border {
            radius: PROPERTY_FIELD_RADIUS.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The tooltip that shows a field's whole value: a raised card with the
/// field's ink and hairline.
pub fn value_tip(theme: &Theme) -> container::Style {
    let l = FormLook::of(theme);
    container::Style {
        background: Some(Background::Color(l.raised)),
        text_color: Some(l.ink),
        border: Border {
            width: 1.0,
            radius: PROPERTY_FIELD_RADIUS.into(),
            color: l.line_strong,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// `text_input` face of a form field.
pub fn text_input_face(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let l = FormLook::of(theme);
    let border = match status {
        text_input::Status::Focused { .. } => l.accent,
        text_input::Status::Hovered => l.line_strong,
        _ => l.line,
    };
    text_input::Style {
        background: Background::Color(l.field),
        border: Border {
            width: 1.0,
            radius: PROPERTY_FIELD_RADIUS.into(),
            color: border,
            ..Border::default()
        },
        placeholder: l.ink4,
        value: l.ink,
        selection: Color { a: 0.4, ..l.accent },
    }
}

/// `text_editor` face of a multi-line form box: the [`text_input_face`]
/// ground and hairline; a disabled box takes the read-only look.
pub fn text_editor_face(
    theme: &Theme,
    status: iced::widget::text_editor::Status,
) -> iced::widget::text_editor::Style {
    use iced::widget::text_editor::{Status as Editor, Style};
    use iced::widget::text_input::Status as Field;
    let as_field = match status {
        Editor::Active => Field::Active,
        Editor::Hovered => Field::Hovered,
        Editor::Focused { is_hovered } => Field::Focused { is_hovered },
        Editor::Disabled => Field::Disabled,
    };
    let field = text_input_face(theme, as_field);
    let mut style = Style {
        background: field.background,
        border: field.border,
        placeholder: field.placeholder,
        value: field.value,
        selection: field.selection,
    };
    if matches!(status, Editor::Disabled) {
        let look = FormLook::of(theme);
        style.background = Background::Color(look.sunken);
        style.border.width = 0.0;
        style.value = look.ink3;
    }
    style
}

/// `checkbox` face of a form toggle.
pub fn checkbox_face(theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    let base = checkbox::primary(theme, status);
    let l = FormLook::of(theme);
    let checked = match status {
        checkbox::Status::Active { is_checked }
        | checkbox::Status::Hovered { is_checked }
        | checkbox::Status::Disabled { is_checked } => is_checked,
    };
    checkbox::Style {
        background: Background::Color(if checked { l.primary } else { l.field }),
        icon_color: l.primary_ink,
        border: Border {
            width: 1.0,
            radius: CHECKBOX_RADIUS.into(),
            color: if checked { l.primary } else { l.line_strong },
            ..Border::default()
        },
        text_color: base.text_color,
    }
}

/// `checkbox` face of a group box whose rows are partly ticked: checked on
/// the `selected` fill with an accent hairline.
pub fn mixed_checkbox_face(theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    let l = FormLook::of(theme);
    checkbox::Style {
        background: Background::Color(l.selected),
        icon_color: l.selected_ink,
        border: Border {
            width: 1.0,
            radius: CHECKBOX_RADIUS.into(),
            color: l.accent,
            ..Border::default()
        },
        ..checkbox_face(theme, status)
    }
}

/// The frame of a segmented control: the sunken fill at the frame radius.
pub fn segment_frame(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(FormLook::of(theme).sunken)),
        border: Border {
            radius: SEGMENT_FRAME_RADIUS.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// One cell of a Graphite segmented control: raised and bold-ink when on,
/// flat when off.
pub fn segment_face(theme: &Theme, active: bool, hovered: bool) -> button::Style {
    let l = FormLook::of(theme);
    let fill = if active {
        Some(Background::Color(l.raised))
    } else if hovered {
        Some(Background::Color(Color {
            a: SEGMENT_HOVER_ALPHA,
            ..l.ink
        }))
    } else {
        None
    };
    button::Style {
        background: fill,
        text_color: if active { l.ink } else { l.ink3 },
        border: Border {
            radius: SEGMENT_RADIUS.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// The sunken frame of the anchor grid, at the control radius.
pub fn anchor_frame(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(FormLook::of(theme).sunken)),
        border: Border {
            radius: crate::styles::Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The dot of an anchor cell, `diameter` wide: accent when `on`, the strong
/// line otherwise.
pub fn anchor_dot(on: bool, diameter: f32) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| {
        let l = FormLook::of(theme);
        container::Style {
            background: Some(Background::Color(if on { l.accent } else { l.line_strong })),
            border: Border {
                radius: (diameter / 2.0).into(),
                ..Border::default()
            },
            ..container::Style::default()
        }
    }
}

/// The face of an anchor cell: raised with a shadow when `on`, bare
/// otherwise.
pub fn anchor_cell_face(
    on: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme: &Theme, _| {
        let shadow = if on {
            iced::Shadow {
                color: resolve(&theme_tokens(FormLook::theme_id(theme))).shadow,
                offset: iced::Vector::new(0.0, 1.0),
                blur_radius: 2.0,
            }
        } else {
            iced::Shadow::default()
        };
        button::Style {
            background: on.then(|| Background::Color(FormLook::of(theme).raised)),
            border: Border {
                radius: crate::styles::Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            shadow,
            ..button::Style::default()
        }
    }
}

/// Ghost button: transparent, hairline, field radius; a neutral fill on hover.
pub fn ghost_face(theme: &Theme, status: button::Status) -> button::Style {
    let l = FormLook::of(theme);
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: hovered.then_some(Background::Color(l.hover)),
        text_color: l.ink,
        border: Border {
            width: 1.0,
            radius: PROPERTY_FIELD_RADIUS.into(),
            color: l.line,
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A value shown as a field that opens something when pressed: field fill,
/// hairline, ink text; the hairline strengthens on hover.
pub fn value_field_face(theme: &Theme, status: button::Status) -> button::Style {
    let l = FormLook::of(theme);
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(l.field)),
        text_color: l.ink,
        border: Border {
            width: 1.0,
            radius: PROPERTY_FIELD_RADIUS.into(),
            color: if hovered { l.line_strong } else { l.line },
            ..Border::default()
        },
        ..button::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The read-only value is sunken with no edge; the tip is raised with a
    /// 1 px strong line; both at the field radius.
    #[test]
    fn the_value_surfaces_follow_the_form_look() {
        let theme = Theme::Dark;
        let l = FormLook::of(&theme);
        let ro = read_only_value(&theme);
        assert_eq!(ro.background, Some(Background::Color(l.sunken)));
        assert_eq!(ro.border.width, 0.0);
        let tip = value_tip(&theme);
        assert_eq!(tip.background, Some(Background::Color(l.raised)));
        assert_eq!(tip.border.color, l.line_strong);
        assert_eq!(tip.border.radius, PROPERTY_FIELD_RADIUS.into());
    }

    /// A focused input takes the accent edge, a hovered one the strong line.
    #[test]
    fn an_input_edge_follows_its_status() {
        let theme = Theme::Dark;
        let l = FormLook::of(&theme);
        let focus = text_input_face(&theme, text_input::Status::Focused { is_hovered: false });
        assert_eq!(focus.border.color, l.accent);
        assert_eq!(
            text_input_face(&theme, text_input::Status::Hovered)
                .border
                .color,
            l.line_strong
        );
        assert_eq!(
            text_input_face(&theme, text_input::Status::Active)
                .border
                .color,
            l.line
        );
    }

    /// A segment is raised when on, washed on hover, flat otherwise.
    #[test]
    fn a_segment_is_raised_washed_or_flat() {
        let theme = Theme::Dark;
        let l = FormLook::of(&theme);
        assert_eq!(
            segment_face(&theme, true, false).background,
            Some(Background::Color(l.raised))
        );
        assert_eq!(
            segment_face(&theme, false, true).background,
            Some(Background::Color(Color {
                a: SEGMENT_HOVER_ALPHA,
                ..l.ink
            }))
        );
        assert_eq!(segment_face(&theme, false, false).background, None);
        assert_eq!(segment_face(&theme, false, false).text_color, l.ink3);
    }

    /// The ghost button fills only on hover; the value-field button
    /// strengthens its edge.
    #[test]
    fn the_buttons_light_on_hover() {
        let theme = Theme::Dark;
        let l = FormLook::of(&theme);
        assert_eq!(ghost_face(&theme, button::Status::Active).background, None);
        assert_eq!(
            ghost_face(&theme, button::Status::Hovered).background,
            Some(Background::Color(l.hover))
        );
        assert_eq!(
            value_field_face(&theme, button::Status::Hovered)
                .border
                .color,
            l.line_strong
        );
    }

    /// Only the anchor's own cell is raised and shadowed.
    #[test]
    fn only_the_anchor_cell_is_raised() {
        let theme = Theme::Dark;
        let on = anchor_cell_face(true)(&theme, button::Status::Active);
        let off = anchor_cell_face(false)(&theme, button::Status::Active);
        assert!(on.background.is_some() && off.background.is_none());
        assert_eq!(off.shadow, iced::Shadow::default());
        assert_eq!(on.shadow.blur_radius, 2.0);
    }
}
