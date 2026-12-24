//! The board as a binary glTF 2.0 file: the 3D view's own scene, a node
//! per board layer and a node per part, in metres with y up. Rules:
//! `docs/BOARD_OUTPUT.md`, "GLB export".
//!
//! CLEAN ROOM DECLARATION
//! This module was written without reference to GPL-licensed software.
//! Sources: Khronos glTF 2.0 specification, IEC 61966-2-1.

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

use serde_json::{Value, json};
use signex_3d_model_importer::ModelImportError;
use signex_3d_model_importer::glb::writer::write_glb;
use signex_gfx::scene3d::Scene3d;
use signex_types::theme::srgb_to_linear;
use uuid::Uuid;

use super::{BoardScene3d, Part3d};

/// glTF component and target codes.
const FLOAT: u32 = 5126;
const UNSIGNED_SHORT: u32 = 5123;
const UNSIGNED_INT: u32 = 5125;
const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;
const TRIANGLES: u32 = 4;
/// Scene millimetres to file metres.
const METRES_PER_MM: f32 = 0.001;

/// What a board GLB file is made from.
pub struct BoardGlbInput<'a> {
    /// The board as the 3D view builds it.
    pub scene: &'a BoardScene3d,
    /// The root node's name, e.g. the board's file stem.
    pub name: &'a str,
    /// Footprints not fitted in the current variant: their part nodes stay,
    /// marked `fitted: false`, with no body.
    pub not_fitted: &'a BTreeSet<Uuid>,
    /// What the file records of its own limits in `asset.extras`.
    pub limits: GlbLimits<'a>,
}

/// The limits a board GLB file records of itself, so a reader holding only
/// the file knows them; each part node records its own `shape`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlbLimits<'a> {
    /// The variant whose fits the parts follow; `None` for a board in no
    /// project, whose parts are all fitted.
    pub variant: Option<&'a str>,
    /// Whether the via drills are cut into the laminate; the via copper is
    /// drawn either way.
    pub vias: bool,
    /// What the export warns of, as the file words it: the caller's own
    /// wording for the file, which holds no local path. Written as given.
    pub warnings: &'a [String],
}

impl GlbLimits<'_> {
    fn extras(&self) -> Value {
        json!({
            "variant": self.variant,
            "vias": self.vias,
            "warnings": self.warnings,
        })
    }
}

/// A board GLB file and what went into it.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardGlb {
    pub bytes: Vec<u8>,
    /// Part nodes written, fitted or not.
    pub parts: usize,
}

/// Why a board GLB file could not be made.
#[derive(Debug, thiserror::Error)]
pub enum BoardGlbError {
    /// The file would pass the format's 4 GiB limit.
    #[error("the board GLB file could not be written: {0}")]
    Container(#[from] ModelImportError),
    /// A coordinate or colour of the node's triangles is not a finite
    /// number as the file stores it (single precision): a value the board
    /// holds out of range, or one too large for single precision.
    #[error(
        "the board GLB file could not be written: {node} has a coordinate or colour that is not a finite number"
    )]
    NonFinite { node: String },
}

/// The GLB file of `input.scene`.
///
/// # Errors
///
/// [`BoardGlbError::Container`] when the file would pass the format's
/// 4 GiB limit; [`BoardGlbError::NonFinite`] when a vertex the file holds
/// has a position or colour that is not finite, so no NaN or infinity
/// reaches the file.
pub fn board_glb(input: &BoardGlbInput<'_>) -> Result<BoardGlb, BoardGlbError> {
    let scene = &input.scene.scene;
    let mut file = GltfFile::default();
    let root = file.push_node(json!({ "name": input.name }));
    let pcb = file.push_node(json!({ "name": "PCB" }));
    let mut layers = Vec::with_capacity(input.scene.layer_ranges.len());
    for (name, range) in &input.scene.layer_ranges {
        layers.push(file.layer_node(scene, name.as_str(), range.clone())?);
    }
    file.set_children(pcb, layers);
    let mut children = vec![pcb];
    for part in &input.scene.parts {
        let fitted = !input.not_fitted.contains(&part.footprint);
        children.push(file.part_node(scene, part, fitted)?);
    }
    file.set_children(root, children);
    let bytes = file.into_glb(root, input.limits.extras())?;
    Ok(BoardGlb {
        bytes,
        parts: input.scene.parts.len(),
    })
}

/// A scene point (mm, z up) in the file's frame (m, y up): `(x, z, -y)`
/// over 1000. A rotation, so the triangles keep their winding.
fn gltf_position(p: [f32; 3]) -> [f32; 3] {
    [
        p[0] * METRES_PER_MM,
        p[2] * METRES_PER_MM,
        -(p[1] * METRES_PER_MM),
    ]
}

/// An sRGB colour as the linear colour glTF stores; alpha unchanged.
fn linear_rgba(c: [f32; 4]) -> [f32; 4] {
    [
        srgb_to_linear(c[0]),
        srgb_to_linear(c[1]),
        srgb_to_linear(c[2]),
        c[3],
    ]
}

/// The triangles of one colour, re-indexed into their own vertices.
struct Primitive {
    color: [f32; 4],
    /// In the file's frame.
    positions: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

/// Whether every channel of `v` is a finite number.
fn finite<const N: usize>(v: [f32; N]) -> bool {
    v.iter().all(|c| c.is_finite())
}

/// The triangles of `range` of `scene.indices`, one primitive per colour,
/// in the order each colour first appears. A triangle naming a missing
/// vertex is skipped; one whose position or colour is not finite (in the
/// file's frame) refuses the node `node`.
fn by_colour(
    scene: &Scene3d,
    range: Range<u32>,
    node: &str,
) -> Result<Vec<Primitive>, BoardGlbError> {
    let Some(indices) = scene.indices.get(range.start as usize..range.end as usize) else {
        return Ok(Vec::new());
    };
    let mut groups: Vec<(Primitive, HashMap<u32, u32>)> = Vec::new();
    for triangle in indices.as_chunks::<3>().0 {
        if triangle.iter().any(|&i| i as usize >= scene.vertices.len()) {
            continue;
        }
        let corners = triangle.map(|i| &scene.vertices[i as usize]);
        let sound = corners
            .iter()
            .all(|v| finite(gltf_position(v.position)) && finite(v.color));
        if !sound {
            return Err(BoardGlbError::NonFinite {
                node: node.to_owned(),
            });
        }
        let color = corners[0].color;
        let bits = color.map(f32::to_bits);
        let at = match groups
            .iter()
            .position(|(group, _)| group.color.map(f32::to_bits) == bits)
        {
            Some(at) => at,
            None => {
                let group = Primitive {
                    color,
                    positions: Vec::new(),
                    indices: Vec::new(),
                };
                groups.push((group, HashMap::new()));
                groups.len() - 1
            }
        };
        let (group, local) = &mut groups[at];
        for &i in triangle {
            let next = group.positions.len() as u32;
            let index = *local.entry(i).or_insert_with(|| {
                group
                    .positions
                    .push(gltf_position(scene.vertices[i as usize].position));
                next
            });
            group.indices.push(index);
        }
    }
    Ok(groups.into_iter().map(|(group, _)| group).collect())
}

/// The file's JSON arrays and binary buffer as they are built.
#[derive(Default)]
struct GltfFile {
    bin: Vec<u8>,
    buffer_views: Vec<Value>,
    accessors: Vec<Value>,
    meshes: Vec<Value>,
    materials: Vec<Value>,
    nodes: Vec<Value>,
    /// The part materials, one per colour, shared by every part.
    part_materials: Vec<([u32; 4], usize)>,
}

impl GltfFile {
    fn push_node(&mut self, node: Value) -> usize {
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    /// glTF refuses an empty `children` array, so none is written.
    fn set_children(&mut self, node: usize, children: Vec<usize>) {
        if !children.is_empty() {
            self.nodes[node]["children"] = json!(children);
        }
    }

    /// `PCB/<layer>`: one primitive per colour, each its own material.
    fn layer_node(
        &mut self,
        scene: &Scene3d,
        layer: &str,
        range: Range<u32>,
    ) -> Result<usize, BoardGlbError> {
        let name = format!("PCB/{layer}");
        let mut primitives = Vec::new();
        for (k, primitive) in by_colour(scene, range, &name)?.iter().enumerate() {
            let material_name = if k == 0 {
                name.clone()
            } else {
                format!("{name} {}", k + 1)
            };
            let material = self.push_material(&material_name, primitive.color);
            primitives.push(self.push_primitive(primitive, material));
        }
        let mut node = json!({ "name": name });
        if let Some(mesh) = self.push_mesh(&name, primitives) {
            node["mesh"] = json!(mesh);
        }
        Ok(self.push_node(node))
    }

    /// A part's node, named by its designator; a part not fitted has no
    /// mesh. Its triangles are in board coordinates, so the node has no
    /// transform of its own.
    fn part_node(
        &mut self,
        scene: &Scene3d,
        part: &Part3d,
        fitted: bool,
    ) -> Result<usize, BoardGlbError> {
        let mut node = json!({
            "name": part.name,
            "extras": {
                "footprint": part.footprint.to_string(),
                "fitted": fitted,
                "shape": part.shape.as_str(),
            },
        });
        if fitted {
            let mut primitives = Vec::new();
            for primitive in by_colour(scene, part.indices.clone(), &part.name)? {
                let material = self.part_material(primitive.color);
                primitives.push(self.push_primitive(&primitive, material));
            }
            if let Some(mesh) = self.push_mesh(&part.name, primitives) {
                node["mesh"] = json!(mesh);
            }
        }
        Ok(self.push_node(node))
    }

    fn part_material(&mut self, color: [f32; 4]) -> usize {
        let bits = color.map(f32::to_bits);
        if let Some(&(_, material)) = self.part_materials.iter().find(|(b, _)| *b == bits) {
            return material;
        }
        let name = format!("Part body {}", self.part_materials.len() + 1);
        let material = self.push_material(&name, color);
        self.part_materials.push((bits, material));
        material
    }

    /// A matte material in `color` (sRGB, written linear), lit on both
    /// faces as the 3D view lights them; see-through when alpha < 1.
    fn push_material(&mut self, name: &str, color: [f32; 4]) -> usize {
        let mut material = json!({
            "name": name,
            "pbrMetallicRoughness": {
                "baseColorFactor": linear_rgba(color),
                "metallicFactor": 0.0,
                "roughnessFactor": 1.0,
            },
            "doubleSided": true,
        });
        if color[3] < 1.0 {
            material["alphaMode"] = json!("BLEND");
        }
        self.materials.push(material);
        self.materials.len() - 1
    }

    fn push_mesh(&mut self, name: &str, primitives: Vec<Value>) -> Option<usize> {
        if primitives.is_empty() {
            return None;
        }
        self.meshes
            .push(json!({ "name": name, "primitives": primitives }));
        Some(self.meshes.len() - 1)
    }

    /// Write `primitive`'s positions and indices to the buffer; returns
    /// its JSON. u16 indices while they fit (the largest value is never
    /// used: glTF reserves it), u32 above.
    fn push_primitive(&mut self, primitive: &Primitive, material: usize) -> Value {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        let mut bytes = Vec::with_capacity(primitive.positions.len() * 12);
        for p in &primitive.positions {
            for (axis, &v) in p.iter().enumerate() {
                lo[axis] = lo[axis].min(v);
                hi[axis] = hi[axis].max(v);
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        let view = self.push_view(&bytes, ARRAY_BUFFER);
        let position = self.push_accessor(json!({
            "bufferView": view,
            "componentType": FLOAT,
            "count": primitive.positions.len(),
            "type": "VEC3",
            "min": lo,
            "max": hi,
        }));
        let (component, bytes) = index_bytes(primitive);
        let view = self.push_view(&bytes, ELEMENT_ARRAY_BUFFER);
        let indices = self.push_accessor(json!({
            "bufferView": view,
            "componentType": component,
            "count": primitive.indices.len(),
            "type": "SCALAR",
        }));
        json!({
            "attributes": { "POSITION": position },
            "indices": indices,
            "material": material,
            "mode": TRIANGLES,
        })
    }

    fn push_accessor(&mut self, accessor: Value) -> usize {
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    /// Append `bytes` at a 4-byte boundary as a buffer view.
    fn push_view(&mut self, bytes: &[u8], target: u32) -> usize {
        pad_to_four(&mut self.bin);
        self.buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": self.bin.len(),
            "byteLength": bytes.len(),
            "target": target,
        }));
        self.bin.extend_from_slice(bytes);
        self.buffer_views.len() - 1
    }

    /// The file, with `root` as the one scene's one node and `extras` as
    /// its asset's. glTF refuses an empty array, so an empty one is left
    /// out.
    fn into_glb(mut self, root: usize, extras: Value) -> Result<Vec<u8>, ModelImportError> {
        pad_to_four(&mut self.bin);
        let mut gltf = json!({
            "asset": { "version": "2.0", "generator": "Signex", "extras": extras },
            "scene": 0,
            "scenes": [{ "nodes": [root] }],
            "nodes": self.nodes,
        });
        let arrays = [
            ("meshes", self.meshes),
            ("materials", self.materials),
            ("accessors", self.accessors),
            ("bufferViews", self.buffer_views),
        ];
        for (key, array) in arrays {
            if !array.is_empty() {
                gltf[key] = Value::Array(array);
            }
        }
        if !self.bin.is_empty() {
            gltf["buffers"] = json!([{ "byteLength": self.bin.len() }]);
        }
        write_glb(gltf.to_string().as_bytes(), &self.bin)
    }
}

/// The primitive's indices as little-endian u16 when every vertex fits
/// under 65535, else u32, with their component type.
fn index_bytes(primitive: &Primitive) -> (u32, Vec<u8>) {
    if primitive.positions.len() <= usize::from(u16::MAX) {
        let bytes = primitive
            .indices
            .iter()
            .flat_map(|&i| (i as u16).to_le_bytes())
            .collect();
        (UNSIGNED_SHORT, bytes)
    } else {
        let bytes = primitive
            .indices
            .iter()
            .flat_map(|&i| i.to_le_bytes())
            .collect();
        (UNSIGNED_INT, bytes)
    }
}

fn pad_to_four(bin: &mut Vec<u8>) {
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
}
