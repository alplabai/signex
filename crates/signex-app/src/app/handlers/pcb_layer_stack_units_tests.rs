//! #3736: a length typed in the Layer Stack with a unit suffix is read in
//! that unit, not in the unit the panel shows; a unitless field takes only a
//! bare number.

use super::*;

/// Type `text` in `field` of the first dielectric row and press Enter; the
/// row.
fn type_and_submit(app: &mut Signex, path: &Path, field: StackField, text: &str) -> usize {
    let row = row_of(&facts(app), StackLayerKind::Dielectric, 0);
    send(
        app,
        LayerStackMsg::FieldTyped {
            board: path.to_path_buf(),
            row,
            field,
            text: text.into(),
        },
    );
    send(
        app,
        LayerStackMsg::FieldSubmitted {
            board: path.to_path_buf(),
            row,
            field,
        },
    );
    row
}

fn thickness_after(unit: StackUnit, text: &str) -> Option<f64> {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), false);
    send(
        &mut app,
        LayerStackMsg::UnitPicked {
            board: path.clone(),
            unit,
        },
    );
    let row = type_and_submit(&mut app, &path, StackField::Thickness, text);
    board_of(&app, &path)
        .stackup
        .as_ref()
        .map(|stack| stack.layers[row].thickness_mm)
}

#[test]
fn a_thickness_with_a_mm_suffix_is_mm_whatever_the_panel_unit() {
    let stored = thickness_after(StackUnit::Mil, "0.2mm").expect("applied");
    assert!((stored - 0.2).abs() < 1e-9, "{stored}");
}

#[test]
fn a_thickness_with_a_mil_suffix_is_mil_whatever_the_panel_unit() {
    let stored = thickness_after(StackUnit::Mm, "8mil").expect("applied");
    assert!((stored - 0.2032).abs() < 1e-9, "{stored}");
}

/// Guard, not a red test: this passes on the base commit too. It pins the
/// existing bare-number behaviour so the typed-unit fix cannot regress it.
#[test]
fn a_bare_thickness_is_in_the_panel_unit() {
    let stored = thickness_after(StackUnit::Mil, "8").expect("applied");
    assert!((stored - 0.2032).abs() < 1e-9, "{stored}");
}

#[test]
fn a_degree_sign_is_not_a_dielectric_constant() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), false);
    type_and_submit(&mut app, &path, StackField::DielectricConstant, "4.5°");
    assert!(
        board_of(&app, &path).stackup.is_none(),
        "a typed unit on a unitless field is refused"
    );
}

fn app_on_mil() -> (tempfile::TempDir, Signex, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), false);
    send(
        &mut app,
        LayerStackMsg::UnitPicked {
            board: path.clone(),
            unit: StackUnit::Mil,
        },
    );
    (dir, app, path)
}

#[test]
fn an_over_laminate_thickness_with_a_mm_suffix_is_mm_on_a_mil_panel() {
    let (_dir, mut app, path) = app_on_mil();
    let board = path.clone();
    send(
        &mut app,
        LayerStackMsg::Finish(FinishMsg::OverLaminateTyped {
            board: board.clone(),
            text: "0.03mm".into(),
        }),
    );
    send(
        &mut app,
        LayerStackMsg::Finish(FinishMsg::OverLaminateSubmitted { board }),
    );
    let stored = board_of(&app, &path).stackup.clone().expect("applied");
    let mm = stored.finish.expect("finish").mask.over_laminate_mm;
    assert!((mm - 0.03).abs() < 1e-9, "{mm}");
}

#[test]
fn a_via_plating_with_a_mm_suffix_is_mm_on_a_mil_panel() {
    let (_dir, mut app, path) = app_on_mil();
    let board = path.clone();
    send(
        &mut app,
        LayerStackMsg::Finish(FinishMsg::PlatingTyped {
            board: board.clone(),
            text: "0.02mm".into(),
        }),
    );
    send(
        &mut app,
        LayerStackMsg::Finish(FinishMsg::PlatingSubmitted { board }),
    );
    let stored = board_of(&app, &path).stackup.clone().expect("applied");
    let mm = stored.finish.expect("finish").plating_mm.expect("plating");
    assert!((mm - 0.02).abs() < 1e-9, "{mm}");
}

/// Add a material from the typed fields; the user library's entries.
fn added_entries(app: &mut Signex, path: &Path, fields: &[(MaterialField, &str)]) -> usize {
    sub_tab(app, path, StackSubTab::Materials);
    send(
        app,
        LayerStackMsg::Materials(MaterialsMsg::UserLibraryRead(Ok(Vec::new()))),
    );
    for (field, text) in fields {
        send(
            app,
            LayerStackMsg::Materials(MaterialsMsg::DraftTyped {
                board: path.to_path_buf(),
                field: *field,
                text: (*text).into(),
            }),
        );
    }
    send(
        app,
        LayerStackMsg::Materials(MaterialsMsg::Added {
            board: path.to_path_buf(),
        }),
    );
    match facts(app).materials.library {
        UserLibrary::Read(entries) => entries.len(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_drafted_material_thickness_with_a_mm_suffix_is_mm_on_a_mil_panel() {
    let (_dir, mut app, path) = app_on_mil();
    let n = added_entries(
        &mut app,
        &path,
        &[
            (MaterialField::Name, "Mine"),
            (MaterialField::Thickness, "0.2mm"),
        ],
    );
    assert_eq!(n, 1);
    let UserLibrary::Read(entries) = facts(&app).materials.library else {
        panic!("not read");
    };
    assert!((entries[0].thickness_mm - 0.2).abs() < 1e-9);
}

#[test]
fn a_drafted_dk_or_df_with_a_unit_is_refused() {
    for (field, text) in [
        (MaterialField::DielectricConstant, "4.5°"),
        (MaterialField::LossTangent, "0.02mm"),
    ] {
        let (_dir, mut app, path) = app_on_mil();
        let n = added_entries(
            &mut app,
            &path,
            &[
                (MaterialField::Name, "Mine"),
                (MaterialField::Thickness, "0.1"),
                (field, text),
            ],
        );
        assert_eq!(n, 0, "{text} is not a unitless number");
    }
}

/// #2182: a stack length typed with a comma is refused with the reason,
/// `1,000` too; the same length with `.` is applied.
#[test]
fn a_comma_thickness_is_refused_with_the_reason() {
    for typed in ["0,2", "1,000"] {
        assert_eq!(thickness_after(StackUnit::Mm, typed), None, "{typed}");
        let dir = tempfile::tempdir().unwrap();
        let (app, _path) = app_with(dir.path(), false);
        assert_eq!(
            app.stack_not_a_number(typed),
            "Use '.' as the decimal separator."
        );
    }
    let stored = thickness_after(StackUnit::Mm, "0.2").expect("applied");
    assert!((stored - 0.2).abs() < 1e-9, "{stored}");
}
