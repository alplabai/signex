//! #3743: a successful author write keeps what was typed while it ran.

use super::ProjectGitMsg;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, Signex};

fn send(app: &mut Signex, msg: ProjectGitMsg) -> iced::Task<Message> {
    app.update(Message::from(msg))
}

#[test]
fn text_typed_during_an_author_write_is_kept_when_the_write_lands() {
    let dir = tempfile::tempdir().expect("a folder");
    git2::Repository::init(dir.path()).expect("a repository");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    app.open_project_tab(0);
    let id = app.document_state.projects[0].id;
    let edited = |text: &str| ProjectGitMsg::AuthorEdited {
        project_id: id,
        text: text.into(),
    };

    let _ = send(&mut app, edited("Jo Berg <jo@example.com>"));
    let writing = send(&mut app, ProjectGitMsg::AuthorSubmitted { project_id: id });
    let _ = send(&mut app, edited("Jo Berg <jo@example.com> and more"));
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, writing)
        .expect("the write settles");

    let repo = app.ui_state.project_git.repo(id).expect("the repo state");
    assert_eq!(repo.author_text(), "Jo Berg <jo@example.com> and more");
}
