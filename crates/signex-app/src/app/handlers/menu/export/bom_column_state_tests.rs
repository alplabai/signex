//! A resized BOM column keeps its width, and the sort keeps its column, when
//! columns are reordered or hidden (#3739).

use std::collections::BTreeMap;
use std::path::PathBuf;

use signex_output::BomColumn;
use signex_types::schematic::{SchematicSheet, Symbol};

use crate::app::{BomPreviewMsg, Message, Signex};

fn app_with_dialog() -> Signex {
    let _ = crate::diagnostics::init_logging();
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        symbols: vec![Symbol {
            uuid: uuid::Uuid::now_v7(),
            lib_id: "Device:R".to_string(),
            reference: "RC1".to_string(),
            value: "10k".to_string(),
            footprint: "R_0603".to_string(),
            ..Default::default()
        }],
        variables: BTreeMap::new(),
        ..Default::default()
    };
    let path = PathBuf::from("bom-column-state-3739.snxsch");
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    let (mut app, _boot) = Signex::new();
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "bom-column-state-3739".to_string(),
        path: path.clone(),
        project_id: None,
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    let _ = app.handle_bom_preview_open();
    app
}

fn send(app: &mut Signex, msg: BomPreviewMsg) {
    let _ = app.update(Message::BomPreview(msg));
}

fn preview(app: &Signex) -> &crate::app::state::BomPreviewState {
    app.document_view.bom_preview.as_ref().expect("dialog open")
}

fn position(app: &Signex, col: &BomColumn) -> usize {
    preview(app)
        .options
        .columns
        .iter()
        .position(|c| c == col)
        .expect("column shown")
}

#[test]
fn a_dragged_column_keeps_its_width() {
    let mut app = app_with_dialog();
    let moved = preview(&app).options.columns[0].clone();
    let other = preview(&app).options.columns[1].clone();
    let p = app.document_view.bom_preview.as_mut().unwrap();
    p.column_widths.insert(0, 222.0);
    p.column_widths.insert(1, 111.0);
    send(&mut app, BomPreviewMsg::ColumnDragStart(0));
    send(&mut app, BomPreviewMsg::ColumnDragDrop(2));
    let widths = &preview(&app).column_widths;
    assert_eq!(widths.get(&position(&app, &moved)), Some(&222.0));
    assert_eq!(widths.get(&position(&app, &other)), Some(&111.0));
    assert_eq!(widths.len(), 2);
}

#[test]
fn a_hidden_column_leaves_the_sort_and_widths_on_their_columns() {
    let mut app = app_with_dialog();
    let hidden = preview(&app).options.columns[0].clone();
    let kept = preview(&app).options.columns[1].clone();
    let p = app.document_view.bom_preview.as_mut().unwrap();
    p.column_widths.insert(0, 222.0);
    p.column_widths.insert(1, 111.0);
    p.sort = Some((1, false));
    send(&mut app, BomPreviewMsg::ToggleColumn(hidden));
    let p = preview(&app);
    let at = position(&app, &kept);
    assert_eq!(p.column_widths.get(&at), Some(&111.0));
    assert_eq!(p.column_widths.len(), 1);
    assert_eq!(p.sort, Some((at, false)));
}
