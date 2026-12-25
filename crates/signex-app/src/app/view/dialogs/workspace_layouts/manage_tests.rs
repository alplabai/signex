//! Manage Layouts (mockup row 166): Import… and Export… are accent links in
//! the footer, and Update from current and Apply hug their labels. Graphite
//! Light and Dark.

use iced::{Element, Size};
use signex_i18n::I18n;
use signex_types::theme::{ThemeId, theme_tokens};

use super::manage::{detail_actions, footer};
use crate::app::Message;
use crate::layout_probe::{draw_pixels, find, frame_around, lay_out_frames, lay_out_texts};
use crate::styles::tokens::resolve;
use crate::workspace_layouts::ManageLayoutsMsg;

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const WINDOW: Size = Size::new(820.0, 60.0);

fn close() -> Message {
    ManageLayoutsMsg::Closed.into()
}

/// How many pixels inside `label`'s laid-out text are drawn within a few
/// steps of `ink`.
fn pixels_in<'a>(
    element: impl Fn() -> Element<'a, Message>,
    label: &str,
    ink: iced::Color,
) -> usize {
    let texts = lay_out_texts(element(), WINDOW);
    let at = find(&texts, label).bounds;
    let pixels = draw_pixels(element(), WINDOW);
    let width = WINDOW.width as usize;
    let want = [ink.r, ink.g, ink.b].map(|c| (c * 255.0).round() as i32);
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(i, px)| {
            let (x, y) = ((i % width) as f32, (i / width) as f32);
            at.contains(iced::Point::new(x + 0.5, y + 0.5))
                && px[..3]
                    .iter()
                    .zip(want)
                    .all(|(got, want)| (i32::from(*got) - want).abs() <= 24)
        })
        .count()
}

/// Import… and Export… are drawn in the accent text ink (mockup `.btn.ghost`),
/// Close in the body ink.
#[test]
fn import_and_export_are_accent_links_in_both_themes() {
    let i18n = I18n::en_us_ref();
    for id in THEMES {
        let tokens = theme_tokens(id);
        let accent = resolve(&tokens).accent_text;
        let foot = || footer(true, true, close(), i18n, &tokens);
        for label in ["Import…", "Export…"] {
            assert!(
                pixels_in(foot, label, accent) > 0,
                "{id:?}: {label} is not drawn in the accent text"
            );
        }
        assert_eq!(pixels_in(foot, "Close", accent), 0, "{id:?}: Close");
        let texts = lay_out_texts(foot(), WINDOW);
        let (import, export, shut) = (
            find(&texts, "Import…").bounds,
            find(&texts, "Export…").bounds,
            find(&texts, "Close").bounds,
        );
        assert!(
            import.x < export.x && export.x < shut.x,
            "{id:?}: {texts:#?}"
        );
    }
}

/// Update from current and Apply are as wide as their label and the button
/// padding, not a width guessed from the character count (#3479 T12).
#[test]
fn update_from_current_and_apply_hug_their_labels_in_both_themes() {
    let i18n = I18n::en_us_ref();
    let pad = crate::kit::metrics::BUTTON_PAD_X;
    for id in THEMES {
        let tokens = theme_tokens(id);
        let texts = lay_out_texts(detail_actions(true, i18n, &tokens), WINDOW);
        let frames = lay_out_frames(detail_actions(true, i18n, &tokens), WINDOW);
        for label in ["Update from current", "Apply"] {
            let words = find(&texts, label).bounds;
            let button = frame_around(&frames, words);
            assert!(
                button.width <= words.width + 2.0 * pad + 1.0,
                "{id:?}: {label} button {} for a {} label",
                button.width,
                words.width
            );
        }
    }
}
