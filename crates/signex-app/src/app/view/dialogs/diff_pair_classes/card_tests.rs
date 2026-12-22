//! The Differential Pair Classes card is drawn by `kit::modal_card` (#3527):
//! the kit title bar with the title, the body, and the kit footer with the
//! caption at its left and Cancel / OK inside the card. Light and Dark.

use iced::advanced::widget::Id;
use iced::{Rectangle, Size};
use signex_i18n::{I18n, ids};
use signex_types::theme::{ThemeId, theme_tokens};

use super::SIZE;
use crate::app::Signex;
use crate::app::diff_pair_classes::{DiffPairClassesState, PairPreview, new_class};
use crate::app::state::ProjectId;
use crate::kit::metrics::DIALOG_HEAD_HEIGHT;
use crate::kit::modal::CARD_ID;
use crate::layout_probe::{lay_out_containers, lay_out_texts};

const WINDOW: Size = Size::new(1400.0, 900.0);

fn opened(theme: ThemeId) -> Signex {
    let (mut app, _boot) = Signex::new();
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    app.ui_state.theme_id = theme;
    app.document_view.panel_ctx.tokens = theme_tokens(theme);
    app.ui_state.diff_pair_classes = Some(Box::new(DiffPairClassesState {
        project: ProjectId::test_id(41),
        project_name: "dcdc-buck".to_string(),
        classes: vec![new_class("USB".to_string())],
        original_names: vec![Some("USB".to_string())],
        has_closed_sheets: false,
        selected: 0,
        menu: None,
        members: Vec::new(),
        drafts: Vec::new(),
        problem: None,
        preview: PairPreview::default(),
    }));
    app
}

fn card_of(app: &Signex) -> Rectangle {
    lay_out_containers(app.view_diff_pair_classes_dialog(), WINDOW)
        .into_iter()
        .find(|(id, _)| *id == Id::new(CARD_ID))
        .map(|(_, bounds)| bounds)
        .expect("the card")
}

/// The card keeps its designed size, the title sits in the title bar, and the
/// footer's caption and buttons are inside the card, under the title.
#[test]
fn the_card_builds_in_both_graphite_themes_with_its_kit_chrome() {
    let i18n = I18n::en_us_ref();
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let app = opened(id);
        let card = card_of(&app);
        assert!((card.width - SIZE.0).abs() < 0.5, "{id:?}: {card:?}");
        assert!((card.height - SIZE.1).abs() < 0.5, "{id:?}: {card:?}");
        let texts = lay_out_texts(app.view_diff_pair_classes_dialog(), WINDOW);
        let find = |message| {
            let words = i18n.message_plain(message, &[]);
            texts
                .iter()
                .find(|t| t.text == words)
                .unwrap_or_else(|| panic!("{id:?}: no {words:?}"))
                .bounds
        };
        let title = find(ids::DIALOG_DPC_TITLE);
        assert!(
            title.y >= card.y && title.y + title.height <= card.y + DIALOG_HEAD_HEIGHT,
            "{id:?}: the title is in the title bar {title:?} {card:?}"
        );
        for message in [
            ids::DIALOG_DPC_FOOTER,
            ids::DIALOG_DPC_CANCEL,
            ids::DIALOG_DPC_OK,
        ] {
            let b = find(message);
            assert!(
                b.y > title.y + title.height
                    && b.y + b.height <= card.y + card.height
                    && b.x >= card.x
                    && b.x + b.width <= card.x + card.width,
                "{id:?}: {message:?} inside the card {b:?} {card:?}"
            );
        }
    }
}

/// #2182: on a comma layout the keypad's decimal key types `.` in each
/// value field of the class: impedance, tolerance, width and gap.
#[test]
fn the_keypad_decimal_key_types_a_point_in_each_value_field() {
    use crate::app::Message;
    use crate::app::diff_pair_classes::{DiffPairClassesMsg, PairClassField};
    use crate::keypad_probe::{keypad_decimal_in, last_typed};
    for field in [
        PairClassField::Impedance,
        PairClassField::Tolerance,
        PairClassField::Width,
        PairClassField::Gap,
    ] {
        let mut app = opened(ThemeId::GraphiteLight);
        if let Some(state) = app.ui_state.diff_pair_classes.as_deref_mut() {
            state.drafts = vec![(field, "77".to_string())];
        }
        let messages = keypad_decimal_in(|| app.view_diff_pair_classes_dialog(), WINDOW, "77");
        let typed = last_typed(messages, |m| match m {
            Message::DiffPairClasses(DiffPairClassesMsg::FieldEdited(f, text)) if f == field => {
                Some(text)
            }
            _ => None,
        });
        assert!(
            typed.contains('.') && !typed.contains(','),
            "{field:?}: {typed:?}"
        );
    }
}
