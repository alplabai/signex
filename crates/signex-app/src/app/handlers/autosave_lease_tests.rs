//! #3076: a Restore of a recovery copy into a document an extension holds
//! changes nothing, says why and offers the copy again, for every kind of
//! document a copy is kept for. The project file's case is in
//! `autosave_project_tests.rs`.

use std::path::{Path, PathBuf};

use signex_types::schematic::SchematicSheet;

use crate::app::block_diagram::BlockDiagramEditor;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::autosave_row::row_snapshot_bytes;
use crate::app::handlers::menu::export::tests as fx;
use crate::app::{ComponentEditorTab, FootprintDocument, Signex, SymbolDocument, TabInfo, TabKind};
use crate::autosave::{RecoveryOffer, RestoreLoaded, RestoredDocument};
use crate::library::state::{ComponentPreviewState, EditorAddress};

/// One kind: the app with the document open, the path its copy is keyed
/// by, the path a lease holds it under, the copy, and a check that the open
/// document is as it was.
pub(super) struct Case {
    pub(super) app: Signex,
    pub(super) path: PathBuf,
    held: PathBuf,
    pub(super) copy: RestoredDocument,
    pub(super) unchanged: Box<dyn Fn(&Signex) -> bool>,
}

fn push_tab(app: &mut Signex, path: &Path, kind: TabKind) {
    app.document_state.tabs.push(TabInfo {
        title: "held".into(),
        path: path.to_path_buf(),
        project_id: None,
        kind,
    });
}

pub(super) fn schematic() -> Case {
    let mut app = fx::app_workspace("/w/restore-lease", &["top.snxsch"]);
    let path = PathBuf::from("/w/restore-lease/top.snxsch");
    let sheet = SchematicSheet {
        paper_size: "A4".into(),
        ..Default::default()
    };
    fx::open_with(&mut app.document_state, &path, sheet);
    push_tab(&mut app, &path, TabKind::Schematic);
    let copy = SchematicSheet {
        paper_size: "A3".into(),
        ..Default::default()
    };
    let at = path.clone();
    Case {
        app,
        held: path.clone(),
        path,
        copy: RestoredDocument::Schematic(Box::new(copy)),
        unchanged: Box::new(move |app| {
            app.document_state.engines[&at].document().paper_size == "A4"
        }),
    }
}

pub(super) fn symbol() -> Case {
    let (mut app, _task) = Signex::new();
    let path = PathBuf::from("held.snxsym");
    let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("A"));
    let mut copy = file.clone();
    copy.symbols.push(signex_library::Symbol::empty("B"));
    let editor = SymbolDocument::new(path.clone(), file);
    app.document_state
        .symbol_editors
        .insert(path.clone(), editor);
    push_tab(&mut app, &path, TabKind::SymbolEditor(path.clone()));
    let at = path.clone();
    Case {
        app,
        held: path.clone(),
        path,
        copy: RestoredDocument::Symbol(Box::new(copy)),
        unchanged: Box::new(move |app| {
            app.document_state.symbol_editors[&at]
                .draft
                .file
                .symbols
                .len()
                == 1
        }),
    }
}

pub(super) fn footprint() -> Case {
    let (mut app, _task) = Signex::new();
    let path = PathBuf::from("held.snxfpt");
    let file = signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("A"));
    let mut copy = file.clone();
    copy.footprints.push(signex_library::Footprint::empty("B"));
    let editor = FootprintDocument::new(path.clone(), file);
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    push_tab(&mut app, &path, TabKind::FootprintEditor(path.clone()));
    let at = path.clone();
    Case {
        app,
        held: path.clone(),
        path,
        copy: RestoredDocument::Footprint(Box::new(copy)),
        unchanged: Box::new(move |app| {
            app.document_state.footprint_editors[&at]
                .draft
                .file
                .footprints
                .len()
                == 1
        }),
    }
}

fn board(uuid: u128) -> signex_types::pcb::PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": uuid::Uuid::from_u128(uuid),
        "thickness": 1.6,
        "layers": [{"id": 0, "name": "TopCopper", "layer_type": "signal"}],
    }))
    .expect("a board")
}

pub(super) fn pcb() -> Case {
    let mut app = fx::app_workspace("/w/restore-lease", &[]);
    let path = PathBuf::from("/w/restore-lease/board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board(1));
    let mut copy = board(1);
    copy.thickness = 2.4;
    let at = path.clone();
    Case {
        app,
        held: path.clone(),
        path,
        copy: RestoredDocument::Pcb(Box::new(copy)),
        unchanged: Box::new(move |app| {
            app.document_state
                .pcb_board(&at)
                .is_some_and(|board| (board.thickness - 1.6).abs() < 1e-9)
        }),
    }
}

pub(super) fn row() -> Case {
    let (mut app, _task) = Signex::new();
    let library = PathBuf::from("/w/restore-lease/lib.snxlib");
    let row = crate::library::component_preview::test_row();
    let address = EditorAddress::new(
        library.clone(),
        "R".into(),
        signex_library::RowId::from_uuid(row.row_id),
    );
    let preview = ComponentPreviewState::from_row(row.clone());
    app.open_row_editor(address.clone(), preview);
    let tab = ComponentEditorTab {
        library_path: address.library_path.clone(),
        table: address.table.clone(),
        row_id: address.row_id,
    };
    push_tab(
        &mut app,
        &address.synthetic_tab_path(),
        TabKind::ComponentEditor(tab),
    );
    let before = row_snapshot_bytes(&row).expect("row bytes");
    let mut copy = row;
    copy.class = signex_library::ComponentClass::new("HeldCopyClass");
    let at = address.clone();
    Case {
        app,
        path: address.synthetic_tab_path(),
        held: library,
        copy: RestoredDocument::Row(Box::new(copy)),
        unchanged: Box::new(move |app| {
            let draft = &app.document_state.row_drafts[&at];
            !draft.dirty && row_snapshot_bytes(&draft.row).ok() == Some(before.clone())
        }),
    }
}

/// A saved, empty diagram, and a copy with one block.
pub(super) fn diagram() -> Case {
    use signex_types::block_diagram as bd;
    let read = |diagram: &bd::BlockDiagram| {
        let text = bd::encode_block_diagram(diagram).expect("encodes");
        bd::parse_block_diagram(&text).expect("reads")
    };
    let mut app = fx::app_workspace("/w/restore-lease", &[]);
    let path = PathBuf::from("/w/restore-lease/power.snxblk");
    let mut content = bd::BlockDiagram::new();
    let editor = BlockDiagramEditor::opened(read(&content));
    let editors = &mut app.document_state.block_diagrams.editors;
    editors.insert(path.clone(), editor);
    push_tab(&mut app, &path, TabKind::BlockDiagram(path.clone()));
    let fields = bd::BlockFields::named("Buck", signex_types::schematic::Point::new(0.0, 0.0));
    content
        .add_block(&mut signex_types::object_id::UuidV7Ids, fields)
        .expect("a block");
    let at = path.clone();
    Case {
        app,
        held: path.clone(),
        path,
        copy: RestoredDocument::BlockDiagram(Box::new(read(&content))),
        unchanged: Box::new(move |app| {
            let editor = &app.document_state.block_diagrams.editors[&at];
            editor.diagram.blocks.is_empty() && !editor.can_step(true)
        }),
    }
}

/// A saved, empty job, and a copy with another output folder.
pub(super) fn job() -> Case {
    use signex_types::output_job::OutputJob;
    let mut app = fx::app_workspace("/w/restore-lease", &[]);
    let path = PathBuf::from("/w/restore-lease/fab.snxout");
    let read = crate::persist::ContentHash::of(b"read");
    app.document_state
        .install_read_output_job(path.clone(), OutputJob::default(), read);
    push_tab(&mut app, &path, TabKind::OutputJob);
    let copy = OutputJob {
        folder: "copied".into(),
        ..OutputJob::default()
    };
    let at = path.clone();
    Case {
        app,
        held: path.clone(),
        path,
        copy: RestoredDocument::OutputJob(Box::new(copy)),
        unchanged: Box::new(move |app| app.document_state.output_jobs[&at] == OutputJob::default()),
    }
}

/// A saved notebook, and a copy with other text.
pub(super) fn notebook() -> Case {
    let mut app = fx::app_workspace("/w/restore-lease", &["top.snxsch"]);
    let id = app.document_state.projects[0].id;
    let path = app.notebook_path_of(id).expect("a loaded project");
    let mut doc = signex_notebook::NotebookDocument::reading(path.clone());
    doc.open_text("= Held\n").expect("a notebook");
    app.document_state.notebooks.insert(id, doc);
    app.ui_state.notebook_tabs.entry(id).or_default();
    push_tab(&mut app, &path, TabKind::Notebook(id));
    Case {
        app,
        held: path.clone(),
        path,
        copy: RestoredDocument::Notebook("= Copy\n".into()),
        unchanged: Box::new(move |app| {
            app.document_state.notebooks[&id].body.as_deref() == Some("= Held\n")
        }),
    }
}

/// A held document that was also edited meanwhile: the edits are the reason
/// given, and the extension that holds it is not asked.
#[test]
fn a_copy_for_an_edited_and_held_sheet_is_refused_for_the_edits() {
    let Case {
        app,
        path,
        held,
        copy,
        unchanged,
    } = schematic();
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    hold(&book, &held);
    app.document_state.mark_document_dirty(&path);
    let offer = RecoveryOffer {
        path: path.clone(),
        age_secs: 0,
        older_than_file: false,
        saved_age_secs: Some(0),
        checked_at: std::time::SystemTime::UNIX_EPOCH,
    };

    let _task = app.restore_loaded(RestoreLoaded {
        path: path.clone(),
        offer,
        looked_under: Default::default(),
        result: Ok(copy),
    });

    assert!(unchanged(&app));
    assert!(app.document_state.is_document_dirty(&path));
    let notice = app.document_view.error_notice.as_ref().expect("a card");
    let text = signex_i18n::RenderTranslatable::render_en_us(&notice.detail);
    assert!(
        text.contains("was edited while the prompt was open") && !text.contains(HELD_REASON),
        "{text}"
    );
    let offered = app.document_state.autosave.current_offer();
    assert_eq!(offered.map(|o| o.path.clone()), Some(path));
}

#[test]
fn a_copy_is_not_restored_into_a_held_document_of_any_kind() {
    for (kind, case) in [
        ("schematic", schematic as fn() -> Case),
        ("symbol", symbol),
        ("footprint", footprint),
        ("pcb", pcb),
        ("row", row),
        ("diagram", diagram),
        ("job", job),
        ("notebook", notebook),
    ] {
        let Case {
            app,
            path,
            held,
            copy,
            unchanged,
        } = case();
        let (host, book) = holder_host();
        let mut app = app.with_extensions(host);
        hold(&book, &held);
        let offer = RecoveryOffer {
            path: path.clone(),
            age_secs: 0,
            older_than_file: false,
            saved_age_secs: Some(0),
            checked_at: std::time::SystemTime::UNIX_EPOCH,
        };

        let _task = app.restore_loaded(RestoreLoaded {
            path: path.clone(),
            offer,
            looked_under: Default::default(),
            result: Ok(copy),
        });

        assert!(unchanged(&app), "{kind}: the open document is as it was");
        assert!(
            !app.document_state.is_document_dirty(&path)
                && !app.document_state.is_primitive_unsaved(&path)
                && !app.document_state.is_board_unsaved(&path)
                && !app.document_state.is_row_unsaved(&path),
            "{kind}: nothing marked dirty"
        );
        let notice = app.document_view.error_notice.as_ref();
        let text = notice.map(|n| signex_i18n::RenderTranslatable::render_en_us(&n.detail));
        assert!(
            text.as_deref().is_some_and(|t| t.contains(HELD_REASON)),
            "{kind}: {text:?}"
        );
        let offered = app
            .document_state
            .autosave
            .current_offer()
            .map(|o| o.path.clone());
        assert_eq!(offered, Some(path), "{kind}: offered again");
    }
}
