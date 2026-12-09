//! The one pair of textures every [`super::MsaaLayer`] of a device and format
//! draws on, and what composites them. Why sharing is safe:
//! `docs/architecture/schematic-gpu-mount.md`, "One shared target".

use std::cell::RefCell;
use std::pin::pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::task::{Context, Poll, Waker};

use super::MSAA_SAMPLES;
use super::plan::{Size, Step, TargetPlan, samples_usage};
use crate::shader;

thread_local! {
    /// The targets in use, found by the next layer of the same device. The
    /// layers own them, so a target goes, and its device with it, with its
    /// last layer. Per thread: iced draws every window on one, and on wasm32
    /// a device cannot be shared between threads at all.
    static TARGETS: RefCell<Vec<Weak<SharedTarget>>> = const { RefCell::new(Vec::new()) };
}

pub(super) struct SharedTarget {
    device: wgpu::Device,
    format: wgpu::TextureFormat,
    samples_usage: wgpu::TextureUsages,
    composite: wgpu::RenderPipeline,
    texture_layout: wgpu::BindGroupLayout,
    placement_layout: wgpu::BindGroupLayout,
    /// Locked for one look or change, never across a render pass.
    state: Mutex<State>,
}

struct State {
    /// Frames ended so far.
    frame: u64,
    plan: TargetPlan,
    /// As big as the plan says.
    textures: Option<Textures>,
}

/// Cheap to clone. Not to be kept past a `render`: another layer may need
/// larger ones.
#[derive(Clone)]
pub(super) struct Textures {
    size: Size,
    pub(super) samples: wgpu::TextureView,
    pub(super) resolved: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

impl SharedTarget {
    /// The target of every layer for `device` and `format`.
    pub(super) fn of(device: &wgpu::Device, format: wgpu::TextureFormat) -> Arc<Self> {
        #[cfg(any(test, feature = "test-support"))]
        if super::test_hooks::is_unshared() {
            return Arc::new(Self::new(device, format));
        }
        TARGETS.with_borrow_mut(|targets| {
            targets.retain(|target| target.strong_count() > 0);
            let found = targets
                .iter()
                .filter_map(Weak::upgrade)
                .find(|target| target.format == format && is_same_device(&target.device, device));
            found.unwrap_or_else(|| {
                let target = Arc::new(Self::new(device, format));
                targets.push(Arc::downgrade(&target));
                target
            })
        })
    }

    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let layout = |label: &'static str, ty: wgpu::BindingType| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty,
                    count: None,
                }],
            })
        };
        let texture_layout = layout(
            "signex_gfx_msaa_texture_layout",
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
        );
        let placement_layout = layout(
            "signex_gfx_msaa_placement_layout",
            wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
        );
        let layouts = [&texture_layout, &placement_layout].map(Some);
        let composite = composite_pipeline(device, format, layouts);
        Self {
            device: device.clone(),
            format,
            samples_usage: samples_usage(device.adapter_info().transient_saves_memory),
            composite,
            texture_layout,
            placement_layout,
            state: Mutex::new(State {
                frame: 0,
                plan: TargetPlan::new(device.limits().max_texture_dimension_2d),
                textures: None,
            }),
        }
    }

    pub(super) fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Frames ended so far; what a new layer starts to count from.
    pub(super) fn frame(&self) -> u64 {
        lock(&self.state).frame
    }

    /// A layer has seen its `frame`th frame end. iced tells every layer of
    /// every frame, so the first to say it speaks for all.
    pub(super) fn end_frame(&self, frame: u64) {
        let mut state = lock(&self.state);
        if frame <= state.frame {
            return;
        }
        state.frame = frame;
        if state.plan.end_frame() {
            state.textures = None;
        }
    }

    /// See to it that there are textures of at least `size` to the end of the
    /// frame. `false`: there are none to be had.
    pub(super) fn reserve(&self, device: &wgpu::Device, size: Size) -> bool {
        let mut state = lock(&self.state);
        match state.plan.reserve(size) {
            Step::Keep => true,
            Step::Refuse => false,
            Step::Allocate(grown) => {
                let made = self.allocate(device, grown);
                let is_made = made.is_some();
                if is_made {
                    state.plan.allocated(grown, size);
                    state.textures = made;
                } else {
                    // What there is stays: layers it is big enough for use it.
                    state.plan.failed();
                }
                is_made
            }
        }
    }

    /// The textures there are now, if they are at least `size`.
    pub(super) fn textures(&self, size: Size) -> Option<Textures> {
        let state = lock(&self.state);
        let textures = state.textures.as_ref()?;
        let is_enough = size[0] <= textures.size[0] && size[1] <= textures.size[1];
        is_enough.then(|| textures.clone())
    }

    /// A layer's own half of what [`Self::composite`] binds.
    pub(super) fn placement(&self, uniform: &wgpu::Buffer) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("signex_gfx_msaa_placement_bind_group"),
            layout: &self.placement_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        })
    }

    /// Put the resolved texture on `pass`, inside its scissor.
    pub(super) fn composite(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        textures: &Textures,
        placement: &wgpu::BindGroup,
    ) {
        pass.set_pipeline(&self.composite);
        pass.set_bind_group(0, &textures.bind_group, &[]);
        pass.set_bind_group(1, placement, &[]);
        pass.draw(0..3, 0..1);
    }

    /// New textures, unless the GPU has no room. Its errors end here: iced's
    /// handler counts what it gets as the device's, and panics in a debug build.
    fn allocate(&self, device: &wgpu::Device, size: Size) -> Option<Textures> {
        #[cfg(any(test, feature = "test-support"))]
        let size = if super::test_hooks::attempt() {
            [u32::MAX, 1]
        } else {
            size
        };
        let scopes = [
            wgpu::ErrorFilter::Validation,
            wgpu::ErrorFilter::Internal,
            wgpu::ErrorFilter::OutOfMemory,
        ]
        .map(|filter| device.push_error_scope(filter));
        let textures = self.create(device, size);
        let mut error = None;
        for scope in scopes.into_iter().rev() {
            // The first is the cause: out of memory, before what follows it.
            error = error.or(now(scope.pop()).flatten());
        }
        match error {
            None => Some(textures),
            Some(error) => {
                warn_once(size, &error);
                None
            }
        }
    }

    fn create(&self, device: &wgpu::Device, size: Size) -> Textures {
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
                    usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let samples = view("signex_gfx_msaa_samples", MSAA_SAMPLES, self.samples_usage);
        let resolved = view(
            "signex_gfx_msaa_resolved",
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("signex_gfx_msaa_texture_bind_group"),
            layout: &self.texture_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&resolved),
            }],
        });
        Textures {
            size,
            samples,
            resolved,
            bind_group,
        }
    }
}

/// `mutex`, also after a panic: no state here is ever half changed.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The outcome of a future that has one already, as an error scope's has
/// everywhere but in a browser.
fn now<T>(future: impl Future<Output = T>) -> Option<T> {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(outcome) => Some(outcome),
        Poll::Pending => None,
    }
}

/// Whether the two are one device. `==` is not enough: wgpu 30 compares ids,
/// and two instances hand out the same ones. But an error scope belongs to one
/// device, so a (harmless) error of `other` lands in the scope of `ours` only
/// if they are the same. A lost device has no errors, and is never the same.
fn is_same_device(ours: &wgpu::Device, other: &wgpu::Device) -> bool {
    if ours != other {
        return false;
    }
    let outer = other.push_error_scope(wgpu::ErrorFilter::Validation);
    // On one device this is the inner one, which takes the error.
    let inner = ours.push_error_scope(wgpu::ErrorFilter::Validation);
    drop(other.create_buffer(&wgpu::BufferDescriptor {
        label: Some("signex_gfx_invalid_on_purpose"),
        size: 4,
        usage: wgpu::BufferUsages::empty(),
        mapped_at_creation: false,
    }));
    let caught = now(inner.pop()).flatten();
    drop(outer);
    caught.is_some()
}

/// Say that there is no antialiasing; once, as it is tried again now and then.
fn warn_once(size: Size, error: &wgpu::Error) {
    static WARNED: std::sync::Once = std::sync::Once::new();
    WARNED.call_once(|| {
        log::warn!(
            "signex_gfx: no {}x{} textures to antialias with, drawing without: {error}",
            size[0],
            size[1]
        );
    });
}

fn composite_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    layouts: [Option<&wgpu::BindGroupLayout>; 2],
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("signex_gfx_msaa_composite_shader"),
        source: wgpu::ShaderSource::Wgsl(shader::MSAA_COMPOSITE_WGSL.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("signex_gfx_msaa_composite_pipeline_layout"),
        bind_group_layouts: &layouts,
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
