//! The Project tab's Fonts edits (#1178, mockup row 205): list a font file
//! that was copied into `assets/fonts/`, drop a family, set a family's
//! license. Each is one step on the project's General history; the checks
//! that refuse one live in `signex-types`. Copying the file is the app's IO;
//! this only changes the list.

use signex_types::project::{FontEmbedding, FontFace, ProjectData, ProjectFontProblem};

/// One edit of the project's font list. A family is named without case.
#[derive(Debug, Clone, PartialEq)]
pub enum ProjectFontCommand {
    /// List the file at `path` (already in the font folder) under each
    /// family of `faces`.
    AddFile {
        path: String,
        faces: Vec<FontFace>,
        embedding: FontEmbedding,
    },
    /// List several files, each as `AddFile` does, as one step and all or
    /// nothing (#3401 Q12, Add <family> to project): one refused file lists
    /// none of them.
    AddFiles {
        files: Vec<(String, Vec<FontFace>, FontEmbedding)>,
    },
    Remove {
        family: String,
    },
    /// The license as typed; blank clears it.
    SetLicense {
        family: String,
        license: String,
    },
    /// The family new board text is placed in (#3379); `None` clears it.
    /// Any family, not only a project font, as the schematic default.
    SetBoardTextFont {
        family: Option<String>,
    },
}

impl ProjectFontCommand {
    /// Apply to `data`. A refused edit changes nothing.
    pub fn apply(&self, data: &mut ProjectData) -> Result<(), ProjectFontProblem> {
        match self {
            Self::AddFile {
                path,
                faces,
                embedding,
            } => data
                .add_project_font_file(path, faces, *embedding)
                .map(|_| ()),
            Self::AddFiles { files } => {
                let mut next = data.clone();
                for (path, faces, embedding) in files {
                    next.add_project_font_file(path, faces, *embedding)?;
                }
                *data = next;
                Ok(())
            }
            Self::Remove { family } => data.remove_project_font(family),
            Self::SetLicense { family, license } => data.set_project_font_license(family, license),
            Self::SetBoardTextFont { family } => data.set_board_text_font(family.as_deref()),
        }
    }
}
