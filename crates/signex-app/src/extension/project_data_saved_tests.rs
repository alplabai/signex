//! #3901: a Project Options save that writes an extension's project data
//! tells that extension once, with the value written; another extension's
//! data does not tell it, and a save that leaves its value as the file held
//! it tells it nothing.

use std::sync::{Arc, Mutex};

use iced::Task;
use serde_json::{Value, json};

use super::ProjectDataSaved;
use crate::app::{Message, ProjectId, ProjectMsg, ProjectTabMsg, Signex, app_workspace};
use crate::extension::test_project_data::{STEP_TITLE, ValueView};
use crate::extension::{Extension, ExtensionHost, ExtensionMsg, ExtensionPoints};
use crate::persist::run_task::outputs;

/// Every save notice the extensions received: who, and what.
type Heard = Arc<Mutex<Vec<(&'static str, ProjectDataSaved)>>>;

/// An extension with one Project Options section that records each
/// [`ProjectDataSaved`] its `update` receives.
struct Keeper {
    name: &'static str,
    section: &'static str,
    heard: Heard,
}

impl Extension for Keeper {
    fn name(&self) -> &str {
        self.name
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let view = ValueView {
            next: json!({ "from": self.name }),
        };
        points
            .project_options
            .add(self.section, STEP_TITLE, view)
            .expect("the section");
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if let Some(saved) = message.payload::<ProjectDataSaved>() {
            let heard = (self.name, saved.clone());
            self.heard.lock().expect("heard").push(heard);
        }
        Task::none()
    }
}

struct Fx {
    app: Signex,
    id: ProjectId,
    heard: Heard,
    _dir: tempfile::TempDir,
}

/// A project with `keeper` and `other` installed, its Project tab open.
fn fixture() -> Fx {
    let dir = tempfile::tempdir().expect("a temp dir");
    let heard = Heard::default();
    let host = ExtensionHost::install(vec![
        Box::new(Keeper {
            name: "keeper",
            section: "ext.keeper.options",
            heard: Arc::clone(&heard),
        }),
        Box::new(Keeper {
            name: "other",
            section: "ext.other.options",
            heard: Arc::clone(&heard),
        }),
    ])
    .expect("the keepers install");
    let app = app_workspace(dir.path().to_str().expect("utf8"), &[]);
    let mut app = app.with_extensions(host);
    app.open_project_tab(0);
    crate::test_adapter::saves_to_disk(&mut app);
    let id = app.document_state.projects[0].id;
    Fx {
        app,
        id,
        heard,
        _dir: dir,
    }
}

/// The value `extension`'s section sends, as the Project tab stores it.
fn edit(fx: &mut Fx, extension: &str, value: Value) {
    let _ = fx.app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::ExtensionDataEdited {
            project_id: fx.id,
            extension: extension.to_owned(),
            value,
        },
    )));
}

fn describe(fx: &mut Fx, text: &str) {
    let _ = fx.app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::DescriptionEdited {
            project_id: fx.id,
            text: text.to_owned(),
        },
    )));
}

/// Save the project and deliver the write's completion.
fn save(fx: &mut Fx) {
    let task = fx.app.begin_project_save(fx.id).expect("planned");
    let mut done = outputs(task);
    assert_eq!(done.len(), 1, "one completion per save");
    drop(fx.app.update(done.remove(0)));
    let path = &fx.app.document_state.projects[0].path;
    assert!(!fx.app.document_state.is_document_dirty(path), "saved");
}

fn heard(fx: &Fx) -> Vec<(&'static str, ProjectDataSaved)> {
    fx.heard.lock().expect("heard").clone()
}

fn saved(fx: &Fx, value: Option<Value>) -> ProjectDataSaved {
    ProjectDataSaved {
        project: fx.app.document_state.projects[0].path.clone(),
        value,
    }
}

#[test]
fn a_save_tells_the_owner_once_with_the_saved_value() {
    let mut fx = fixture();
    edit(&mut fx, "keeper", json!({"n": 1}));
    assert!(heard(&fx).is_empty(), "an edit alone tells nothing");

    save(&mut fx);
    let value = Some(json!({"n": 1}));
    assert_eq!(heard(&fx), [("keeper", saved(&fx, value.clone()))]);

    describe(&mut fx, "another edit");
    save(&mut fx);
    assert_eq!(
        heard(&fx),
        [("keeper", saved(&fx, value))],
        "a later save that keeps the value tells nothing more"
    );
}

#[test]
fn another_extensions_data_does_not_tell_it() {
    let mut fx = fixture();
    edit(&mut fx, "other", json!("theirs"));
    save(&mut fx);
    let told: Vec<&str> = heard(&fx).iter().map(|(name, _)| *name).collect();
    assert_eq!(told, ["other"], "only the owner of the saved data");
}

#[test]
fn a_save_after_undoing_the_value_tells_the_owner_it_is_gone() {
    let mut fx = fixture();
    edit(&mut fx, "keeper", json!(1));
    save(&mut fx);
    assert!(fx.app.step_project_tab_history(fx.id, true), "undo");
    save(&mut fx);
    assert_eq!(
        heard(&fx),
        [
            ("keeper", saved(&fx, Some(json!(1)))),
            ("keeper", saved(&fx, None)),
        ]
    );
}

#[test]
fn an_edit_back_to_the_saved_value_tells_nothing() {
    let mut fx = fixture();
    edit(&mut fx, "keeper", json!(1));
    save(&mut fx);
    edit(&mut fx, "keeper", json!(2));
    edit(&mut fx, "keeper", json!(1));
    describe(&mut fx, "keeps the project dirty");
    save(&mut fx);
    assert_eq!(heard(&fx).len(), 1, "the file held 1 already");
}
