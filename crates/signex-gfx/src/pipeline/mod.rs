//! Pipeline module namespace.
//!
//! CLEAN ROOM DECLARATION
//! This module was written without reference to GPL-licensed software.
//! Sources: IPC-2612-1, IEEE 315, IEC 60617, wgpu/WGSL public docs.

pub mod arc;
pub mod checked;
pub mod circle;
pub mod glyph;
pub mod glyph_mesh;
pub mod grid;
pub(crate) mod growth;
pub mod held_weight;
pub mod line;
pub mod mesh;
pub mod msaa_layer;
pub mod ordered;
pub mod polygon;
pub mod text;
mod text_cache;
pub mod text_measure;

/// The multisample state of a pipeline for a target with `samples` samples.
fn multisample(samples: u32) -> wgpu::MultisampleState {
    wgpu::MultisampleState {
        count: samples,
        ..wgpu::MultisampleState::default()
    }
}

/// Tells the line, circle, arc and polygon shaders of such a target (their
/// `MULTISAMPLED`).
fn shader_options(samples: u32) -> wgpu::PipelineCompilationOptions<'static> {
    const MULTISAMPLED: &[(&str, f64)] = &[("MULTISAMPLED", 1.0)];
    wgpu::PipelineCompilationOptions {
        constants: if samples > 1 { MULTISAMPLED } else { &[] },
        ..wgpu::PipelineCompilationOptions::default()
    }
}
