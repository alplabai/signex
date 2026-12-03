//! #3073: Project Options sections installed extensions add. With no
//! extension the section list is the built-in one; with sections they are
//! listed under Extensions, a section draws its extension's stored value,
//! and the value it sends is stored as one undo step that dirties the
//! project and is saved under `extensions.<name>`.

use serde_json::json;
use signex_i18n::{MessageId, ids};

use super::{ProjectSection, ProjectTabMsg};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, Signex};
use crate::extension::test_project_data::{SET, STEP_TITLE, UNSET, planners};
use crate::layout_probe::{lay_out_texts, messages_on_click};

const WINDOW: iced::Size = iced::Size::new(1200.0, 800.0);

fn app(extensions: crate::extension::ExtensionHost) -> (Signex, ProjectId) {
    let dir = std::env::temp_dir().join(format!("signex-prj-ext-{}", uuid::Uuid::now_v7()));
    let app = app_workspace(&dir.to_string_lossy(), &["a.snxsch"]);
    let mut app = app.with_extensions(extensions);
    app.open_project_tab(0);
    let id = app.document_state.projects[0].id;
    (app, id)
}

fn says(id: MessageId) -> String {
    signex_i18n::I18n::en_us().message(id, &[]).into_string()
}

fn texts(app: &Signex, id: ProjectId) -> Vec<String> {
    lay_out_texts(app.view_project_tab(id), WINDOW)
        .into_iter()
        .map(|laid_out| laid_out.text)
        .collect()
}

fn dirty(app: &Signex) -> bool {
    let path = &app.document_state.projects[0].path;
    app.document_state.is_document_dirty(path)
}

fn select_first(app: &mut Signex, id: ProjectId) {
    let section = app.extension_sections()[0];
    let _ = app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::SectionSelected {
            project_id: id,
            section,
        },
    )));
}

#[test]
fn with_no_extension_the_section_list_is_the_built_in_one() {
    let (app, id) = app(crate::extension::ExtensionHost::default());
    assert!(app.extension_sections().is_empty());
    let shown = texts(&app, id);
    assert!(!shown.contains(&says(ids::PROJECT_SECTION_GROUP_EXTENSIONS)));
    assert!(!shown.contains(&says(STEP_TITLE)));
}

#[test]
fn the_sections_are_listed_under_extensions_after_the_built_in_groups() {
    let (app, id) = app(planners());
    assert_eq!(
        app.extension_sections(),
        [
            ProjectSection::Extension {
                key: "ext.first.options",
                title: STEP_TITLE
            },
            ProjectSection::Extension {
                key: "ext.second.options",
                title: STEP_TITLE
            },
        ]
    );
    let shown = texts(&app, id);
    let heading = shown
        .iter()
        .position(|t| *t == says(ids::PROJECT_SECTION_GROUP_EXTENSIONS))
        .expect("the Extensions group");
    let tracking = shown
        .iter()
        .position(|t| *t == says(ids::PROJECT_SECTION_GROUP_TRACKING))
        .expect("the built-in groups");
    assert!(tracking < heading, "Extensions follows the built-in groups");
    let entries = shown[heading..].iter().filter(|t| **t == says(STEP_TITLE));
    assert_eq!(entries.count(), 2, "one entry per section");
}

#[test]
fn a_section_reads_and_writes_its_extension_s_value_as_one_undo_step() {
    let (mut app, id) = app(planners());
    select_first(&mut app, id);
    assert!(texts(&app, id).contains(&says(UNSET)), "nothing stored yet");

    let sent = messages_on_click(app.view_project_tab(id), WINDOW, &says(SET));
    assert_eq!(sent.len(), 1, "one press, one message");
    assert!(matches!(
        &sent[0],
        Message::Project(ProjectMsg::Tab(ProjectTabMsg::ExtensionDataEdited { extension, .. }))
            if extension == "first"
    ));
    for message in sent {
        let _ = app.update(message);
    }
    let data = &app.document_state.projects[0].data;
    assert_eq!(
        data.extensions.value("first"),
        Some(json!({"from": "first"}))
    );
    assert_eq!(
        data.extensions.value("second"),
        None,
        "another extension's value"
    );
    assert!(dirty(&app));
    assert!(
        texts(&app, id).contains(&json!({"from": "first"}).to_string()),
        "the section reads the stored value"
    );
    let saved = signex_types::project::encode_project(data).expect("encodes");
    let saved: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(saved["extensions"]["first"], json!({"from": "first"}));

    assert!(app.step_project_tab_history(id, true), "one undo step");
    assert!(app.document_state.projects[0].data.extensions.is_empty());
    assert!(!dirty(&app), "undo returned to the file's content");
}

fn edited(app: &mut Signex, id: ProjectId, value: serde_json::Value) {
    let _ = app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::ExtensionDataEdited {
            project_id: id,
            extension: "first".into(),
            value,
        },
    )));
}

fn can_undo(app: &Signex, id: ProjectId) -> bool {
    app.document_state
        .general_history
        .get(&id)
        .is_some_and(|history| history.can_undo())
}

/// A project whose `extensions` entry is not an object refuses the store:
/// nothing changes, no undo step, the project stays clean, and Messages
/// says why.
#[test]
fn a_store_over_unreadable_extension_data_is_refused_and_said_in_messages() {
    let _ = crate::diagnostics::init_logging();
    let (mut app, id) = app(planners());
    let project = &mut app.document_state.projects[0];
    let mut json: serde_json::Value =
        serde_json::from_slice(&signex_types::project::encode_project(&project.data).unwrap())
            .unwrap();
    json["extensions"] = json!([1]);
    project.data = signex_types::project::parse_project_bytes(
        &project.path,
        json.to_string().as_bytes(),
        |_| false,
    )
    .expect("parses");
    assert!(project.data.has_unreadable_extension_data());
    let before = signex_types::project::encode_project(&project.data).unwrap();
    select_first(&mut app, id);
    let mark = crate::diagnostics::newest_entry_id();

    edited(&mut app, id, json!({"from": "first"}));

    let after = signex_types::project::encode_project(&app.document_state.projects[0].data);
    assert_eq!(after.unwrap(), before, "nothing stored");
    assert!(!can_undo(&app, id), "no undo step");
    assert!(!dirty(&app), "the project stays clean");
    let said: Vec<String> = crate::diagnostics::entries_since(mark)
        .entries
        .into_iter()
        .map(|entry| entry.message)
        .collect();
    assert!(
        said.contains(&says(ids::PROJECT_EXTENSION_DATA_UNREADABLE)),
        "{said:?}"
    );
}

/// A section that sends a value per keystroke records one undo step for
/// the run, so typing does not push earlier Project tab edits out of undo.
#[test]
fn values_a_section_sends_in_a_row_are_one_undo_step() {
    let (mut app, id) = app(planners());
    select_first(&mut app, id);
    for text in ["a", "ab", "abc"] {
        edited(&mut app, id, json!(text));
    }
    assert!(dirty(&app));
    assert!(app.step_project_tab_history(id, true), "one undo step");
    assert!(app.document_state.projects[0].data.extensions.is_empty());
    assert!(!can_undo(&app, id), "the run was the only step");
    assert!(!dirty(&app));
}

/// #3076: a value sent while an extension holds the project file is not
/// stored: no undo step, the project stays clean.
#[test]
fn a_value_for_a_held_project_file_is_not_stored() {
    use crate::app::document_lease::tests::{hold, holder_host};
    let (host, book) = holder_host();
    let (mut app, id) = app(host);
    hold(&book, &app.document_state.projects[0].path.clone());
    edited(&mut app, id, json!("held"));
    assert!(app.document_state.projects[0].data.extensions.is_empty());
    assert!(!can_undo(&app, id), "no undo step");
    assert!(!dirty(&app), "the project stays clean");
}
