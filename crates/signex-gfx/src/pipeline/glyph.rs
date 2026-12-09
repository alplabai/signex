//! Draws rotated text from cached glyph meshes, instanced (#3590).
//!
//! One [`GlyphPipeline`] belongs to **one** primitive instance, meshes
//! included: iced prepares every primitive of a window before it renders any,
//! so two sharing one would overwrite each other's texts. The mounting
//! primitive returns its own non-zero `pipeline_key`.
//!
//! Per frame: [`GlyphPipeline::prepare`], then [`GlyphPipeline::draw`] in the
//! shared pass, and [`GlyphPipeline::render`] if that returned `false`. Last,
//! [`GlyphPipeline::end_frame`], also in a frame without the others.
//!
//! Colours are straight RGBA, blended by `ALPHA_BLENDING` like the other 2D
//! pipelines. Paint order: see [`GlyphStage`].
//!
//! CLEAN ROOM DECLARATION
//! This module was written without reference to GPL-licensed software.
//! Sources: wgpu/WGSL public docs.

mod stage;

use std::hash::Hash;

use super::glyph_mesh::GlyphMeshBuffers;
use super::growth::{GrowthParams, ensure_capacity};
use super::msaa_layer::{MSAA_SAMPLES, MsaaLayer};
use crate::primitive::glyph::{GlyphFrame, GlyphInstance, GlyphUniform};
use crate::shader;

pub use stage::GlyphStage;

const INSTANCE_LABEL: &str = "signex_gfx_glyph_instances";
const INSTANCE_USAGE: wgpu::BufferUsages =
    wgpu::BufferUsages::VERTEX.union(wgpu::BufferUsages::COPY_DST);

/// `K` names one glyph outline, see [`GlyphStage::intern`].
pub struct GlyphPipeline<K> {
    single_sample: wgpu::RenderPipeline,
    multisampled: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    stage: GlyphStage<K>,
    meshes: GlyphMeshBuffers,
    instances: wgpu::Buffer,
    instance_capacity: usize,
    /// Instances in the buffer; fewer than staged only past the device limit.
    instance_count: u32,
    msaa: MsaaLayer,
    antialias: bool,
}

impl<K: Hash + Eq + Clone> GlyphPipeline<K> {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("signex_gfx_glyph_shader"),
            source: wgpu::ShaderSource::Wgsl(shader::GLYPH_WGSL.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("signex_gfx_glyph_uniform_layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("signex_gfx_glyph_uniform"),
            size: size_of::<GlyphUniform>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("signex_gfx_glyph_bind_group"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("signex_gfx_glyph_pipeline_layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline =
            |samples| render_pipeline(device, &pipeline_layout, &module, format, samples);
        Self {
            single_sample: pipeline(1),
            multisampled: pipeline(MSAA_SAMPLES),
            uniform,
            bind_group,
            stage: GlyphStage::new(),
            meshes: GlyphMeshBuffers::new(device),
            instances: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(INSTANCE_LABEL),
                size: size_of::<GlyphInstance>() as wgpu::BufferAddress,
                usage: INSTANCE_USAGE,
                mapped_at_creation: false,
            }),
            instance_capacity: 1,
            instance_count: 0,
            msaa: MsaaLayer::new(device, format),
            antialias: false,
        }
    }

    /// Get `frame` ready. `stage` lists the texts, bottom to top, and runs
    /// only when `revision` differs from the last one. A pan writes just the
    /// uniform.
    ///
    /// **Revision.** It must name one list of texts, process-wide: a new one
    /// when the scene changes, and also when a zoom or a display change moves
    /// a text to or from another drawer (the canvas, past the atlas limit).
    /// With a stale one that text is drawn twice or not at all.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &GlyphFrame,
        revision: u64,
        stage: impl FnOnce(&mut GlyphStage<K>),
    ) {
        if self.stage.update(revision, frame.sizing(), stage) {
            self.meshes.upload(device, queue, self.stage.arena());
            self.upload_instances(device, queue);
        }
        queue.write_buffer(
            &self.uniform,
            0,
            bytemuck::bytes_of(&GlyphUniform::new(frame)),
        );

        self.antialias = frame.antialias;
        if frame.antialias && !self.stage.draws().is_empty() {
            self.msaa
                .prepare(device, queue, frame.bounds, frame.target_px);
        } else {
            self.msaa.release();
        }
    }

    /// Draw single-sample into `pass`, whose viewport is the frame's bounds
    /// and whose scissor is the clip. `false`: nothing was drawn, because
    /// antialiasing needs passes of its own; call [`Self::render`].
    #[must_use]
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> bool {
        if self.stage.draws().is_empty() {
            return true;
        }
        if self.antialias {
            return false;
        }
        self.draw_glyphs(pass, &self.single_sample);
        true
    }

    /// Draw antialiased onto `target`, inside `clip` (x, y, width, height).
    pub fn render(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip: [u32; 4],
    ) {
        if !self.antialias || self.stage.draws().is_empty() {
            return;
        }
        match self.msaa.samples() {
            Some(MSAA_SAMPLES) => self.msaa.render(encoder, target, clip, |pass| {
                self.draw_glyphs(pass, &self.multisampled);
            }),
            // No textures to be had. Still here and not in `draw`, for the
            // paint order.
            Some(_) => self.msaa.render_plain(encoder, target, clip, |pass| {
                self.draw_glyphs(pass, &self.single_sample);
            }),
            None => {}
        }
    }

    /// A frame is over, whether this was drawn in it or not.
    pub fn end_frame(&mut self) {
        self.msaa.end_frame();
    }

    #[cfg(test)]
    pub(crate) fn mesh_generation(&self) -> u64 {
        self.stage.generation()
    }

    #[cfg(test)]
    pub(crate) fn holds_msaa_textures(&self) -> bool {
        self.msaa.holds_textures()
    }

    fn upload_instances(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let instances = self.stage.instances();
        let writable = ensure_capacity(
            device,
            &mut self.instances,
            &mut self.instance_capacity,
            instances.len(),
            &GrowthParams {
                elem_size: size_of::<GlyphInstance>(),
                label: INSTANCE_LABEL,
                usage: INSTANCE_USAGE,
                max_buffer_size: device.limits().max_buffer_size,
            },
        );
        if writable > 0 {
            queue.write_buffer(
                &self.instances,
                0,
                bytemuck::cast_slice(&instances[..writable]),
            );
        }
        self.instance_count = writable as u32;
    }

    fn draw_glyphs(&self, pass: &mut wgpu::RenderPass<'_>, pipeline: &wgpu::RenderPipeline) {
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, self.meshes.vertices().slice(..));
        pass.set_vertex_buffer(1, self.instances.slice(..));
        pass.set_index_buffer(self.meshes.indices().slice(..), wgpu::IndexFormat::Uint32);
        for draw in self.stage.draws() {
            let Some(indices) = self.meshes.draw_range(&draw.mesh) else {
                continue;
            };
            let instances = draw.instances.start..draw.instances.end.min(self.instance_count);
            if !instances.is_empty() {
                pass.draw_indexed(indices, 0, instances);
            }
        }
    }
}

fn render_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    samples: u32,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("signex_gfx_glyph_pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<[f32; 2]>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<GlyphInstance>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &GlyphInstance::ATTRIBUTES,
                }),
            ],
        },
        // No culling: lyon's triangles are wound either way.
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: samples,
            ..wgpu::MultisampleState::default()
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use wgpu::naga;

    #[test]
    fn the_shaders_parse_and_validate() {
        for source in [
            crate::shader::GLYPH_WGSL,
            crate::shader::MSAA_COMPOSITE_WGSL,
        ] {
            let module = naga::front::wgsl::parse_str(source)
                .unwrap_or_else(|err| panic!("{err:?}\n{source}"));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .unwrap_or_else(|err| panic!("{err:?}\n{source}"));
        }
    }

    /// iced keeps a pipeline in a map shared between threads.
    #[test]
    fn the_pipeline_can_be_stored_by_iced() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<super::GlyphPipeline<u32>>();
    }
}
