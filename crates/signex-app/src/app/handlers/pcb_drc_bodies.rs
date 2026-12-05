//! The parts' 3D bodies a DRC run and `query_part_heights` measure (#2939):
//! the library models of the footprints a board's parts came from, read
//! with `signex_library::footprint_model` (blocking IO, so only in a worker,
//! and no 3D view) and turned into `signex_drc` body models. The libraries
//! a read opens are an input of the run (`LibraryRoot`s): the
//! `libraries` operand when the command gives one, else the session's open
//! libraries. Which are chosen is decided here, on the update thread; the
//! worker reads only what it is handed.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_drc::{BodyModel, BodyModels};
use signex_i18n::{Translatable, ids};
use signex_library::footprint_model::{
    FootprintModel, LibraryRoot, ModelsRead, read_footprint_models,
};
use signex_types::part::FootprintSourceRef;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::{CommandArgs, OperandValue};
use crate::app::document_ids::{readable_file, resolves_inside};

impl Signex {
    /// The open libraries by id and root, for a worker that reads models.
    pub(crate) fn open_library_roots(&self) -> Vec<(Uuid, PathBuf)> {
        self.library
            .open_libraries
            .iter()
            .map(|l| (l.library_id, l.root.clone()))
            .collect()
    }

    /// The libraries a DRC read of the command `args` opens: the ones its
    /// `libraries` operand names, else the session's open libraries. A
    /// confined run (an agent or a headless one, `read_confinement`) may
    /// name only files inside `project_dir` (the board's folder when it is
    /// in no project) or open libraries, links followed; any other is
    /// refused, naming it, and said in Messages, before anything is read
    /// (#3032). Only a person in the GUI is unconfined.
    pub(crate) fn drc_library_roots(
        &self,
        args: &CommandArgs,
        project_dir: Option<&Path>,
        board: &Path,
    ) -> Result<DrcLibraries, Translatable> {
        let dir = project_dir.or_else(|| board.parent());
        let confine = dir.and_then(|dir| self.read_confinement(dir));
        let Some(roots) = libraries_operand(args) else {
            // On the agent channel only the document's project's libraries
            // are read (#3571); a person or a headless run reads all open.
            let session = DrcLibraries::open(
                self.scoped_open_library_roots(args)
                    .into_iter()
                    .map(|(id, file)| LibraryRoot::known(id, file))
                    .collect(),
            );
            let Some(_) = confine else {
                return Ok(session);
            };
            // An open library's files stay in its own folder; one whose
            // file no longer resolves is not read at all (fail closed).
            let mut confined = DrcLibraries::confined();
            for root in session.roots.into_iter().filter_map(confined_open) {
                confined.push(root.0, root.1);
            }
            return Ok(confined);
        };
        let Some(confine) = confine else {
            return Ok(DrcLibraries::open(roots));
        };
        // Resolved once, here: the worker opens exactly the file checked.
        let open: Vec<PathBuf> = self
            .scoped_open_library_roots(args)
            .iter()
            .filter_map(|(_, file)| std::fs::canonicalize(file).ok())
            .collect();
        let project = std::fs::canonicalize(&confine).ok();
        let mut confined = DrcLibraries::confined();
        for root in roots {
            let resolved = std::fs::canonicalize(&root.file)
                .ok()
                .filter(|file| readable_file(file).is_ok());
            let allowed = resolved.as_ref().and_then(|file| {
                if open.contains(file) {
                    file.parent().map(Path::to_path_buf)
                } else if resolves_inside(&confine, file).is_ok() {
                    project.clone()
                } else {
                    None
                }
            });
            let (Some(file), Some(allowed)) = (resolved, allowed) else {
                let path = root.file.display().to_string();
                crate::diagnostics::log_warning(format!(
                    "DRC: `libraries` refused, outside the project: {path}"
                ));
                return Err(Translatable::new(ids::DRC_LIBRARY_OUTSIDE).arg("path", path));
            };
            confined.push(LibraryRoot::at(file), allowed);
        }
        Ok(confined)
    }

    /// The open libraries whose id is in `ids`, as roots to read (#3571).
    pub(crate) fn session_library_roots_of(
        &self,
        ids: &std::collections::HashSet<Uuid>,
    ) -> DrcLibraries {
        DrcLibraries::open(
            self.open_library_roots()
                .into_iter()
                .filter(|(id, _)| ids.contains(id))
                .map(|(id, file)| LibraryRoot::known(id, file))
                .collect(),
        )
    }

    /// The session's open libraries, the roots a run from the GUI reads.
    pub(crate) fn session_library_roots(&self) -> DrcLibraries {
        DrcLibraries::open(
            self.open_library_roots()
                .into_iter()
                .map(|(id, file)| LibraryRoot::known(id, file))
                .collect(),
        )
    }
}

/// The libraries a DRC run reads the parts' 3D bodies from, handed to its
/// worker. A confined run (#1924) also holds, per library file, the canonical
/// folder every footprint or model file read for it must resolve into.
#[derive(Debug, Clone, Default)]
pub(crate) struct DrcLibraries {
    roots: Vec<LibraryRoot>,
    /// `Some` for a confined run: library file -> its allowed folder.
    folders: Option<HashMap<PathBuf, PathBuf>>,
}

impl DrcLibraries {
    /// Libraries read with no limit on the files under them: a person in the GUI.
    pub(crate) fn open(roots: Vec<LibraryRoot>) -> Self {
        Self {
            roots,
            folders: None,
        }
    }

    /// No library yet, the files of each added to stay in a folder.
    fn confined() -> Self {
        Self {
            roots: Vec::new(),
            folders: Some(HashMap::new()),
        }
    }

    fn push(&mut self, root: LibraryRoot, folder: PathBuf) {
        if let Some(folders) = &mut self.folders {
            folders.insert(root.file.clone(), folder);
        }
        self.roots.push(root);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// How many libraries the run reads (tests count the roots kept).
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.roots.len()
    }

    /// The model of each of `sources`; in a confined run a file that does
    /// not resolve into its library's folder is not read. Blocking IO.
    pub(crate) fn read(&self, sources: &[FootprintSourceRef]) -> ModelsRead {
        match &self.folders {
            None => read_footprint_models(sources, &self.roots, None),
            Some(folders) => {
                let may_read = |library: &Path, file: &Path| {
                    folders
                        .get(library)
                        .is_some_and(|folder| resolves_inside(folder, file).is_ok())
                };
                read_footprint_models(sources, &self.roots, Some(&may_read))
            }
        }
    }
}

/// `root`, an open library, and the canonical folder its files stay in.
/// `None` when its file or folder does not resolve: a confined run then
/// reads nothing of it, never an unconfined root.
fn confined_open(root: LibraryRoot) -> Option<(LibraryRoot, PathBuf)> {
    let file = std::fs::canonicalize(&root.file).ok()?;
    let folder = file.parent()?.to_path_buf();
    Some((LibraryRoot { file, ..root }, folder))
}

/// The libraries the `libraries` operand names: `.snxlib` files, separated
/// as a PATH list is on this host (`;` on Windows, `:` elsewhere). `None`
/// when the operand is not given.
fn libraries_operand(args: &CommandArgs) -> Option<Vec<LibraryRoot>> {
    let Some(OperandValue::Text(list)) = args.operand("libraries") else {
        return None;
    };
    Some(
        std::env::split_paths(list)
            .filter(|path| !path.as_os_str().is_empty())
            .map(LibraryRoot::at)
            .collect(),
    )
}

/// The models of `board`'s parts from `libraries`, and a line per model
/// that could not be read (that part's stored height is used). Nothing is
/// read when no library is given. Blocking IO.
pub(crate) fn body_models(board: &PcbBoard, libraries: &DrcLibraries) -> (BodyModels, Vec<String>) {
    if libraries.is_empty() {
        return (BodyModels::new(), Vec::new());
    }
    let mut seen = HashSet::new();
    let sources: Vec<FootprintSourceRef> = board
        .footprints
        .iter()
        .filter_map(|f| f.library_ref.clone())
        .filter(|source| seen.insert(source.clone()))
        .collect();
    let read = libraries.read(&sources);
    let models = read
        .models
        .iter()
        .map(|(source, model)| (source.clone(), body_model(model)))
        .collect();
    let unread = read
        .failures
        .iter()
        .map(|(source, why)| {
            format!(
                "DRC: the 3D model of {source} could not be read ({why}); its stored height is used"
            )
        })
        .collect();
    (models, unread)
}

/// A model as the 3D view reads it, as DRC measures it.
fn body_model(model: &FootprintModel) -> BodyModel {
    match model {
        FootprintModel::Model(attached) => BodyModel::Points(
            attached
                .meshes
                .iter()
                .flat_map(|mesh| mesh.positions.iter())
                .map(|&p| attached.point_on_footprint(p))
                .collect(),
        ),
        FootprintModel::Body(body) => BodyModel::Extrusion {
            outline: body.outline.clone(),
            offset_z_mm: body.offset_z_mm,
            height_mm: body.height_mm,
        },
    }
}

#[cfg(test)]
mod tests {
    use signex_library::footprint_model::{AttachedModel, BodyExtrusion, ModelMesh};

    use super::*;

    /// An attached model is measured where the 3D view draws it: its
    /// offset applied and its y turned to point down the board.
    #[test]
    fn a_model_is_measured_where_the_3d_view_draws_it() {
        let model = FootprintModel::Model(AttachedModel {
            meshes: vec![ModelMesh {
                positions: vec![[1.0, 2.0, 3.0]],
                triangles: Vec::new(),
                color: [1.0; 4],
            }],
            offset_mm: [0.5, 0.5, 1.0],
            rotation_deg: [0.0; 3],
        });
        assert_eq!(
            body_model(&model),
            BodyModel::Points(vec![[1.5, -2.5, 4.0]])
        );
        let body = FootprintModel::Body(BodyExtrusion {
            outline: None,
            height_mm: 2.0,
            offset_z_mm: 0.25,
            colors: None,
        });
        assert_eq!(
            body_model(&body),
            BodyModel::Extrusion {
                outline: None,
                offset_z_mm: 0.25,
                height_mm: 2.0,
            }
        );
    }
}
