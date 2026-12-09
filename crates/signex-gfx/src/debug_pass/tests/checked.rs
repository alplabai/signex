//! GPU state built under an error scope (#199): what a driver refuses is the
//! caller's to handle.

use super::on_gpu;
use crate::pipeline::checked::{checked, checked_pipelines, test_hooks};
use crate::pipeline::glyph::GlyphPipeline;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

async fn device() -> wgpu::Device {
    let adapter = wgpu::Instance::default()
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        })
        .await
        .expect("an adapter");
    let (device, _queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("signex_gfx_checked_test_device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        })
        .await
        .expect("a device");
    // What escapes a scope fails the test, not the process.
    device.on_uncaptured_error(std::sync::Arc::new(|error| {
        panic!("an error escaped its scope: {error}");
    }));
    device
}

/// A shader the device refuses, as a driver may refuse one of ours.
fn refused_shader(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("signex_gfx_refused_shader"),
        source: wgpu::ShaderSource::Wgsl("@vertex fn vs_main() -> vec4<f32> {}".into()),
    })
}

#[test]
fn a_refused_shader_is_the_callers_error() {
    on_gpu(async {
        let device = device().await;
        let error = checked(&device, || refused_shader(&device)).err();
        assert!(
            matches!(error, Some(wgpu::Error::Validation { .. })),
            "{error:?}"
        );
    });
}

#[test]
fn what_the_device_accepts_is_handed_over() {
    on_gpu(async {
        let device = device().await;
        let built = checked(&device, || GlyphPipeline::<u32>::new(&device, FORMAT));
        assert!(built.is_ok());
    });
}

#[test]
fn a_test_can_make_the_pipelines_of_a_mount_fail() {
    on_gpu(async {
        let device = device().await;
        let refused = test_hooks::failing(|| {
            checked_pipelines(&device, || GlyphPipeline::<u32>::new(&device, FORMAT))
        });
        assert!(refused.is_err());
        // Only inside `failing`, and only for the pipelines of a mount.
        assert!(checked_pipelines(&device, || GlyphPipeline::<u32>::new(&device, FORMAT)).is_ok());
        assert!(test_hooks::failing(|| checked(&device, || ())).is_ok());
    });
}
