//! The 3D model of a library footprint, read without a window: what the
//! board 3D view draws and a DRC run measures. UI-free; blocking IO, so a
//! worker's job, never the update thread's.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_3d_model_importer::placement::point_on_footprint;
use signex_3d_model_importer::vrml::VrmlMesh;
use signex_3d_model_importer::{step, vrml};
use signex_types::part::FootprintSourceRef;
use uuid::Uuid;

use crate::adapter::LibraryAdapter;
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
/// library is opened to find out. With `allowed` set, no footprint or model
/// file of the library is read unless it resolves, links followed, to a place
/// inside that folder (a confined run, #1924).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryRoot {
    pub id: Option<Uuid>,
    pub file: PathBuf,
    /// The canonical folder every file read for this library must stay in.
    pub allowed: Option<PathBuf>,
}

impl LibraryRoot {
    /// A library whose id is known.
    pub fn known(id: Uuid, file: PathBuf) -> Self {
        Self {
            id: Some(id),
            file,
            allowed: None,
        }
    }

    /// A library named by its `.snxlib` file alone.
    pub fn at(file: PathBuf) -> Self {
        Self {
            id: None,
            file,
            allowed: None,
        }
    }

    /// This library, its files read only inside the canonical folder `folder`.
    pub fn confined_to(mut self, folder: PathBuf) -> Self {
        self.allowed = Some(folder);
        self
    }

    /// Why `path` may not be read for this library, or `Ok`: with a folder
    /// to stay in, it must resolve to a place inside it.
    fn may_read(&self, path: &Path) -> Result<(), String> {
        let Some(folder) = &self.allowed else {
            return Ok(());
        };
        match std::fs::canonicalize(path) {
            Ok(resolved) if resolved.starts_with(folder) => Ok(()),
            _ => Err(format!(
                "{} is outside {} or cannot be resolved; it is not read",
                path.display(),
                folder.display()
            )),
        }
    }
}

/// The models read, and a `(source, why)` per model that could not be.
#[derive(Debug, Default)]
pub struct ModelsRead {
    pub models: Vec<(FootprintSourceRef, FootprintModel)>,
    pub failures: Vec<(String, String)>,
}

/// Read the model of each of `sources` from `roots`, each library opened
/// once. Blocking IO.
pub fn read_footprint_models(sources: &[FootprintSourceRef], roots: &[LibraryRoot]) -> ModelsRead {
    let mut libraries: HashMap<Uuid, Result<(LocalGitAdapter, LibraryRoot), String>> =
        HashMap::new();
    let mut read = ModelsRead::default();
    for source in sources {
        let library = libraries
            .entry(source.library)
            .or_insert_with(|| open_library(source.library, roots));
        let model = match &*library {
            Ok((adapter, root)) => read_model(source, adapter, root),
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
fn open_library(
    library: Uuid,
    roots: &[LibraryRoot],
) -> Result<(LocalGitAdapter, LibraryRoot), String> {
    let open = |root: &LibraryRoot| {
        root.may_read(&root.file)?;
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
fn read_model(
    source: &FootprintSourceRef,
    adapter: &LocalGitAdapter,
    root: &LibraryRoot,
) -> Result<FootprintModel, String> {
    let file = root.file.as_path();
    root.may_read(&adapter.footprint_file_path(source.footprint))?;
    let envelope = adapter
        .read_footprint_file(source.footprint)
        .map_err(|e| e.to_string())?;
    let footprint = envelope
        .footprints
        .first()
        .ok_or_else(|| "its footprint file holds no footprint".to_string())?;
    if let Some(attachment) = footprint.step_attachment.as_ref() {
        let meshes = match envelope.step_model(footprint).map_err(|e| e.to_string())? {
            Some(bytes) => step_meshes(&bytes)?,
            None => {
                let path = legacy_model_path(&attachment.content_hash, file)?;
                root.may_read(&path)?;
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
fn legacy_model_path(hash: &str, file: &Path) -> Result<PathBuf, String> {
    if hash.is_empty() || hash.len() > 128 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("its model name {hash} is not a hex digest"));
    }
    let dir = file
        .parent()
        .ok_or_else(|| format!("{} has no folder", file.display()))?;
    Ok(dir.join("step").join(format!("{hash}.step")))
}

/// The meshes of the model at `path`, in the file's own units (taken as mm).
/// `name` is the file's name as the user attached it: a `.wrl` or `.vrml`
/// name reads VRML, any other STEP, since the library stores every
/// attachment under its content hash.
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

/// The meshes of a STEP model held in memory: one a footprint file embeds
/// (#3107). Embedded models are STEP only.
fn step_meshes(bytes: &[u8]) -> Result<Vec<ModelMesh>, String> {
    let source = std::str::from_utf8(bytes).map_err(|e| format!("not STEP text: {e}"))?;
    let result = step::p21::parse_to_meshes(source).map_err(|e| e.to_string())?;
    Ok(result.meshes.into_iter().filter_map(model_mesh).collect())
}

fn model_mesh(mesh: VrmlMesh) -> Option<ModelMesh> {
    let positions: Vec<[f32; 3]> = mesh
        .positions
        .chunks_exact(3)
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    let triangles: Vec<[u32; 3]> = mesh
        .indices
        .chunks_exact(3)
        .map(|t| [t[0], t[1], t[2]])
        .collect();
    (!triangles.is_empty()).then_some(ModelMesh {
        positions,
        triangles,
        color: mesh.color,
    })
}

#[cfg(test)]
#[path = "footprint_model_tests.rs"]
mod tests;
