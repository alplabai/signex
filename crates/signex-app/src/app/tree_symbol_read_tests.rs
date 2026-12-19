//! A symbol opened from the project tree reads through admission, the job's
//! performer and the installed `DocumentStore` over the project's bound root
//! (IO grant series S2). Driven as the app drives it: the project opens with
//! `FileMsg::Opened`, the person picks the tree row with
//! `ProjectTreeAction::OpenNode`, and every task settles, against a real
//! folder. Each refusal case leaves a valid symbol file on disk that the old
//! direct read would have opened, so a tab appearing there would mean the old
//! path ran.

use std::path::{Path, PathBuf};

use signex_types::project::{LibraryEntry, LibraryEntryKind};
use signex_widgets::tree_view::{TreeKey, TreeNode, key_of};

use crate::app::{ContextMenuMsg, FileMsg, Message, ProjectTreeAction, Signex};
use crate::configure::native::native_ports;
use crate::task_driver::TaskDriver;

use super::root_binding::folder_key;

const SYMBOL: &str = "g.snxsym";

fn app() -> Box<Signex> {
    let _ = crate::diagnostics::init_logging();
    let (app, _boot) = Signex::new();
    Box::new(app)
}

fn configure(app: &mut Signex) {
    app.configure_ports(native_ports())
        .expect("the native set has every required port");
}

fn write_symbol(path: &Path) {
    use signex_library::{Symbol, SymbolFile};
    let text = SymbolFile::from_symbol(Symbol::empty("s"))
        .to_toml_string()
        .expect("encode");
    std::fs::write(path, text).expect("write symbol");
}

fn settle(app: &mut Signex, message: Message) {
    let task = app.update(message);
    TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
}

/// Open the project in `dir` as File > Open does, with `g.snxsym` listed
/// under its libraries so the tree shows the row.
fn open_project(app: &mut Signex, dir: &Path) {
    let project = dir.join("p.snxprj");
    std::fs::write(&project, b"").expect("the project marker is written");
    settle(app, Message::File(FileMsg::Opened(Some(project))));
    let loaded = app
        .document_state
        .projects
        .first_mut()
        .expect("the project loaded");
    loaded.data.libraries.push(LibraryEntry {
        path: PathBuf::from(SYMBOL),
        kind: LibraryEntryKind::ProjectLocal,
        library_id: None,
        unknown: Default::default(),
    });
    app.refresh_panel_ctx();
}

/// The tree path of the first row labelled `label`, depth first.
fn find_row(nodes: &[TreeNode], label: &str) -> Option<Vec<usize>> {
    nodes.iter().enumerate().find_map(|(index, node)| {
        if node.label == label {
            return Some(vec![index]);
        }
        find_row(&node.children, label).map(|below| std::iter::once(index).chain(below).collect())
    })
}

/// The person picks Open on the tree row of the symbol.
fn pick_symbol(app: &mut Signex) {
    let tree = app.document_view.panel_ctx.project_tree.as_slice();
    let path = find_row(tree, SYMBOL).expect("the tree shows the symbol row");
    let key: TreeKey = key_of(tree, &path).expect("the row has a key");
    settle(
        app,
        Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
            ProjectTreeAction::OpenNode(key),
        )),
    );
}

fn is_open(app: &Signex, path: &Path) -> bool {
    app.document_state.symbol_editors.contains_key(path)
        && app.document_state.tabs.iter().any(|tab| tab.path == path)
}

fn logged(app: &Signex, needle: &str) -> bool {
    app.document_view
        .panel_ctx
        .diagnostics
        .iter()
        .any(|entry| entry.message.contains(needle))
}

/// The project's root is bound when it opens; the tree's symbol open is
/// admitted over it and the store reads the file: the editor opens.
#[test]
fn a_tree_symbol_opens_through_the_bound_project_root() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let symbol = dir.path().join(SYMBOL);
    write_symbol(&symbol);
    let mut app = app();
    configure(&mut app);
    open_project(&mut app, dir.path());
    let project = app.document_state.projects[0].id;
    assert_eq!(
        app.document_state.admission.project_root(project),
        folder_key(dir.path()).as_ref(),
        "the project's folder is bound"
    );

    pick_symbol(&mut app);

    assert!(is_open(&app, &symbol), "the symbol editor opened");
}

/// With the project's root not bound (its bind ran before ports were
/// installed here, as a bind still running or refused leaves it), admission
/// refuses the open with its typed reason in Messages, and nothing reads the
/// valid file.
#[test]
fn a_tree_symbol_open_with_no_bound_root_is_refused_and_reads_nothing() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let symbol = dir.path().join(SYMBOL);
    write_symbol(&symbol);
    let mut app = app();
    open_project(&mut app, dir.path());
    configure(&mut app);

    pick_symbol(&mut app);

    assert!(!is_open(&app, &symbol), "no tab without a bound root");
    assert!(
        app.document_state.pending_opens.is_empty(),
        "no read started"
    );
    assert!(
        logged(&app, "was not opened: the Store root is not bound yet"),
        "the refusal reaches Messages"
    );
}

/// A shell that installed no ports has no store to read through: the open
/// is refused in Messages, never read directly.
#[test]
fn a_tree_symbol_open_with_no_ports_is_refused() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let symbol = dir.path().join(SYMBOL);
    write_symbol(&symbol);
    let mut app = app();
    open_project(&mut app, dir.path());

    pick_symbol(&mut app);

    assert!(!is_open(&app, &symbol));
    assert!(logged(&app, "was not opened: no ports are installed"));
}

/// A file that is gone when the person picks its row says so as the tree
/// always did: the store's `NotFound`, in the tree's words.
#[test]
fn a_tree_symbol_that_is_gone_says_the_tree_file_does_not_exist() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let symbol = dir.path().join(SYMBOL);
    write_symbol(&symbol);
    let mut app = app();
    configure(&mut app);
    open_project(&mut app, dir.path());
    std::fs::remove_file(&symbol).expect("the symbol is removed");

    pick_symbol(&mut app);

    assert!(!is_open(&app, &symbol));
    assert!(logged(&app, "project tree file does not exist"));
}

/// The store reads inside the bound root only: a symbol that is a link out
/// of the project folder is refused (a direct read would follow the link and
/// open it), and the refusal reaches Messages.
#[cfg(unix)]
#[test]
fn a_tree_symbol_linked_out_of_the_project_is_refused() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let outside = tempfile::tempdir().expect("a temp folder");
    let target = outside.path().join(SYMBOL);
    write_symbol(&target);
    let symbol = dir.path().join(SYMBOL);
    std::os::unix::fs::symlink(&target, &symbol).expect("the link is made");
    let mut app = app();
    configure(&mut app);
    open_project(&mut app, dir.path());

    pick_symbol(&mut app);

    assert!(!is_open(&app, &symbol), "the link out is not followed");
    assert!(
        logged(&app, "it lies outside the folders this open may"),
        "the refusal reaches Messages: {:?}",
        app.document_view
            .panel_ctx
            .diagnostics
            .iter()
            .map(|entry| entry.message.clone())
            .collect::<Vec<_>>()
    );
}
