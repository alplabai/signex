//! The glyph pipeline, rendered and read back (#3590).

use super::on_gpu;
use crate::pipeline::glyph::{GlyphPipeline, GlyphStage};
use crate::pipeline::glyph_mesh::{OutlineCommand, REF_EM_PX};
use crate::pipeline::mesh::PixelRect;
use crate::primitive::glyph::{GlyphFrame, GlyphText};
use crate::primitive::text::TextSizePolicy;

/// Edge of the square target; 64 * 4 bytes is one unpadded row.
const PX: u32 = 64;
/// Of the test texts, at [`SCALE`].
const EM_PX: f32 = 32.0;
const SCALE: f32 = 16.0;

const WHITE: [f32; 4] = [1.0; 4];
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

type Pixels = Vec<u8>;

struct Rig {
    device: wgpu::Device,
    queue: wgpu::Queue,
    target: wgpu::Texture,
    pipeline: GlyphPipeline<u32>,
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
                label: Some("signex_gfx_glyph_test_device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults(),
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                memory_hints: wgpu::MemoryHints::Performance,
                trace: wgpu::Trace::Off,
            })
            .await
            .expect("a device");
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("signex_gfx_glyph_test_target"),
            size: wgpu::Extent3d {
                width: PX,
                height: PX,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let pipeline = GlyphPipeline::new(&device, FORMAT);
        Self {
            device,
            queue,
            target,
            pipeline,
        }
    }

    /// One frame over blue, inside `clip`, the way iced draws a primitive.
    fn draw(
        &mut self,
        frame: &GlyphFrame,
        clip: [u32; 4],
        revision: u64,
        stage: impl FnOnce(&mut GlyphStage<u32>),
    ) -> Pixels {
        self.pipeline
            .prepare(&self.device, &self.queue, frame, revision, stage);
        let view = self
            .target
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let drawn = {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("signex_gfx_glyph_test_pass"),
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
            });
            let bounds = frame.bounds;
            // iced does not draw a primitive with no size.
            if bounds.width > 0.0 {
                pass.set_viewport(bounds.x, bounds.y, bounds.width, bounds.height, 0.0, 1.0);
            }
            pass.set_scissor_rect(clip[0], clip[1], clip[2], clip[3]);
            self.pipeline.draw(&mut pass)
        };
        if !drawn {
            self.pipeline.render(&mut encoder, &view, clip);
        }
        self.read_back(encoder)
    }

    /// [`Self::draw`] on the whole target.
    fn frame(
        &mut self,
        frame: &GlyphFrame,
        revision: u64,
        stage: impl FnOnce(&mut GlyphStage<u32>),
    ) -> Pixels {
        self.draw(frame, [0, 0, PX, PX], revision, stage)
    }

    fn read_back(&self, mut encoder: wgpu::CommandEncoder) -> Pixels {
        let bytes_per_row = PX * 4;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("signex_gfx_glyph_test_readback"),
            size: wgpu::BufferAddress::from(bytes_per_row * PX),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(PX),
                },
            },
            wgpu::Extent3d {
                width: PX,
                height: PX,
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

/// The whole target, [`SCALE`] px/mm, world (0, 0) in the middle.
fn view(antialias: bool) -> GlyphFrame {
    let size = PX as f32;
    GlyphFrame {
        bounds: PixelRect {
            x: 0.0,
            y: 0.0,
            width: size,
            height: size,
        },
        target_px: [PX, PX],
        offset_px: [size / 2.0; 2],
        scale_px_per_mm: SCALE,
        size: TextSizePolicy::UNCLAMPED,
        antialias,
    }
}

/// A rectangle from the pen, in em.
fn push_rect(stage: &mut GlyphStage<u32>, key: u32, text: &GlyphText, size_em: [f32; 2]) {
    let [w, h] = size_em.map(|v| v * REF_EM_PX);
    let glyph = stage.intern(&key, || {
        [
            OutlineCommand::MoveTo([0.0, 0.0]),
            OutlineCommand::LineTo([w, 0.0]),
            OutlineCommand::LineTo([w, h]),
            OutlineCommand::LineTo([0.0, h]),
            OutlineCommand::Close,
        ]
        .into()
    });
    stage.push(text, [(glyph, [0.0, 0.0])]);
}

/// A text at `px` from the middle of [`view`].
fn text(px: [f32; 2], color: [f32; 4]) -> GlyphText {
    GlyphText {
        anchor_mm: px.map(|v| v / SCALE),
        rotation: 0.0,
        em_mm: EM_PX / SCALE,
        color,
    }
}

/// The pixel `px` from the middle of [`view`].
fn at(pixels: &[u8], px: [f32; 2]) -> [u8; 3] {
    let [x, y] = px.map(|v| (v + PX as f32 / 2.0).floor() as usize);
    let offset = (y * PX as usize + x) * 4;
    [pixels[offset], pixels[offset + 1], pixels[offset + 2]]
}

const LIT: [u8; 3] = [255, 255, 255];
const CLEAR: [u8; 3] = [0, 0, 255];

#[test]
fn a_glyph_turns_clockwise_about_its_anchor() {
    on_gpu(async {
        let mut rig = Rig::new().await;
        let mut revision = 0;
        for antialias in [false, true] {
            for degrees in [0.0_f32, 90.0, 180.0, 270.0, 37.0] {
                let rotation = degrees.to_radians();
                let (sin, cos) = rotation.sin_cos();
                let turned = |[x, y]: [f32; 2]| [x * cos - y * sin, x * sin + y * cos];
                revision += 1;
                // 16 x 8 px right of and below the anchor.
                let pixels = rig.frame(&view(antialias), revision, |stage| {
                    let text = GlyphText {
                        rotation,
                        ..text([0.0, 0.0], WHITE)
                    };
                    push_rect(stage, 1, &text, [0.5, 0.25]);
                });
                let case = format!("{degrees} degrees, antialias {antialias}");
                assert_eq!(at(&pixels, turned([8.0, 4.0])), LIT, "{case}");
                assert_eq!(at(&pixels, turned([13.0, 4.0])), LIT, "{case}");
                for outside in [[8.0, -4.0], [-8.0, 4.0], [-8.0, -4.0], [8.0, 13.0]] {
                    assert_eq!(at(&pixels, turned(outside)), CLEAR, "{case} {outside:?}");
                }
            }
        }
    });
}

#[test]
fn only_the_antialiased_frame_has_edges_between_the_colours() {
    on_gpu(async {
        let mut rig = Rig::new().await;
        for antialias in [false, true] {
            let pixels = rig.frame(&view(antialias), 1, |stage| {
                let text = GlyphText {
                    rotation: 0.3,
                    ..text([0.0, 0.0], WHITE)
                };
                push_rect(stage, 1, &text, [0.5, 0.5]);
            });
            let reds = || pixels.iter().step_by(4);
            assert!(reds().any(|&red| red == 255), "antialias {antialias}");
            let blended = reds().filter(|&&red| red != 0 && red != 255).count();
            assert_eq!(blended > 0, antialias, "{blended} blended pixels");
        }
    });
}

/// Both paths blend a translucent glyph over the target the same way.
#[test]
fn a_translucent_glyph_blends_alike_with_and_without_msaa() {
    on_gpu(async {
        let mut rig = Rig::new().await;
        for antialias in [false, true] {
            let pixels = rig.frame(&view(antialias), 1, |stage| {
                let orange = text([0.0, 0.0], [1.0, 0.5, 0.0, 0.5]);
                push_rect(stage, 1, &orange, [0.5, 0.5]);
            });
            // Half of (255, 128, 0) over half of the blue.
            for (got, expected) in at(&pixels, [8.0, 8.0]).into_iter().zip([128, 64, 128]) {
                assert!(got.abs_diff(expected) <= 2, "{got} against {expected}");
            }
        }
    });
}

/// Glyph 1 is on top in the scene though it sorts first.
#[test]
fn an_overlapping_text_of_another_colour_stays_on_top() {
    on_gpu(async {
        let mut rig = Rig::new().await;
        for antialias in [false, true] {
            let pixels = rig.frame(&view(antialias), 1, |stage| {
                // Off screen; it gives glyph 1 the lower id.
                push_rect(stage, 1, &text([900.0, 0.0], WHITE), [0.5, 0.5]);
                let red = text([0.0, 0.0], [1.0, 0.0, 0.0, 1.0]);
                push_rect(stage, 2, &red, [0.5, 0.25]);
                push_rect(stage, 1, &text([0.0, 0.0], WHITE), [0.5, 0.5]);
            });
            assert_eq!(at(&pixels, [8.0, 4.0]), LIT, "antialias {antialias}");
        }
    });
}

#[test]
fn a_pan_and_a_size_clamp_need_no_new_texts() {
    on_gpu(async {
        let mut rig = Rig::new().await;
        for antialias in [false, true] {
            rig.frame(&view(antialias), 1, |stage| {
                push_rect(stage, 1, &text([0.0, 0.0], WHITE), [0.5, 0.5]);
            });
            let panned = GlyphFrame {
                offset_px: [8.0, 8.0],
                ..view(antialias)
            };
            let pixels = rig.frame(&panned, 1, |_| panic!("staged again"));
            assert_eq!(at(&pixels, [-20.0, -20.0]), LIT);
            assert_eq!(at(&pixels, [8.0, 8.0]), CLEAR);

            // 16 px wide at true size, 4 px under an 8 px ceiling.
            let small = GlyphFrame {
                size: TextSizePolicy::new(1.0, 8.0),
                ..view(antialias)
            };
            let pixels = rig.frame(&small, 1, |_| panic!("staged again"));
            assert_eq!(at(&pixels, [2.0, 2.0]), LIT);
            assert_eq!(at(&pixels, [8.0, 8.0]), CLEAR);
        }
    });
}

/// A widget off the origin, at a fractional pixel, cut by a clip.
#[test]
fn the_layer_lands_on_the_widget_and_inside_the_clip() {
    on_gpu(async {
        let mut rig = Rig::new().await;
        for antialias in [false, true] {
            let frame = GlyphFrame {
                bounds: PixelRect {
                    x: 20.5,
                    y: 10.25,
                    width: 40.0,
                    height: 50.0,
                },
                offset_px: [4.0, 8.0],
                ..view(antialias)
            };
            // The glyph covers 24.5..40.5 by 18.25..34.25; the clip ends at 32.
            let pixels = rig.draw(&frame, [22, 12, 10, 40], 1, |stage| {
                push_rect(stage, 1, &text([0.0, 0.0], WHITE), [0.5, 0.5]);
            });
            let absolute = |x: f32, y: f32| at(&pixels, [x - 32.0, y - 32.0]);
            assert_eq!(absolute(26.0, 20.0), LIT, "antialias {antialias}");
            assert_eq!(absolute(31.0, 32.0), LIT, "antialias {antialias}");
            assert_eq!(absolute(23.0, 20.0), CLEAR, "left of the glyph");
            assert_eq!(absolute(26.0, 16.0), CLEAR, "above the glyph");
            assert_eq!(absolute(33.0, 20.0), CLEAR, "past the clip");
        }
    });
}

/// The mesh buffers: a first upload, one that appends, and those after a
/// reset of the cache.
#[test]
fn later_mesh_uploads_keep_every_glyph_drawn() {
    on_gpu(async {
        let mut rig = Rig::new().await;
        let left = text([-24.0, -8.0], WHITE);
        let right = text([8.0, -8.0], WHITE);
        let (on_left, on_right) = ([-16.0, 0.0], [16.0, 0.0]);

        let pixels = rig.frame(&view(false), 1, |stage| {
            push_rect(stage, 1, &left, [0.5, 0.5]);
        });
        assert_eq!((at(&pixels, on_left), at(&pixels, on_right)), (LIT, CLEAR));

        let pixels = rig.frame(&view(false), 2, |stage| {
            push_rect(stage, 1, &left, [0.5, 0.5]);
            push_rect(stage, 2, &right, [0.5, 0.45]);
        });
        assert_eq!((at(&pixels, on_left), at(&pixels, on_right)), (LIT, LIT));
        assert_eq!(rig.pipeline.mesh_generation(), 0);

        // More glyphs than the cache holds, all but two of them off screen.
        let pixels = rig.frame(&view(false), 3, |stage| {
            push_rect(stage, 1, &left, [0.5, 0.5]);
            for key in 3..16 * 1024 + 3 {
                push_rect(stage, key, &text([900.0, 0.0], WHITE), [0.5, 0.5]);
            }
            push_rect(stage, 2, &right, [0.5, 0.45]);
        });
        assert_eq!(rig.pipeline.mesh_generation(), 1);
        assert_eq!((at(&pixels, on_left), at(&pixels, on_right)), (LIT, LIT));

        let pixels = rig.frame(&view(false), 4, |stage| {
            push_rect(stage, 1_000_000, &left, [0.5, 0.4]);
            push_rect(stage, 2, &right, [0.5, 0.45]);
        });
        assert_eq!(rig.pipeline.mesh_generation(), 2);
        assert_eq!((at(&pixels, on_left), at(&pixels, on_right)), (LIT, LIT));
    });
}

/// Only the claim goes: the shared textures stay until no layer has needed
/// them for 120 frames (`msaa_sharing::the_textures_go_when_no_layer_has_drawn_for_a_while`).
#[test]
fn a_frame_with_no_text_releases_its_claim_on_the_msaa_textures() {
    on_gpu(async {
        let mut rig = Rig::new().await;
        for (antialias, revision, holds) in [(true, 1, true), (true, 2, false), (true, 3, true)] {
            rig.frame(&view(antialias), revision, |stage| {
                if holds {
                    push_rect(stage, 1, &text([0.0, 0.0], WHITE), [0.5, 0.5]);
                }
            });
            assert_eq!(rig.pipeline.holds_msaa_textures(), holds, "{revision}");
        }
        let pixels = rig.frame(&view(true), 3, |_| panic!("staged again"));
        assert_eq!(at(&pixels, [8.0, 8.0]), LIT);
        rig.frame(&view(false), 3, |_| panic!("staged again"));
        assert!(!rig.pipeline.holds_msaa_textures());
    });
}

#[test]
fn a_widget_with_no_pixels_releases_its_claim_on_the_msaa_textures() {
    on_gpu(async {
        let mut rig = Rig::new().await;
        for (width, holds) in [(PX as f32, true), (0.0, false), (PX as f32, true)] {
            let mut frame = view(true);
            frame.bounds.width = width;
            rig.frame(&frame, 1, |stage| {
                push_rect(stage, 1, &text([0.0, 0.0], WHITE), [0.5, 0.5]);
            });
            assert_eq!(rig.pipeline.holds_msaa_textures(), holds, "{width}");
        }
    });
}

#[test]
fn glyphs_that_get_no_msaa_textures_are_drawn_without() {
    use crate::pipeline::msaa_layer::test_hooks;
    on_gpu(async {
        let mut rig = Rig::new().await;
        let mut draw = |antialias, revision| {
            rig.frame(&view(antialias), revision, |stage| {
                let glass = GlyphText {
                    rotation: 0.3,
                    ..text([0.0, 0.0], [1.0, 0.5, 0.0, 0.5])
                };
                push_rect(stage, 1, &glass, [0.5, 0.5]);
            })
        };
        let plain = draw(false, 1);
        let before = test_hooks::attempts();
        let refused = test_hooks::refusing(|| [2, 3].map(|revision| draw(true, revision)));
        assert!(refused.iter().all(|pixels| *pixels == plain));
        assert_eq!(test_hooks::attempts() - before, 1);
    });
}

/// wgpu panics on a validation error, so these only have to return.
#[test]
fn a_widget_with_no_pixels_draws_nothing() {
    on_gpu(async {
        let mut rig = Rig::new().await;
        for (x, width) in [(10.0, 0.0), (200.0, 40.0), (-90.0, 40.0)] {
            let frame = GlyphFrame {
                bounds: PixelRect {
                    x,
                    y: 0.0,
                    width,
                    height: PX as f32,
                },
                ..view(true)
            };
            let pixels = rig.frame(&frame, 1, |stage| {
                push_rect(stage, 1, &text([-32.0, 0.0], WHITE), [0.5, 0.5]);
            });
            assert!(pixels.iter().step_by(4).all(|&red| red == 0), "{x}");
        }
        // The text is there: with an empty clip it stays out, else it shows.
        let clipped = rig.draw(&view(true), [0, 0, 0, 0], 1, |_| ());
        assert_eq!(at(&clipped, [-24.0, 8.0]), CLEAR);
        let shown = rig.frame(&view(true), 1, |_| ());
        assert_eq!(at(&shown, [-24.0, 8.0]), LIT);
    });
}
