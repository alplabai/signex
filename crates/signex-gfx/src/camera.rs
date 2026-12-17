//! Camera uniform definitions for 2D and 3D views.
//!
//! CLEAN ROOM DECLARATION
//! This module was written without reference to GPL-licensed software.
//! Sources: IPC-2612-1, IEEE 315, IEC 60617, wgpu/WGSL public docs.

use wgpu::util::DeviceExt;

/// Shared camera uniform uploaded once per frame.
///
/// The layout is mirrored by the `Camera` struct in every `shader/*.wgsl`, and
/// the two must agree byte for byte: `view_proj` 64, `viewport` 8,
/// `mm_per_px` 4, the two feature floors 8, then 12 of padding to the 16-byte
/// alignment a uniform block requires — 96 bytes total.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraUniform {
    pub view_proj: [[f32; 4]; 4],
    pub viewport: [f32; 2],
    pub mm_per_px: f32,
    /// Thinnest a stroke may render, in **screen pixels**. `0.0` disables the
    /// floor. See [`Self::with_min_feature_px`].
    pub min_stroke_px: f32,
    /// Smallest a circle may render, in **screen pixels**. `0.0` disables it.
    pub min_radius_px: f32,
    /// Padding to the 16-byte alignment; `_pad[0]` carries the device pixels
    /// per logical pixel a screen-width line is drawn at (`line.wgsl` reads
    /// it as `device_px_per_logical_px`, 0 counts as 1). See
    /// [`Self::with_device_scale`].
    pub _pad: [f32; 3],
}

impl CameraUniform {
    /// Build an orthographic camera for 2D views.
    ///
    /// Feature floors default to off; a surface that wants them adds
    /// [`Self::with_min_feature_px`].
    pub fn ortho(viewport_px: [f32; 2], offset_mm: [f32; 2], scale_px_per_mm: f32) -> Self {
        let width_mm = viewport_px[0] / scale_px_per_mm;
        let height_mm = viewport_px[1] / scale_px_per_mm;

        let left = offset_mm[0];
        let right = left + width_mm;
        let top = offset_mm[1];
        let bottom = top + height_mm;

        #[expect(
            deprecated,
            reason = "glam::camera's replacement rounds tx/ty differently; kept bit-identical (#3969)"
        )]
        let proj = glam::Mat4::orthographic_rh_gl(left, right, bottom, top, -1.0, 1.0);

        Self {
            view_proj: proj.to_cols_array_2d(),
            viewport: viewport_px,
            mm_per_px: 1.0 / scale_px_per_mm,
            min_stroke_px: 0.0,
            min_radius_px: 0.0,
            _pad: [0.0; 3],
        }
    }

    /// An orthographic camera for a view turned on screen (#2316): the
    /// mapping `screen_px = rotation(world_mm) * scale + offset_px`, the one
    /// the CPU canvas applies, then pixels to clip space. With no turn this is
    /// [`Self::ortho`] at `offset_mm = -offset_px / scale`.
    pub fn ortho_turned(
        viewport_px: [f32; 2],
        offset_px: [f32; 2],
        scale_px_per_mm: f32,
        rotation: crate::view_rotation::ViewRotation,
    ) -> Self {
        let [cos, sin] = rotation.factors();
        let (sx, sy) = (2.0 / viewport_px[0], -2.0 / viewport_px[1]);
        let s = scale_px_per_mm;
        // Seen from below (#2394) world x is negated before the turn.
        let m = if rotation.is_mirrored() { -1.0 } else { 1.0 };
        let view_proj = glam::Mat4::from_cols(
            glam::Vec4::new(m * sx * s * cos, m * sy * s * sin, 0.0, 0.0),
            glam::Vec4::new(-sx * s * sin, sy * s * cos, 0.0, 0.0),
            // `orthographic_rh_gl` with near -1, far 1 sends z to -z.
            glam::Vec4::new(0.0, 0.0, -1.0, 0.0),
            glam::Vec4::new(sx * offset_px[0] - 1.0, sy * offset_px[1] + 1.0, 0.0, 1.0),
        );
        Self {
            view_proj: view_proj.to_cols_array_2d(),
            viewport: viewport_px,
            mm_per_px: 1.0 / scale_px_per_mm,
            min_stroke_px: 0.0,
            min_radius_px: 0.0,
            _pad: [0.0; 3],
        }
    }

    /// Keep thin geometry legible when zoomed out, the way the CPU replays do.
    ///
    /// Both CPU paths clamp in screen space — the schematic to 0.6 px and the
    /// PCB to 0.5 px for strokes, both to 0.5 px for circle radii — so
    /// world-space geometry never fades below a readable width. The GPU had no
    /// equivalent, which is why thin traces and junction dots thinned toward
    /// nothing as you zoomed out on the shader path (#645).
    ///
    /// The floors travel in the uniform rather than as shader constants
    /// because they differ per surface, and because `mm_per_px` is already the
    /// conversion the shaders need: a floor of `p` pixels is `p * mm_per_px`
    /// world millimetres at the current zoom.
    ///
    /// Does **not** reach polygon outlines. Those are expanded into triangles
    /// at upload time (`pipeline::polygon::append_stroke`), before any camera
    /// exists, so the shader never sees a stroke width to clamp. Giving them a
    /// floor means either handing the scale to `upload` — which would make the
    /// scene camera-dependent, the very property the GPU path exists to avoid
    /// — or moving stroke expansion into the shader. That is a design call,
    /// not an oversight; recorded on #645.
    #[must_use]
    pub fn with_min_feature_px(mut self, min_stroke_px: f32, min_radius_px: f32) -> Self {
        self.min_stroke_px = min_stroke_px.max(0.0);
        self.min_radius_px = min_radius_px.max(0.0);
        self
    }

    /// The device pixels per logical pixel of the target, for lines whose
    /// width is in logical pixels (`LineSegment::STYLE_SCREEN_WIDTH`, #3983).
    #[must_use]
    pub fn with_device_scale(mut self, device_px_per_logical_px: f32) -> Self {
        self._pad[0] = device_px_per_logical_px.max(0.0);
        self
    }

    /// Build a perspective camera for future 3D views.
    pub fn perspective(
        viewport_px: [f32; 2],
        eye: glam::Vec3,
        target: glam::Vec3,
        fov_rad: f32,
    ) -> Self {
        let aspect = if viewport_px[1] > 0.0 {
            viewport_px[0] / viewport_px[1]
        } else {
            1.0
        };

        let view = glam::camera::rh::view::look_at_mat4(eye, target, glam::Vec3::Y);
        #[expect(
            deprecated,
            reason = "glam::camera's replacement rounds the focal term differently; kept bit-identical (#3969)"
        )]
        let proj = glam::Mat4::perspective_rh_gl(fov_rad, aspect, 0.01, 10_000.0);
        let view_proj = proj * view;

        Self {
            view_proj: view_proj.to_cols_array_2d(),
            viewport: viewport_px,
            // A perspective view has no single mm-per-pixel — it varies with
            // depth — so the screen-space feature floors, which are derived
            // from it, are meaningless here and stay off.
            mm_per_px: 0.0,
            min_stroke_px: 0.0,
            min_radius_px: 0.0,
            _pad: [0.0; 3],
        }
    }
}

/// GPU resources for the shared camera uniform.
pub struct CameraGpu {
    buffer: wgpu::Buffer,
    bind_group_layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
}

impl CameraGpu {
    pub fn new(device: &wgpu::Device, initial: CameraUniform) -> Self {
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("signex_gfx_camera_uniform"),
            contents: bytemuck::bytes_of(&initial),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("signex_gfx_camera_layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("signex_gfx_camera_bind_group"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });

        Self {
            buffer,
            bind_group_layout,
            bind_group,
        }
    }

    pub fn update(&self, queue: &wgpu::Queue, camera: CameraUniform) {
        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&camera));
    }

    pub fn bind_group_layout(&self) -> &wgpu::BindGroupLayout {
        &self.bind_group_layout
    }

    pub fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_rotation::ViewRotation;

    fn clip(camera: &CameraUniform, world: [f32; 2]) -> [f32; 2] {
        let m = glam::Mat4::from_cols_array_2d(&camera.view_proj);
        let p = m * glam::Vec4::new(world[0], world[1], 0.0, 1.0);
        [p.x, p.y]
    }

    /// With no turn the turned camera is the plain one.
    #[test]
    fn an_unturned_camera_matches_ortho() {
        let (vp, offset, scale) = ([800.0, 600.0], [80.0, -40.0], 4.0);
        let plain = CameraUniform::ortho(vp, [-offset[0] / scale, -offset[1] / scale], scale);
        let turned = CameraUniform::ortho_turned(vp, offset, scale, ViewRotation::IDENTITY);
        for (a, b) in plain
            .view_proj
            .iter()
            .flatten()
            .zip(turned.view_proj.iter().flatten())
        {
            assert!(
                (a - b).abs() < 1e-5,
                "{:?} vs {:?}",
                plain.view_proj,
                turned.view_proj
            );
        }
    }

    /// A world point lands where the CPU mapping puts it on screen.
    #[test]
    fn a_turned_camera_follows_the_screen_mapping() {
        let (vp, offset, scale) = ([800.0, 600.0], [400.0, 300.0], 2.0);
        let rotation = ViewRotation::from_degrees(37.0);
        let camera = CameraUniform::ortho_turned(vp, offset, scale, rotation);
        let world = [25.0, -10.0];
        let turned = rotation.apply(world);
        let screen = [turned[0] * scale + offset[0], turned[1] * scale + offset[1]];
        let want = [2.0 * screen[0] / vp[0] - 1.0, 1.0 - 2.0 * screen[1] / vp[1]];
        let got = clip(&camera, world);
        assert!((got[0] - want[0]).abs() < 1e-5 && (got[1] - want[1]).abs() < 1e-5);
    }

    /// #2394: a view seen from below maps as the CPU mapping does.
    #[test]
    fn a_mirrored_camera_follows_the_screen_mapping() {
        let (vp, offset, scale) = ([800.0, 600.0], [400.0, 300.0], 2.0);
        let rotation = ViewRotation::from_degrees(90.0).with_mirror(true);
        let camera = CameraUniform::ortho_turned(vp, offset, scale, rotation);
        let world = [25.0, -10.0];
        let turned = rotation.apply(world);
        let screen = [turned[0] * scale + offset[0], turned[1] * scale + offset[1]];
        let want = [2.0 * screen[0] / vp[0] - 1.0, 1.0 - 2.0 * screen[1] / vp[1]];
        let got = clip(&camera, world);
        assert!((got[0] - want[0]).abs() < 1e-5 && (got[1] - want[1]).abs() < 1e-5);
    }
}
