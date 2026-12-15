//! #3946: a property illustration keeps its drawing from frame to frame
//! while nothing it shows changes. The kept picture is the one a fresh
//! drawing makes, pixel for pixel, after every change: no stale screen.

use iced::{Element, Length, Point, Size, Widget};
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::property_illustration::{
    Anchor, FieldId, Illustration, IllustrationHover, IllustrationMsg, Ink, Part, TextLabel,
    TextRole, property_illustration,
};

use crate::layout_probe::Capture;

const W: FieldId = FieldId::new("w");

/// One state of the panel around the drawing.
#[derive(Clone)]
struct Shown {
    label: &'static str,
    hovered: bool,
    theme: ThemeId,
    window: Size,
    scale: f32,
}

fn drawing(label: &'static str) -> Illustration {
    let text = TextLabel {
        at: Point::new(20.0, 20.0),
        text: signex_i18n::UserText::new(label).into(),
        anchor: Anchor::default(),
        role: TextRole::Caption,
    };
    Illustration::new(100.0, 60.0).part(Part::label(text, Ink::Secondary).linked(W))
}

fn view(shown: &Shown) -> Element<'static, IllustrationMsg> {
    let mut hover = IllustrationHover::default();
    if shown.hovered {
        hover.update(IllustrationMsg::FieldHovered(W));
    }
    let drawing = property_illustration(
        drawing(shown.label),
        &hover,
        &theme_tokens(shown.theme),
        12.0,
    );
    iced::widget::container(drawing).width(Length::Fill).boxed()
}

/// What changes, and how.
type Change = (&'static str, fn(&mut Shown));

#[test]
fn a_kept_drawing_is_the_fresh_one_after_every_change() {
    let mut shown = Shown {
        label: "Width",
        hovered: false,
        theme: ThemeId::GraphiteLight,
        window: Size::new(240.0, 200.0),
        scale: 1.0,
    };
    let mut kept = Capture::new(view(&shown), shown.window);
    let changes: [Change; 7] = [
        ("as it was", |_| {}),
        ("a hovered field", |s| s.hovered = true),
        ("the hover gone", |s| s.hovered = false),
        ("the dark theme", |s| s.theme = ThemeId::GraphiteDark),
        ("a resize", |s| s.window = Size::new(320.0, 220.0)),
        ("another label", |s| s.label = "A much longer label"),
        ("another scale", |s| s.scale = 2.0),
    ];
    for (what, change) in changes {
        change(&mut shown);
        kept.replace(view(&shown), shown.window);
        let fresh = Capture::new(view(&shown), shown.window).pixels_at(shown.scale);
        // Twice: the second frame draws from what the first one kept.
        let _ = kept.pixels_at(shown.scale);
        assert!(
            kept.pixels_at(shown.scale) == fresh,
            "a stale drawing after {what}"
        );
    }
}
