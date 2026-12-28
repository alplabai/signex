//! Fields of free arcs, free pads, board strings and dimensions (#2373),
//! each set on every selected item as one [`BoardCommand::ReplaceItems`].
//! Positions and angles are the model's: the app turns what the user typed
//! from the board origin (Y up) into these.

use signex_types::format::pcb_layer_token;
use signex_types::pcb::{BoardText, Pad, PcbBoard, Point};
use signex_types::pcb_arc::{ArcSweep, TrackArc};
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_kind::DimensionKind;
use signex_types::pcb_dimension_value::DatumAxis;
use signex_types::pcb_end_cap::EndCap;
use signex_types::pcb_free::free_pad_frame;
use signex_types::pcb_layer::PcbLayer;
use uuid::Uuid;

use super::dimension_style::{DimensionStyleEdit, apply_style};
use super::pad::{PadEdit, apply as apply_pad};
use super::{PrimitiveEditRefusal, finite};
use crate::pcb::{BoardCommand, BoardItem};

/// An arc as its circle and the angles it runs between, in degrees: from
/// `from_deg` up to `to_deg` as the model's angle rises (clockwise on
/// screen, where y grows down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArcSpan {
    pub center: Point,
    pub radius: f64,
    pub from_deg: f64,
    pub to_deg: f64,
}

/// `radians` as degrees in [0, 360). `rem_euclid` of a tiny negative angle
/// rounds up to 360.0 itself, which is 0.
fn degrees(radians: f64) -> f64 {
    let deg = radians.to_degrees().rem_euclid(360.0);
    if deg >= 360.0 { 0.0 } else { deg }
}

impl ArcSpan {
    /// The span of `arc`; `None` for one with no circle.
    pub fn of(arc: &TrackArc) -> Option<Self> {
        let sweep = arc.sweep()?;
        let (from, to) = if sweep.sweep >= 0.0 {
            (sweep.start_angle, sweep.start_angle + sweep.sweep)
        } else {
            (sweep.start_angle + sweep.sweep, sweep.start_angle)
        };
        Some(Self {
            center: sweep.center,
            radius: sweep.radius,
            from_deg: degrees(from),
            to_deg: degrees(to),
        })
    }

    /// The start, a point on the arc and the end; `None` for a span with no
    /// turn or radius.
    fn three_points(self) -> Option<(Point, Point, Point)> {
        let turn = (self.to_deg - self.from_deg).rem_euclid(360.0);
        if turn == 0.0 || !(self.radius.is_finite() && self.radius > 0.0) {
            return None;
        }
        let sweep = ArcSweep {
            center: self.center,
            radius: self.radius,
            start_angle: self.from_deg.to_radians(),
            sweep: turn.to_radians(),
        };
        Some(sweep.three_points())
    }
}

/// One field of the selected arcs, set to an absolute value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ArcEdit {
    CenterX(f64),
    CenterY(f64),
    Radius(f64),
    FromAngle(f64),
    ToAngle(f64),
    Width(f64),
    /// A copper layer keeps the net; any other layer drops it.
    Layer(PcbLayer),
    /// 0 is no net.
    Net(u32),
    /// How the arc ends (#2575).
    EndCap(EndCap),
}

/// The command setting `edit` on every arc in `arcs`. Refused when an arc
/// is locked (#2582).
pub fn arc_edit_command(
    board: &PcbBoard,
    arcs: &[Uuid],
    edit: ArcEdit,
) -> Result<Option<BoardCommand>, PrimitiveEditRefusal> {
    let found = find_all(&board.free.arcs, arcs, |a| a.uuid)?;
    refuse_locked(&found, |a| a.locked)?;
    replace_each(found, BoardItem::Arc, |arc| apply_arc(arc, edit))
}

/// `edit` applied to `arc`: the edit of a placed arc and of the one the
/// Arc tool is about to place.
pub fn apply_arc(arc: &mut TrackArc, edit: ArcEdit) -> Result<(), PrimitiveEditRefusal> {
    let shaped =
        |arc: &mut TrackArc, change: &dyn Fn(&mut ArcSpan)| -> Result<(), PrimitiveEditRefusal> {
            let mut span = ArcSpan::of(arc).ok_or(PrimitiveEditRefusal::NoArc)?;
            change(&mut span);
            let (start, mid, end) = span.three_points().ok_or(PrimitiveEditRefusal::NoArc)?;
            (arc.start, arc.mid, arc.end) = (start, mid, end);
            Ok(())
        };
    match edit {
        ArcEdit::CenterX(x) => {
            let span = ArcSpan::of(arc).ok_or(PrimitiveEditRefusal::NoArc)?;
            let dx = finite(x)? - span.center.x;
            for p in [&mut arc.start, &mut arc.mid, &mut arc.end] {
                p.x += dx;
            }
        }
        ArcEdit::CenterY(y) => {
            let span = ArcSpan::of(arc).ok_or(PrimitiveEditRefusal::NoArc)?;
            let dy = finite(y)? - span.center.y;
            for p in [&mut arc.start, &mut arc.mid, &mut arc.end] {
                p.y += dy;
            }
        }
        ArcEdit::Radius(r) => {
            let r = finite(r)?;
            shaped(arc, &|span: &mut ArcSpan| span.radius = r)?;
        }
        ArcEdit::FromAngle(deg) => {
            let deg = finite(deg)?;
            shaped(arc, &|span: &mut ArcSpan| span.from_deg = deg)?;
        }
        ArcEdit::ToAngle(deg) => {
            let deg = finite(deg)?;
            shaped(arc, &|span: &mut ArcSpan| span.to_deg = deg)?;
        }
        ArcEdit::Width(w) => arc.width = finite(w)?,
        ArcEdit::Layer(layer) => {
            arc.layer = pcb_layer_token(layer);
            if !layer.is_copper() {
                arc.net = 0;
            }
        }
        ArcEdit::Net(net) => {
            let copper = arc.pcb_layer().is_some_and(PcbLayer::is_copper);
            arc.net = if copper { net } else { 0 };
        }
        ArcEdit::EndCap(cap) => arc.end_cap = cap,
    }
    Ok(())
}

/// One field of the selected strings, set to an absolute value.
#[derive(Debug, Clone, PartialEq)]
pub enum TextEdit {
    Text(String),
    X(f64),
    Y(f64),
    Height(f64),
    Rotation(f64),
    Layer(PcbLayer),
    /// The TrueType family (#4383); blank is the stroke font.
    Font(String),
    Bold(bool),
    Italic(bool),
    Inverted(bool),
    /// The inverted box's margin around the glyphs, mm; None returns to
    /// the default share of the height and removes the key.
    InvertedMargin(Option<f64>),
}

/// The command setting `edit` on every string in `texts`. Refused when a
/// string is locked (#2582).
pub fn text_edit_command(
    board: &PcbBoard,
    texts: &[Uuid],
    edit: &TextEdit,
) -> Result<Option<BoardCommand>, PrimitiveEditRefusal> {
    let found = find_all(&board.texts, texts, |t| t.uuid)?;
    refuse_locked(&found, |t| t.locked)?;
    replace_each(found, BoardItem::Text, |text| apply_text(text, edit))
}

/// `edit` applied to `text`.
pub fn apply_text(text: &mut BoardText, edit: &TextEdit) -> Result<(), PrimitiveEditRefusal> {
    match edit {
        TextEdit::Text(value) => text.text = value.clone(),
        TextEdit::X(x) => text.position.x = finite(*x)?,
        TextEdit::Y(y) => text.position.y = finite(*y)?,
        TextEdit::Height(h) => text.font_size = finite(*h)?,
        TextEdit::Rotation(r) => text.rotation = finite(*r)?.rem_euclid(360.0),
        TextEdit::Layer(layer) if layer.takes_text() => text.layer = pcb_layer_token(*layer),
        TextEdit::Layer(_) => return Err(PrimitiveEditRefusal::LayerNotAllowed),
        TextEdit::Font(family) => {
            let family = family.trim();
            text.face.font = (!family.is_empty()).then(|| family.to_string());
            // The stroke font has one weight and slant.
            if text.face.font.is_none() {
                text.face.bold = false;
                text.face.italic = false;
            }
        }
        TextEdit::Bold(true) | TextEdit::Italic(true) if text.face.family().is_none() => {
            return Err(PrimitiveEditRefusal::NoFamily);
        }
        TextEdit::Bold(on) => text.face.bold = *on,
        TextEdit::Italic(on) => text.face.italic = *on,
        TextEdit::Inverted(on) => text.face.inverted = *on,
        TextEdit::InvertedMargin(mm) => text.face.inverted_margin = margin(*mm)?,
    }
    Ok(())
}

/// A margin the string may set: finite, 0 or more, at most
/// [`MAX_INVERTED_MARGIN_MM`] mm; None is the default.
fn margin(mm: Option<f64>) -> Result<Option<f64>, PrimitiveEditRefusal> {
    use signex_types::pcb_text_face::MAX_INVERTED_MARGIN_MM;
    let Some(mm) = mm else {
        return Ok(None);
    };
    match finite(mm)? {
        mm if mm < 0.0 => Err(PrimitiveEditRefusal::Negative),
        mm if mm > MAX_INVERTED_MARGIN_MM => Err(PrimitiveEditRefusal::MarginTooLarge),
        mm => Ok(Some(mm)),
    }
}

/// One field of the selected dimensions, set to an absolute value.
#[derive(Debug, Clone, PartialEq)]
pub enum DimensionEdit {
    StartX(f64),
    StartY(f64),
    EndX(f64),
    EndY(f64),
    Offset(f64),
    LineWidth(f64),
    TextHeight(f64),
    Precision(u8),
    Layer(PcbLayer),
    /// A field of its look (#2868).
    Style(DimensionStyleEdit),
    /// A leader's note (#2906); empty clears it.
    Text(String),
    /// A datum's axis (#2906).
    Axis(DatumAxis),
}

pub use signex_types::pcb_dimension::DIMENSION_MAX_PRECISION;

/// The command setting `edit` on every dimension in `dimensions`. Refused
/// when a dimension is locked (#2582).
pub fn dimension_edit_command(
    board: &PcbBoard,
    dimensions: &[Uuid],
    edit: DimensionEdit,
) -> Result<Option<BoardCommand>, PrimitiveEditRefusal> {
    let found = find_all(&board.free.dimensions, dimensions, |d| d.uuid)?;
    refuse_locked(&found, |d| d.locked)?;
    replace_each(found, BoardItem::Dimension, |d| {
        apply_dimension(d, edit.clone())
    })
}

/// `edit` applied to `dimension`.
pub fn apply_dimension(
    dimension: &mut BoardDimension,
    edit: DimensionEdit,
) -> Result<(), PrimitiveEditRefusal> {
    match edit {
        DimensionEdit::StartX(v) => dimension.start.x = finite(v)?,
        DimensionEdit::StartY(v) => dimension.start.y = finite(v)?,
        DimensionEdit::EndX(v) => dimension.end.x = finite(v)?,
        DimensionEdit::EndY(v) => dimension.end.y = finite(v)?,
        DimensionEdit::Offset(v) => dimension.offset = finite(v)?,
        DimensionEdit::LineWidth(v) => dimension.line_width = finite(v)?,
        DimensionEdit::TextHeight(v) => dimension.text_height = finite(v)?,
        DimensionEdit::Precision(p) if p <= DIMENSION_MAX_PRECISION => dimension.precision = p,
        DimensionEdit::Precision(_) => return Err(PrimitiveEditRefusal::OutOfRange),
        // Any layer, copper included (Caner, 2026-11-21).
        DimensionEdit::Layer(layer) => dimension.layer = pcb_layer_token(layer),
        DimensionEdit::Style(edit) => apply_style(dimension, &edit)?,
        DimensionEdit::Text(text) if dimension.effective_kind() == Some(DimensionKind::Leader) => {
            dimension.text = (!text.is_empty()).then_some(text);
        }
        DimensionEdit::Axis(axis) if dimension.effective_kind() == Some(DimensionKind::Datum) => {
            dimension.axis = Some(axis);
        }
        DimensionEdit::Text(_) | DimensionEdit::Axis(_) => {
            return Err(PrimitiveEditRefusal::NotOfDimensionKind);
        }
    }
    if measures_nothing(dimension) {
        return Err(PrimitiveEditRefusal::NoLength);
    }
    Ok(())
}

/// Whether `dimension` is left measuring nothing: both ends on one point
/// (#2373), a leader with every elbow there too. A datum reads from its
/// `origin` and a centre mark can have its own size (#2906), so their
/// ends may meet.
fn measures_nothing(dimension: &BoardDimension) -> bool {
    let (start, end) = (dimension.start, dimension.end);
    match dimension.effective_kind() {
        Some(DimensionKind::Datum | DimensionKind::CenterMark) => false,
        Some(DimensionKind::Leader) => start == end && dimension.points.iter().all(|&p| p == start),
        _ => start == end,
    }
}

/// The command setting `edit` on every free pad in `pads`. Positions and
/// turns are the board's, since a free pad has no footprint.
pub fn free_pad_edit_command(
    board: &PcbBoard,
    pads: &[Uuid],
    edit: &PadEdit,
) -> Result<Option<BoardCommand>, PrimitiveEditRefusal> {
    let found = find_all(&board.free.pads, pads, |p| p.uuid)?;
    replace_each(found, BoardItem::FreePad, |pad| {
        apply_free_pad(board, pad, edit)
    })
}

/// `edit` applied to the free pad `pad`. A free pad stores no mask or paste
/// expansion of its own (#3228): it follows the board's rule.
pub fn apply_free_pad(
    board: &PcbBoard,
    pad: &mut Pad,
    edit: &PadEdit,
) -> Result<(), PrimitiveEditRefusal> {
    if matches!(edit, PadEdit::Mask(..) | PadEdit::MaskManual(_)) {
        return Err(PrimitiveEditRefusal::FreePadMask);
    }
    apply_pad(board, &free_pad_frame(), pad, edit)
}

/// Every item of `list` named in `ids`, in the order named.
fn find_all<'a, T>(
    list: &'a [T],
    ids: &[Uuid],
    uuid: impl Fn(&T) -> Uuid,
) -> Result<Vec<&'a T>, PrimitiveEditRefusal> {
    if ids.is_empty() {
        return Err(PrimitiveEditRefusal::Empty);
    }
    ids.iter()
        .map(|id| list.iter().find(|x| uuid(x) == *id))
        .collect::<Option<_>>()
        .ok_or(PrimitiveEditRefusal::Gone)
}

/// Refused when an item of `found` is locked: a locked item takes no edit
/// but its unlock, which is its own command (`SetItemsLocked`).
pub(super) fn refuse_locked<T>(
    found: &[&T],
    locked: impl Fn(&T) -> bool,
) -> Result<(), PrimitiveEditRefusal> {
    if found.iter().any(|item| locked(*item)) {
        return Err(PrimitiveEditRefusal::ItemLocked);
    }
    Ok(())
}

/// The replace of every item `change` changes; `None` when none changes.
fn replace_each<T: Clone + PartialEq>(
    found: Vec<&T>,
    wrap: fn(T) -> BoardItem,
    mut change: impl FnMut(&mut T) -> Result<(), PrimitiveEditRefusal>,
) -> Result<Option<BoardCommand>, PrimitiveEditRefusal> {
    let mut changed = Vec::new();
    for old in found {
        let mut new = old.clone();
        change(&mut new)?;
        if new != *old {
            changed.push(wrap(new));
        }
    }
    Ok((!changed.is_empty()).then_some(BoardCommand::ReplaceItems { items: changed }))
}
