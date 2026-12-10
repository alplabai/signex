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
