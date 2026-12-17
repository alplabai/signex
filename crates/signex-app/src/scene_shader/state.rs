//! A [`ScenePipeline`] as iced keeps it, and what changes it between frames:
//! built under an error scope or refused (#199, `crate::gpu_check`), the
//! samples of its layer, and the end of a frame.

use iced::wgpu;
use iced::widget::shader;
use signex_gfx::pipeline::mesh::PixelRect;
use signex_gfx::pipeline::msaa_layer::{MSAA_SAMPLES, MsaaLayer};

use super::ScenePipeline;

/// What [`SceneState`] calls its pipelines in a refusal.
const SCENE_PIPELINES: &str = "scene pipelines";

/// A [`ScenePipeline`] as iced keeps it: built, or refused by the device with
/// the reason. A refused one draws nothing, so the frame keeps the rest of the
/// window.
pub struct SceneState(pub(super) Result<ScenePipeline, String>);

impl SceneState {
    /// What iced builds for a primitive with antialiasing (a key other than 0)
    /// or without, under an error scope.
    fn new_for(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        antialias: bool,
    ) -> Self {
        Self(crate::gpu_check::build_checked(
            device,
            SCENE_PIPELINES,
            || {
                let msaa = antialias.then(|| MsaaLayer::new(device, format));
                let samples = if msaa.is_some() { MSAA_SAMPLES } else { 1 };
                ScenePipeline::build(device, queue, format, samples, msaa)
            },
        ))
    }

    /// Whether the device builds those pipelines; `Err` has the reason.
    pub(crate) fn build_for(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        antialias: bool,
    ) -> Result<(), String> {
        Self::new_for(device, queue, format, antialias).0.map(drop)
    }
}

impl shader::Pipeline for SceneState {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self::new_for(device, queue, format, false)
    }

    /// Only an antialiased primitive has a key
    /// ([`super::ScenePrimitive::antialiased`]).
    fn new_keyed(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        key: u64,
    ) -> Self {
        Self::new_for(device, queue, format, key != 0)
    }

    fn trim(&mut self) {
        if let Ok(pipeline) = &mut self.0 {
            pipeline.trim();
        }
    }
}

impl ScenePipeline {
    /// Size the layer, if there is one, for a frame that draws geometry or
    /// not; the samples it can be drawn with.
    pub(super) fn prepare_layer(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds_px: PixelRect,
        target_px: [u32; 2],
        has_geometry: bool,
    ) -> Option<u32> {
        let msaa = self.msaa.as_mut()?;
        if has_geometry {
            msaa.prepare(device, queue, bounds_px, target_px);
        } else {
            msaa.prepare_plain(bounds_px, target_px);
        }
        msaa.samples()
    }

    /// Make everything but the layer again when the layer can get no textures
    /// (1 sample), or can again. That is rare, so there is one set of
    /// pipelines, and the new buffers are filled like those of a new state.
    /// `Err`: the device refused the new pipelines, with the reason.
    pub(super) fn use_samples(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        samples: u32,
    ) -> Result<(), String> {
        if self.samples == samples {
            return Ok(());
        }
        if let Some(msaa) = self.msaa.take() {
            let format = msaa.format();
            *self = crate::gpu_check::build_checked(device, SCENE_PIPELINES, || {
                Self::build(device, queue, format, samples, Some(msaa))
            })?;
        }
        Ok(())
    }

    fn trim(&mut self) {
        // CORRECTNESS-CRITICAL, not memory hygiene. iced calls this at the end
        // of every frame and the trait's own body is a no-op
        // (`iced_wgpu::primitive::Pipeline::trim`), so omitting this override
        // is silently legal and silently wrong: `PrepareError::AtlasFull` is
        // the one error `prepare` can hit, and it is swallowed there on the
        // grounds that the next frame retries. Without this call nothing ever
        // releases atlas pages, so that failure never clears and text stays
        // gone for the rest of the session (#599 / #609).
        //
        // The instance/vertex buffers are intentionally left resident — they
        // only ever grow to the scene's high-water mark.
        self.text.trim_atlas();
        if let Some(msaa) = &mut self.msaa {
            msaa.end_frame();
        }
    }
}
