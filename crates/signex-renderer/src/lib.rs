//! View-level renderer bridge crate.
//!
//! CLEAN ROOM DECLARATION
//! This module was written without reference to GPL-licensed software.
//! Sources: IPC-2612-1, IEEE 315, IEC 60617, wgpu/WGSL public docs.

pub mod board3d;
mod marker_shape;
pub mod pcb;
pub mod pcb3d;
pub mod scene_svg;
pub mod schematic;
pub mod theme;
