//! Step 2's footer (mockup row 211): the short "Nothing is written until
//! Import." at the left, a Back with an arrow, and the staged preview's note
//! in the body, so no caption runs into Back.

use signex_i18n::I18n;
use signex_types::theme::{ThemeId, theme_tokens};

use super::tests::outcome;
use super::{ImportDialogContext, ImportDialogState, PreviewState, Step, view};
use crate::layout_probe::{find, lay_out_texts};

fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '\u{2068}' | '\u{2069}'))
        .collect()
}

#[test]
fn the_preview_footer_keeps_its_caption_clear_of_back_in_both_themes() {
    let i18n = I18n::en_us();
    let state = ImportDialogState {
        step: Step::Preview,
        preview: Some(PreviewState::Ready(Box::new(outcome()))),
        ..ImportDialogState::new()
    };
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        let ctx = ImportDialogContext {
            running: None,
            project_open: false,
            library_open: false,
            look: crate::library::browser::PreviewLook::for_tests(),
        };
        let texts: Vec<_> = lay_out_texts(
            view(&state, ctx, &tokens, &i18n, false),
            iced::Size::new(1400.0, 1000.0),
        )
        .into_iter()
        .map(|t| crate::layout_probe::LaidOutText {
            text: plain(&t.text),
            bounds: t.bounds,
        })
        .collect();
        let note = find(&texts, "Nothing is written until Import.").bounds;
        let back = find(&texts, "\u{2190} Back").bounds;
        assert!(
            note.x + note.width < back.x,
            "{id:?}: the caption ends before Back: {note:?} {back:?}"
        );
        assert!(
            (note.center_y() - back.center_y()).abs() < 4.0,
            "{id:?}: one footer line"
        );
    }
}
