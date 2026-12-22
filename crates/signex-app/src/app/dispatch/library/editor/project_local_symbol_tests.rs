//! #4034: the #3835 project-local check on a symbol save. A symbol in a
//! library on disk that the owning project does not list as project-local:
//! an agent's save is refused, a person's goes through with a warning. A
//! listed library saves for both.

use std::path::{Path, PathBuf};

use signex_library::{Symbol, SymbolFile};
use signex_types::project::{LibraryEntry, LibraryEntryKind};
use uuid::Uuid;

use crate::app::agent::Origin;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Signex, SymbolDocument, TabInfo, TabKind};
use crate::library::NewLibraryDefaults;
use crate::persist::run_task::outputs;

const UNLISTED: &str = "not listed as project-local";

/// A project in `dir` and, under its folder, a library on disk named
/// uniquely, listed by the project as project-local when `listed`. Its
/// symbol is open in a tab with an unsaved edit. Returns the app, the symbol
/// file and the library's name.
fn project_with_library_symbol(dir: &Path, listed: bool) -> (Signex, PathBuf, String) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let name = format!("vendor-{}", Uuid::now_v7().simple());
    let file_name = format!("{name}.snxlib");
    std::fs::create_dir_all(dir.join("vendor")).expect("vendor folder");
    crate::library::commands::create_library_file(
        &dir.join("vendor").join(&file_name),
        &NewLibraryDefaults::default(),
    )
    .expect("library");
    if listed {
        app.document_state.projects[0]
            .data
            .libraries
            .push(LibraryEntry {
                path: PathBuf::from("vendor").join(&file_name),
                kind: LibraryEntryKind::ProjectLocal,
                library_id: None,
                unknown: Default::default(),
            });
    }
    let path = dir.join("vendor").join("symbols").join("X.snxsym");
    std::fs::create_dir_all(path.parent().expect("parent")).expect("symbols folder");
    let file = SymbolFile::from_symbol(Symbol::empty("X"));
    std::fs::write(&path, file.to_toml_string().expect("encode")).expect("symbol");
    let mut editor = SymbolDocument::new(path.clone(), file);
    editor.draft.file.symbols[0].description = "edited".into();
    editor.mark_dirty();
    app.document_state
        .symbol_editors
        .insert(path.clone(), editor);
    app.document_state.mark_document_dirty(&path);
    app.document_state.tabs.push(TabInfo {
        title: "X".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::SymbolEditor(path.clone()),
    });
    (app, path, file_name)
}

fn land(app: &mut Signex, task: iced::Task<crate::app::Message>) {
    for message in outputs(task) {
        let _ = app.update(message);
    }
}

fn agent_saves(app: &mut Signex, path: &Path) {
    let task = app
        .with_origin(Origin::agent(Some(7)), |app| {
            app.save_primitive_tab_at(path)
        })
        .expect("save starts");
    land(app, task);
}

fn person_saves(app: &mut Signex, path: &Path) {
    let task = app
        .save_primitive_tab_explicitly(path)
        .expect("save starts");
    land(app, task);
}

fn description_on_disk(path: &Path) -> String {
    let bytes = std::fs::read(path).expect("symbol on disk");
    let file = SymbolFile::from_bytes(&bytes).expect("decode");
    file.symbols[0].description.clone()
}

/// Whether Messages holds the unlisted-library line naming `library`.
fn messages_name_unlisted(app: &Signex, library: &str) -> bool {
    (app.document_view.panel_ctx.diagnostics.iter())
        .any(|entry| entry.message.contains(library) && entry.message.contains(UNLISTED))
}

#[test]
fn an_agent_symbol_save_through_an_unlisted_library_is_refused_with_the_reason_in_messages() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, library) = project_with_library_symbol(dir.path(), false);

    agent_saves(&mut app, &path);

    assert_eq!(description_on_disk(&path), "", "nothing was written");
    assert!(app.document_state.symbol_editors[&path].is_dirty());
    assert!(app.document_state.is_document_dirty(&path));
    assert!(
        (app.document_view.panel_ctx.diagnostics.iter()).any(|entry| {
            entry.message.contains(&library) && entry.message.contains("an agent may not save")
        }),
        "the refusal must reach the Messages panel"
    );
}

#[test]
fn a_person_symbol_save_through_an_unlisted_library_is_written_with_a_warning() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, library) = project_with_library_symbol(dir.path(), false);

    person_saves(&mut app, &path);

    assert_eq!(description_on_disk(&path), "edited");
    assert!(!app.document_state.symbol_editors[&path].is_dirty());
    assert!(
        messages_name_unlisted(&app, &library),
        "the warning must reach the Messages panel"
    );
}

#[test]
fn a_listed_project_local_library_saves_a_symbol_for_an_agent_and_a_person() {
    let _ = crate::diagnostics::init_logging();
    for agent in [true, false] {
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut app, path, library) = project_with_library_symbol(dir.path(), true);

        if agent {
            agent_saves(&mut app, &path);
        } else {
            person_saves(&mut app, &path);
        }

        assert_eq!(description_on_disk(&path), "edited", "agent: {agent}");
        assert!(
            !app.document_state.symbol_editors[&path].is_dirty(),
            "agent: {agent}"
        );
        assert!(!messages_name_unlisted(&app, &library), "agent: {agent}");
    }
}

/// As for a footprint: the refusal comes before the library is opened,
/// since opening a library with a repository writes its Git settings.
#[test]
fn a_refused_agent_symbol_save_leaves_the_unlisted_librarys_repository_alone() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, _) = project_with_library_symbol(dir.path(), false);
    let vendor = dir.path().join("vendor");
    git2::Repository::init(&vendor).expect("git init");
    let config = vendor.join(".git").join("config");
    let attributes = vendor.join(".git").join("info").join("attributes");
    let config_before = std::fs::read(&config).expect("config");
    assert!(!attributes.exists(), "git init writes no attributes");

    agent_saves(&mut app, &path);

    assert_eq!(description_on_disk(&path), "", "nothing was written");
    assert!(
        !attributes.exists(),
        "the repository's attributes untouched"
    );
    assert_eq!(std::fs::read(&config).expect("config"), config_before);
}
