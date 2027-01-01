//! The box a page draws a label's or a part field's text in, for ERC's
//! layout checks (#3665): the face, anchor, alignment and rotation the text
//! element gets in `document.rs`, measured with the PDF's own glyph widths
//! of the bundled faces, so no installed font changes a box.

use signex_types::schematic::{
    Aabb, HAlign, Label, SCHEMATIC_TEXT_MM, SchematicSheet, Symbol, SymbolFieldText, VAlign,
    field_effective_style, text_aabb_lines, text_height_mm,
};
use signex_types::variables::TextTable;

use super::family::export_face;
use super::labels::label_text_place;
use super::{
    SvgTextAlign, SvgTextVAlign, normalize_standard_text, normalize_standard_text_with_ctx,
    symbol_eval_ctx, symbol_text_tables,
};

/// The size widths are measured at, then scaled: the measure reads nothing
/// below 1 pt.
const PROBE_PT: f32 = 100.0;

/// The bundled family of an export face alias: Roboto for `F1`/`F2`,
/// Iosevka for the rest. Its cap height turns a size into an em.
fn alias_family(alias: &str) -> &'static str {
    match alias {
        "F1" | "F2" => "Roboto",
        _ => "Iosevka",
    }
}

fn h_align(align: SvgTextAlign) -> HAlign {
    match align {
        SvgTextAlign::Left => HAlign::Left,
        SvgTextAlign::Center => HAlign::Center,
        SvgTextAlign::Right => HAlign::Right,
    }
}

fn v_align(align: SvgTextVAlign) -> VAlign {
    match align {
        SvgTextVAlign::Top => VAlign::Top,
        SvgTextVAlign::Center => VAlign::Center,
        SvgTextVAlign::Bottom => VAlign::Bottom,
    }
}

/// Width in mm of `text` drawn in `alias` at cap height `size_mm`, from the
/// bundled face's own glyph widths.
fn bundled_width_mm(text: &str, alias: &str, size_mm: f64) -> f64 {
    let family = Some(alias_family(alias));
    let em_mm = size_mm / f64::from(signex_types::font::mm_per_em(family));
    let per_em = crate::pdf::drawn_text_width_pt(alias, text, PROBE_PT) / PROBE_PT;
    f64::from(per_em) * em_mm
}

/// Box of `text` drawn in `alias` at cap height `size_mm` from `anchor`,
/// one line as the page draws it.
fn drawn_box(
    text: &str,
    alias: &str,
    size_mm: f64,
    anchor: (f64, f64),
    rotation_deg: f64,
    align: (HAlign, VAlign),
) -> Aabb {
    let width = bundled_width_mm(text, alias, text_height_mm(size_mm));
    text_aabb_lines(
        width,
        1,
        size_mm,
        anchor,
        rotation_deg,
        align.0,
        align.1,
        Some(alias_family(alias)),
    )
}

/// Width in mm of `text` drawn in `alias` at cap height `size_mm`: from the
/// project face `faces` draws under it (#4410), else as
/// [`bundled_width_mm`].
fn face_width_mm(faces: &crate::ProjectFaces, text: &str, alias: &str, size_mm: f64) -> f64 {
    let Some(ratio) = faces.mm_per_em(alias) else {
        return bundled_width_mm(text, alias, size_mm);
    };
    let em_mm = size_mm / f64::from(ratio);
    let per_em = crate::pdf::drawn_text_width_in(faces, alias, text, PROBE_PT) / PROBE_PT;
    f64::from(per_em) * em_mm
}

/// Box of the plain note `note`, which prints `text` in `alias`, a bundled
/// face or one of `faces`: as many lines as the text has, as wide as its
/// widest (#4368).
pub(super) fn note_box(
    text: &str,
    alias: &str,
    note: &signex_types::schematic::TextNote,
    faces: &crate::ProjectFaces,
) -> Aabb {
    let size_mm = text_height_mm(note.font_size);
    let width = text
        .lines()
        .map(|line| face_width_mm(faces, line, alias, size_mm))
        .fold(0.0, f64::max);
    // A project face's lines are as high as the canvas has its family's.
    let family = match crate::ProjectFaces::is_project_alias(alias) {
        true => note.font_family.as_deref(),
        false => Some(alias_family(alias)),
    };
    text_aabb_lines(
        width,
        text.lines().count(),
        note.font_size,
        (note.position.x, note.position.y),
        note.rotation,
        note.justify_h,
        note.justify_v,
        family,
    )
}

/// Box of `label`'s text on `sheet`. A hierarchical label's flag is
/// measured in the bundled face too, where the page asks the shaper.
pub(crate) fn label_box(sheet: &SchematicSheet, label: &Label) -> Aabb {
    let document_family = sheet.font_family.as_deref();
    let style = label.style.face();
    let (alias, family) = export_face(label.font_family.as_deref(), document_family, "F3", style);
    let flag_width = |shown: &str, unit: f64| bundled_width_mm(shown, alias, unit);
    let (anchor, align, valign, rot) = label_text_place(label, family, &flag_width);
    drawn_box(
        &normalize_standard_text(&label.text),
        alias,
        label.font_size,
        anchor,
        f64::from(rot),
        (h_align(align), v_align(valign)),
    )
}

/// Box of `sym`'s reference designator; `None` when it draws none.
pub(crate) fn reference_box(sheet: &SchematicSheet, sym: &Symbol) -> Option<Aabb> {
    let field = sym.ref_text.as_ref()?;
    if sym.reference.is_empty() || !sym.draws_reference() || field.hidden {
        return None;
    }
    let document_family = sheet.font_family.as_deref();
    let style = field.style.face();
    let (alias, _) = export_face(field.font_family.as_deref(), document_family, "F3", style);
    let (rot, h, v) = field_effective_style(field, sym);
    let at = (field.position.x, field.position.y);
    // Read as the page reads it (`document.rs`), with no export's cell or
    // designator table.
    let (vars, refdes) = symbol_text_tables(sym);
    let (part, own) = (TextTable(&vars), TextTable(&refdes));
    let ctx = symbol_eval_ctx(sym, &part, &own, None);
    let text = normalize_standard_text_with_ctx(&sym.reference, &ctx);
    Some(drawn_box(&text, alias, SCHEMATIC_TEXT_MM, at, rot, (h, v)))
}

/// Box of `sym`'s value; `None` when it draws none. The value is shown as
/// the page shows it without the project's special strings.
pub(crate) fn value_box(sheet: &SchematicSheet, sym: &Symbol) -> Option<Aabb> {
    if sym.value.is_empty() {
        return None;
    }
    let field = sheet.drawn_value_text(sym)?;
    if field.hidden {
        return None;
    }
    let document_family = sheet.font_family.as_deref();
    let style = field.style.face();
    let (alias, _) = export_face(field.font_family.as_deref(), document_family, "F1", style);
    let (rot, h, v) = field_effective_style(&field, sym);
    let at = (field.position.x, field.position.y);
    let scope = crate::ValueScope {
        symbols: &sheet.symbols,
        special: None,
        signed: false,
        refdes: None,
        cell: None,
    };
    let text = crate::shown_value(&scope, sym).text;
    Some(drawn_box(&text, alias, SCHEMATIC_TEXT_MM, at, rot, (h, v)))
}

/// Box of the parameter text `field` of `sym` (#4070); `None` when it draws
/// none. Read as the value is (no project special strings), in the face and
/// at the text's own size, as `field_texts.rs` prints it.
pub(crate) fn parameter_box(
    sheet: &SchematicSheet,
    sym: &Symbol,
    field: &SymbolFieldText,
) -> Option<Aabb> {
    let scope = crate::ValueScope::of_sheet(&sheet.symbols, None);
    let text = crate::shown_field_text(&scope, sym, field)?;
    let prop = &field.text;
    let document_family = sheet.font_family.as_deref();
    let style = prop.style.face();
    let (alias, _) = export_face(prop.font_family.as_deref(), document_family, "F1", style);
    let (rot, h, v) = field_effective_style(prop, sym);
    let at = (prop.position.x, prop.position.y);
    Some(drawn_box(&text, alias, prop.font_size, at, rot, (h, v)))
}
