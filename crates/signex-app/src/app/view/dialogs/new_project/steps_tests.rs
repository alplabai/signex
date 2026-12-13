//! #3073: the New Project dialog with and without extension steps. With no
//! extension the footer is the built-in one; with steps it says which page
//! of how many, offers Next until the last page, and a step page shows the
//! step's heading and view, whose new value reaches the draft.

use iced::Size;
use serde_json::json;
use signex_i18n::{MessageId, ids};

use crate::app::new_project::{ExtensionStepMsg, NewProjectMsg};
use crate::app::{Message, Signex};
use crate::extension::test_project_data::{SET, STEP_TITLE, UNSET, planners};
use crate::layout_probe::{lay_out_texts, messages_on_click};
use crate::task_driver::TaskDriver;

const WINDOW: Size = Size::new(1200.0, 800.0);

fn says(id: MessageId, args: &[(&str, signex_i18n::Arg)]) -> String {
    signex_i18n::I18n::en_us().message(id, args).into_string()
}
fn settle(app: &mut Signex, msg: Message) {
    let task = app.update(msg);
    TaskDriver::new().settle(app, task).expect("settled");
}

/// The dialog open, named and placed in `dir`, so its target is clear.
fn open(app: &mut Signex, dir: &std::path::Path) {
    let task = app.open_new_project_dialog();
    TaskDriver::new().settle(app, task).expect("settled");
    let location = NewProjectMsg::LocationEdited(dir.display().to_string());
    settle(app, Message::from(location));
}

fn texts(app: &Signex) -> Vec<String> {
    lay_out_texts(app.view_new_project_window(), WINDOW)
        .into_iter()
        .map(|laid_out| laid_out.text)
        .collect()
}

#[test]
fn with_no_extension_the_footer_is_the_built_in_one() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, _t) = Signex::new();
    open(&mut app, tmp.path());
    let shown = texts(&app);
    assert!(shown.contains(&says(ids::DIALOG_NEW_PROJECT_CREATE, &[])));
    assert!(shown.contains(&says(ids::DIALOG_NEW_PROJECT_FOOTER_HINT, &[])));
    for absent in [
        ids::DIALOG_NEW_PROJECT_NEXT,
        ids::DIALOG_NEW_PROJECT_BACK,
        ids::DIALOG_NEW_PROJECT_SKIP,
    ] {
        assert!(!shown.contains(&says(absent, &[])), "{absent:?} shown");
    }
}

#[test]
fn a_step_page_shows_its_view_and_its_value_reaches_the_draft() {
    let tmp = tempfile::tempdir().unwrap();
    let (app, _t) = Signex::new();
    let mut app = app.with_extensions(planners());
    open(&mut app, tmp.path());
    let step_of = |step: usize| {
        let i18n = signex_i18n::I18n::en_us();
        signex_i18n::t!(i18n, ids::DIALOG_NEW_PROJECT_STEP_OF, "step" => step, "count" => 3_usize)
            .into_string()
    };

    // The dialog's own page: Next where Create was, and page 1 of 3.
    let shown = texts(&app);
    assert!(shown.contains(&says(ids::DIALOG_NEW_PROJECT_NEXT, &[])));
    assert!(!shown.contains(&says(ids::DIALOG_NEW_PROJECT_CREATE, &[])));
    assert!(shown.contains(&step_of(1)));
    assert!(!shown.contains(&says(STEP_TITLE, &[])), "no step drawn yet");

    settle(&mut app, Message::from(NewProjectMsg::SubmitRequested));
    let shown = texts(&app);
    assert!(shown.contains(&step_of(2)));
    assert!(shown.contains(&says(STEP_TITLE, &[])), "the step's heading");
    assert!(shown.contains(&says(UNSET, &[])), "no value yet");
    assert!(shown.contains(&says(ids::DIALOG_NEW_PROJECT_BACK, &[])));
    assert!(shown.contains(&says(ids::DIALOG_NEW_PROJECT_SKIP, &[])));

    // The step's button sends its new value for its own extension.
    let sent = messages_on_click(app.view_new_project_window(), WINDOW, &says(SET, &[]));
    assert_eq!(sent.len(), 1, "one press, one message");
    let Message::Project(crate::app::ProjectMsg::Setup(NewProjectMsg::Step(
        ExtensionStepMsg::ValueEdited { extension, value },
    ))) = &sent[0]
    else {
        panic!("a step value: {:?}", sent[0]);
    };
    assert_eq!(
        (extension.as_str(), value),
        ("first", &json!({"from": "first"}))
    );
    for message in sent {
        settle(&mut app, message);
    }
    let shown = texts(&app);
    assert!(
        shown.contains(&json!({"from": "first"}).to_string()),
        "{shown:?}"
    );

    // The last page creates.
    settle(&mut app, Message::from(NewProjectMsg::SubmitRequested));
    let shown = texts(&app);
    assert!(shown.contains(&step_of(3)));
    assert!(shown.contains(&says(ids::DIALOG_NEW_PROJECT_CREATE, &[])));
}

/// #3889: a step reads the draft's name and folder from its view context,
/// and the footer's count leaves out a step its hook hides.
#[test]
fn a_step_reads_the_draft_and_the_count_leaves_out_hidden_steps() {
    use crate::extension::test_project_data::{
        SHOWN_NAME, draft_folder_line, draft_name_line, gated_planners,
    };
    let tmp = tempfile::tempdir().unwrap();
    let (app, _t) = Signex::new();
    let (host, _closings) = gated_planners();
    let mut app = app.with_extensions(host);
    open(&mut app, tmp.path());
    let step_of = |step: usize, count: usize| {
        let i18n = signex_i18n::I18n::en_us();
        signex_i18n::t!(i18n, ids::DIALOG_NEW_PROJECT_STEP_OF, "step" => step, "count" => count)
            .into_string()
    };
    assert!(
        texts(&app).contains(&step_of(1, 3)),
        "the gated step hidden"
    );

    let named = NewProjectMsg::NameEdited(SHOWN_NAME.into());
    settle(&mut app, Message::from(named));
    assert!(texts(&app).contains(&step_of(1, 4)), "the gated step shown");
    settle(&mut app, Message::from(NewProjectMsg::SubmitRequested));
    settle(&mut app, Message::from(NewProjectMsg::SubmitRequested));
    let shown = texts(&app);
    assert!(shown.contains(&step_of(3, 4)), "{shown:?}");
    assert!(shown.contains(&draft_name_line(SHOWN_NAME)), "{shown:?}");
    let folder = tmp.path().join(SHOWN_NAME);
    assert!(
        shown.contains(&draft_folder_line(Some(&folder))),
        "{shown:?}"
    );
}
