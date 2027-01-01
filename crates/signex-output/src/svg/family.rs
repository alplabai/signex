//! Which bundled face an exported schematic text uses (#510).
//!
//! The canvas can draw any installed family; an export can only outline the
//! faces compiled into the app (`text::face_for_alias`). So the export honours
//! a stored family when it names a bundled one and otherwise draws the
//! bundled default, Iosevka, which is also what the canvas draws when the
//! family is missing. The app's missing-font notice says so.

use signex_types::font::{FaceStyle, requested_family};

use crate::ProjectFaces;

/// Alias of Roboto Regular in `text::face_for_alias`.
const ROBOTO_REGULAR: &str = "F1";
/// Alias of Iosevka Regular in `text::face_for_alias`.
pub(super) const IOSEVKA_REGULAR: &str = "F3";

/// The bundled family an export face outlines, as `family_width_mm` takes it
/// (`None` is the bundled default, Iosevka).
const ROBOTO_FAMILY: &str = "Roboto";

/// The alias to draw an item in. `default_alias` is what the item used before
/// it could name a family, kept for text that names none so existing exports
/// do not change. `style` is the item's bold and italic (#4394). The
/// export picks through [`project_alias_for_family`]; this is its bundled
/// half, checked on its own.
#[cfg(test)]
pub(super) fn alias_for_family(
    item: Option<&str>,
    document: Option<&str>,
    default_alias: &'static str,
    style: FaceStyle,
) -> &'static str {
    export_face(item, document, default_alias, style).0
}

/// The face an item is exported in: its alias, and the family the export must
/// measure offsets in so they fit the glyphs it draws. An installed family
/// that cannot be embedded is drawn (and so measured) in Iosevka. A bold or
/// italic item (#4394) takes the bundled cut [`styled_alias`] picks, and is
/// measured in that cut's family and style ([`alias_style`]); the export
/// only embeds bundled faces until project font files are read (#4383).
pub(super) fn export_face(
    item: Option<&str>,
    document: Option<&str>,
    default_alias: &'static str,
    style: FaceStyle,
) -> (&'static str, Option<&'static str>) {
    let regular = match requested_family(item, document) {
        None => default_alias,
        Some(name) if name.eq_ignore_ascii_case(ROBOTO_FAMILY) => ROBOTO_REGULAR,
        // The bundled default itself, or a family that cannot be embedded.
        Some(_) => IOSEVKA_REGULAR,
    };
    if style == FaceStyle::REGULAR {
        let family = (regular == ROBOTO_REGULAR).then_some(ROBOTO_FAMILY);
        return (regular, family);
    }
    let alias = styled_alias(regular, style);
    let family = matches!(alias, ROBOTO_REGULAR | "F2").then_some(ROBOTO_FAMILY);
    (alias, family)
}

/// The face an item is exported in when the project carries font files
/// (#4410): the project's face for its family if `faces` has one, measured
/// in that family and the item's own `style`; otherwise [`export_face`],
/// measured in the bundled cut it picks.
pub(super) fn project_export_face<'a>(
    faces: &ProjectFaces,
    (item, document): (Option<&'a str>, Option<&'a str>),
    default_alias: &'static str,
    style: FaceStyle,
) -> (&'static str, Option<&'a str>, FaceStyle) {
    if let Some(name) = requested_family(item, document)
        && let Some(alias) = faces.alias_of(name, style)
    {
        return (alias, Some(name), style);
    }
    let (alias, family) = export_face(item, document, default_alias, style);
    (alias, family, alias_style(alias))
}

/// [`alias_for_family`] with the project's faces first (#4410).
pub(super) fn project_alias_for_family(
    faces: &ProjectFaces,
    (item, document): (Option<&str>, Option<&str>),
    default_alias: &'static str,
    style: FaceStyle,
) -> &'static str {
    project_export_face(faces, (item, document), default_alias, style).0
}

/// The bundled cut that draws `style` in the family of `alias`, which must be
/// a regular face (`F1` Roboto or `F3` Iosevka, as [`alias_for_family`]
/// returns); a regular `style` returns `alias` itself (#4394). Roboto ships
/// no italic, so italic text of either family is drawn in the Iosevka
/// italic cuts.
pub(super) fn styled_alias(alias: &'static str, style: FaceStyle) -> &'static str {
    match (style.bold, style.italic) {
        (false, false) => alias,
        (true, false) if alias == ROBOTO_REGULAR => "F2",
        (true, false) => "F4",
        (false, true) => "F5",
        (true, true) => "F6",
    }
}

/// The weight and slant the bundled face `alias` is cut in.
pub(super) fn alias_style(alias: &str) -> FaceStyle {
    FaceStyle {
        bold: matches!(alias, "F2" | "F4" | "F6"),
        italic: matches!(alias, "F5" | "F6"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: FaceStyle = FaceStyle::REGULAR;

    #[test]
    fn unnamed_text_keeps_its_existing_face() {
        assert_eq!(alias_for_family(None, None, "F1", PLAIN), "F1");
        assert_eq!(alias_for_family(None, None, "F3", PLAIN), "F3");
    }

    #[test]
    fn a_bundled_family_selects_its_own_face() {
        assert_eq!(alias_for_family(Some("roboto"), None, "F3", PLAIN), "F1");
        assert_eq!(alias_for_family(Some("Iosevka"), None, "F1", PLAIN), "F3");
    }

    #[test]
    fn any_other_family_exports_in_the_bundled_default() {
        assert_eq!(alias_for_family(Some("Fira Mono"), None, "F1", PLAIN), "F3");
        assert_eq!(alias_for_family(None, Some("Fira Mono"), "F1", PLAIN), "F3");
    }

    #[test]
    fn an_installed_but_unbundled_family_is_measured_in_the_face_it_is_drawn_in() {
        // Arial cannot be embedded: drawn in Iosevka, so measured in Iosevka.
        assert_eq!(export_face(Some("Arial"), None, "F3", PLAIN), ("F3", None));
        assert_eq!(
            export_face(Some("Roboto"), None, "F3", PLAIN),
            ("F1", Some("Roboto"))
        );
        assert_eq!(export_face(None, None, "F3", PLAIN), ("F3", None));
    }

    #[test]
    fn the_item_beats_the_document_default() {
        assert_eq!(
            alias_for_family(Some("Roboto"), Some("Fira Mono"), "F3", PLAIN),
            "F1"
        );
    }

    /// #4394: a bold or italic item takes the bundled cut and is measured in
    /// it; italic Roboto, which is not bundled, draws and measures in the
    /// Iosevka italic.
    #[test]
    fn a_styled_item_takes_its_bundled_cut() {
        let bold = FaceStyle {
            bold: true,
            italic: false,
        };
        let italic = FaceStyle {
            bold: false,
            italic: true,
        };
        assert_eq!(
            export_face(Some("Roboto"), None, "F3", bold),
            ("F2", Some("Roboto"))
        );
        assert_eq!(export_face(None, None, "F3", bold), ("F4", None));
        assert_eq!(
            export_face(Some("Roboto"), None, "F3", italic),
            ("F5", None)
        );
        assert_eq!(export_face(None, None, "F1", italic), ("F5", None));
    }
}
