//! Mockup row 158: the filter is the kit search field (icon, white field),
//! and Add / Remove selection are small bordered buttons that hug their
//! label. Light and Dark.

use iced::Size;
use signex_types::theme::{ThemeId, theme_tokens};
use uuid::Uuid;

use super::{PanelContext, foot};
use crate::app::Signex;
use crate::app::unions::{UnionFoot, UnionsPanelView};
use crate::kit::metrics::{BUTTON_SMALL_HEIGHT, FIELD_GAP, FIELD_PAD_X, SEARCH_ICON};
use crate::layout_probe::{lay_out_inputs, root_size};

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

fn context(id: ThemeId) -> PanelContext {
    let (app, _boot) = Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.tokens = theme_tokens(id);
    ctx.theme_id = id;
    ctx.unions = Box::new(UnionsPanelView {
        has_sheet: true,
        foot: Some(UnionFoot {
            sheet: "a.snxsch".into(),
            uuid: Uuid::nil(),
            name: "Input filter".into(),
            members: 5,
            pills: Vec::new(),
            wires: 0,
            others: 0,
            locked: false,
            hidden: false,
            can_add: true,
            can_remove: true,
        }),
        ..UnionsPanelView::default()
    });
    ctx
}

/// The filter's input starts after the search field's padding, icon and
/// gap.
#[test]
fn the_filter_is_the_kit_search_field_in_both_themes() {
    for id in THEMES {
        let ctx = context(id);
        let inputs = lay_out_inputs(super::view(&ctx), Size::new(320.0, 500.0));
        let lead = FIELD_PAD_X + SEARCH_ICON + FIELD_GAP;
        assert!(inputs[0].bounds.x >= lead - 0.5, "{id:?} {:?}", inputs[0]);
    }
}

/// "Remove selection" is the small button height and no wider than its
/// label needs.
#[test]
fn the_selection_buttons_are_small_and_hug_their_label_in_both_themes() {
    for id in THEMES {
        let ctx = context(id);
        let label = signex_i18n::t!(ctx.i18n, signex_i18n::ids::UNIONS_FOOT_REMOVE);
        let button = foot::small_button(&ctx, label, Some(crate::panels::PanelMsg::ClearErc));
        let size = root_size(button, Size::new(400.0, 100.0));
        assert!(
            (size.height - BUTTON_SMALL_HEIGHT).abs() < 0.5,
            "{id:?} {size:?}"
        );
        assert!(size.width < 200.0, "{id:?} {size:?}");
    }
}
