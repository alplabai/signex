//! The Compare Board card is drawn by `kit::modal_card` (#3527): the kit
//! title bar holds the title and the subtitle, and the kit footer holds
//! Compare again and the counts at its left and Close at its right. Light
//! and Dark.

use iced::advanced::widget::Id;
use iced::{Rectangle, Size};
use signex_i18n::{I18n, ids};
use signex_types::theme::{ThemeId, theme_tokens};

use super::SIZE;
use super::link_row_tests::{app_with, laid_out, link_j1};
use crate::app::Signex;
use crate::kit::metrics::DIALOG_HEAD_HEIGHT;
use crate::kit::modal::CARD_ID;
use crate::layout_probe::{find, lay_out_containers};

const WINDOW: Size = Size::new(1440.0, 900.0);

fn card_of(app: &Signex) -> Rectangle {
    lay_out_containers(app.view_compare_board_card(), WINDOW)
        .into_iter()
        .find(|(id, _)| *id == Id::new(CARD_ID))
        .map(|(_, bounds)| bounds)
        .expect("the card")
}

/// The card keeps its designed size and the title is in the title bar.
/// Compare again is a footer button under the title, left of the counts and
/// of Close, and the counts are left of Close too.
#[test]
fn the_card_has_the_kit_footer_with_compare_again_and_the_counts_at_the_left() {
    let i18n = I18n::en_us_ref();
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let mut app = app_with(vec![link_j1()], Vec::new());
        app.ui_state.theme_id = id;
        app.document_view.panel_ctx.tokens = theme_tokens(id);
        let card = card_of(&app);
        assert!((card.width - SIZE.0).abs() < 0.5, "{id:?}: {card:?}");
        assert!((card.height - SIZE.1).abs() < 0.5, "{id:?}: {card:?}");
        let laid = laid_out(&app);
        let at = |message| find(&laid, &i18n.message_plain(message, &[])).bounds;
        let title = at(ids::COMPARE_BOARD_TITLE);
        assert!(
            title.y >= card.y && title.y + title.height <= card.y + DIALOG_HEAD_HEIGHT,
            "{id:?}: the title is in the title bar {title:?} {card:?}"
        );
        let (again, close) = (at(ids::COMPARE_BOARD_AGAIN), at(ids::COMPARE_BOARD_CLOSE));
        let counts = laid
            .iter()
            .find(|t| t.text.contains(" to PCB · "))
            .unwrap_or_else(|| panic!("{id:?}: no counts in {laid:#?}"))
            .bounds;
        assert!(
            again.y > card.y + DIALOG_HEAD_HEIGHT && again.y + again.height <= card.y + card.height,
            "{id:?}: Compare again is in the footer {again:?} {card:?}"
        );
        assert!(
            again.x < counts.x && counts.x + counts.width <= close.x,
            "{id:?}: Compare again, the counts, then Close: {again:?} {counts:?} {close:?}"
        );
    }
}
