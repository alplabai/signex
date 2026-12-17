//! #3479, mockup row 90: the matrix card's Pour – Any row edits the board's
//! pour clearance (`PcbSetup::pour_clearance`), one undo step on the board,
//! and an unset value follows the global clearance.

use iced::Size;
use signex_types::theme::{ThemeId, theme_tokens};

use super::RulesTabMsg;
use super::matrix_tests::{app_with_board, send, show_matrix};
use super::update_pour::parsed_mm;
use crate::app::Signex;
use crate::app::state::ProjectId;
use crate::layout_probe::{LaidOutText, lay_out_texts};

fn pour_of(app: &Signex, id: ProjectId) -> Option<f64> {
    let (_, board) = app.rules_board(id).expect("the board is open");
    board.setup.as_ref().and_then(|s| s.pour_clearance)
}

fn type_and_enter(app: &mut Signex, id: ProjectId, text: &str) {
    send(
        app,
        RulesTabMsg::PourClearanceTyped {
            project_id: id,
            text: text.into(),
        },
    );
    send(app, RulesTabMsg::PourClearanceCommitted { project_id: id });
}

#[test]
fn a_typed_pour_clearance_is_one_board_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    show_matrix(&mut app, id);
    assert_eq!(
        pour_of(&app, id),
        None,
        "unset: pours follow the global one"
    );

    type_and_enter(&mut app, id, "0.4");
    assert_eq!(pour_of(&app, id), Some(0.4));
    assert_eq!(app.document_view.project_tabs[&id].rules.pour_edit, None);
    let (_, board) = app.rules_board(id).unwrap();
    assert_eq!(board.pour_clearance_mm(), 0.4);

    // The same value again is no step; the undo glyph is one.
    type_and_enter(&mut app, id, "0.4mm");
    send(
        &mut app,
        RulesTabMsg::PourClearanceCleared { project_id: id },
    );
    assert_eq!(pour_of(&app, id), None);

    let (path, _) = app.rules_board(id).unwrap();
    assert!(app.step_board_history(&path, true), "undo the clear");
    assert_eq!(pour_of(&app, id), Some(0.4));
    assert!(app.step_board_history(&path, true), "undo the set");
    assert_eq!(
        pour_of(&app, id),
        None,
        "two steps: the repeated value made none"
    );
}

#[test]
fn a_bad_pour_clearance_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    show_matrix(&mut app, id);
    for bad in ["abc", "-1", "0"] {
        type_and_enter(&mut app, id, bad);
        assert_eq!(pour_of(&app, id), None, "{bad}");
        assert!(
            app.document_view.project_tabs[&id].rules.refused.is_some(),
            "{bad}: the refusal is kept"
        );
    }
    assert_eq!(parsed_mm(""), Ok(None), "blank follows the global one");
    assert_eq!(parsed_mm(" 0.25 mm "), Ok(Some(0.25)));
}

fn laid_out(app: &Signex, id: ProjectId) -> Vec<LaidOutText> {
    lay_out_texts(app.view_rules_tab(id), Size::new(1400.0, 760.0))
}

/// The Pour – Any row sits in the card under Via – Via, its label in the
/// same column as the other pairs, in both themes.
#[test]
fn the_pour_row_is_the_last_row_of_the_card_in_light_and_dark() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    show_matrix(&mut app, id);
    app.rules_tab_mut(id).matrix_open = Some(("HV".into(), "LV".into()));
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        app.document_view.panel_ctx.tokens = theme_tokens(theme);
        let texts = laid_out(&app, id);
        let find = |label: &str| {
            texts
                .iter()
                .find(|t| t.text.replace(['\u{2068}', '\u{2069}'], "") == label)
                .unwrap_or_else(|| panic!("{theme:?}: no {label} row: {texts:#?}"))
        };
        let (via, pour) = (find("Via – Via"), find("Pour – Any"));
        assert!(
            pour.bounds.y > via.bounds.y,
            "{theme:?}: {pour:?} is not under {via:?}"
        );
        assert!(
            (pour.bounds.x - via.bounds.x).abs() < 1.0,
            "{theme:?}: the label is not in the pair column"
        );
        // The grey global clearance the row follows is the input's
        // placeholder, which the probe cannot read (it is not a text widget):
        // the view takes it from `pour_placeholder`, checked here against the
        // board's own global clearance and against another value; the row
        // itself is an input on the label's line with no value typed.
        let i18n = app.ui_state.i18n.as_ref();
        let plain = |mm: f64| {
            super::view::pour_placeholder(mm, i18n)
                .as_str()
                .replace(['\u{2068}', '\u{2069}'], "")
        };
        let (_, board) = app.rules_board(id).expect("the board is open");
        let global = board.pour_clearance_mm();
        let follows = plain(global);
        assert!(
            follows.contains(&global.to_string()),
            "{theme:?}: {follows} does not show {global}"
        );
        let other = if (global - 0.3).abs() < 1e-9 {
            0.4
        } else {
            0.3
        };
        assert!(plain(other).contains(&other.to_string()), "{theme:?}");
        assert_ne!(
            follows,
            plain(other),
            "{theme:?}: the value follows the clearance"
        );
        // The value itself is empty: the board sets no pour clearance and no
        // draft is typed, so what the input shows is only its placeholder.
        assert_eq!(pour_of(&app, id), None, "{theme:?}: the board sets none");
        assert_eq!(
            app.document_view.project_tabs[&id].rules.pour_edit, None,
            "{theme:?}: a draft is typed"
        );
        let inputs =
            crate::layout_probe::lay_out_inputs(app.view_rules_tab(id), Size::new(1400.0, 760.0));
        // With no value typed, the probe reports the input's placeholder: the
        // clearance the row follows.
        assert!(
            inputs.iter().any(|i| {
                (i.bounds.center_y() - pour.bounds.center_y()).abs() < 1.0
                    && i.bounds.x > pour.bounds.x
                    && i.text.replace(['\u{2068}', '\u{2069}'], "") == follows
            }),
            "{theme:?}: the row's input does not show {follows:?}: {inputs:#?}"
        );
        assert!(
            pour.bounds.x + pour.bounds.width < 1400.0,
            "{theme:?}: {pour:?} leaves the window"
        );
    }
}

/// #2182: a clearance typed with a comma is refused with the reason.
#[test]
fn a_comma_clearance_is_refused_with_the_reason() {
    for typed in ["0,25", "1,000"] {
        assert_eq!(
            parsed_mm(typed),
            Err("Use '.' as the decimal separator.".to_string())
        );
    }
    assert_eq!(parsed_mm("0.25"), Ok(Some(0.25)));
}

/// #2182: on a comma layout the keypad's decimal key types `.` in the
/// Pour – Any value, as in the matrix's other clearance cells.
#[test]
fn the_keypad_decimal_key_types_a_point_in_the_pour_value() {
    use crate::app::{Message, ProjectMsg};
    use crate::keypad_probe::{keypad_decimal_in, last_typed};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    show_matrix(&mut app, id);
    app.rules_tab_mut(id).matrix_open = Some(("HV".into(), "LV".into()));
    send(
        &mut app,
        RulesTabMsg::PourClearanceTyped {
            project_id: id,
            text: "77".into(),
        },
    );
    let messages = keypad_decimal_in(|| app.view_rules_tab(id), Size::new(1400.0, 760.0), "77");
    let typed = last_typed(messages, |m| match m {
        Message::Project(ProjectMsg::Rules(RulesTabMsg::PourClearanceTyped { text, .. })) => {
            Some(text)
        }
        _ => None,
    });
    assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
}
