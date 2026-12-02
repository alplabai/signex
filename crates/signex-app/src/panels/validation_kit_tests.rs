//! Layout probes of the pieces the ERC and DRC panels share, in Graphite
//! Light and Dark: the dashed hint edge, the 22 px small buttons and the
//! inset, rounded finding row.

use iced::advanced::widget::Id;
use iced::{Size, Widget as _};
use signex_types::theme::{ThemeId, theme_tokens};

use super::*;
use crate::layout_probe::{lay_out_containers, root_size};

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

/// The idle hint card is edged by a dashed 1 px `line-strong` outline.
#[test]
fn the_hint_card_outline_is_dashed() {
    for id in THEMES {
        let t = theme_tokens(id);
        let outline = hint_outline(&t);
        assert!(outline.dash[0] > 0.0 && outline.dash[1] > 0.0, "{id:?}");
        assert_eq!(outline.color, resolve(&t).line_strong, "{id:?}");
        assert_eq!(outline.width, crate::styles::HAIRLINE, "{id:?}");
        assert_eq!(outline.radius, Radii::GRAPHITE.button, "{id:?}");
    }
}

/// A small action is 22 px tall and as wide as its label, bordered or ghost.
#[test]
fn a_small_action_is_22_px_tall() {
    for id in THEMES {
        let t = theme_tokens(id);
        for is_ghost in [false, true] {
            let size = root_size(
                small_action(
                    signex_widgets::raw("Restore"),
                    PanelMsg::RunErc,
                    is_ghost,
                    &t,
                ),
                Size::new(300.0, 200.0),
            );
            assert!((size.height - 22.0).abs() < 0.5, "{id:?} {size:?}");
            assert!(size.width < 120.0, "{id:?} content width: {size:?}");
        }
    }
}

/// A finding row is inset 4.4 px from each dock edge on top of the button's
/// own padding, and its fill has the 6 px corner.
#[test]
fn a_finding_row_is_inset_with_a_rounded_fill() {
    const WINDOW: Size = Size::new(300.0, 200.0);
    for id in THEMES {
        let t = theme_tokens(id);
        let item = FindingRow {
            badge: severity_badge(signex_widgets::raw("E"), PillTone::Err, true, &t),
            message: signex_widgets::raw("Finding"),
            place: text(signex_widgets::raw("sheet")).boxed(),
            extra: Vec::new(),
            actions: Vec::new(),
            selected: true,
            hovered: false,
            on_press: None,
            on_enter: None,
            on_exit: None,
        };
        let face = lay_out_containers(finding_row(item, &t), WINDOW)
            .into_iter()
            .find(|(i, _)| *i == Id::new(ROW_FACE_ID))
            .map(|(_, b)| b)
            .expect("the row's face is laid out");
        let edge = ROW_INSET + SP.m;
        assert!((face.x - edge).abs() < 0.5, "{id:?} left: {face:?}");
        assert!(
            (face.x + face.width - (WINDOW.width - edge)).abs() < 0.5,
            "{id:?} right: {face:?}"
        );
        assert_eq!(
            row_border(iced::Border::default()).radius,
            6.0.into(),
            "{id:?}"
        );
    }
}
