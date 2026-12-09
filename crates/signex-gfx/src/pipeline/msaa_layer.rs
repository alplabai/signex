//! A 4x MSAA layer of its own, resolved and composited onto a single-sample
//! target (#3590). For any drawing whose pipelines have [`MSAA_SAMPLES`] and
//! `ALPHA_BLENDING`: over the layer's transparent clear that blending leaves
//! premultiplied colour, which is what the composite expects.
//!
//! [`MsaaLayer::prepare`] once per frame, then [`MsaaLayer::render`].
//!
//! CLEAN ROOM DECLARATION
//! This module was written without reference to GPL-licensed software.
//! Sources: wgpu/WGSL public docs.

#[cfg(test)]
mod plan;
#[cfg(any(test, feature = "test-support"))]
pub mod test_hooks;

use super::mesh::PixelRect;
use crate::shader;

/// Samples per pixel of the layer; every colour format must support 4.
pub const MSAA_SAMPLES: u32 = 4;

/// The whole target pixels a layer covers. Empty when `size` has a zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PixelArea {
    origin: [u32; 2],
    size: [u32; 2],
}

impl PixelArea {
    /// Every pixel of a `target` this big that `bounds` touches.
    fn covering(bounds: &PixelRect, target: [u32; 2]) -> Self {
        // `as u32` sends NaN and anything negative to 0.
        let span = |start: f32, length: f32, limit: u32| {
            let from = (start.floor() as u32).min(limit);
            let to = ((start + length).ceil() as u32).min(limit);
            (from, to.saturating_sub(from))
        };
        let (x, width) = span(bounds.x, bounds.width, target[0]);
        let (y, height) = span(bounds.y, bounds.height, target[1]);
        Self {
            origin: [x, y],
            size: [width, height],
        }
    }

    fn is_empty(&self) -> bool {
        self.size.contains(&0)
    }

    /// The part of `clip` (x, y, width, height) inside the area.
    fn intersection(&self, clip: [u32; 4]) -> Option<[u32; 4]> {
        let axis = |i: usize| {
            let from = clip[i].max(self.origin[i]);
            let to = clip[i]
                .saturating_add(clip[i + 2])
                .min(self.origin[i] + self.size[i]);
            (from < to).then(|| (from, to - from))
        };
        let (x, width) = axis(0)?;
        let (y, height) = axis(1)?;
        Some([x, y, width, height])
    }
}

/// The size-dependent half of an [`MsaaLayer`].
struct Targets {
    size: [u32; 2],
    samples: wgpu::TextureView,
    resolved: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

pub struct MsaaLayer {
    format: wgpu::TextureFormat,
    composite: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    placement: wgpu::Buffer,
    bounds: PixelRect,
    area: PixelArea,
    targets: Option<Targets>,
}

impl MsaaLayer {
    /// For targets of `format`. No textures until the first
    /// [`Self::prepare`].
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("signex_gfx_msaa_composite_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let placement = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("signex_gfx_msaa_composite_placement"),
            size: size_of::<[f32; 4]>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            format,
            composite: composite_pipeline(device, format, &layout),
            layout,
            placement,
            bounds: PixelRect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            },
            area: PixelArea::default(),
            targets: None,
        }
    }

    /// Cover `bounds` (physical pixels) of a target `target_px` big. The
    /// textures are made again only when the covered size changed.
    ///
    /// **Precondition.** `bounds` becomes a wgpu viewport, which is not checked
    /// here: it must be finite, no wider or higher than the device's
    /// `max_texture_dimension_2d`, and within wgpu's range for the position
    /// (twice that, either way). iced skips a primitive outside those limits.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: PixelRect,
        target_px: [u32; 2],
    ) {
        self.place(bounds, target_px);
        if self.area.is_empty() {
            self.release();
            return;
        }
        let [x, y] = self.area.origin.map(|v| v as f32);
        queue.write_buffer(&self.placement, 0, bytemuck::bytes_of(&[x, y, 0.0, 0.0]));

        let size = self.area.size;
        if self.targets.as_ref().is_none_or(|t| t.size != size) {
            self.targets = Some(self.create_targets(device, size));
        }
    }

    /// [`Self::prepare`] for [`Self::render_plain`], which needs no textures.
    pub fn prepare_plain(&mut self, bounds: PixelRect, target_px: [u32; 2]) {
        self.place(bounds, target_px);
        self.release();
    }

    fn place(&mut self, bounds: PixelRect, target_px: [u32; 2]) {
        self.bounds = bounds;
        self.area = PixelArea::covering(&bounds, target_px);
    }

    /// Give the textures back, for a layer that is off or has nothing to draw.
    pub fn release(&mut self) {
        self.targets = None;
    }

    #[cfg(test)]
    pub(crate) fn holds_textures(&self) -> bool {
        self.targets.is_some()
    }

    /// Run `draw` on the layer and composite it onto `target`, inside `clip`
    /// (x, y, width, height in target pixels). The pass `draw` gets has the
    /// viewport of the prepared bounds, as iced sets up its own.
    pub fn render(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip: [u32; 4],
        draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
    ) {
        self.render_below(encoder, target, clip, draw, |_| {});
    }

    /// [`Self::render`], then `above` on the target itself, single-sample.
    pub fn render_below(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip: [u32; 4],
        draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
        above: impl FnOnce(&mut wgpu::RenderPass<'_>),
    ) {
        let Some(targets) = &self.targets else {
            return;
        };
        if targets.size != self.area.size {
            return;
        }
        let Some([x, y, width, height]) = self.drawable(target, clip) else {
            return;
        };

        let [left, top] = self.area.origin;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("signex_gfx_msaa_layer_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.samples,
                    depth_slice: None,
                    resolve_target: Some(&targets.resolved),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_viewport(
                self.bounds.x - left as f32,
                self.bounds.y - top as f32,
                self.bounds.width,
                self.bounds.height,
                0.0,
                1.0,
            );
            pass.set_scissor_rect(x - left, y - top, width, height);
            draw(&mut pass);
        }

        let mut pass = pass_over(encoder, target);
        pass.set_scissor_rect(x, y, width, height);
        pass.set_pipeline(&self.composite);
        pass.set_bind_group(0, &targets.bind_group, &[]);
        pass.draw(0..3, 0..1);

        self.set_bounds_viewport(&mut pass);
        above(&mut pass);
    }

    /// `draw` on the target itself, single-sample, in a pass of its own: for
    /// what must be drawn when a layer would be, and needs no layer.
    pub fn render_plain(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip: [u32; 4],
        draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
    ) {
        let Some([x, y, width, height]) = self.drawable(target, clip) else {
            return;
        };
        let mut pass = pass_over(encoder, target);
        self.set_bounds_viewport(&mut pass);
        pass.set_scissor_rect(x, y, width, height);
        draw(&mut pass);
    }

    fn set_bounds_viewport(&self, pass: &mut wgpu::RenderPass<'_>) {
        let bounds = self.bounds;
        pass.set_viewport(bounds.x, bounds.y, bounds.width, bounds.height, 0.0, 1.0);
    }

    /// The part of `clip` to draw on `target`, if it can be drawn on.
    fn drawable(&self, target: &wgpu::TextureView, clip: [u32; 4]) -> Option<[u32; 4]> {
        let texture = target.texture();
        let whole = PixelArea {
            origin: [0, 0],
            size: [texture.width(), texture.height()],
        };
        let clip = self.area.intersection(whole.intersection(clip)?)?;
        // Not what the pipelines were built for: skip it, do not fail validation.
        if !can_composite(self.format, texture.format(), texture.sample_count()) {
            warn_target_once(self.format, texture);
            return None;
        }
        Some(clip)
    }

    /// A frame is over, whether this layer was drawn in it or not.
    pub fn end_frame(&mut self) {}

    /// Samples per pixel of what is drawn on the layer in this frame: one if
    /// it got no textures. `None`: nothing is.
    pub fn samples(&self) -> Option<u32> {
        self.targets.as_ref().map(|_| MSAA_SAMPLES)
    }

    fn create_targets(&self, device: &wgpu::Device, size: [u32; 2]) -> Targets {
        #[cfg(any(test, feature = "test-support"))]
        test_hooks::attempt();
        let view = |label: &'static str, sample_count: u32, usage: wgpu::TextureUsages| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    format: self.format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let samples = view(
            "signex_gfx_msaa_samples",
            MSAA_SAMPLES,
            wgpu::TextureUsages::empty(),
        );
        let resolved = view(
            "signex_gfx_msaa_resolved",
            1,
            wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("signex_gfx_msaa_composite_bind_group"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&resolved),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.placement.as_entire_binding(),
                },
            ],
        });
        Targets {
            size,
            samples,
            resolved,
            bind_group,
        }
    }
}

/// A pass over what `target` already shows.
fn pass_over<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("signex_gfx_msaa_composite_pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// Whether a layer of `format` can be composited onto such a target.
fn can_composite(format: wgpu::TextureFormat, target: wgpu::TextureFormat, samples: u32) -> bool {
    samples == 1 && target == format
}

/// Say that the layer is not drawn; once, as this runs every frame.
fn warn_target_once(format: wgpu::TextureFormat, target: &wgpu::Texture) {
    static WARNED: std::sync::Once = std::sync::Once::new();
    WARNED.call_once(|| {
        log::warn!(
            "signex_gfx: an MSAA layer for a single-sample {format:?} target is \
             not drawn on a {:?} target with {} samples",
            target.format(),
            target.sample_count()
        );
    });
}

fn composite_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("signex_gfx_msaa_composite_shader"),
        source: wgpu::ShaderSource::Wgsl(shader::MSAA_COMPOSITE_WGSL.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("signex_gfx_msaa_composite_pipeline_layout"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("signex_gfx_msaa_composite_pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f32, y: f32, width: f32, height: f32) -> PixelArea {
        let bounds = PixelRect {
            x,
            y,
            width,
            height,
        };
        PixelArea::covering(&bounds, [100, 80])
    }

    #[test]
    fn an_area_covers_every_pixel_its_bounds_touch() {
        let fractional = area(10.25, 20.75, 30.5, 10.0);
        assert_eq!((fractional.origin, fractional.size), ([10, 20], [31, 11]));
        // Cut at the target's edges.
        let cut = area(-5.5, 70.0, 300.0, 300.0);
        assert_eq!((cut.origin, cut.size), ([0, 70], [100, 10]));
        assert!(!cut.is_empty());
    }

    #[test]
    fn bounds_with_nothing_on_the_target_give_an_empty_area() {
        for empty in [
            area(10.0, 10.0, 0.0, 20.0),
            area(10.0, 10.0, 20.0, 0.0),
            area(200.0, 10.0, 20.0, 20.0),
            area(-50.0, 10.0, 20.0, 20.0),
            area(f32::NAN, 10.0, 20.0, f32::NAN),
        ] {
            assert!(empty.is_empty(), "{empty:?}");
            assert_eq!(empty.intersection([0, 0, 100, 80]), None, "{empty:?}");
        }
    }

    #[test]
    fn only_a_single_sample_target_of_the_layers_format_can_be_drawn_on() {
        use wgpu::TextureFormat::{Bgra8Unorm, Rgba8Unorm};
        assert!(can_composite(Rgba8Unorm, Rgba8Unorm, 1));
        assert!(!can_composite(Rgba8Unorm, Bgra8Unorm, 1));
        assert!(!can_composite(Rgba8Unorm, Rgba8Unorm, 4));
    }

    #[test]
    fn a_clip_is_kept_inside_the_area() {
        let area = area(10.0, 10.0, 20.0, 20.0);
        assert_eq!(area.intersection([15, 5, 100, 10]), Some([15, 10, 15, 5]));
        assert_eq!(area.intersection([30, 10, 5, 5]), None);
        assert_eq!(area.intersection([12, 12, 0, 5]), None);
        assert_eq!(
            area.intersection([0, 0, u32::MAX, u32::MAX]),
            Some([10, 10, 20, 20])
        );
    }
}
