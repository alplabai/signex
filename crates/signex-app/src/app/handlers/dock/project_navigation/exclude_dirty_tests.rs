//! #738 / #694 — the Exclude prompt keys paths by the dialog project's probed
//! volume rule, not by the host family. Unit tests because `CaseFold` is
//! crate-private, so an integration test cannot build a folding project.

use signex_i18n::RenderTranslatable;
use std::path::{Path, PathBuf};

use super::exclude_dirty::DiscardBlock;
use crate::app::handlers::editing_commands::net_color_driver::{colour_of, paint_on};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::scope::CaseFold;
use crate::app::{ExcludeDirtyChoice, Message, RemoveChoice, RemoveDialogState, RemoveMsg, Signex};

const ORIGINAL: &[u8] = b"original-bytes";

/// A project on a case-insensitive volume listing `X.snxsch`, with that sheet
/// held dirty under the spelling `x.snxsch`, and an Exclude dialog opened on
/// `X.snxsch`. The probe says "folds" on every host, so a host-family fold
/// would disagree on macOS and Linux.
fn folding_project_with_dirty_lowercase_sheet() -> (Signex, tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().to_str().expect("utf8 tempdir").to_string();
    let mut app = app_workspace(&dir, &["X.snxsch"]);
    app.document_state.projects[0].case_fold = CaseFold::from_probe(true);
    app.document_state.projects[0].case_decided = true;
    let held = tmp.path().join("x.snxsch");
    std::fs::write(&held, ORIGINAL).expect("write sheet");
    let mut engine = signex_engine::Engine::new(signex_types::schematic::SchematicSheet::default())
        .expect("engine");
    engine.set_path(Some(held.clone()));
    app.document_state.engines.insert(held.clone(), engine);
    app.document_state.mark_document_dirty(&held);
    app.ui_state.remove_dialog = Some(RemoveDialogState {
        target_path: tmp.path().join("X.snxsch"),
        tree_path: vec![0, 0],
        project_id: Some(app.document_state.projects[0].id),
        display_name: "X.snxsch".to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });
    crate::test_adapter::saves_to_disk(&mut app);
    (app, tmp, held)
}

fn exclude_then(app: &mut Signex, choice: ExcludeDirtyChoice) {
    let _ = app.update(Message::Remove(RemoveMsg::Confirm(
        RemoveChoice::ExcludeFromProject,
    )));
    assert!(
        app.ui_state
            .remove_dialog
            .as_ref()
            .is_some_and(|d| d.unsaved_prompt),
        "a dirty sheet held under a case variant must still prompt"
    );
    let task = app.update(Message::Remove(RemoveMsg::ExcludeDirty(choice)));
    // Save writes off the UI thread and excludes when the writes land (#3734).
    if choice == ExcludeDirtyChoice::Save {
        crate::app::path_ops::settle_task(app, task);
    }
}

fn project_lists_sheet(app: &Signex) -> bool {
    app.document_state.projects[0]
        .data
        .sheets
        .iter()
        .any(|s| s.filename == "X.snxsch")
}

/// #3734 — the prompt's Save neither waits for other writes nor writes on the
/// UI thread: `update` returns the writes as a task, and the sheet is
/// excluded only when they land.
#[test]
fn the_exclude_save_writes_off_the_ui_thread_and_excludes_when_it_lands() {
    let (mut app, _tmp, held) = folding_project_with_dirty_lowercase_sheet();
    let _ = app.update(Message::Remove(RemoveMsg::Confirm(
        RemoveChoice::ExcludeFromProject,
    )));

    let task = app.update(Message::Remove(RemoveMsg::ExcludeDirty(
        ExcludeDirtyChoice::Save,
    )));

    assert_eq!(
        std::fs::read(&held).unwrap(),
        ORIGINAL,
        "nothing is written inside update"
    );
    assert!(project_lists_sheet(&app), "not excluded before the write");
    crate::app::path_ops::settle_task(&mut app, task);
    assert_ne!(std::fs::read(&held).unwrap(), ORIGINAL, "the task writes");
    assert!(!app.document_state.is_document_dirty(&held));
    assert!(!project_lists_sheet(&app), "excluded once it landed");
}

#[test]
fn save_finds_a_dirty_sheet_under_a_case_variant_on_a_folding_volume() {
    let (mut app, _tmp, held) = folding_project_with_dirty_lowercase_sheet();

    exclude_then(&mut app, ExcludeDirtyChoice::Save);

    assert_ne!(std::fs::read(&held).unwrap(), ORIGINAL, "Save must write");
    assert!(!app.document_state.is_document_dirty(&held));
    assert!(app.ui_state.remove_dialog.is_none());
    assert!(!project_lists_sheet(&app));
}

#[test]
fn discard_drops_a_dirty_sheet_under_a_case_variant_on_a_folding_volume() {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _tmp, held) = folding_project_with_dirty_lowercase_sheet();

    exclude_then(&mut app, ExcludeDirtyChoice::Discard);

    assert_eq!(std::fs::read(&held).unwrap(), ORIGINAL, "must not write");
    assert!(!app.document_state.is_document_dirty(&held));
    assert!(!app.document_state.engines.contains_key(Path::new(&held)));
    assert!(!project_lists_sheet(&app));
}

/// #4565 — a Discard whose exclusion is refused drops nothing: the sheet, its
/// tab, its edits and a typed value stay, and the prompt takes the answer
/// again once the running operation ended.
#[test]
fn a_discard_refused_by_a_running_operation_keeps_the_edits_and_the_prompt() {
    use crate::app::path_ops::PathOpKind;
    use crate::app::{TabInfo, TabKind};
    use crate::panels::TitleBlockField;

    let _ = crate::diagnostics::init_logging();
    let (mut app, _tmp, held) = folding_project_with_dirty_lowercase_sheet();
    app.document_state.tabs.push(TabInfo {
        title: "x".into(),
        path: held.clone(),
        project_id: Some(app.document_state.projects[0].id),
        kind: TabKind::Schematic,
    });
    (app.document_view.drafts).set_title_block(&held, TitleBlockField::DrawnBy, "typed");
    let reading = app.document_state.pending_path_ops.begin(
        PathOpKind::ProjectRead,
        vec![held.clone()],
        CaseFold::from_probe(true),
    );

    exclude_then(&mut app, ExcludeDirtyChoice::Discard);

    assert!(app.document_state.is_document_dirty(&held));
    assert!(app.document_state.engines.contains_key(&held));
    assert!(app.document_state.tabs.iter().any(|tab| tab.path == held));
    assert_eq!(app.document_view.drafts.title_blocks().len(), 1);
    assert!(project_lists_sheet(&app));
    let dialog = app.ui_state.remove_dialog.as_ref();
    assert!(dialog.is_some_and(|dialog| dialog.unsaved_prompt));
    let card = app.document_view.error_notice.take().expect("says why");
    let why = card.detail.render_en_us();
    assert!(why.contains("X.snxsch was not excluded"), "{why}");

    app.document_state.pending_path_ops.finish(reading);
    let _ = app.update(Message::Remove(RemoveMsg::ExcludeDirty(
        ExcludeDirtyChoice::Discard,
    )));
    assert!(!project_lists_sheet(&app), "the same answer works now");
    assert!(!app.document_state.is_document_dirty(&held));
    assert!(!app.document_state.tabs.iter().any(|tab| tab.path == held));
    assert!(app.document_view.drafts.is_empty());
    assert!(app.ui_state.remove_dialog.is_none());
    assert_eq!(std::fs::read(&held).unwrap(), ORIGINAL, "must not write");
}

/// #1051 — a discarded sheet's net-colour overrides go with its engine.
#[test]
fn discard_forgets_the_discarded_sheets_net_colours() {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _tmp, held) = folding_project_with_dirty_lowercase_sheet();
    let wire = uuid::Uuid::now_v7();
    let sheet = signex_types::schematic::SchematicSheet {
        wires: vec![signex_types::schematic::Wire {
            uuid: wire,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut engine = signex_engine::Engine::new(sheet).expect("engine");
    engine.set_path(Some(held.clone()));
    app.document_state.engines.insert(held.clone(), engine);
    let red = signex_types::theme::Color {
        r: 255,
        g: 0,
        b: 0,
        a: 255,
    };
    paint_on(&mut app, &held, &[wire], red);

    exclude_then(&mut app, ExcludeDirtyChoice::Discard);

    assert!(
        !colour_of(&app, wire).is_some(),
        "a discarded sheet must not leave its net colours behind"
    );
}

/// Project A holds `Power.snxsch` dirty. Project B, on the same folding
/// volume, lists and has loaded the same file as `power.snxsch`. Both probes
/// say "folds", so the host family must not decide (#1034).
fn two_folding_projects_sharing_one_sheet() -> (Signex, tempfile::TempDir, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().to_str().expect("utf8 tempdir").to_string();
    let mut app = app_workspace(&dir, &["Power.snxsch"]);
    let mut other = app_workspace(&dir, &["power.snxsch"])
        .document_state
        .projects
        .remove(0);
    other.id = app.document_state.mint_project_id();
    other.path = tmp.path().join("ProjectB.snxprj");
    app.document_state.projects.push(other);
    for project in &mut app.document_state.projects {
        project.case_fold = CaseFold::from_probe(true);
        project.case_decided = true;
    }
    let a_sheet = tmp.path().join("Power.snxsch");
    let b_sheet = tmp.path().join("power.snxsch");
    for sheet in [&a_sheet, &b_sheet] {
        let mut engine =
            signex_engine::Engine::new(signex_types::schematic::SchematicSheet::default())
                .expect("engine");
        engine.set_path(Some(sheet.clone()));
        app.document_state.engines.insert(sheet.clone(), engine);
    }
    app.document_state.mark_document_dirty(&a_sheet);
    app.ui_state.remove_dialog = Some(RemoveDialogState {
        target_path: a_sheet.clone(),
        tree_path: vec![0, 0],
        project_id: Some(app.document_state.projects[0].id),
        display_name: "Power.snxsch".to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });
    (app, tmp, a_sheet, b_sheet)
}

/// #1034 — the share check keys both spellings as one file, so Discard is
/// withheld and a Discard attempt drops neither project's engine.
#[test]
fn discard_is_withheld_when_a_folding_project_reaches_the_sheet_under_another_spelling() {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _tmp, a_sheet, b_sheet) = two_folding_projects_sharing_one_sheet();
    let _ = app.update(Message::Remove(RemoveMsg::Confirm(
        RemoveChoice::ExcludeFromProject,
    )));
    let state = app.ui_state.remove_dialog.clone().expect("prompt open");
    assert!(state.unsaved_prompt);

    assert_eq!(app.discard_block(&state), Some(DiscardBlock::Shared));

    let _ = app.update(Message::Remove(RemoveMsg::ExcludeDirty(
        ExcludeDirtyChoice::Discard,
    )));
    assert!(app.document_state.engines.contains_key(&a_sheet));
    assert!(
        app.document_state.engines.contains_key(&b_sheet),
        "the other project's engine must survive a refused Discard"
    );
    assert!(app.document_state.is_document_dirty(&a_sheet));
}

/// The prompt names the owner by the project's current index, so closing an
/// earlier project while the stage is open does not make the dialog's own
/// project look like "another project".
#[test]
fn prompt_follows_its_project_when_an_earlier_project_closes() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().to_str().expect("utf8 tempdir").to_string();
    let mut app = app_workspace(&dir, &["Other.snxsch"]);
    let mut owner = app_workspace(&dir, &["X.snxsch"])
        .document_state
        .projects
        .remove(0);
    owner.id = app.document_state.mint_project_id();
    owner.path = tmp.path().join("ProjectB.snxprj");
    let owner_id = owner.id;
    app.document_state.projects.push(owner);
    let sheet = tmp.path().join("X.snxsch");
    let mut engine = signex_engine::Engine::new(signex_types::schematic::SchematicSheet::default())
        .expect("engine");
    engine.set_path(Some(sheet.clone()));
    app.document_state.engines.insert(sheet.clone(), engine);
    app.document_state.mark_document_dirty(&sheet);
    let state = RemoveDialogState {
        target_path: sheet,
        tree_path: vec![1, 0],
        project_id: Some(owner_id),
        display_name: "X.snxsch".to_string(),
        is_outside_project: false,
        unsaved_prompt: true,
        is_directory_package: false,
        choice: None,
    };

    app.document_state.projects.remove(0);

    let (body, can_discard) = app.exclude_dirty_prompt(&state);
    assert!(can_discard, "only the dialog's own project is open: {body}");
}

/// Two engines for one file, held as `Lib`/`lib` with different edits, both
/// dirty, under `dir`.
fn hold_differing_case_variants(app: &mut Signex, dir: &Path) -> (PathBuf, PathBuf) {
    let upper = dir.join("Lib.snxsch");
    let lower = dir.join("lib.snxsch");
    for (path, paper) in [(&upper, "A4"), (&lower, "A3")] {
        let sheet = signex_types::schematic::SchematicSheet {
            paper_size: paper.to_string(),
            ..Default::default()
        };
        let mut engine = signex_engine::Engine::new(sheet).expect("engine");
        engine.set_path(Some(path.clone()));
        app.document_state.engines.insert(path.clone(), engine);
        app.document_state.mark_document_dirty(path);
    }
    (upper, lower)
}

/// #1077 — Save All keys by the owning project's probed fold.
#[test]
fn save_all_refuses_differing_variants_on_a_folding_project_and_keeps_markers() {
    let _ = crate::diagnostics::init_logging();
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().to_str().expect("utf8 tempdir").to_string();
    let mut app = app_workspace(&dir, &["Lib.snxsch"]);
    app.document_state.projects[0].case_fold = CaseFold::from_probe(true);
    app.document_state.projects[0].case_decided = true;
    let (upper, lower) = hold_differing_case_variants(&mut app, tmp.path());
    std::fs::write(&upper, ORIGINAL).unwrap();

    let result = app.try_save_dirty_path(&upper);

    assert!(result.is_err(), "differing variants must be refused");
    assert_eq!(std::fs::read(&upper).unwrap(), ORIGINAL, "nothing written");
    assert!(app.document_state.is_document_dirty(&upper));
    assert!(app.document_state.is_document_dirty(&lower));
}

/// #1447 — a loose document in a folder no probe answered is treated as one
/// file, as open and Ctrl+S treat it, on every host.
#[test]
fn save_all_treats_an_unprobed_loose_document_as_one_file() {
    let _ = crate::diagnostics::init_logging();
    let tmp = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    let (upper, lower) = hold_differing_case_variants(&mut app, tmp.path());

    let result = app.try_save_dirty_path(&upper);

    assert!(result.is_err(), "unknown folds: variants are one file");
    assert!(app.document_state.is_document_dirty(&lower));
}

/// #1447 — a project whose probe DECIDED case-sensitive keeps the spellings
/// apart on every host; an assumed fold would refuse them.
#[test]
fn a_decided_case_sensitive_project_saves_each_spelling_on_its_own() {
    let _ = crate::diagnostics::init_logging();
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().to_str().expect("utf8 tempdir").to_string();
    let mut app = app_workspace(&dir, &["Lib.snxsch"]);
    app.document_state.projects[0].case_fold = CaseFold::from_probe(false);
    app.document_state.projects[0].case_decided = true;
    let (upper, lower) = hold_differing_case_variants(&mut app, tmp.path());

    app.try_save_dirty_path(&upper)
        .expect("first spelling saves");
    app.try_save_dirty_path(&lower)
        .expect("second spelling saves");

    assert!(!app.document_state.has_dirty_documents());
}

/// #1447 — in a folder whose case rule is unknown, the Exclude save writes
/// one spelling and keeps the other. The card names the kept one, the prompt
/// stays open, and the next Save finishes.
#[test]
fn an_exclude_save_in_an_undecided_folder_names_the_kept_spelling() {
    let _ = crate::diagnostics::init_logging();
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().to_str().expect("utf8 tempdir").to_string();
    let mut app = app_workspace(&dir, &["Lib.snxsch"]);
    crate::test_adapter::saves_to_disk(&mut app);
    assert!(!app.document_state.projects[0].case_decided);
    let (upper, lower) = (tmp.path().join("Lib.snxsch"), tmp.path().join("lib.snxsch"));
    for path in [&upper, &lower] {
        let mut engine =
            signex_engine::Engine::new(signex_types::schematic::SchematicSheet::default())
                .expect("engine");
        engine.set_path(Some(path.clone()));
        app.document_state.engines.insert(path.clone(), engine);
        app.document_state.mark_document_dirty(path);
    }
    app.ui_state.remove_dialog = Some(RemoveDialogState {
        target_path: upper.clone(),
        tree_path: vec![0, 0],
        project_id: Some(app.document_state.projects[0].id),
        display_name: "Lib.snxsch".to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });

    exclude_then(&mut app, ExcludeDirtyChoice::Save);

    let notice = app.document_view.error_notice.take().expect("card");
    let detail = notice.detail.render_en_us();
    // The Save runs as a Save All (#3734): its card lists the kept spelling.
    assert!(
        detail.starts_with("Could not save 1 item(s), so \"Lib.snxsch\" was not excluded:"),
        "{detail}"
    );
    let (_, kept) = detail.split_once("excluded:").expect("lists them");
    assert_eq!(
        kept.trim(),
        "lib.snxsch — folder case rule unknown, save it separately",
        "only lib.snxsch was kept"
    );
    // The listing names the file; the kept spelling is the full path `lower`.
    assert!(
        app.document_state.is_document_dirty(&lower),
        "{} is kept unsaved",
        lower.display()
    );
    assert!(
        !app.document_state.is_document_dirty(&upper),
        "{} was written",
        upper.display()
    );
    assert!(
        app.ui_state.remove_dialog.is_some(),
        "the prompt stays open"
    );
    let lists_lib = |app: &Signex| {
        app.document_state.projects[0]
            .data
            .sheets
            .iter()
            .any(|s| s.filename == "Lib.snxsch")
    };
    assert!(lists_lib(&app), "nothing was excluded yet");

    let task = app.update(Message::Remove(RemoveMsg::ExcludeDirty(
        ExcludeDirtyChoice::Save,
    )));
    crate::app::path_ops::settle_task(&mut app, task);
    assert!(
        app.ui_state.remove_dialog.is_none(),
        "the second Save finishes"
    );
    assert!(!lists_lib(&app));
    // The dialog lists files by the project's own rule (host default while
    // undecided). Where the host folds (Windows) that list holds `lib` too,
    // so the retry writes it and clears its marker. Where the host keeps case
    // apart, the retry excludes `Lib` without writing `lib`: its marker and
    // engine survive, and Quit and Save All still catch it.
    if CaseFold::host_default().fold_case {
        assert!(!app.document_state.is_document_dirty(&lower));
    } else {
        assert!(app.document_state.is_document_dirty(&lower));
        assert!(app.document_state.engines.contains_key(&lower));
    }
}

/// #1077 — the project's rule decides, even when it is the opposite of the
/// host family's, so this fails without the fix on every host.
#[test]
fn save_all_follows_the_projects_rule_not_the_hosts() {
    let _ = crate::diagnostics::init_logging();
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().to_str().expect("utf8 tempdir").to_string();
    let mut app = app_workspace(&dir, &["Lib.snxsch"]);
    let project_folds = !CaseFold::host_default().fold_case;
    app.document_state.projects[0].case_fold = CaseFold::from_probe(project_folds);
    app.document_state.projects[0].case_decided = true;
    let (upper, lower) = hold_differing_case_variants(&mut app, tmp.path());

    let result = app.try_save_dirty_path(&upper);

    if project_folds {
        assert!(result.is_err(), "folding project: variants are one file");
        assert!(app.document_state.is_document_dirty(&upper));
        assert!(app.document_state.is_document_dirty(&lower));
    } else {
        assert!(result.is_ok(), "case-preserving project: {result:?}");
        app.try_save_dirty_path(&lower)
            .expect("save second spelling");
        assert!(!app.document_state.has_dirty_documents());
    }
}

/// #1077 — nested project directories: the inner project's volume rule wins
/// over an earlier-loaded outer one.
#[test]
fn save_all_uses_the_innermost_projects_rule_for_nested_projects() {
    let _ = crate::diagnostics::init_logging();
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().to_str().expect("utf8 tempdir").to_string();
    let mut app = app_workspace(&dir, &["Top.snxsch"]);
    app.document_state.projects[0].case_fold = CaseFold::from_probe(false);
    app.document_state.projects[0].case_decided = true;
    let inner_dir = tmp.path().join("inner");
    std::fs::create_dir(&inner_dir).expect("inner dir");
    let mut inner = app.document_state.projects[0].clone();
    inner.id = app.document_state.mint_project_id();
    inner.path = inner_dir.join("Inner.snxprj");
    inner.case_fold = CaseFold::from_probe(true);
    inner.case_decided = true;
    app.document_state.projects.push(inner);
    let (upper, lower) = hold_differing_case_variants(&mut app, &inner_dir);

    let result = app.try_save_dirty_path(&upper);

    assert!(result.is_err(), "the inner folding volume decides");
    assert!(app.document_state.is_document_dirty(&upper));
    assert!(app.document_state.is_document_dirty(&lower));
}

/// #1077 — a project with an empty dir must not claim every file.
#[test]
fn save_all_ignores_a_project_with_an_empty_dir() {
    let _ = crate::diagnostics::init_logging();
    let tmp = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    let id = app.document_state.mint_project_id();
    let mut stray = crate::app::LoadedProject {
        id,
        path: PathBuf::from("Stray.snxprj"),
        data: signex_types::project::ProjectData {
            document_id: None,
            description: None,
            name: "s".into(),
            dir: String::new(),
            schematic_root: None,
            pcb_file: None,
            sheets: Vec::new(),
            variant_definitions: Vec::new(),
            active_variant: None,
            variant_settings: Default::default(),
            libraries: Vec::new(),
            enable_git: false,
            net_classes: Vec::new(),
            rules: None,
            annotation: None,
            schematic_defaults: Default::default(),
            project_defaults: Default::default(),
            agent_journal: Default::default(),
            schematic_design: Default::default(),
            fab_outputs: None,
            router_tool_diameter: None,
            bom_alternates: Vec::new(),
            layout: None,
            extensions: Default::default(),
            lib_symbols: Default::default(),
            requirements: Default::default(),
            parameters: Default::default(),
            unknown: Default::default(),
        },
        pending_libraries: std::collections::HashMap::new(),
        case_fold: CaseFold::default(),
        case_probed: false,
        case_decided: false,
    };
    stray.case_fold = CaseFold::from_probe(!CaseFold::host_default().fold_case);
    app.document_state.projects.push(stray);
    let (upper, _lower) = hold_differing_case_variants(&mut app, tmp.path());

    let result = app.try_save_dirty_path(&upper);

    assert!(
        result.is_err(),
        "an empty-dir project owns nothing; the loose rule folds: {result:?}"
    );
}
