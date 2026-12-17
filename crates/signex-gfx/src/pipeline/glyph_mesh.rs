//! Glyph outlines tessellated once per (glyph, tolerance bucket), in
//! glyph-local coordinates, for text the glyph atlas cannot draw (#3590).
//!
//! Glyph-local: y down, origin at the pen position, one em is [`REF_EM_PX`]
//! units. The outline comes in as plain [`OutlineCommand`]s, so this crate
//! needs no UI toolkit.
//!
//! A frame uses it in this order:
//!
//! 1. [`GlyphMeshCache::intern`] each distinct glyph. Ids live as long as the
//!    cache, across resets.
//! 2. [`GlyphMeshCache::resolve`] **every** (glyph, bucket) the frame draws, in
//!    one call. Meshes of one call are always valid together.
//! 3. [`GlyphMeshBuffers::upload`] the cache's arena.
//! 4. At draw time, [`GlyphMeshBuffers::draw_range`] per mesh.
//!
//! **Resets.** A full cache is emptied inside `resolve`, which bumps
//! [`GlyphMeshCache::generation`] and makes every earlier [`GlyphMesh`] stale.
//! A caller that keeps meshes between frames resolves again when the
//! generation differs from the one it resolved at. Drawing a stale range is
//! not possible: a `GlyphMesh` gives its index range only through
//! `draw_range`, which answers `None` unless the mesh is in the GPU buffers.
//!
//! Bucket, tolerance and limits mirror the fork's canvas glyph cache,
//! alplabai/iced `wgpu/src/geometry/glyph_mesh.rs` (`bucket`,
//! `local_tolerance`, `Cache::insert`) at acc852d.
//!
//! CLEAN ROOM DECLARATION
//! This module was written without reference to GPL-licensed software.
//! Sources: lyon and wgpu public docs, the MIT-licensed iced source.

use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;
use std::sync::Arc;

use lyon_tessellation::math::{Point, point};
use lyon_tessellation::path::Path;
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, VertexBuffers,
};

use super::growth::{GrowthParams, ensure_capacity};

/// The em size, in glyph-local units, outlines are given at.
pub const REF_EM_PX: f32 = 64.0;

/// The fill tolerance in pixels, the same as every canvas fill
/// (lyon's `FillOptions::DEFAULT_TOLERANCE`).
const TOLERANCE_PX: f32 = 0.1;

/// How many tolerance buckets one doubling of the em size spans.
const BUCKETS_PER_OCTAVE: f32 = 4.0;

/// The largest bucket either way: em sizes from a quarter of a pixel to 16384.
/// Narrower than the fork's 160, because a bucket here is always tessellated
/// and a tolerance far below that takes millions of vertices.
const MAX_BUCKET: i32 = 32;

/// The most meshes the cache holds before it is emptied.
const MAX_MESHES: usize = 16 * 1024;

/// The most mesh data, in bytes, the cache holds before it is emptied.
const MAX_MESH_BYTES: usize = 64 * 1024 * 1024;

/// The furthest a point of an outline may be from its origin: 64 em. Further
/// out (or not finite) the outline is broken.
const MAX_COORD: f32 = 64.0 * REF_EM_PX;

/// One step of a glyph outline, in glyph-local coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OutlineCommand {
    MoveTo([f32; 2]),
    LineTo([f32; 2]),
    QuadTo {
        control: [f32; 2],
        to: [f32; 2],
    },
    CubicTo {
        control_a: [f32; 2],
        control_b: [f32; 2],
        to: [f32; 2],
    },
    Close,
}

impl OutlineCommand {
    fn points(&self) -> impl Iterator<Item = [f32; 2]> {
        match *self {
            Self::MoveTo(to) | Self::LineTo(to) => [Some(to), None, None],
            Self::QuadTo { control, to } => [Some(control), Some(to), None],
            Self::CubicTo {
                control_a,
                control_b,
                to,
            } => [Some(control_a), Some(control_b), Some(to)],
            Self::Close => [None; 3],
        }
        .into_iter()
        .flatten()
    }
}

/// A glyph of one [`GlyphMeshCache`]; means nothing to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GlyphId(u32);

/// A quarter octave of on-screen em sizes; one mesh serves all of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ToleranceBucket(i32);

impl ToleranceBucket {
    /// The bucket of text drawn `em_px` physical pixels per em, rounded up so
    /// its mesh is fine enough for every size in it. `None` for a size that
    /// cannot be drawn: not positive, not finite, or past any real zoom.
    pub fn for_em_px(em_px: f32) -> Option<Self> {
        let scale = em_px / REF_EM_PX;

        (scale.is_finite() && scale > 0.0)
            .then(|| (scale.log2() * BUCKETS_PER_OCTAVE).ceil() as i32)
            .filter(|bucket| (-MAX_BUCKET..=MAX_BUCKET).contains(bucket))
            .map(Self)
    }

    /// The glyph-local fill tolerance of the bucket.
    pub fn tolerance(self) -> f32 {
        TOLERANCE_PX / (self.0 as f32 / BUCKETS_PER_OCTAVE).exp2()
    }
}

/// A mesh handed out by [`GlyphMeshCache::resolve`]. Copy it freely; only
/// [`GlyphMeshBuffers::draw_range`] turns it into indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlyphMesh {
    generation: u64,
    first_index: u32,
    end_index: u32,
    /// One past the last arena vertex the mesh uses.
    end_vertex: u32,
}

impl GlyphMesh {
    /// Nothing to draw: a blank glyph, or an outline that is broken.
    pub fn is_empty(&self) -> bool {
        self.first_index == self.end_index
    }
}

/// Every cached mesh, end to end. Append-only within one generation; indices
/// are into the whole arena, so draws need no base vertex.
#[derive(Debug, Default)]
pub struct MeshArena {
    generation: u64,
    vertices: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl MeshArena {
    /// Append `mesh`, or hand back an empty one if it overflows the indices.
    fn push(&mut self, mesh: &LocalMesh) -> GlyphMesh {
        let empty = GlyphMesh {
            generation: self.generation,
            first_index: 0,
            end_index: 0,
            end_vertex: 0,
        };
        if mesh.indices.is_empty() {
            return empty;
        }

        let (Ok(first_vertex), Ok(end_vertex), Ok(first_index), Ok(end_index)) = (
            u32::try_from(self.vertices.len()),
            u32::try_from(self.vertices.len() + mesh.vertices.len()),
            u32::try_from(self.indices.len()),
            u32::try_from(self.indices.len() + mesh.indices.len()),
        ) else {
            return empty;
        };

        self.vertices.extend_from_slice(&mesh.vertices);
        self.indices
            .extend(mesh.indices.iter().map(|index| first_vertex + index));

        GlyphMesh {
            generation: self.generation,
            first_index,
            end_index,
            end_vertex,
        }
    }

    fn bytes(&self) -> usize {
        mesh_bytes(&self.vertices, &self.indices)
    }
}

fn mesh_bytes(vertices: &[[f32; 2]], indices: &[u32]) -> usize {
    size_of_val(vertices) + size_of_val(indices)
}

/// One tessellated glyph, indices from zero.
type LocalMesh = VertexBuffers<[f32; 2], u32>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Limits {
    meshes: usize,
    bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            meshes: MAX_MESHES,
            bytes: MAX_MESH_BYTES,
        }
    }
}

/// The glyph mesh cache; see the module docs for its use. `K` is whatever
/// names one outline: equal keys must have equal outlines.
pub struct GlyphMeshCache<K> {
    ids: HashMap<K, GlyphId>,
    /// By [`GlyphId`]. Kept across resets, one per distinct glyph ever drawn.
    outlines: Vec<Arc<[OutlineCommand]>>,
    meshes: HashMap<(GlyphId, ToleranceBucket), GlyphMesh>,
    arena: MeshArena,
    limits: Limits,
    tessellator: FillTessellator,
    #[cfg(test)]
    tessellations: usize,
}

impl<K: Hash + Eq + Clone> Default for GlyphMeshCache<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Hash + Eq + Clone> GlyphMeshCache<K> {
    pub fn new() -> Self {
        Self::with_limits(Limits::default())
    }

    fn with_limits(limits: Limits) -> Self {
        Self {
            ids: HashMap::new(),
            outlines: Vec::new(),
            meshes: HashMap::new(),
            arena: MeshArena::default(),
            limits,
            tessellator: FillTessellator::new(),
            #[cfg(test)]
            tessellations: 0,
        }
    }

    /// The id of the glyph `key`. `outline` is asked for only the first time.
    ///
    /// `key` must not vary with the zoom or the text size: lay glyphs out at
    /// [`REF_EM_PX`] only. Ids and outlines are kept for the life of the cache.
    pub fn intern(&mut self, key: &K, outline: impl FnOnce() -> Arc<[OutlineCommand]>) -> GlyphId {
        if let Some(id) = self.ids.get(key) {
            return *id;
        }
        let id = GlyphId(self.outlines.len() as u32);
        self.outlines.push(outline());
        self.ids.insert(key.clone(), id);
        id
    }

    /// The meshes of `wanted`, in its order, tessellating those not cached.
    ///
    /// All of them are valid together, whatever the cache had to drop. They
    /// stay valid until a later call resets the cache, which changes
    /// [`Self::generation`]. So pass everything a frame draws in one call.
    ///
    /// The limits never cost a frame its text: one call that needs more than
    /// they allow gets it, and the next call that misses resets.
    pub fn resolve(&mut self, wanted: &[(GlyphId, ToleranceBucket)]) -> Vec<GlyphMesh> {
        let within_limits: Option<Vec<_>> = wanted
            .iter()
            .map(|&wanted| self.mesh(wanted, true))
            .collect();

        if let Some(meshes) = within_limits {
            return meshes;
        }

        self.reset();
        wanted
            .iter()
            .filter_map(|&wanted| self.mesh(wanted, false))
            .collect()
    }

    /// Changes whenever a reset made every earlier [`GlyphMesh`] stale.
    pub fn generation(&self) -> u64 {
        self.arena.generation
    }

    /// The mesh data, for [`GlyphMeshBuffers::upload`].
    pub fn arena(&self) -> &MeshArena {
        &self.arena
    }

    /// The mesh of `wanted`; `None` only when `limited` and it does not fit.
    fn mesh(&mut self, wanted: (GlyphId, ToleranceBucket), limited: bool) -> Option<GlyphMesh> {
        if let Some(mesh) = self.meshes.get(&wanted) {
            return Some(*mesh);
        }

        let local = self.tessellate(wanted);
        if limited && !self.fits(&local) {
            return None;
        }

        let mesh = self.arena.push(&local);
        self.meshes.insert(wanted, mesh);
        Some(mesh)
    }

    fn fits(&self, mesh: &LocalMesh) -> bool {
        let bytes = self.arena.bytes() + mesh_bytes(&mesh.vertices, &mesh.indices);
        self.meshes.len() < self.limits.meshes && bytes <= self.limits.bytes
    }

    fn reset(&mut self) {
        // Replace rather than `clear`, so the memory goes too.
        self.meshes = HashMap::new();
        self.arena = MeshArena {
            generation: self.arena.generation + 1,
            ..MeshArena::default()
        };
    }

    fn tessellate(&mut self, (glyph, bucket): (GlyphId, ToleranceBucket)) -> LocalMesh {
        #[cfg(test)]
        {
            self.tessellations += 1;
        }
        let path = self
            .outlines
            .get(glyph.0 as usize)
            .and_then(|outline| outline_path(outline));
        let Some(path) = path else {
            return LocalMesh::default();
        };

        // Non-zero, as the canvas fills a glyph.
        let options = FillOptions::tolerance(bucket.tolerance()).with_fill_rule(FillRule::NonZero);
        let mut mesh = LocalMesh::default();
        let filled = self.tessellator.tessellate_path(
            &path,
            &options,
            &mut BuffersBuilder::new(&mut mesh, |vertex: FillVertex<'_>| {
                vertex.position().to_array()
            }),
        );

        match filled {
            Ok(()) => mesh,
            Err(_) => LocalMesh::default(),
        }
    }
}

/// `None` when the outline is broken: a point that is not finite or past
/// [`MAX_COORD`], or a segment with no contour to belong to. lyon would panic
/// on either in a debug build.
fn outline_path(outline: &[OutlineCommand]) -> Option<Path> {
    let in_range = |p: [f32; 2]| p.iter().all(|v| v.abs() <= MAX_COORD);
    if !outline
        .iter()
        .flat_map(OutlineCommand::points)
        .all(in_range)
    {
        return None;
    }

    let at = |p: [f32; 2]| -> Point { point(p[0], p[1]) };
    let mut path = Path::builder();
    let mut open = false;

    for command in outline {
        match *command {
            OutlineCommand::MoveTo(to) => {
                if open {
                    path.end(false);
                }
                path.begin(at(to));
                open = true;
            }
            OutlineCommand::Close => {
                if open {
                    path.end(true);
                }
                open = false;
            }
            _ if !open => return None,
            OutlineCommand::LineTo(to) => {
                path.line_to(at(to));
            }
            OutlineCommand::QuadTo { control, to } => {
                path.quadratic_bezier_to(at(control), at(to));
            }
            OutlineCommand::CubicTo {
                control_a,
                control_b,
                to,
            } => {
                path.cubic_bezier_to(at(control_a), at(control_b), at(to));
            }
        }
    }
    if open {
        path.end(false);
    }
    Some(path.build())
}

/// What of an arena is in the GPU buffers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Resident {
    generation: u64,
    vertices: usize,
    indices: usize,
}

impl Resident {
    fn whole(arena: &MeshArena) -> Self {
        Self {
            generation: arena.generation,
            vertices: arena.vertices.len(),
            indices: arena.indices.len(),
        }
    }

    /// What of `arena` the buffers already hold: nothing of a new generation.
    fn held(self, arena: &MeshArena) -> Self {
        if self.generation == arena.generation {
            self
        } else {
            Self::default()
        }
    }

    fn draw_range(&self, mesh: &GlyphMesh) -> Option<Range<u32>> {
        let resident = mesh.generation == self.generation
            && mesh.end_index as usize <= self.indices
            && mesh.end_vertex as usize <= self.vertices;

        (resident && !mesh.is_empty()).then_some(mesh.first_index..mesh.end_index)
    }
}

/// The GPU copy of one cache's [`MeshArena`]: `Float32x2` vertices, `Uint32`
/// indices.
pub struct GlyphMeshBuffers {
    vertices: ArenaBuffer,
    indices: ArenaBuffer,
    resident: Resident,
}

impl GlyphMeshBuffers {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            vertices: ArenaBuffer::new::<[f32; 2]>(
                device,
                "signex_gfx_glyph_mesh_vertices",
                wgpu::BufferUsages::VERTEX,
            ),
            indices: ArenaBuffer::new::<u32>(
                device,
                "signex_gfx_glyph_mesh_indices",
                wgpu::BufferUsages::INDEX,
            ),
            resident: Resident::default(),
        }
    }

    /// Send what the buffers do not hold yet. Call after every `resolve`.
    pub fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, arena: &MeshArena) {
        if self.resident == Resident::whole(arena) {
            return;
        }
        let held = self.resident.held(arena);
        self.resident = Resident {
            generation: arena.generation,
            vertices: self
                .vertices
                .write(device, queue, &arena.vertices, held.vertices),
            indices: self
                .indices
                .write(device, queue, &arena.indices, held.indices),
        };
    }

    /// The indices to draw `mesh` with, base vertex 0. `None` when it is empty,
    /// stale, or not on the GPU: draw nothing.
    pub fn draw_range(&self, mesh: &GlyphMesh) -> Option<Range<u32>> {
        self.resident.draw_range(mesh)
    }

    /// The vertex buffer; re-bind it every pass, as an upload may replace it.
    pub fn vertices(&self) -> &wgpu::Buffer {
        &self.vertices.buffer
    }

    /// The `Uint32` index buffer; re-bind it every pass.
    pub fn indices(&self) -> &wgpu::Buffer {
        &self.indices.buffer
    }
}

struct ArenaBuffer {
    buffer: wgpu::Buffer,
    /// In elements.
    capacity: usize,
    label: &'static str,
    usage: wgpu::BufferUsages,
}

impl ArenaBuffer {
    const INITIAL_CAPACITY: usize = 1024;

    fn new<T>(device: &wgpu::Device, label: &'static str, usage: wgpu::BufferUsages) -> Self {
        let usage = usage | wgpu::BufferUsages::COPY_DST;
        Self {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: (Self::INITIAL_CAPACITY * size_of::<T>()) as u64,
                usage,
                mapped_at_creation: false,
            }),
            capacity: Self::INITIAL_CAPACITY,
            label,
            usage,
        }
    }

    /// Bring the buffer up to `data`, whose first `held` elements it already
    /// has. Returns how many it holds after (fewer only past the device limit).
    fn write<T: bytemuck::Pod>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        data: &[T],
        held: usize,
    ) -> usize {
        let capacity = self.capacity;
        let writable = ensure_capacity(
            device,
            &mut self.buffer,
            &mut self.capacity,
            data.len(),
            &GrowthParams {
                elem_size: size_of::<T>(),
                label: self.label,
                usage: self.usage,
                max_buffer_size: device.limits().max_buffer_size,
            },
        );

        // A grown buffer is a new one, with nothing in it.
        let from = if self.capacity == capacity { held } else { 0 };
        if from < writable {
            queue.write_buffer(
                &self.buffer,
                (from * size_of::<T>()) as u64,
                bytemuck::cast_slice(&data[from..writable]),
            );
        }
        writable
    }
}

#[cfg(test)]
mod tests;
