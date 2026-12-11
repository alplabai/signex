//! #3743: an unsaved document is found under every spelling of the
//! repository's folder, so a branch switch cannot reload it over its edits.

use std::path::PathBuf;

use super::SwitchBlock;
use crate::app::handlers::menu::export::tests::app_workspace;

#[test]
fn a_dirty_document_under_another_spelling_of_the_repo_folder_blocks_the_switch() {
    let dir = std::env::temp_dir().join(format!("Signex-Case-{}", uuid::Uuid::now_v7()));
    let mut app = app_workspace(&dir.to_string_lossy(), &["a.snxsch"]);
    let root = app.document_state.projects[0].dir().to_path_buf();
    app.document_state
        .mark_document_dirty(&root.join("a.snxsch"));
    let respelled = PathBuf::from(root.to_string_lossy().to_lowercase());
    assert_ne!(respelled, root, "the spelling differs");

    assert_eq!(
        app.branch_switch_block(&respelled),
        Some(SwitchBlock::UnsavedEdits("a.snxsch".into()))
    );
}
