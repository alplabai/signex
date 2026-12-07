//! The title-block metadata an export prints, the printed variant, and the
//! channel naming its parts are named through.

use std::collections::HashMap;

use signex_net::{ChannelDesignators, ProjectGraph};
use signex_types::project::{ChannelNaming, ProjectData};

use crate::ProjectMetadata;

/// Title-block metadata for the export: the project's parameters with the
/// active sheet's own `title_block` laid over them, plus the project's active
/// variant and name. The canvas title block resolves with the same values
/// (#1079); `ProjectMetadata::project_parameters` lets every other exported
/// page start from the project's values (#1080).
pub fn export_metadata(
    project: Option<&ProjectData>,
    title_block: &HashMap<String, String>,
) -> ProjectMetadata {
    let mut base = ProjectMetadata::default();
    let active_variant = project
        .and_then(|p| p.active_variant.clone())
        .unwrap_or_else(|| "Base".to_string());
    if !active_variant.eq_ignore_ascii_case("Base") {
        base.custom_fields
            .insert("active_variant".to_string(), active_variant);
    }
    base.project_parameters = Some(project.map(|p| p.parameters.clone()).unwrap_or_default());
    if let Some(project) = project {
        base.custom_fields
            .insert("project_name".to_string(), project.name.clone());
        base.variant_settings = project.variant_settings.clone();
    }
    base.for_sheet(title_block)
}

/// Print the dialog's variant, never the project's active one (#2430):
/// title-block substitution reads `active_variant` from `metadata` and
/// `${VARIANT}` from `variant`. Base (or no variant) prints no variant
/// name: an empty `${VARIANT}` and no sheet-bookmark tag (Caner,
/// 2026-11-20). Shared by the Print Preview and the PDF export so the two
/// show the same variant.
pub fn apply_printed_variant(metadata: &mut ProjectMetadata, variant: &mut Option<String>) {
    let named = variant
        .take()
        .filter(|v| !v.trim().is_empty() && !signex_types::project::is_base_variant(v));
    match &named {
        Some(named) => {
            metadata
                .custom_fields
                .insert("active_variant".to_string(), named.clone());
        }
        None => {
            metadata.custom_fields.remove("active_variant");
        }
    }
    *variant = named;
}

/// The saved channel naming to name `design`'s parts and nets through;
/// `None` when the design has a channel and the project's saved naming
/// cannot be read (`is_unreadable`), since an output named from the default
/// naming would not be the project's. A design with no repeated sheet names
/// nothing through it and is unaffected. See `docs/MULTI_CHANNEL.md`,
/// "Stitching".
pub fn naming_for_design<'a>(
    naming: &'a ChannelNaming,
    is_unreadable: bool,
    design: &ProjectGraph,
) -> Option<&'a ChannelNaming> {
    if is_unreadable && ChannelDesignators::of_project(design, naming).has_channels() {
        return None;
    }
    Some(naming)
}
