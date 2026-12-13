//! #3893: New Project... and Open... of the empty card keep their size when
//! they are drawn through the shared card button: a field-tall button with
//! the label at the body size and `BUTTON_PAD_X` at its sides. A pin for a
//! refactor: it passes before and after the move.

use super::*;
use crate::layout_probe::{natural, root_size};
use iced::Size;
use signex_i18n::I18n;
use signex_types::theme::{ThemeId, theme_tokens};

const WINDOW: Size = Size::new(400.0, 200.0);

#[test]
fn new_project_and_open_keep_their_size() {
    let i18n = I18n::en_us();
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(theme);
        for (id, primary, msg) in [
            (
                ids::PANELS_PROJECTS_NEW_PROJECT,
                true,
                ProjectsMsg::NewProjectPressed,
            ),
            (ids::PANELS_PROJECTS_OPEN, false, ProjectsMsg::OpenPressed),
        ] {
            let size = root_size(card_button(t!(i18n, id), primary, msg, &tokens), WINDOW);
            let label = text(t!(i18n, id)).size(TS.body).boxed();
            let shown = i18n.message_plain(id, &[]);
            let label = natural::<PanelMsg>(label, &shown);
            let height = ChromeMetrics::DEFAULT.field;
            let width = label.width + 2.0 * BUTTON_PAD_X;
            assert!((size.height - height).abs() < 1e-3, "{shown}: {size:?}");
            assert!((size.width - width).abs() < 1e-3, "{shown}: {size:?}");
        }
    }
}
