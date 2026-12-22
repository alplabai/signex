//! Notices an edit raises for the Messages panel, as data (ADR-0006: the core
//! returns what happened; the host words it through its catalog).

use signex_types::schematic::Point;

/// One notice of an edit.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineNotice {
    /// A dragged wire could not keep what joined it at these points: each
    /// entry names what was there ("R7 pin 1", "label VCC").
    DraggedWireLeft { held: Vec<String> },
    /// A grip drag could not keep the wires attached at the end it moved,
    /// which sat at `at` before the drag.
    GripEndLeft { at: Point },
    /// Pins "keep wires" held on their own net that were not joined to the
    /// wire of another net their new end lies in.
    HeldPinsNotJoined { pins: Vec<String> },
    /// A "keep wires" move refused, which changed nothing: left as a plain
    /// move, `pin` would join the net `net` names (as the netlist names it;
    /// `None` when nothing does) through the end of one of its wires (#3198).
    MoveRefused { pin: String, net: Option<String> },
    /// Pin ends left with no junction dot because one would merge two nets.
    PinDotRefused { pins: Vec<RefusedPinDot> },
    /// Pins "keep wires" left as a plain move that the plain move would have
    /// put on another net and that were left unconnected instead (#2680,
    /// #3198).
    PinsLeftBare { pins: Vec<BarePin> },
    /// Connected pins a "keep wires" move left as a plain move, because
    /// keeping them connected would cross another net ("R1 pin 1").
    PinsNotKept { pins: Vec<String> },
    /// A replacing document gave net `net` parameter `name` (holding `value`)
    /// again (`repeated`), or with a name or value no edit accepts; the row
    /// was dropped, as loading the file would (#3529).
    NetParameterDropped {
        net: String,
        name: String,
        value: String,
        repeated: bool,
    },
    /// Parameter `name` is kept under `net`, an auto name (`N$k`) no label
    /// or power port gives, which renumbers as the wiring changes; the user
    /// re-attaches it to a named net (#3529).
    NetParameterUnnamed { net: String, name: String },
    /// A discard removed the drawing an open field edit was typing into, so
    /// the typed value had nowhere to land.
    TypedDrawingEditDropped,
    /// The drawing an open field edit was typing into is still there after a
    /// discard, but the sheet the undo left refused the typed value (it is
    /// locked there, for one), so the value was dropped (#4176).
    TypedDrawingEditRefused,
}

#[cfg(test)]
impl EngineNotice {
    /// The pins of a [`Self::PinsNotKept`]; none for any other notice.
    pub(crate) fn pins_not_kept(&self) -> &[String] {
        match self {
            Self::PinsNotKept { pins } => pins,
            _ => &[],
        }
    }
}

/// How many notices the engine held at one moment, so the ones raised after
/// it can be read without draining them ([`crate::Engine::notices_since`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoticeMark {
    pub(crate) warnings: usize,
    pub(crate) notices: usize,
}

/// A pin end left without a dot, and the two nets a dot would have merged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedPinDot {
    /// The pin, "R1 pin 2".
    pub pin: String,
    /// The net of the wire through the pin end, as the netlist names it;
    /// `None` for a net with no name and no part on it.
    pub through: Option<String>,
    /// The other net there: a wire's (as the netlist names it), else a
    /// label's text; `None` when nothing names it.
    pub other: Option<String>,
}

/// A pin "keep wires" left unconnected instead of on another net.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarePin {
    /// The pin, "C1 pin 1".
    pub pin: String,
    /// The net the plain move would have put it on, as the netlist names
    /// it; `None` for a net with no name and no part on it.
    pub other_net: Option<String>,
    /// The net the pin was on before the move; `None` when nothing named it.
    pub was_on: Option<String>,
}
