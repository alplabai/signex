//! Antialiased layers over one shared target, rendered and read back (#199),
//! against the same layers with textures of their own.

use super::on_gpu;
use crate::camera::{CameraGpu, CameraUniform};
use crate::pipeline::mesh::PixelRect;
use crate::pipeline::msaa_layer::{MSAA_SAMPLES, MsaaLayer, test_hooks};
use crate::pipeline::polygon::PolygonPipeline;
use crate::primitive::polygon::GpuPolygon;

/// Edges of the square windows; 64 * 4 bytes is one unpadded row.
const LARGE: u32 = 128;
const SMALL: u32 = 64;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

type Pixels = Vec<u8>;

struct Rig {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

/// One layer and what it draws, in pixels from its corner.
struct Drawing {
    layer: MsaaLayer,
    polygons: PolygonPipeline,
    camera: CameraGpu,
    bounds: PixelRect,
}

impl Rig {
    async fn new() -> Self {
        let adapter = wgpu::Instance::default()
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .expect("an adapter");
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("signex_gfx_msaa_test_device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults(),
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                memory_hints: wgpu::MemoryHints::Performance,
                trace: wgpu::Trace::Off,
            })
            .await
            .expect("a device");
        Self { device, queue }
    }

    fn drawing(&self, [x, y, width, height]: [f32; 4], polygons: &[GpuPolygon]) -> Drawing {
        let Self { device, queue } = self;
        let uniform = CameraUniform::ortho([width, height], [0.0, 0.0], 1.0);
        let camera = CameraGpu::new(device, uniform);
        let layout = camera.bind_group_layout();
        let mut pipeline = PolygonPipeline::with_samples(device, FORMAT, layout, MSAA_SAMPLES);
        pipeline.upload(device, queue, polygons);
        Drawing {
            layer: MsaaLayer::new(device, FORMAT),
            polygons: pipeline,
            camera,
            bounds: PixelRect {
                x,
                y,
                width,
                height,
            },
        }
    }

    /// One frame of a window `px` wide and high, over blue: every layer is
    /// prepared before the first is rendered, as in iced.
    fn frame(&self, px: u32, drawings: &mut [&mut Drawing]) -> Pixels {
        for drawing in drawings.iter_mut() {
            drawing
                .layer
                .prepare(&self.device, &self.queue, drawing.bounds, [px, px]);
        }
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("signex_gfx_msaa_test_target"),
            size: wgpu::Extent3d {
                width: px,
                height: px,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("signex_gfx_msaa_test_clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLUE),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        }));
        for drawing in drawings.iter() {
            drawing
                .layer
                .render(&mut encoder, &view, [0, 0, px, px], |pass| {
                    drawing.polygons.draw(pass, drawing.camera.bind_group());
                });
        }
        for drawing in drawings.iter_mut() {
            drawing.layer.end_frame();
        }
        self.read_back(encoder, &target, px)
    }

    fn read_back(
        &self,
        mut encoder: wgpu::CommandEncoder,
        target: &wgpu::Texture,
        px: u32,
    ) -> Pixels {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("signex_gfx_msaa_test_readback"),
            size: wgpu::BufferAddress::from(px * 4 * px),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(px * 4),
                    rows_per_image: Some(px),
                },
            },
            wgpu::Extent3d {
                width: px,
                height: px,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        buffer.slice(..).map_async(wgpu::MapMode::Read, |result| {
            result.expect("the readback maps");
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the device polls");
        buffer
            .slice(..)
            .get_mapped_range()
            .expect("the readback is mapped")
            .to_vec()
    }
}

fn polygon(vertices: &[[f32; 2]], fill_color: [f32; 4]) -> GpuPolygon {
    GpuPolygon {
        holes: Vec::new(),
        vertices: vertices.to_vec(),
        fill_color,
        stroke_color: None,
        stroke_width: 0.0,
    }
}

/// Red on every pixel of any layer here.
fn everywhere() -> Vec<GpuPolygon> {
    let (from, to) = (-10.0, 300.0);
    let corners = [[from, from], [to, from], [to, to], [from, to]];
    vec![polygon(&corners, [1.0, 0.0, 0.0, 1.0])]
}

/// Two slanted translucent triangles, one over the other, and clear pixels.
fn glass() -> Vec<GpuPolygon> {
    vec![
        polygon(
            &[[3.0, 2.0], [31.0, 12.3], [9.0, 40.0]],
            [0.0, 1.0, 0.0, 0.4],
        ),
        polygon(
            &[[12.0, 4.0], [36.0, 30.0], [5.0, 21.7]],
            [1.0, 1.0, 1.0, 0.3],
        ),
    ]
}

/// The layer of a whole `LARGE` window, and one inside it off whole pixels.
const WHOLE: [f32; 4] = [0.0, 0.0, LARGE as f32, LARGE as f32];
const INSIDE: [f32; 4] = [30.5, 20.25, 40.0, 50.0];

fn attempts_of<R>(f: impl FnOnce() -> R) -> (usize, R) {
    let before = test_hooks::attempts();
    let result = f();
    (test_hooks::attempts() - before, result)
}

/// The smaller layer comes last, after one that painted everywhere.
#[test]
fn two_layers_of_one_frame_do_not_see_each_other() {
    on_gpu(async {
        let rig = Rig::new().await;
        let frame = || {
            let mut whole = rig.drawing(WHOLE, &everywhere());
            let mut inside = rig.drawing(INSIDE, &glass());
            // Alone as well, where a leftover of the other would show on blue.
            [
                rig.frame(LARGE, &mut [&mut whole, &mut inside]),
                rig.frame(LARGE, &mut [&mut inside]),
                rig.frame(LARGE, &mut [&mut whole]),
                rig.frame(LARGE, &mut [&mut inside, &mut whole]),
            ]
        };
        let (own, expected) = attempts_of(|| test_hooks::unshared(frame));
        let (shared, frames) = attempts_of(frame);
        assert_eq!((own, shared), (2, 1), "textures made");
        for (at, (got, want)) in frames.iter().zip(&expected).enumerate() {
            assert!(got == want, "frame {at}");
        }
        // The fixture shows something, and not the same thing.
        assert!(expected[0] != expected[1] && expected[0] != expected[2]);
    });
}

/// Two windows of different sizes, each a whole frame, in turn.
#[test]
fn two_windows_drawn_in_turn_do_not_see_each_other() {
    on_gpu(async {
        let rig = Rig::new().await;
        let small = [0.0, 0.0, SMALL as f32, SMALL as f32];
        let expected = test_hooks::unshared(|| {
            [
                rig.frame(LARGE, &mut [&mut rig.drawing(WHOLE, &everywhere())]),
                rig.frame(SMALL, &mut [&mut rig.drawing(small, &glass())]),
            ]
        });
        let mut one = rig.drawing(WHOLE, &everywhere());
        let mut other = rig.drawing(small, &glass());
        let (made, ()) = attempts_of(|| {
            for round in 0..5 {
                let large = rig.frame(LARGE, &mut [&mut one]);
                assert!(large == expected[0], "the large one, round {round}");
                let small = rig.frame(SMALL, &mut [&mut other]);
                assert!(small == expected[1], "the small one, round {round}");
            }
        });
        assert_eq!(made, 1, "textures made");
    });
}

/// A `prepare` that makes new textures comes between a layer's own `prepare`
/// and its `render`.
#[test]
fn a_layer_is_drawn_on_textures_a_later_layer_replaced() {
    on_gpu(async {
        let rig = Rig::new().await;
        let frames = || {
            let mut inside = rig.drawing(INSIDE, &glass());
            let mut whole = rig.drawing(WHOLE, &glass());
            let mut third = rig.drawing([5.0, 70.0, 45.0, 45.0], &glass());
            [
                rig.frame(LARGE, &mut [&mut inside, &mut whole]),
                rig.frame(LARGE, &mut [&mut inside, &mut whole, &mut third]),
            ]
        };
        let (own, expected) = attempts_of(|| test_hooks::unshared(frames));
        let (shared, got) = attempts_of(frames);
        assert_eq!((own, shared), (3, 2), "textures made");
        assert!(got == expected);
    });
}

/// As in iced, where every layer ends every frame, whoever drew it.
#[test]
fn the_textures_go_when_no_layer_has_drawn_for_a_while() {
    on_gpu(async {
        let rig = Rig::new().await;
        let mut one = rig.drawing(WHOLE, &glass());
        let mut other = rig.drawing(INSIDE, &glass());
        let expected = rig.frame(LARGE, &mut [&mut one, &mut other]);
        let place = |drawing: &mut Drawing| {
            let px = [LARGE, LARGE];
            drawing
                .layer
                .prepare(&rig.device, &rig.queue, drawing.bounds, px);
        };
        for _ in 0..1000 {
            place(&mut one);
            one.layer.end_frame();
            other.layer.end_frame();
        }
        assert!(one.layer.holds_textures(), "still in use by one");

        let frames = (1..1000).find(|_| {
            one.layer.end_frame();
            other.layer.end_frame();
            !one.layer.holds_textures()
        });
        assert!(frames.is_some_and(|frames| frames > 10), "{frames:?}");
        assert!(!other.layer.holds_textures());
        assert!(rig.frame(LARGE, &mut [&mut one, &mut other]) == expected);
    });
}

/// wgpu calls the two equal: it compares ids, and each instance has its own.
#[test]
fn layers_of_two_devices_share_nothing() {
    on_gpu(async {
        let (one, other) = (Rig::new().await, Rig::new().await);
        let (made, (first, second)) = attempts_of(|| {
            let mut first = one.drawing(WHOLE, &glass());
            let mut second = other.drawing(WHOLE, &glass());
            let frames = |first: &mut Drawing, second: &mut Drawing| {
                (
                    one.frame(LARGE, &mut [first]),
                    other.frame(LARGE, &mut [second]),
                )
            };
            frames(&mut first, &mut second);
            frames(&mut first, &mut second)
        });
        assert_eq!(made, 2, "textures made");
        assert!(first == second);
    });
}

/// The GPU's refusal is a real one, and reaches no error handler: the default
/// one panics.
#[test]
fn a_layer_that_gets_no_textures_says_so() {
    on_gpu(async {
        let rig = Rig::new().await;
        let mut drawing = rig.drawing(WHOLE, &glass());
        let place = |drawing: &mut Drawing| {
            let px = [LARGE, LARGE];
            drawing
                .layer
                .prepare(&rig.device, &rig.queue, drawing.bounds, px);
        };
        let (attempts, ()) = attempts_of(|| {
            test_hooks::refusing(|| {
                for _ in 0..100 {
                    place(&mut drawing);
                    drawing.layer.end_frame();
                }
            });
        });
        assert!(!drawing.layer.holds_textures());
        assert_eq!(drawing.layer.samples(), Some(1));
        assert_eq!(attempts, 1);
        for _ in 0..1000 {
            place(&mut drawing);
            drawing.layer.end_frame();
        }
        assert_eq!(drawing.layer.samples(), Some(MSAA_SAMPLES));
    });
}
