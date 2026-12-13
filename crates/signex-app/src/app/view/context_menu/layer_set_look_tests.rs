//! #3893: the layer set menu's Save and Delete buttons keep their size when
//! they are drawn through the shared card button: the label at the body
//! size, `SP.xs` above and below it and `SP.s` at its sides. A pin for a
//! refactor: it passes before and after the move.

use super::*;
use crate::layout_probe::{natural, root_size};
use crate::styles::LINE_HEIGHT;
use iced::Size;
use iced::Widget as _;
use signex_types::theme::theme_tokens;

const WINDOW: Size = Size::new(400.0, 200.0);

#[test]
fn the_save_and_delete_buttons_keep_their_size() {
    let i18n = I18n::en_us();
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(theme);
        for (id, primary) in [
            (ids::PCB_LAYER_SET_SAVE_BUTTON, true),
            (ids::PCB_LAYER_SET_DELETE, false),
        ] {
            let message = set_msg(LayerSetMenuMsg::NameSubmitted);
            let size = root_size(card_button(t!(i18n, id), message, primary, &tokens), WINDOW);
            let label = signex_widgets::text(t!(i18n, id)).size(TS.body).boxed();
            let shown = i18n.message_plain(id, &[]);
            let label = natural::<Message>(label, &shown);
            let height = TS.body * LINE_HEIGHT + 2.0 * SP.xs;
            let width = label.width + 2.0 * SP.s;
            assert!((size.height - height).abs() < 1e-3, "{shown}: {size:?}");
            assert!((size.width - width).abs() < 1e-3, "{shown}: {size:?}");
        }
    }
}
