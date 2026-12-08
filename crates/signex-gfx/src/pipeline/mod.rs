//! Pipeline module namespace.
//!
//! CLEAN ROOM DECLARATION
//! This module was written without reference to GPL-licensed software.
//! Sources: IPC-2612-1, IEEE 315, IEC 60617, wgpu/WGSL public docs.

pub mod arc;
pub mod circle;
pub mod glyph;
pub mod glyph_mesh;
pub mod grid;
pub(crate) mod growth;
pub mod line;
pub mod mesh;
pub mod msaa_layer;
pub mod ordered;
pub mod polygon;
pub mod text;
mod text_cache;
pub mod text_measure;
