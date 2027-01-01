//! A Parameter Manager column rename (#4070): every listed part's value and
//! shown text move to the new name in one undo step, the text keeping its id
//! and settings. Something else naming the old name refuses it whole; a part
//! that already has the new name, or is locked, keeps the old one.

use std::path::PathBuf;

use signex_types::project::VariantPart;
use signex_types::schematic::{SchematicSheet, Symbol, SymbolFieldText};
use uuid::Uuid;

use crate::app::{EditMsg, Message, ParameterManagerMsg as Pm, Signex, TabInfo, TabKind};

const SHEET: &str = "/w/rename.snxsch";

fn part(n: u128) -> Symbol {
    let mut symbol = Symbol {
        uuid: Uuid::from_u128(n),
        lib_id: "Device:R".into(),
        reference: format!("R{n}"),
        value: "10k".into(),
        ..Default::default()
    };
    symbol.fields.insert("Tolerance".into(), "1%".into());
    let mut text = symbol.new_field_text("Tolerance", Uuid::from_u128(0x100 + n));
    text.show_name = true;
    text.text.rotation = 90.0;
    symbol.field_texts.push(text);
    symbol
}

fn app_with(symbols: Vec<Symbol>) -> Signex {
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".into(),
        symbols,
        ..Default::default()
    };
    let path = PathBuf::from(SHEET);
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "rename".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    let _ = app.update(Message::ParameterManager(Pm::Open));
    app
}

fn app() -> Signex {
    app_with(vec![part(1), part(2)])
}

/// A loaded project whose variant `Lite` overrides R1's Tolerance.
fn with_variant_override(app: &mut Signex) {
    let mut data: signex_types::project::ProjectData = serde_json::from_value(serde_json::json!({
        "name": "p",
        "dir": "/w",
        "schematic_root": "rename.snxsch",
        "sheets": [],
        "pcb_file": null,
    }))
    .expect("project data");
    data.variant_settings.parts.push(VariantPart {
        variant: "Lite".into(),
        designator: "R1".into(),
        parameters: [("Tolerance".to_string(), "5%".to_string())].into(),
        ..VariantPart::default()
    });
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(crate::app::LoadedProject {
        id,
        path: PathBuf::from("/w/p.snxprj"),
        data,
        pending_libraries: std::collections::HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
}

fn symbols(app: &Signex) -> Vec<Symbol> {
    let engine = app.document_state.active_engine().expect("engine");
    engine.document().symbols.clone()
}

fn texts(app: &Signex) -> Vec<SymbolFieldText> {
    (symbols(app).into_iter())
        .flat_map(|s| s.field_texts)
        .collect()
}

fn rename(app: &mut Signex, from: &str, to: &str) {
    let _ = app.update(Message::ParameterManager(Pm::ParameterRenamed {
        from: from.into(),
        to: to.into(),
    }));
}

#[test]
fn a_column_rename_keeps_each_text_and_one_undo_restores_them() {
    let mut app = app();
    let before = texts(&app);
    rename(&mut app, "Tolerance", "Tol");
    let after = texts(&app);
    assert_eq!(after.len(), 2);
    for (old, new) in before.iter().zip(&after) {
        assert_eq!(new.name, "Tol");
        assert_eq!(
            (new.uuid, &new.text, new.show_name),
            (old.uuid, &old.text, old.show_name)
        );
    }
    assert!(symbols(&app).iter().all(|s| {
        s.fields.get("Tol").map(String::as_str) == Some("1%") && s.shows_field_text("Tol")
    }));
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(texts(&app), before);
}

#[test]
fn a_variant_override_of_the_old_name_refuses_the_rename_whole() {
    let mut app = app();
    with_variant_override(&mut app);
    let before = symbols(&app);
    rename(&mut app, "Tolerance", "Tol");
    assert_eq!(symbols(&app), before, "nothing changed");
}

#[test]
fn an_expression_naming_the_old_name_refuses_the_rename_whole() {
    let mut reader = part(3);
    reader.fields.insert("Note".into(), "= R1.Tolerance".into());
    let mut app = app_with(vec![part(1), reader]);
    let before = symbols(&app);
    rename(&mut app, "Tolerance", "Tol");
    assert_eq!(symbols(&app), before, "nothing changed");
}

/// The Parameter Manager lists the active sheet only, but an expression on
/// another open sheet (a part field or a text note) still names the old name.
#[test]
fn an_expression_on_an_unlisted_open_sheet_refuses_the_rename_whole() {
    for in_note in [false, true] {
        let mut app = app();
        let mut other = SchematicSheet {
            uuid: Uuid::now_v7(),
            paper_size: "A4".into(),
            ..Default::default()
        };
        if in_note {
            other.text_notes.push(signex_types::schematic::TextNote {
                uuid: Uuid::from_u128(0x500),
                text: "= R1.Tolerance".into(),
                position: signex_types::schematic::Point::new(10.0, 10.0),
                rotation: 0.0,
                font_size: 1.27,
                font_family: None,
                style: Default::default(),
                justify_h: Default::default(),
                justify_v: Default::default(),
                locked: false,
                format: Default::default(),
                rich: Default::default(),
                fill: None,
                border_color: None,
                text_color: None,
                author: None,
            });
        } else {
            let mut reader = part(5);
            reader.fields.insert("Note".into(), "= R1.Tolerance".into());
            other.symbols.push(reader);
        }
        let engine = signex_engine::Engine::new(other).expect("engine");
        let path = PathBuf::from("/w/other.snxsch");
        app.document_state.engines.insert(path, engine);
        let before = symbols(&app);
        rename(&mut app, "Tolerance", "Tol");
        assert_eq!(symbols(&app), before, "nothing changed (note: {in_note})");
    }
}

#[test]
fn a_part_with_the_new_name_or_a_lock_keeps_the_old_one() {
    let mut taken = part(2);
    taken.fields.insert("Tol".into(), "5%".into());
    let mut locked = part(3);
    locked.locked = true;
    let mut app = app_with(vec![part(1), taken, locked]);
    rename(&mut app, "Tolerance", "Tol");
    let now = symbols(&app);
    assert_eq!(now[0].fields.get("Tol").map(String::as_str), Some("1%"));
    assert_eq!(now[0].field_texts[0].name, "Tol");
    for kept in &now[1..] {
        assert!(kept.fields.contains_key("Tolerance"), "{}", kept.reference);
        assert_eq!(kept.field_texts[0].name, "Tolerance");
    }
    assert_eq!(now[1].fields.get("Tol").map(String::as_str), Some("5%"));
}

/// Revert changes after a rename restores the edited value under the new
/// name and does not bring the old one back.
#[test]
fn revert_after_a_rename_restores_the_value_under_the_new_name() {
    let mut app = app();
    let _ = app.update(Message::ParameterManager(Pm::Edit {
        sheet: SHEET.into(),
        symbol_uuid: Uuid::from_u128(1),
        key: "Tolerance".to_string(),
        value: "2%".to_string(),
    }));
    let _ = app.update(Message::ParameterManager(Pm::CellSubmitted));
    rename(&mut app, "Tolerance", "Tol");
    let _ = app.update(Message::ParameterManager(Pm::SessionReverted));
    let r1 = &symbols(&app)[0];
    assert_eq!(r1.fields.get("Tol").map(String::as_str), Some("1%"));
    assert!(!r1.fields.contains_key("Tolerance"));
}
