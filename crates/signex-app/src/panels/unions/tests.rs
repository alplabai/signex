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
use crate::layout_probe::{lay_out_inputs, lay_out_texts, root_size};
use crate::styles::{TextScale, TypeScale};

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

fn key(key: iced::keyboard::Key, text: Option<&str>) -> iced::Event {
    use iced::keyboard;
    iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: text.map(Into::into),
        repeat: false,
    })
}

fn click() -> [iced::Event; 2] {
    use iced::mouse;
    [
        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]
}

/// A name field with the focus, in `id`'s theme: the capture and the point
/// over the field.
fn focused_name_field(
    ctx: &PanelContext,
) -> (
    crate::layout_probe::Capture<'_, crate::panels::PanelMsg>,
    iced::Point,
) {
    let window = Size::new(320.0, 500.0);
    let field = lay_out_inputs(foot::view(ctx).expect("a foot"), window)
        .into_iter()
        .next()
        .expect("the name field")
        .bounds
        .center();
    let mut view = crate::layout_probe::Capture::new(foot::view(ctx).expect("a foot"), window);
    let _ = view.move_to(field);
    let _ = view.send(&click());
    (view, field)
}

/// #3482: typing in the name field sends the draft; Enter sends the commit.
#[test]
fn typing_sends_the_draft_and_enter_commits_in_both_themes() {
    use crate::app::unions::UnionsMsg;
    use crate::panels::PanelMsg;
    use iced::keyboard::{Key, key::Named};
    for id in THEMES {
        let ctx = context(id);
        let (mut view, _) = focused_name_field(&ctx);
        let typed = view.send(&[key(Key::Character("x".into()), Some("x"))]);
        assert!(
            typed.iter().any(|m| matches!(
                m,
                PanelMsg::Unions(UnionsMsg::RenameEdited(text)) if text == "Input filterx"
            )),
            "{id:?} {typed:?}"
        );
        let entered = view.send(&[key(Key::Named(Named::Enter), None)]);
        assert!(
            entered
                .iter()
                .any(|m| matches!(m, PanelMsg::Unions(UnionsMsg::RenameCommitted))),
            "{id:?} {entered:?}"
        );
    }
}

/// #3482: Esc sends the cancel ahead of the blur's commit, so a cancelled
/// draft has nothing left to commit.
#[test]
fn escape_cancels_ahead_of_the_blur_in_both_themes() {
    use crate::app::unions::UnionsMsg;
    use crate::panels::PanelMsg;
    use iced::keyboard::{Key, key::Named};
    for id in THEMES {
        let ctx = context(id);
        let (mut view, _) = focused_name_field(&ctx);
        let sent = view.send(&[key(Key::Named(Named::Escape), None)]);
        assert!(
            matches!(
                sent.first(),
                Some(PanelMsg::Unions(UnionsMsg::RenameCancelled))
            ),
            "{id:?} {sent:?}"
        );
    }
}

/// #3482: leaving the field, by a press elsewhere, sends the commit.
#[test]
fn leaving_the_name_field_commits_in_both_themes() {
    use crate::app::unions::UnionsMsg;
    use crate::panels::PanelMsg;
    for id in THEMES {
        let ctx = context(id);
        let (mut view, _) = focused_name_field(&ctx);
        let _ = view.move_to(iced::Point::new(2.0, 400.0));
        let sent = view.send(&click());
        assert!(
            sent.iter()
                .any(|m| matches!(m, PanelMsg::Unions(UnionsMsg::RenameCommitted))),
            "{id:?} {sent:?}"
        );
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

/// The panel's "Tags" caption as it is drawn, and where it lands with the
/// context drawn at text size `scale`.
fn tags_caption(id: ThemeId, scale: TextScale) -> (String, iced::Rectangle) {
    let mut ctx = context(id);
    ctx.text_scale = scale;
    let label = ctx
        .i18n
        .message_plain(signex_i18n::ids::UNIONS_PANEL_TAGS, &[]);
    let texts = lay_out_texts(super::view(&ctx), Size::new(320.0, 500.0));
    let bounds = crate::layout_probe::find(&texts, &label).bounds;
    (label, bounds)
}

/// #4084: the panel draws at its context's text scale, so at 16 px its
/// text and its rows are larger than at the default 12 px, in both themes.
#[test]
fn the_panel_grows_with_the_text_size_in_both_themes() {
    use crate::text_size::scale_for_px;
    for id in THEMES {
        let (_, default) = tags_caption(id, scale_for_px(12));
        let (_, large) = tags_caption(id, scale_for_px(16));
        assert!(
            large.height > default.height,
            "{id:?} {default:?} {large:?}"
        );
        assert!(large.width > default.width, "{id:?} {default:?} {large:?}");
    }
    let row = super::rows::row_height;
    assert!(row(scale_for_px(16)) > row(scale_for_px(12)));
}

/// #4084, the control for the test above: at the default size the panel
/// lays out as it did when it read the per-file default consts.
#[test]
fn at_the_default_text_size_the_panel_is_unchanged_in_both_themes() {
    use iced::widget::Widget as _;
    for id in THEMES {
        let (label, drawn) = tags_caption(id, TextScale::DEFAULT);
        let before = crate::layout_probe::natural::<crate::panels::PanelMsg>(
            signex_widgets::text(signex_i18n::UserText::new(label.clone()))
                .size(TypeScale::DEFAULT.caption)
                .boxed(),
            &label,
        );
        assert_eq!(
            (drawn.width, drawn.height),
            (before.width, before.height),
            "{id:?}"
        );
    }
    assert_eq!(
        super::rows::row_height(TextScale::DEFAULT),
        crate::styles::chrome_px(42.0 * 11.0 / 12.0)
    );
}
