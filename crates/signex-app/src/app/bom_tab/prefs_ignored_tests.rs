//! #3715 (Caner, 2026-12-09): BOM Studio's Build quantity and overages
//! live in the project file only. The `bom_overage` and `bom_boards` keys a
//! development build before this kept in `prefs.json` are ignored: never
//! read, moved, written or removed. The tab and the BOM dialog open on the
//! project's own values, the defaults when it holds none, and the project
//! stays saved.

use std::path::Path;

use serde_json::json;
use signex_output::bom::studio::Overage;
use signex_types::schematic::SchematicSheet;

use super::settings_tests::is_unsaved;
use super::tests_data::tab;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::ProjectId;
use crate::app::{BomPreviewMsg, Message, Signex};

/// An app launched on `prefs.json` holding the old keys for the project in
/// `dir`, with that project and its sheet open.
fn launched_on_old_prefs(dir: &Path) -> (Signex, ProjectId) {
    let workspace = app_workspace(&dir.to_string_lossy(), &["top.snxsch"]);
    let project = workspace.document_state.projects[0].clone();
    let key = project.path.to_string_lossy().replace('\\', "/");
    let prefs = json!({
        "bom_overage": { key.clone(): { "project": 350, "lines": { "mpn:P-1": 500 } } },
        "bom_boards": { key: 25 },
    });
    let (app, _boot) = Signex::new_boxed_from(
        Some(&prefs),
        signex_commands::admission::ConfineRule::desktop(),
    );
    let mut app = *app;
    app.ui_state.first_run_tour_open = false;
    let id = project.id;
    app.document_state.projects.push(project);
    app.document_state.active_project = Some(id);
    open_with(
        &mut app.document_state,
        &dir.join("top.snxsch"),
        SchematicSheet::default(),
    );
    (app, id)
}

/// The BOM dialog's boards, opened on the project's sheet.
fn dialog_boards(app: &mut Signex, dir: &Path) -> u32 {
    let _ = app.update(Message::BomPreview(BomPreviewMsg::Close));
    app.document_state.active_path = Some(dir.join("top.snxsch"));
    let _ = app.handle_bom_preview_open();
    let preview = app.document_view.bom_preview.as_ref().expect("the dialog");
    preview.options.boards
}

#[test]
fn bom_settings_a_development_build_left_in_prefs_are_ignored() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = launched_on_old_prefs(tmp.path());
    let _ = app.open_bom_studio_tab(id);
    assert_eq!(tab(&app, id).boards, 1, "the default, not 25");
    assert_eq!(tab(&app, id).overage, Overage::percent(2));
    assert!(tab(&app, id).line_overage.is_empty());
    assert_eq!(dialog_boards(&mut app, tmp.path()), 1);
    let data = &app.document_state.projects[0].data;
    assert!(!data.holds_bom_settings() && data.bom_line_overages().is_empty());
    assert!(!is_unsaved(&app), "nothing moved");
    assert_eq!(app.project_tab_history_available(id), (false, false));

    // A project holding its own values opens on them.
    let data = &mut app.document_state.projects[0].data;
    data.set_bom_build_quantity(40).unwrap();
    data.set_bom_overage(300).unwrap();
    app.document_view.bom_studio_tabs.remove(&id);
    let _ = app.open_bom_studio_tab(id);
    assert_eq!(tab(&app, id).boards, 40);
    assert_eq!(tab(&app, id).overage, Overage::percent(3));
    assert_eq!(dialog_boards(&mut app, tmp.path()), 40);
}

/// No production code of the app names the old preferences keys, so
/// nothing reads, writes or removes them (an edit of the settings included).
#[test]
fn no_production_code_names_the_old_bom_prefs_keys() {
    fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("read src").flatten() {
            let path = entry.path();
            if path.is_dir() {
                rust_files(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path);
            }
        }
    }
    let is_test = |path: &Path| {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        stem == "tests" || stem.ends_with("_tests") || stem.starts_with("tests_")
    };
    let mut files = Vec::new();
    rust_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let naming: Vec<String> = files
        .iter()
        .filter(|path| !is_test(path))
        .filter(|path| {
            let text = std::fs::read_to_string(path).unwrap_or_default();
            text.contains("\"bom_overage\"") || text.contains("\"bom_boards\"")
        })
        .map(|path| path.display().to_string())
        .collect();
    assert!(naming.is_empty(), "{naming:?}");
}
