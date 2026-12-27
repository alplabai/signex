pub mod cache;
pub mod error;
pub mod glb;
pub mod gltf;
pub mod model_text;
pub mod normalize;
pub mod placement;
pub mod read;
pub mod step;
pub mod vrml;

use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub use error::{ImportWarning, ModelImportError};

/// Supported source model formats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceFormat {
    Vrml,
    Step,
    Gltf,
    Glb,
}

/// Request parameters for a model import operation.
pub struct ModelImportRequest {
    /// Unique identifier for this model (used for diagnostics).
    pub model_id: String,
    /// Absolute path to the source model file.
    pub source_path: PathBuf,
    /// Directory for cached GLB outputs.
    pub cache_dir: PathBuf,
    /// Semver string for this converter build (affects cache key).
    pub converter_version: &'static str,
}

/// Result of a successful model import.
pub struct ModelImportResult {
    /// Path to the produced (or cached) GLB file.
    pub glb_path: PathBuf,
    /// `true` if the GLB was served from cache without re-converting.
    pub cache_hit: bool,
    /// Non-fatal warnings collected during import.
    pub warnings: Vec<ImportWarning>,
    /// Metadata about the imported model.
    pub metadata: ImportMetadata,
}

/// Metadata embedded in the GLB asset.extras and returned to the caller.
pub struct ImportMetadata {
    pub source_format: SourceFormat,
    pub source_path: PathBuf,
    pub source_mtime: SystemTime,
    pub converter_version: String,
    pub mesh_count: usize,
    pub primitive_count: usize,
    pub byte_len: usize,
}

/// Synchronous entry point: convert `request.source_path` → cached GLB.
///
/// On cache hit the existing GLB is returned without re-converting.
pub fn import_model(request: ModelImportRequest) -> Result<ModelImportResult, ModelImportError> {
    let source_path = &request.source_path;

    if !source_path.exists() {
        return Err(ModelImportError::SourceNotFound {
            path: source_path.clone(),
        });
    }

    let format = detect_format(source_path)?;

    let source_meta = source_path
        .metadata()
        .map_err(|e| ModelImportError::IoFailed {
            path: source_path.clone(),
            message: e.to_string(),
        })?;
    let source_mtime = source_meta
        .modified()
        .map_err(|e| ModelImportError::IoFailed {
            path: source_path.clone(),
            message: e.to_string(),
        })?;

    let dependency_stamp = match format {
        SourceFormat::Gltf => gltf::dependency_stamp(source_path),
        _ => String::new(),
    };
    let glb_path = cache::cache_path(
        &request.cache_dir,
        source_path,
        source_mtime,
        source_meta.len(),
        request.converter_version,
        &dependency_stamp,
    )?;

    // Cache hit: a valid GLB plus the warnings its conversion recorded. A GLB
    // with no readable warnings sidecar (written before #871, or damaged) is
    // a miss, so its warnings are produced again instead of lost.
    if cache::is_cache_valid(&glb_path)
        && let Some(warnings) = cache::read_warnings(&glb_path)
    {
        let byte_len = glb_path.metadata().map(|m| m.len() as usize).unwrap_or(0);
        cache::touch(&glb_path);
        return Ok(ModelImportResult {
            glb_path,
            cache_hit: true,
            warnings,
            metadata: ImportMetadata {
                source_format: format,
                source_path: source_path.clone(),
                source_mtime,
                converter_version: request.converter_version.to_owned(),
                mesh_count: 0, // not re-parsed on hit
                primitive_count: 0,
                byte_len,
            },
        });
    }

    // Cache miss: convert
    let (glb_bytes, warnings, mesh_count, primitive_count) = match format {
        SourceFormat::Vrml => {
            let (meshes, parse_warnings) = vrml::load(source_path)?;
            let mesh_count = meshes.len();
            let warnings = parse_warnings
                .into_iter()
                .map(|w| ImportWarning::GeometryAltered {
                    line: w.line,
                    reason: w.reason,
                })
                .collect();
            let (json, bin) = normalize::meshes_to_gltf(
                &meshes,
                "vrml",
                &source_path.to_string_lossy(),
                request.converter_version,
            );
            let glb = glb::writer::write_glb(&json, &bin)?;
            (glb, warnings, mesh_count, mesh_count)
        }
        SourceFormat::Step => {
            let result = step::load(source_path)?;
            let mesh_count = result.meshes.len();
            let mut warnings = Vec::new();
            for entity in result.unsupported_entities {
                warnings.push(ImportWarning::UnsupportedGeometry {
                    entity_type: entity,
                });
            }
            let (json, bin) = normalize::meshes_to_gltf(
                &result.meshes,
                "step",
                &source_path.to_string_lossy(),
                request.converter_version,
            );
            let glb = glb::writer::write_glb(&json, &bin)?;
            (glb, warnings, mesh_count, mesh_count)
        }
        SourceFormat::Gltf => {
            let wrapped = gltf::load(source_path, request.converter_version)?;
            let glb = glb::writer::write_glb(&wrapped.json_bytes, &wrapped.bin_bytes)?;
            (
                glb,
                wrapped.warnings,
                wrapped.mesh_count,
                wrapped.primitive_count,
            )
        }
        SourceFormat::Glb => {
            // GLB pass-through: copy as-is
            let bytes = read::read_capped(source_path, read::MAX_READ_BYTES).map_err(|e| {
                ModelImportError::IoFailed {
                    path: source_path.clone(),
                    message: e.to_string(),
                }
            })?;
            // A corrupt source would otherwise be cached and then always miss.
            if !cache::is_valid_glb(&bytes) {
                return Err(ModelImportError::GltfParseFailed {
                    path: source_path.clone(),
                    reason: "not a well-formed GLB (header, length or chunks)".to_owned(),
                });
            }
            (bytes, vec![], 0, 0)
        }
    };

    // Write to cache
    // The warnings sidecar first: a crash before the GLB lands leaves only a
    // sidecar, which is not a hit on its own (#871).
    let sidecar = cache::warnings_path(&glb_path);
    let warnings_json =
        serde_json::to_vec(&warnings).map_err(|e| ModelImportError::CacheFailed {
            reason: format!("encoding warnings for {}: {e}", glb_path.display()),
        })?;
    signex_types::atomic_io::atomic_write(&sidecar, &warnings_json).map_err(|e| {
        ModelImportError::CacheFailed {
            reason: format!("writing {}: {e}", sidecar.display()),
        }
    })?;
    // Temp + fsync + rename (also creates `cache_dir`): a crash can never
    // leave a partial GLB at `glb_path` for the next import to trust (#147).
    signex_types::atomic_io::atomic_write(&glb_path, &glb_bytes).map_err(|e| {
        ModelImportError::CacheFailed {
            reason: format!("writing {}: {e}", glb_path.display()),
        }
    })?;

    cache::evict_oldest(&request.cache_dir, cache::MAX_CACHE_ENTRIES, &glb_path);

    let byte_len = glb_bytes.len();

    Ok(ModelImportResult {
        glb_path,
        cache_hit: false,
        warnings,
        metadata: ImportMetadata {
            source_format: format,
            source_path: source_path.clone(),
            source_mtime,
            converter_version: request.converter_version.to_owned(),
            mesh_count,
            primitive_count,
            byte_len,
        },
    })
}

fn detect_format(path: &Path) -> Result<SourceFormat, ModelImportError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    SourceFormat::of_name(path).ok_or(ModelImportError::UnsupportedFormat { extension: ext })
}

impl SourceFormat {
    /// The format of a model file named `name`, by its extension in any
    /// case; `None` for one the importer does not read.
    pub fn of_name(name: &Path) -> Option<Self> {
        let ext = name.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "wrl" | "vrml" => Some(Self::Vrml),
            "stp" | "step" => Some(Self::Step),
            "gltf" => Some(Self::Gltf),
            "glb" => Some(Self::Glb),
            _ => None,
        }
    }
}
