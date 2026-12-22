//! Mockup row 217 (#3159): the Annotate dialog's Page Numbering choice sets
//! the project's numbering scheme as one General undo step, and each option
//! shows what it gives.

use iced::{Color, Size};
use signex_i18n::{I18n, ids, t};
use signex_types::designator::NumberingScheme;
use signex_types::theme::{ThemeId, theme_tokens};

use super::{OPTION_H, SP, TS, example_box, example_designators, example_page, scheme_option};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{AnnotateMsg, Message, Signex};
use crate::layout_probe::{draw_pixels, lay_out_texts, root_size};

fn pick(app: &mut Signex, scheme: NumberingScheme) {
    let _ = app.update(Message::Annotate(AnnotateMsg::NumberingPicked(scheme)));
}

fn project_app() -> Signex {
    let dir = std::env::temp_dir().join(format!("signex-annot-num-{}", uuid::Uuid::now_v7()));
    app_workspace(&dir.to_string_lossy(), &["top.snxsch", "power.snxsch"])
}

fn scheme_of(app: &Signex) -> NumberingScheme {
    app.document_state.projects[0].data.annotate_numbering()
}

#[test]
fn the_example_page_comes_from_the_active_start_else_the_sample_page() {
    assert_eq!(example_page(NumberingScheme::PageHundreds, Some(201)), 2);
    assert_eq!(example_page(NumberingScheme::PageThousands, Some(3001)), 3);
    assert_eq!(example_page(NumberingScheme::Continuous, Some(1)), 2);
    assert_eq!(example_page(NumberingScheme::PageHundreds, None), 2);
    assert_eq!(example_designators(201), "R201, C201, U201");
}

#[test]
fn a_pick_sets_the_project_scheme_as_one_undo_step_each() {
    let mut app = project_app();
    let id = app.document_state.projects[0].id;
    assert_eq!(scheme_of(&app), NumberingScheme::Continuous);
    pick(&mut app, NumberingScheme::PageHundreds);
    assert_eq!(scheme_of(&app), NumberingScheme::PageHundreds);
    pick(&mut app, NumberingScheme::PageThousands);
    assert_eq!(scheme_of(&app), NumberingScheme::PageThousands);
    // Picking the scheme already set adds no step.
    pick(&mut app, NumberingScheme::PageThousands);
    assert!(app.step_project_tab_history(id, true));
    assert_eq!(scheme_of(&app), NumberingScheme::PageHundreds);
    assert!(app.step_project_tab_history(id, true));
    assert_eq!(scheme_of(&app), NumberingScheme::Continuous);
    assert!(!app.step_project_tab_history(id, true));
    // Continuous again is stored as no key, as the command stores it.
    pick(&mut app, NumberingScheme::PageHundreds);
    pick(&mut app, NumberingScheme::Continuous);
    assert_eq!(app.document_state.projects[0].data.annotation, None);
}

#[test]
fn a_pick_on_a_sheet_in_no_project_changes_nothing() {
    let (mut app, _boot) = Signex::new();
    assert!(app.document_state.projects.is_empty());
    pick(&mut app, NumberingScheme::PageHundreds);
    assert!(app.document_state.projects.is_empty());
}

#[test]
fn the_dialog_lists_every_scheme_with_its_result() {
    let mut app = project_app();
    app.ui_state.window_size = (1100.0, 760.0);
    let texts: Vec<String> =
        lay_out_texts(app.view_annotate_dialog(), iced::Size::new(1100.0, 760.0))
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect();
    for want in [
        "PAGE NUMBERING",
        "Continuous",
        "R1, R2, R3 …",
        "Per sheet, in 100s",
        "sheet 2 → R201",
        "Per sheet, in 1000s",
        "sheet 2 → R2001",
    ] {
        assert!(
            texts.iter().any(|t| t == want),
            "no {want:?} in the dialog: {texts:#?}"
        );
    }
}

/// #3458 (mockup row 217): the fourth option, Custom prefix per sheet, with
/// its result beside it.
#[test]
fn the_dialog_offers_the_custom_prefix_per_sheet_scheme() {
    let mut app = project_app();
    app.ui_state.window_size = (1100.0, 760.0);
    let texts: Vec<String> =
        lay_out_texts(app.view_annotate_dialog(), iced::Size::new(1100.0, 760.0))
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect();
    for want in ["Custom prefix per sheet", "PWR_R1"] {
        assert!(
            texts.iter().any(|t| t == want),
            "no {want:?} in the dialog: {texts:#?}"
        );
    }
}

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

fn rgb(pixels: &[u8], width: f32, x: f32, y: f32) -> [u8; 3] {
    let i = (y as usize * width as usize + x as usize) * 4;
    [pixels[i], pixels[i + 1], pixels[i + 2]]
}

fn near(got: [u8; 3], want: Color, tolerance: u8) -> bool {
    let [r, g, b, _] = want.into_rgba8();
    got.iter()
        .zip([r, g, b])
        .all(|(g, w)| g.abs_diff(w) <= tolerance)
}

/// Mockup row 217 (S45): an option is a plain 22 px line, and picking it
/// changes only the radio, never a card around the line.
#[test]
fn a_scheme_option_is_a_plain_line_whose_radio_alone_marks_the_pick() {
    let i18n = I18n::en_us();
    let window = Size::new(360.0, 60.0);
    for id in THEMES {
        let theme = theme_tokens(id);
        let option = |picked: bool| {
            scheme_option(
                &i18n,
                &theme,
                NumberingScheme::PageHundreds,
                picked,
                2,
                "",
                Some(Message::noop()),
            )
        };
        assert_eq!(root_size(option(true), window).height, OPTION_H, "{id:?}");
        let (on, off) = (
            draw_pixels(option(true), window),
            draw_pixels(option(false), window),
        );
        let width = window.width as usize;
        let last_changed = (0..width)
            .rev()
            .find(|&x| {
                (0..window.height as usize).any(|y| {
                    let i = (y * width + x) * 4;
                    on[i..i + 3] != off[i..i + 3]
                })
            })
            .expect("the radio changes");
        assert!(
            (last_changed as f32) < TS.body * 2.0,
            "{id:?}: the pick repaints up to x={last_changed}, past the radio"
        );
    }
}

/// Mockup row 217 (S45): the Example sits in a sunken box, its designators
/// in the accent text.
#[test]
fn the_example_box_is_sunken_with_the_designators_in_the_accent() {
    let i18n = I18n::en_us();
    let window = Size::new(360.0, 60.0);
    let (sheet, designators) = ("power.snxsch", "R201, C201, U201");
    for id in THEMES {
        let theme = theme_tokens(id);
        let r = crate::styles::tokens::resolve(&theme);
        let example = || {
            let sentence = t!(
                i18n,
                ids::DIALOG_ANNOTATE_NUMBERING_EXAMPLE_PAGE,
                "sheet" => sheet,
                "page" => 2,
                "designators" => designators
            );
            example_box(sentence, sheet, designators, &theme)
        };
        let size = root_size(example(), window);
        let pixels = draw_pixels(example(), window);
        let fill = rgb(&pixels, window.width, SP.m / 2.0, size.height / 2.0);
        assert!(near(fill, r.sunken, 2), "{id:?}: {fill:?} is not sunken");
        let accent = (0..size.height as usize).any(|y| {
            (0..window.width as usize).any(|x| {
                near(
                    rgb(&pixels, window.width, x as f32, y as f32),
                    r.accent_text,
                    40,
                )
            })
        });
        assert!(accent, "{id:?}: no designator in the accent text");
    }
}

/// #3458: picking the fourth scheme stores `sheet_prefix`, one undo step
/// like the others.
#[test]
fn a_pick_of_the_custom_prefix_scheme_is_one_undo_step() {
    let mut app = project_app();
    let id = app.document_state.projects[0].id;
    pick(&mut app, NumberingScheme::SheetPrefix);
    assert_eq!(scheme_of(&app), NumberingScheme::SheetPrefix);
    assert!(app.step_project_tab_history(id, true));
    assert_eq!(scheme_of(&app), NumberingScheme::Continuous);
}
