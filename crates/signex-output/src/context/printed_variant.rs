//! Which assembly variant an export prints: the rule the Export PDF dialog,
//! its command operand and `signex-batch --variant` all read.

use signex_types::project::{BASE_VARIANT, ProjectData, is_base_variant};

/// A variant name the project does not define.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownVariant {
    /// The name asked for, trimmed.
    pub asked: String,
    /// Base first, then the project's variants in definition order.
    pub known: Vec<String>,
}

/// The variant `asked` names for `project`: [`BASE_VARIANT`] or one the
/// project defines. Left out, the project's active variant (Base without a
/// project), as the Export dialog opens.
pub fn printed_variant_name(
    project: Option<&ProjectData>,
    asked: Option<&str>,
) -> Result<String, UnknownVariant> {
    let Some(name) = asked.map(str::trim) else {
        return Ok(project
            .map_or(BASE_VARIANT, ProjectData::active_variant_name)
            .to_string());
    };
    if is_base_variant(name) {
        return Ok(BASE_VARIANT.to_string());
    }
    let defined = project.map_or(&[][..], |project| &project.variant_definitions[..]);
    if defined.iter().any(|known| known == name) {
        return Ok(name.to_string());
    }
    let mut known = vec![BASE_VARIANT.to_string()];
    known.extend(defined.iter().cloned());
    Err(UnknownVariant {
        asked: name.to_string(),
        known,
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;
    use signex_types::project::{ProjectData, parse_project_bytes};

    use super::{UnknownVariant, printed_variant_name};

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
        assert_eq!(printed_variant_name(Some(&none), None), Ok("Base".into()));
        let active = project(&["Lite"], Some("Lite"));
        assert_eq!(printed_variant_name(Some(&active), None), Ok("Lite".into()));
        assert_eq!(printed_variant_name(None, None), Ok("Base".into()));
    }

    #[test]
    fn base_and_a_defined_name_are_taken() {
        let data = project(&["Lite"], Some("Lite"));
        assert_eq!(
            printed_variant_name(Some(&data), Some(" base ")),
            Ok("Base".into())
        );
        assert_eq!(
            printed_variant_name(Some(&data), Some("Lite")),
            Ok("Lite".into())
        );
    }

    #[test]
    fn an_unknown_name_is_refused_with_the_known_ones() {
        let data = project(&["Lite", "Pro"], None);
        assert_eq!(
            printed_variant_name(Some(&data), Some(" Max ")),
            Err(UnknownVariant {
                asked: "Max".into(),
                known: vec!["Base".into(), "Lite".into(), "Pro".into()],
            })
        );
    }

    #[test]
    fn without_a_project_only_base_is_known() {
        assert_eq!(
            printed_variant_name(None, Some("Lite")),
            Err(UnknownVariant {
                asked: "Lite".into(),
                known: vec!["Base".into()],
            })
        );
    }
}
