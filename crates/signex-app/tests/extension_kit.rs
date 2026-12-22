//! #3903: the app's Graphite kit pieces an extension draws with are public
//! under `signex_app::extension`, so an extension looks like the app
//! without copies. Each re-export is used here only through its public
//! path, as an extension would, and is the app's own item: same type, same
//! colours, same faces.

use iced::widget::button;
use iced::{Element, Theme};
use signex_app::extension::kit::button::{danger, primary, secondary};
use signex_app::extension::kit::callout::callout;
use signex_app::extension::kit::check_pip::PipMark;
use signex_app::extension::kit::list_box::{list_box, status_pill};
use signex_app::extension::kit::row_button;
use signex_app::extension::kit::segmented::Segment;
use signex_app::extension::project_thumbnail::sheet_canvas;
use signex_app::extension::styles::{DialogIcon, PillTone};
use signex_i18n::UserText;
use signex_types::theme::{ThemeId, theme_tokens};

/// Both arguments are the same type: a re-export, not a copy.
fn same<T>(_: T, _: T) {}

#[test]
fn the_list_box_and_its_status_pill_build_from_the_public_path() {
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let pill: Element<'_, ()> = status_pill(&tokens, UserText::new("Ready"));
    let _list: Element<'_, ()> = list_box(&tokens, vec![pill]);
}

#[test]
fn the_callout_builds_with_a_public_dialog_icon() {
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let _note: Element<'_, ()> = callout(&tokens, DialogIcon::Info, UserText::new("Saved"));
    same(DialogIcon::Warn, signex_app::styles::DialogIcon::Warn);
}

#[test]
fn the_row_button_face_is_the_apps() {
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let theme = Theme::Light;
    for selected in [false, true] {
        let public = row_button::style(&tokens, selected)(&theme, button::Status::Active);
        let app =
            signex_app::kit::row_button::style(&tokens, selected)(&theme, button::Status::Active);
        assert_eq!(public.background, app.background, "selected {selected}");
    }
}

/// A row button with rounded corners from the public path is the app's
/// face, and the default stays square.
#[test]
fn the_rounded_row_button_face_is_the_apps() {
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let theme = Theme::Dark;
    let status = button::Status::Hovered;
    for selected in [false, true] {
        let public = row_button::style_with_radius(&tokens, selected, 6.0)(&theme, status);
        let app =
            signex_app::kit::row_button::style_with_radius(&tokens, selected, 6.0)(&theme, status);
        assert_eq!(public, app, "selected {selected}");
        let square = row_button::style(&tokens, selected)(&theme, status);
        assert_eq!(
            square.border.radius,
            row_button::DEFAULT_RADIUS.into(),
            "selected {selected}"
        );
    }
}

/// The canvas legend builds from its public path alone, as an extension's
/// own view would draw it.
#[test]
fn the_canvas_legend_builds_from_the_public_path() {
    use signex_app::extension::kit::canvas_legend::{LegendGlyph, LegendRow, canvas_legend};
    use signex_app::extension::styles::TextScale;
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let glyph = iced::widget::svg::Handle::from_memory(&b"<svg/>"[..]);
    let rows = vec![
        LegendRow {
            glyph: LegendGlyph::Swatch,
            text: UserText::new("Pending").into(),
            ink: iced::Color::BLACK,
        },
        LegendRow {
            glyph: LegendGlyph::Svg(glyph),
            text: UserText::new("Checked").into(),
            ink: iced::Color::BLACK,
        },
    ];
    let _: Element<'_, ()> = canvas_legend(&tokens, TextScale::DEFAULT, rows);
}

#[test]
fn the_button_faces_are_the_apps() {
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let theme = Theme::Dark;
    let status = button::Status::Hovered;
    assert_eq!(
        primary(&tokens)(&theme, status).background,
        signex_app::kit::button::primary(&tokens)(&theme, status).background
    );
    assert_eq!(
        secondary(&tokens)(&theme, status).background,
        signex_app::kit::button::secondary(&tokens)(&theme, status).background
    );
    assert_eq!(
        danger(&tokens)(&theme, status).background,
        signex_app::kit::button::danger(&tokens)(&theme, status).background
    );
}

/// #4171: the small primary face reached through the public path
/// is the app's, every style value in every state, in both themes.
#[test]
fn the_small_primary_face_is_the_apps() {
    use signex_app::extension::kit::button::small_primary;
    for (id, theme) in [
        (ThemeId::GraphiteLight, Theme::Light),
        (ThemeId::GraphiteDark, Theme::Dark),
    ] {
        let tokens = theme_tokens(id);
        for status in [
            button::Status::Active,
            button::Status::Hovered,
            button::Status::Pressed,
            button::Status::Disabled,
        ] {
            assert_eq!(
                small_primary(&tokens)(&theme, status),
                signex_app::kit::button::small_primary(&tokens)(&theme, status),
                "{id:?} {status:?}"
            );
        }
    }
}

/// #4125: the tab close face reached through the public path is the app's,
/// every style value in every state.
#[test]
fn the_tab_close_face_is_the_apps() {
    use signex_app::extension::kit::button_faces::tab_close;
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        let theme = Theme::Dark;
        for status in [
            button::Status::Active,
            button::Status::Hovered,
            button::Status::Pressed,
        ] {
            assert_eq!(
                tab_close(&tokens)(&theme, status),
                signex_app::kit::button_faces::tab_close(&tokens)(&theme, status),
                "{id:?} {status:?}"
            );
        }
    }
}

#[test]
fn the_segment_check_pip_mark_and_pill_tone_are_the_apps_types() {
    let segment = Segment::new(3_u8, UserText::new("Three"));
    assert_eq!(segment.value, 3);
    same(
        segment,
        signex_app::kit::segmented::Segment::new(4_u8, UserText::new("Four")),
    );
    same(PipMark::Mixed, signex_app::kit::check_pip::PipMark::On);
    same(PillTone::Info, signex_app::styles::PillTone::Ok);
}

#[test]
fn the_sheet_canvas_colours_are_the_apps() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        assert_eq!(
            sheet_canvas(&tokens),
            signex_app::project_thumbnail::sheet_canvas(&tokens)
        );
    }
}

/// #4171: the canvas chip shell at the kit's root is the app's, the canvas
/// legend card's shell, in both themes.
#[test]
fn the_canvas_chip_shell_is_the_apps() {
    use signex_app::extension::kit::canvas_chip_shell;
    for (id, theme) in [
        (ThemeId::GraphiteLight, Theme::Light),
        (ThemeId::GraphiteDark, Theme::Dark),
    ] {
        let tokens = theme_tokens(id);
        assert_eq!(
            canvas_chip_shell(&tokens)(&theme),
            signex_app::kit::surface::canvas_chip_shell(&tokens)(&theme),
            "{id:?}"
        );
        let _: Element<'_, ()> = iced::Widget::boxed(
            iced::widget::container(iced::widget::Space::new()).style(canvas_chip_shell(&tokens)),
        );
    }
}

/// #4190: the floating card at the kit's root is the app's floating card
/// face, the one its menus and popovers wear, in both themes, and it builds
/// a container through its public path.
#[test]
fn the_floating_card_is_the_apps_floating_card_face() {
    use signex_app::extension::kit::floating_card;
    use signex_app::kit::chrome_faces::strips::floating_card_face;
    for (id, theme) in [
        (ThemeId::GraphiteLight, Theme::Light),
        (ThemeId::GraphiteDark, Theme::Dark),
    ] {
        let tokens = theme_tokens(id);
        assert_eq!(
            floating_card(&tokens)(&theme),
            floating_card_face(&tokens)(&theme),
            "{id:?}"
        );
        let _: Element<'_, ()> = iced::Widget::boxed(
            iced::widget::container(iced::widget::Space::new()).style(floating_card(&tokens)),
        );
    }
}

/// #4190: a theme switch changes the extension's floating card as it
/// changes the app's: the light and dark faces differ, the same way.
#[test]
fn a_theme_switch_changes_the_floating_card_with_the_apps() {
    use signex_app::extension::kit::floating_card;
    use signex_app::kit::chrome_faces::strips::floating_card_face;
    use signex_types::theme::ThemeTokens;
    let (light, dark) = (
        theme_tokens(ThemeId::GraphiteLight),
        theme_tokens(ThemeId::GraphiteDark),
    );
    let theme = Theme::Light;
    let face = |tokens: &ThemeTokens| floating_card(tokens)(&theme);
    let app = |tokens: &ThemeTokens| floating_card_face(tokens)(&theme);
    assert_ne!(face(&light), face(&dark), "the theme reaches the face");
    assert_eq!(
        (face(&light), face(&dark)),
        (app(&light), app(&dark)),
        "the same change as the app's"
    );
}

/// #4084: the editor's text scale and its steps are the app's own types,
/// and a view reads the scale from its view context, through public paths.
#[test]
fn the_text_scale_is_the_apps_and_a_view_reads_it() {
    use signex_app::extension::ViewContext;
    use signex_app::extension::styles::{Spacing, TextScale, TypeScale};
    same(TextScale::DEFAULT, signex_app::styles::TextScale::DEFAULT);
    same(TypeScale::DEFAULT, signex_app::styles::TypeScale::DEFAULT);
    same(Spacing::DEFAULT, signex_app::styles::Spacing::DEFAULT);
    assert_eq!(TextScale::DEFAULT.type_scale, TypeScale::DEFAULT);
    assert_eq!(TextScale::DEFAULT.spacing, Spacing::DEFAULT);

    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let i18n = signex_i18n::I18n::en_us();
    let cx = ViewContext::for_tests(&tokens, &i18n);
    let scale: TextScale = cx.text_scale();
    assert_eq!(scale, TextScale::DEFAULT);
    assert_eq!(scale.type_scale.body, TypeScale::DEFAULT.body);
}

/// The pieces signex-ai's views draw with: each builds from its public
/// path, and each face is the app's.
#[test]
fn the_further_kit_pieces_build_from_the_public_path() {
    use signex_app::extension::kit;
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let i18n = signex_i18n::I18n::en_us();
    let label = || UserText::new("Label");
    let _: Element<'_, ()> = kit::callout(&tokens, DialogIcon::Warn, label());
    let _: Element<'_, ()> = kit::card(&tokens, kit::key_cap::<()>(&tokens, label()));
    let _: Element<'_, ()> = kit::chip(&tokens, &i18n, label(), Some(2), true, Some(()));
    let glyph = iced::widget::svg::Handle::from_memory(&b"<svg/>"[..]);
    let _: Element<'_, ()> =
        kit::icon_chip(&tokens, &i18n, glyph, label(), Some(2), false, Some(()));
    let _: Element<'_, ()> = kit::icon_button_of(
        &tokens,
        iced::widget::svg(iced::widget::svg::Handle::from_memory(&b"<svg/>"[..])),
        Some(()),
    );
    let _: Element<'_, ()> =
        kit::preview_frame(&tokens, label(), kit::key_cap(&tokens, label()), None);
    let _: Element<'_, ()> = kit::list_box::tone_pill(&tokens, PillTone::Warn, label());
    let _: Element<'_, ()> = kit::segmented::segmented(
        &tokens,
        vec![Segment::new(1_u8, label()), Segment::new(2_u8, label())],
        1,
        |_| (),
    );
    let _: Element<'_, ()> = kit::check_pip::check_pip(&tokens, PipMark::On);
    let _: Element<'_, ()> =
        kit::unit_field::unit_field(&tokens, "1.0".to_owned(), label(), false, |_| (), ());
    let _: Element<'_, ()> =
        kit::button::small_labelled(label().into(), kit::button::small(&tokens), Some(()));

    let theme = Theme::Light;
    let status = button::Status::Hovered;
    assert_eq!(
        kit::ghost(&tokens)(&theme, status).background,
        signex_app::kit::ghost(&tokens)(&theme, status).background
    );
    assert_eq!(
        kit::button::small(&tokens)(&theme, status).background,
        signex_app::kit::button::small(&tokens)(&theme, status).background
    );
    let checkbox = iced::widget::checkbox::Status::Active { is_checked: true };
    assert_eq!(
        kit::form_face::checkbox_face(&theme, checkbox).background,
        signex_app::kit::form_face::checkbox_face(&theme, checkbox).background
    );
}
