/// What a two-click tool is drawing from its anchor. The drawing tools carry
/// the width and fill their commit takes, so the preview is the object the
/// next click places (`draw/object_preview.rs`, #4142).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShapePreviewKind {
    Line {
        width: f64,
    },
    Rect {
        width: f64,
        fill: signex_types::schematic::FillType,
    },
    Circle {
        width: f64,
        fill: signex_types::schematic::FillType,
    },
    /// The Arc tool, anchored at its first click while the arc points are
    /// held.
    Arc {
        width: f64,
        fill: signex_types::schematic::FillType,
    },
    /// The Polyline tool, anchored at its last vertex while the vertices
    /// are held.
    Polyline {
        width: f64,
        fill: signex_types::schematic::FillType,
    },
    /// Measure tool: a line with a live dx / dy / distance readout.
    Measure,
    /// Harness Connector tool: the connector the second click places,
    /// drawn as a placed one (`draw/object_preview.rs`, #4142).
    HarnessConnector,
    Blanket,
    CompileMask,
    /// Place Sheet: the symbol named `sheet<stem_number>`, the name the
    /// sheets in memory leave free when the first corner went down.
    ChildSheet {
        stem_number: u32,
    },
    /// Draw Keepout: drawn as the keepout mark by the marks layer.
    Keepout,
}

/// The way a selection box was dragged, by where it ended against where it
/// started (#1257).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxDirection {
    LeftToRight,
    RightToLeft,
}

impl BoxDirection {
    /// The direction of a drag from `start_x` to `end_x` (world x grows right).
    pub fn of_drag(start_x: f64, end_x: f64) -> Self {
        if end_x < start_x {
            Self::RightToLeft
        } else {
            Self::LeftToRight
        }
    }
}

/// A finished measurement kept on the canvas until Esc or the next click.
#[derive(Debug, Clone, PartialEq)]
pub struct MeasureOverlay {
    pub a: signex_types::schematic::Point,
    pub b: signex_types::schematic::Point,
}
