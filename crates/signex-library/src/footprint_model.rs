//! The 3D model of a library footprint, read without a window: what the
//! board 3D view draws and a DRC run measures. UI-free; the read
//! (`read_footprint_models`, feature `local-git`) is blocking IO, so a
//! worker's job, never the update thread's. The models' types and what DRC
//! measures of them ([`body_models`]) need no feature: a host that reads through a
//! port (`signex-batch`, #3663) builds the bodies with the same code as the
//! app.

#[cfg(feature = "local-git")]
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[cfg(feature = "local-git")]
use signex_3d_model_importer::model_text;
use signex_3d_model_importer::placement::point_on_footprint;
#[cfg(feature = "local-git")]
use signex_3d_model_importer::read::MAX_READ_BYTES;
#[cfg(feature = "local-git")]
use signex_3d_model_importer::vrml::VrmlMesh;
#[cfg(feature = "local-git")]
use signex_3d_model_importer::{step, vrml};
use signex_drc::{BodyModel, BodyModels};
use signex_i18n_ids::{Translatable, ids};
use signex_types::part::FootprintSourceRef;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

#[cfg(feature = "local-git")]
use crate::adapter::LibraryAdapter;
#[cfg(feature = "local-git")]
use crate::adapters::local_git::LocalGitAdapter;

/// One mesh of a model: positions in the model's own frame (mm, z up),
/// triangles into them, one colour.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelMesh {
    pub positions: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub color: [f32; 4],
}

/// A model file attached to a footprint, read, and where it sits on the
/// footprint.
#[derive(Clone, Debug, PartialEq)]
pub struct AttachedModel {
    pub meshes: Vec<ModelMesh>,
    /// Offset from the footprint origin, mm, in the model's frame.
    pub offset_mm: [f64; 3],
    /// Turns about the model's x, then y, then z axis, degrees.
    pub rotation_deg: [f64; 3],
}

impl AttachedModel {
    /// A point `p` of a mesh in the footprint's frame (mm, y down the
    /// board, z up from the face the part stands on).
    pub fn point_on_footprint(&self, p: [f32; 3]) -> [f64; 3] {
        point_on_footprint(self.rotation_deg, self.offset_mm, p)
    }
}

/// A plain body: an outline in the footprint's frame extruded upward from
/// the board face.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyExtrusion {
    /// The 3D Body outline; `None` takes the footprint's body box.
    pub outline: Option<Vec<[f64; 2]>>,
    pub height_mm: f64,
    /// How far above the face the body starts.
    pub offset_z_mm: f64,
    /// The top face's colour and the walls' colour.
    pub colors: Option<([f32; 4], [f32; 4])>,
}

/// What a footprint looks like in 3D.
#[derive(Clone, Debug, PartialEq)]
pub enum FootprintModel {
    Model(AttachedModel),
    Body(BodyExtrusion),
}

/// A library folder a read may open: the `.snxlib` file, and its library id
/// when the caller knows it (a session's open library); without it the
/// library is opened to find out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryRoot {
    pub id: Option<Uuid>,
    pub file: PathBuf,
}

impl LibraryRoot {
    /// A library whose id is known.
    pub fn known(id: Uuid, file: PathBuf) -> Self {
        Self { id: Some(id), file }
    }

    /// A library named by its `.snxlib` file alone.
    pub fn at(file: PathBuf) -> Self {
        Self { id: None, file }
    }
}

/// A host's say on which files a read may open: `(library file, file)` is
/// true when the footprint or model `file` of the library at `library file`
/// may be read. The reader resolves no paths itself, so a confined host (an
/// agent, #1924) resolves links in it.
pub type MayRead<'a> = dyn Fn(&Path, &Path) -> bool + 'a;

/// The models read, and a `(source, why)` per model that could not be.
#[derive(Debug, Default)]
pub struct ModelsRead {
    pub models: Vec<(FootprintSourceRef, FootprintModel)>,
    pub failures: Vec<(String, String)>,
}

/// The library footprints `board`'s parts came from, each once, in board
/// order: the models a DRC run that measures bodies reads. The app (from its
/// open libraries) and `signex-batch` (from the project's declared ones,
/// through its port) both read these and build with [`body_models`] (#3663).
pub fn board_model_sources(board: &PcbBoard) -> Vec<FootprintSourceRef> {
    let mut seen = HashSet::new();
    board
        .footprints
        .iter()
        .filter_map(|f| f.library_ref.clone())
        .filter(|source| seen.insert(source.clone()))
        .collect()
}

/// What DRC measures of the models `read`: a body per model read, and a
/// note per model that could not be ([`unread_model_note`]), whose part is
/// then measured by its stored height. The app and `signex-batch` both
/// build their bodies here (#3663).
pub fn body_models(read: &ModelsRead) -> (BodyModels, Vec<Translatable>) {
    let models = read
        .models
        .iter()
        .map(|(source, model)| (source.clone(), body_model(model)))
        .collect();
    let unread = read
        .failures
        .iter()
        .map(|(source, why)| unread_model_note(source, why))
        .collect();
    (models, unread)
}

/// The note a DRC run gives for the model of `source` it could not read
/// (`why`): that part's stored height is used instead. A catalog message
/// (`drc-model-unread`) with its arguments; the app and `signex-batch` each
/// render it in en-US with `render_en_us`, so the text is the same bytes on
/// both sides and has no bidi isolation marks.
pub fn unread_model_note(source: &str, why: &str) -> Translatable {
    Translatable::new(ids::DRC_MODEL_UNREAD)
        .arg("source", source)
        .arg("why", why)
}

/// A model as the 3D view reads it, as DRC measures it.
pub fn body_model(model: &FootprintModel) -> BodyModel {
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

/// Read the model of each of `sources` from `roots`, each library opened
/// once. With `may_read`, a footprint or model file it refuses is not read
/// and its part is a failure. Blocking IO.
#[cfg(feature = "local-git")]
pub fn read_footprint_models(
    sources: &[FootprintSourceRef],
    roots: &[LibraryRoot],
    may_read: Option<&MayRead>,
) -> ModelsRead {
    let mut libraries: HashMap<Uuid, Result<(LocalGitAdapter, LibraryRoot), String>> =
        HashMap::new();
    let mut read = ModelsRead::default();
    for source in sources {
        let library = libraries
            .entry(source.library)
            .or_insert_with(|| open_library(source.library, roots));
        let model = match &*library {
            Ok((adapter, root)) => read_model(source, adapter, root, may_read),
            Err(why) => Err(why.clone()),
        };
        match model {
            Ok(model) => read.models.push((source.clone(), model)),
            Err(why) => read.failures.push((source.to_string(), why)),
        }
    }
    read
}

/// The library `library` of `roots`, opened to read as a local library.
#[cfg(feature = "local-git")]
fn open_library(
    library: Uuid,
    roots: &[LibraryRoot],
) -> Result<(LocalGitAdapter, LibraryRoot), String> {
    let open = |root: &LibraryRoot| {
        LocalGitAdapter::open_to_read(&root.file)
            .map_err(|e| format!("could not open {}: {e}", root.file.display()))
    };
    if let Some(root) = roots.iter().find(|r| r.id == Some(library)) {
        return Ok((open(root)?, root.clone()));
    }
    for root in roots.iter().filter(|r| r.id.is_none()) {
        // A folder that does not open is not this library; another may be.
        if let Ok(adapter) = open(root)
            && adapter.manifest().library.library_id == library
        {
            return Ok((adapter, root.clone()));
        }
    }
    Err(format!("its library {library} is not open"))
}

/// The model of the library footprint `source` from its library `adapter`
/// at `file`: its attached model, placed by the attachment's offset and
/// turn; else its 3D Body. The model is the one its footprint file embeds
/// (#3107), else `step/<hash>.step` beside the library, where libraries
/// written before #3107 keep it.
#[cfg(feature = "local-git")]
fn read_model(
    source: &FootprintSourceRef,
    adapter: &LocalGitAdapter,
    root: &LibraryRoot,
    may_read: Option<&MayRead>,
) -> Result<FootprintModel, String> {
    let file = root.file.as_path();
    let allowed = |path: &Path| match may_read {
        Some(may_read) if !may_read(file, path) => Err(format!(
            "{} is outside its library's folder or cannot be resolved; it is not read",
            path.display()
        )),
        _ => Ok(()),
    };
    allowed(&adapter.footprint_file_path(source.footprint))?;
    let envelope = adapter
        .read_footprint_file(source.footprint)
        .map_err(|e| e.to_string())?;
    let footprint = envelope
        .footprints
        .first()
        .ok_or_else(|| "its footprint file holds no footprint".to_string())?;
    if let Some(attachment) = footprint.step_attachment.as_ref() {
        let meshes = match embedded_model_meshes(&envelope, footprint)? {
            Some(meshes) => meshes,
            None => {
                let path = legacy_model_path(&attachment.content_hash, file)?;
                allowed(&path)?;
                model_file_meshes(&path, &attachment.filename)?
            }
        };
        return Ok(FootprintModel::Model(AttachedModel {
            meshes,
            offset_mm: attachment.offset_xyz,
            rotation_deg: attachment.rotation_xyz,
        }));
    }
    let body = &footprint.body_3d;
    Ok(FootprintModel::Body(BodyExtrusion {
        outline: body.outline.as_ref().map(|outline| outline.points.clone()),
        height_mm: f64::from(body.height_mm),
        offset_z_mm: f64::from(body.offset_z_mm),
        colors: Some((body.top_color, body.side_color)),
    }))
}

/// `step/<hash>.step` beside the library file `file`. The hash names a
/// file; only a hex digest may, so a hostile footprint file cannot point the
/// read elsewhere.
#[cfg(feature = "local-git")]
fn legacy_model_path(hash: &str, file: &Path) -> Result<PathBuf, String> {
    if hash.is_empty() || hash.len() > 128 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("its model name {hash} is not a hex digest"));
    }
    let dir = file
        .parent()
        .ok_or_else(|| format!("{} has no folder", file.display()))?;
    Ok(dir.join("step").join(format!("{hash}.step")))
}

/// Why a model that read without error is still a failure: it gave no
/// triangles (a VRML of only primitives, `Inline` or `PROTO` instances).
pub const NO_GEOMETRY: &str = "its model holds no geometry this reader supports";

/// The meshes of the model `footprint` attaches, from the copy `file`
/// embeds (#3107): VRML or STEP by its header, else by the attached name,
/// under the importer's size cap; none is a failure ([`NO_GEOMETRY`]).
/// `Ok(None)` when it attaches none or `file` does not embed it.
#[cfg(feature = "local-git")]
pub fn embedded_model_meshes(
    file: &crate::FootprintFile,
    footprint: &crate::Footprint,
) -> Result<Option<Vec<ModelMesh>>, String> {
    let Some(attachment) = footprint.step_attachment.as_ref() else {
        return Ok(None);
    };
    let Some(bytes) = file.step_model(footprint).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    model_meshes(&bytes, &attachment.filename, MAX_READ_BYTES).map(Some)
}

/// The meshes of the model at `path`, in mm: a STEP model in the length unit
/// its file declares (mm without one), VRML numbers taken as mm. `name` is
/// the file's name as the user attached it: a `.wrl` or `.vrml` name reads
/// VRML, any other STEP, since the library stores every attachment under
/// its content hash.
#[cfg(feature = "local-git")]
fn model_file_meshes(path: &Path, name: &str) -> Result<Vec<ModelMesh>, String> {
    let extension = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let meshes = match extension.as_str() {
        "wrl" | "vrml" => vrml::load(path).map(|(meshes, _warnings)| meshes),
        _ => step::load(path).map(|result| result.meshes),
    }
    .map_err(|e| e.to_string())?;
    Ok(meshes.into_iter().filter_map(model_mesh).collect())
}

/// The meshes of a model's `bytes` attached as `name`, in mm as
/// [`model_file_meshes`] gives them; over `max` bytes it is refused
/// ([`model_text`]).
#[cfg(feature = "local-git")]
fn model_meshes(bytes: &[u8], name: &str, max: u64) -> Result<Vec<ModelMesh>, String> {
    let name = Path::new(name);
    let meshes = model_text::meshes_by_name(bytes, name, name, max).map_err(|e| e.to_string())?;
    model_meshes_of(meshes)
}

/// The meshes an embedded model reads as. No triangles at all is a failure
/// ([`NO_GEOMETRY`]), so the part is reported and DRC falls back to its
/// stored height rather than measuring nothing.
#[cfg(feature = "local-git")]
fn model_meshes_of(meshes: Vec<VrmlMesh>) -> Result<Vec<ModelMesh>, String> {
    let meshes: Vec<ModelMesh> = meshes.into_iter().filter_map(model_mesh).collect();
    if meshes.is_empty() {
        return Err(NO_GEOMETRY.to_string());
    }
    Ok(meshes)
}

#[cfg(feature = "local-git")]
fn model_mesh(mesh: VrmlMesh) -> Option<ModelMesh> {
    let positions: Vec<[f32; 3]> = mesh
        .positions
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    let triangles: Vec<[u32; 3]> = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| [t[0], t[1], t[2]])
        .collect();
    (!triangles.is_empty()).then_some(ModelMesh {
        positions,
        triangles,
        color: mesh.color,
    })
}

#[cfg(all(test, feature = "local-git"))]
#[path = "footprint_model_tests.rs"]
mod tests;
