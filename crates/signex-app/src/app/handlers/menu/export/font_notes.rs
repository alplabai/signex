//! What a schematic PDF or PNG export says of the project's fonts (#4410):
//! the File ▸ Export PDF dialog and an Export Job's outputs take it from
//! here, so both say the same.

use std::path::Path;
use std::sync::Arc;

use signex_i18n::RenderTranslatable as _;
use signex_i18n::{Translatable, ids};
use signex_output::UndrawnFont;
use signex_types::schematic::SchematicSheet;

use crate::app::state::DocumentState;
use crate::fonts::project_fonts::ProjectFamilies;

/// What an export needs to word its font warnings, gathered in `update`
/// and carried to the worker that lays the pages out.
#[derive(Debug, Clone)]
pub(crate) struct ExportFontNotes {
    /// How the project's fonts spell their families.
    families: Arc<ProjectFamilies>,
    /// The project's font read had not landed while a text is in one of
    /// its file-backed families ([`DocumentState::export_fonts_unread`]).
    unread: bool,
}

impl ExportFontNotes {
    /// The notes of an export of the scope of the open sheet `source`, of
    /// the sheets `exported`.
    pub(crate) fn of<'a>(
        state: &DocumentState,
        source: &Path,
        exported: impl IntoIterator<Item = &'a SchematicSheet>,
    ) -> Self {
        Self {
            families: crate::fonts::project_fonts::current(),
            unread: state.export_fonts_unread(source, exported),
        }
    }

    /// The warnings of an export that reported `undrawn`
    /// (`PdfOutput::undrawn_fonts`): one line when the project's fonts
    /// were not read yet, then one per family and reason. The caller puts
    /// what made the file in front: "PDF export: " in the dialog, the
    /// output's name in an Export Job.
    pub(crate) fn warnings<'a>(
        &'a self,
        undrawn: &'a [(String, UndrawnFont)],
    ) -> impl Iterator<Item = String> + 'a {
        let unread = (self.unread)
            .then(|| Translatable::new(ids::PROJECT_FONTS_EXPORT_NOT_READ).render_en_us());
        unread
            .into_iter()
            .chain(undrawn_fonts_warnings(undrawn, &self.families))
    }
}

/// One warning per family and reason the export reported (#4410): its
/// texts printed in the bundled default font, or not bold. It travels with
/// the write outcome like `uncovered_chars_warning`. A family is named as
/// the project's fonts spell it (`project`), the export's own key being
/// lower case.
pub(crate) fn undrawn_fonts_warnings<'a>(
    undrawn: &'a [(String, UndrawnFont)],
    project: &'a ProjectFamilies,
) -> impl Iterator<Item = String> + 'a {
    undrawn.iter().map(|(family, why)| {
        let shown = project.canonical(family).unwrap_or(family);
        let line = match *why {
            UndrawnFont::VariableWeight { weight, default } => {
                Translatable::new(ids::PROJECT_FONTS_EXPORT_VARIABLE_WEIGHT)
                    .arg("weight", u32::from(weight))
                    .arg("default", u32::from(default))
            }
            UndrawnFont::NoBoldFace { weight } => {
                Translatable::new(ids::PROJECT_FONTS_EXPORT_NO_BOLD)
                    .arg("weight", u32::from(weight))
            }
            UndrawnFont::NotTrueType => Translatable::new(ids::PROJECT_FONTS_EXPORT_NOT_TRUETYPE),
            UndrawnFont::Unreadable => Translatable::new(ids::PROJECT_FONTS_EXPORT_UNREADABLE),
            UndrawnFont::Damaged => Translatable::new(ids::PROJECT_FONTS_EXPORT_DAMAGED),
            UndrawnFont::NotEmbeddable => {
                Translatable::new(ids::PROJECT_FONTS_EXPORT_NOT_EMBEDDABLE)
            }
            UndrawnFont::NoSubsetting => Translatable::new(ids::PROJECT_FONTS_EXPORT_NO_SUBSETTING),
            UndrawnFont::BitmapOnly => Translatable::new(ids::PROJECT_FONTS_EXPORT_BITMAP_ONLY),
            UndrawnFont::TooManyFaces => Translatable::new(ids::PROJECT_FONTS_EXPORT_TOO_MANY)
                .arg("max", signex_output::MAX_EXPORT_FACES),
            UndrawnFont::TooMuchFontData => Translatable::new(ids::PROJECT_FONTS_EXPORT_TOO_LARGE)
                .arg(
                    "megabytes",
                    signex_output::MAX_EXPORT_FONT_BYTES / (1024 * 1024),
                ),
        };
        line.arg("family", shown.to_string()).render_en_us()
    })
}
