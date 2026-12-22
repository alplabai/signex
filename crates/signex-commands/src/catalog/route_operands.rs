//! The operands of the board routing tools (#2470): a track, a route, a
//! differential pair, a multi-net route or a via named in full, so the
//! command line routes net by net through the interactive router without a
//! pointer. Points count from the board origin with Y up, as the status bar
//! shows them; a point also takes a pad as `<designator>.<pad>`. See
//! `docs/CLI.md`, "Routing a board".

use super::operands::{Operand, OperandKind, optional, required};

/// One net's run from `start` to `end`, through the corners `through`
/// (`x,y;x,y`, in order), on the copper `layer` (the layer of the copper
/// under `start` when left out), `width` mm wide (the net class's, held
/// within the rules, when left out) and on `net` (the net under `start`
/// when left out). `corner` is how each leg bends: `90`, `45_start`,
/// `45_end` (the default, #3495) or `any_angle`, as `route_options` names
/// them (#4105; `free` is also read as `any_angle`), one set of names for
/// both, `signex_types::corner::CornerMode::from_command_name` (#4161); a
/// refused name is answered with the modes' names. `dry_run` answers
/// without changing the board. Loop removal (#3498): `remove_loops` takes off an old run the
/// route duplicates, `loop_vias` lets it go through vias, `net_antennas`
/// takes its dead-ended stubs; each `on`/`true` or `off`/`false`, off when
/// left out, the person's switches never read. Gloss (#3498):
/// `gloss_route` and `gloss_pushed`, each `off`, `weak` or `strong`, off
/// when left out. Track and Quick Route take these; Track refuses the loop
/// and gloss operands with the reason (it never removes a loop or
/// glosses).
pub const BOARD_TRACK: &[Operand] = &[
    required("document", OperandKind::Document),
    required("start", OperandKind::Point),
    required("end", OperandKind::Point),
    optional("through", OperandKind::Text),
    optional("layer", OperandKind::Text),
    optional("width", OperandKind::Text),
    optional("net", OperandKind::Text),
    optional("corner", OperandKind::Text),
    optional("remove_loops", OperandKind::Text),
    optional("loop_vias", OperandKind::Text),
    optional("net_antennas", OperandKind::Text),
    optional("gloss_route", OperandKind::Text),
    optional("gloss_pushed", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
];

/// Interactive Routing: as [`BOARD_TRACK`], each leg routed around
/// other nets' copper, or pushing their tracks aside with `mode=shove`
/// (`walkaround`, the default).
pub const BOARD_ROUTE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("start", OperandKind::Point),
    required("end", OperandKind::Point),
    optional("through", OperandKind::Text),
    optional("layer", OperandKind::Text),
    optional("width", OperandKind::Text),
    optional("net", OperandKind::Text),
    optional("corner", OperandKind::Text),
    optional("mode", OperandKind::Text),
    optional("remove_loops", OperandKind::Text),
    optional("loop_vias", OperandKind::Text),
    optional("net_antennas", OperandKind::Text),
    optional("gloss_route", OperandKind::Text),
    optional("gloss_pushed", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
];

/// Differential Pair Routing: the pair of `net` (either of its nets), each
/// member started at its copper nearest `start`, the centre line routed to
/// `end` through `through`, at the pair's coupled width and gap. Loop
/// removal as [`BOARD_TRACK`]: every member's old run, or none.
pub const BOARD_PAIR_ROUTE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("net", OperandKind::Text),
    required("start", OperandKind::Point),
    required("end", OperandKind::Point),
    optional("through", OperandKind::Text),
    optional("layer", OperandKind::Text),
    optional("corner", OperandKind::Text),
    optional("remove_loops", OperandKind::Text),
    optional("loop_vias", OperandKind::Text),
    optional("net_antennas", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
];

/// Multi-Route: the `nets` named (two or more, comma separated) side by
/// side, as [`BOARD_PAIR_ROUTE`].
pub const BOARD_MULTI_ROUTE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("nets", OperandKind::Text),
    required("start", OperandKind::Point),
    required("end", OperandKind::Point),
    optional("through", OperandKind::Text),
    optional("layer", OperandKind::Text),
    optional("corner", OperandKind::Text),
    optional("remove_loops", OperandKind::Text),
    optional("loop_vias", OperandKind::Text),
    optional("net_antennas", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
];

/// `route_net` (#4118): every unrouted connection of `net`, the shortest
/// first, each routed from pad to pad as [`BOARD_ROUTE`] routes it, on the
/// copper `layer` and `width` mm wide when given (each connection's own
/// when left out). `dry_run` answers without changing the board.
pub const ROUTE_NET: &[Operand] = &[
    required("document", OperandKind::Document),
    required("net", OperandKind::Text),
    optional("layer", OperandKind::Text),
    optional("width", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
];

/// A via `at` a point, on `net` (the net under it when left out), joining
/// the two copper `layers` (`TopCopper,BottomCopper`, a through via, when
/// left out), `via_diameter` and `via_drill` mm (the board's when left out).
pub const BOARD_VIA: &[Operand] = &[
    required("document", OperandKind::Document),
    required("at", OperandKind::Point),
    optional("net", OperandKind::Text),
    optional("layers", OperandKind::Text),
    optional("via_diameter", OperandKind::Text),
    optional("via_drill", OperandKind::Text),
    optional("dry_run", OperandKind::Bool),
];
