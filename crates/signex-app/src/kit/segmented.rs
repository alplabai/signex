//! The segmented control of mockup v16's `.seg`: a sunken track of options,
//! the picked one raised. An option that cannot be picked now (a corner
//! style the router does not draw yet) stays in the row, faded, and takes
//! no press; the surface says why in a caption. The look is
//! `ResolvedTokens::segmented`; the control is `signex_widgets::segmented`.

use iced::Element;
use signex_types::theme::ThemeTokens;
use signex_widgets::Label;
use signex_widgets::segmented::segmented_partly;

use crate::styles::TypeScale;
use crate::styles::tokens::resolve;

/// One option of the row.
pub struct Segment<'a, V> {
    pub value: V,
    pub label: Label<'a>,
    /// Whether it can be picked now.
    pub enabled: bool,
}

impl<'a, V> Segment<'a, V> {
    /// An option that can be picked.
    pub fn new(value: V, label: impl Into<Label<'a>>) -> Self {
        Self {
            value,
            label: label.into(),
            enabled: true,
        }
    }

    /// The option, faded and inert while `enabled` is false.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

/// The row over `segments`, `selected` raised, the full width; a press on an
/// option that can be picked sends `on_select` with its value.
pub fn segmented<'a, V, M>(
    tokens: &ThemeTokens,
    segments: Vec<Segment<'a, V>>,
    selected: V,
    on_select: impl Fn(V) -> M + 'a,
) -> Element<'a, M>
where
    V: Copy + PartialEq + 'a,
    M: Clone + 'a,
{
    let style = resolve(tokens)
        .segmented(TypeScale::DEFAULT.body)
        .fill_width(true)
        .compact(true);
    let options = segments.into_iter().map(|s| (s.value, s.label, s.enabled));
    segmented_partly(options, selected, style, on_select)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{lay_out_texts, messages_on_click};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    const WINDOW: iced::Size = iced::Size::new(320.0, 60.0);

    fn row(t: &ThemeTokens) -> Element<'static, u8> {
        let label = |s: &'static str| UserText::new(s);
        segmented(
            t,
            vec![
                Segment::new(1u8, label("90°")),
                Segment::new(2u8, label("90° arc")).enabled(false),
                Segment::new(3u8, label("45°")),
            ],
            3,
            |v| v,
        )
    }

    /// Every option is drawn, the faded one too, in both Graphite themes.
    #[test]
    fn every_option_is_drawn_in_both_themes() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let laid = lay_out_texts(row(&t), WINDOW);
            for label in ["90°", "90° arc", "45°"] {
                assert!(laid.iter().any(|l| l.text == label), "{id:?} {label}");
            }
        }
    }

    /// A press picks an option that can be picked; one that cannot sends
    /// nothing.
    #[test]
    fn an_option_that_cannot_be_picked_takes_no_press() {
        let t = theme_tokens(ThemeId::GraphiteLight);
        assert_eq!(messages_on_click(row(&t), WINDOW, "90°"), vec![1]);
        assert!(messages_on_click(row(&t), WINDOW, "90° arc").is_empty());
    }
}
