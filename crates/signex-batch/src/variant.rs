//! `--variant`: which assembly variant an export prints.
//!
//! The rule is the GUI's `printed_variant` (the `export_schematic_pdf`
//! operand): Base, or one the project defines; left out, the project's active
//! variant, as the Export dialog opens.

use signex_types::project::{BASE_VARIANT, ProjectData, is_base_variant};

/// The variant `asked` names for `data`: [`BASE_VARIANT`] or a defined name.
/// Otherwise the reason, naming the known variants.
pub(crate) fn resolve_variant(data: &ProjectData, asked: Option<&str>) -> Result<String, String> {
    let Some(name) = asked.map(str::trim) else {
        return Ok(data.active_variant_name().to_string());
    };
    if is_base_variant(name) {
        return Ok(BASE_VARIANT.to_string());
    }
    if data.variant_definitions.iter().any(|known| known == name) {
        return Ok(name.to_string());
    }
    let mut known = vec![BASE_VARIANT.to_string()];
    known.extend(data.variant_definitions.iter().cloned());
    Err(format!(
        "`--variant` is `{name}`; the project's variants are: {}",
        known.join(", ")
    ))
}

/// `variant` as the BOM options take it: `None` is Base.
pub(crate) fn named_variant(variant: &str) -> Option<String> {
    (!is_base_variant(variant)).then(|| variant.to_string())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;
    use signex_types::project::{ProjectData, parse_project_bytes};

    use super::{named_variant, resolve_variant};

    /// A project file that defines `defined` and has `active` selected,
    /// parsed as the loader parses it.
    fn project(defined: &[&str], active: Option<&str>) -> ProjectData {
        let file = json!({
            "format": "snxprj/1.1",
            "name": "p",
            "dir": "",
            "schematic_root": "root.snxsch",
            "pcb_file": null,
            "sheets": [{ "name": "root", "filename": "root.snxsch" }],
            "variant_definitions": defined,
            "active_variant": active,
        });
        let bytes = serde_json::to_vec(&file).expect("a fixture project encodes");
        parse_project_bytes(Path::new("/p/p.snxprj"), &bytes, |_| false)
            .expect("a fixture project parses")
    }

    #[test]
    fn left_out_it_is_the_projects_active_variant_or_base() {
        let none = project(&["Lite"], None);
        assert_eq!(resolve_variant(&none, None), Ok("Base".to_string()));
        let active = project(&["Lite"], Some("Lite"));
        assert_eq!(resolve_variant(&active, None), Ok("Lite".to_string()));
    }

    #[test]
    fn base_and_a_defined_name_are_taken() {
        let data = project(&["Lite"], Some("Lite"));
        assert_eq!(
            resolve_variant(&data, Some(" base ")),
            Ok("Base".to_string())
        );
        assert_eq!(resolve_variant(&data, Some("Lite")), Ok("Lite".to_string()));
    }

    #[test]
    fn an_unknown_name_is_refused_with_the_known_ones() {
        let reason = resolve_variant(&project(&["Lite", "Pro"], None), Some("Max"))
            .expect_err("Max is not defined");
        assert!(reason.contains("`Max`"), "{reason}");
        assert!(reason.ends_with("Base, Lite, Pro"), "{reason}");
    }

    #[test]
    fn base_reads_as_no_variant_for_the_bom() {
        assert_eq!(named_variant("Base"), None);
        assert_eq!(named_variant("Lite"), Some("Lite".to_string()));
    }
}
