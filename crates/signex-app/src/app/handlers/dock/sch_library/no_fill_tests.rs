//! #2511: the Symbol Editor's No fill marks a closed shape unfilled on
//! purpose, clears its colour, and a colour picked later ends the mark.

use crate::app::{Message, Signex, SymbolDocument, TabInfo, TabKind};
use crate::dock::DockMessage;
use crate::panels::PanelMsg;
use signex_library::{Symbol, SymbolFile, SymbolGraphic, SymbolGraphicKind};

fn app_with_rect() -> (Signex, std::path::PathBuf) {
    let mut symbol = Symbol::empty("BOX");
    symbol.graphics.push(SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Rectangle {
            from: [-2.0, -2.0],
            to: [2.0, 2.0],
        },
        stroke_width: 0.15,
        fill: Some([200, 10, 10, 255]),
        part_number: 0,
        unfilled: false,
    });
    let (mut app, _task) = Signex::new();
    let path = std::path::PathBuf::from("box.snxsym");
    let file = SymbolFile::from_symbol(symbol);
    app.document_state
        .symbol_editors
        .insert(path.clone(), SymbolDocument::new(path.clone(), file));
    app.document_state.tabs.push(TabInfo {
        title: "BOX".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::SymbolEditor(path.clone()),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    (app, path)
}

fn send(app: &mut Signex, msg: PanelMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(msg)));
}

fn graphic(app: &Signex, path: &std::path::Path) -> SymbolGraphic {
    let editor = app.document_state.symbol_editors.get(path).unwrap();
    editor.primitive().graphics[0].clone()
}

#[test]
fn no_fill_clears_the_colour_and_a_picked_colour_ends_it() {
    let (mut app, path) = app_with_rect();
    send(
        &mut app,
        PanelMsg::SymEditorSetGraphicNoFill {
            idx: 0,
            no_fill: true,
        },
    );
    let g = graphic(&app, &path);
    assert!(g.unfilled);
    assert_eq!(g.fill, None);
    let editor = app.document_state.symbol_editors.get(&path).unwrap();
    assert!(editor.is_dirty());
    let placed = editor.primitive().to_lib_symbol("id");
    assert!(placed.graphics[0].is_explicitly_unfilled());

    send(
        &mut app,
        PanelMsg::SymEditorSetGraphicFill {
            idx: 0,
            color: [1, 2, 3, 255],
        },
    );
    let g = graphic(&app, &path);
    assert!(!g.unfilled);
    assert_eq!(g.fill, Some([1, 2, 3, 255]));
}

#[test]
fn taking_no_fill_off_leaves_the_fill_unset() {
    let (mut app, path) = app_with_rect();
    for no_fill in [true, false] {
        send(
            &mut app,
            PanelMsg::SymEditorSetGraphicNoFill { idx: 0, no_fill },
        );
    }
    let g = graphic(&app, &path);
    assert!(!g.unfilled);
    assert_eq!(g.fill, None, "unset: the default body fill applies");
}
