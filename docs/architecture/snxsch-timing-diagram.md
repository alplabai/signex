# Timing diagrams in `.snxsch` (#3522)

A timing diagram is a sheet object holding WaveJSON source
([WAVEFORMS.md](../WAVEFORMS.md)). The sheet stores the source and where the
diagram sits; drawing it is the renderer's job. In memory it is a drawing,
`SchDrawing::TimingDiagram(SchTimingDiagram)`
(`signex-types/src/schematic/sch_timing.rs`), so it moves, turns, locks,
selects, copies and undoes through the same engine commands as the other
drawings.

## Stored fields

One `[[extras.sheet.timing_diagrams]]` row per diagram, in drawing order
(`format/timing_rows.rs`):

| Key | Type | Default (not written) | Meaning |
|---|---|---|---|
| `uuid` | uuid | (required) | The object's id |
| `name` | string | `""` | What ERC findings, the caption and export summaries call it; empty is unnamed, and names need not be unique. A blank name falls back to the WaveJSON `head` text, then "Timing diagram N" (N counts the sheet's diagrams in drawing order), all through `SchTimingDiagram::display_name` (Caner, 2026-12-05) |
| `position` | `{ x, y }` mm | (required) | Top-left corner of the drawn box |
| `rotation` | integer | `0` | Quarter turns clockwise on screen, 0 to 3 |
| `scale_percent` | integer | `100` | 10 to 1000; at 100 % the diagram's text em is the sheet's default text size |
| `size_mm` | `[w, h]` mm | `[0, 0]` | The drawn size at 100 % and upright |
| `locked` | bool | `false` | The object lock (`snxsch-object-lock.md`) |
| `source` | string | (required) | The WaveJSON, byte for byte |
| `bindings` | array of tables | empty | Lane bindings, below |

A binding is `{ lane, lane_name, net }`: the lane's index, its name when it
was bound, and the net's name. When the lane at that index now has another
name, the binding is kept and shown as stale (`LaneBinding::is_current`),
and "keep for <new name>" re-records `lane_name` at the same index; it
never moves to another lane on its own. Any key this build does not know, in
a row or a binding, is kept and written back.

The drawn box is `size_mm` scaled by `scale_percent`, its sides swapped on an
odd turn (`SchTimingDiagram::drawn_size`). The size is stored so hit-testing,
selection and export layout need no rendering; the renderer refreshes it
when the source or the scale changes. A size that is not a finite positive
number counts as 0.

## Placement, turn and mirror

A diagram is always drawn above the circuit, like a text frame: it has no
Above/Behind choice, and the row has no placement key. A rotation turns it in
quarter turns about the selection centre (its centre follows, its sides
swap). A mirror of a selection holding a diagram is refused whole with
`EngineError::TimingDiagramMirrorRefused`, as its text would read backwards.
A move shifts `position` and keeps the turn.

The text is drawn in DejaVu Sans Mono from the bundled font in every theme
and on every OS, so widths match the crate's monospace metrics exactly; the
sheet's own font family is not used.

## Format token

`snxsch/1.12` while the sheet holds a diagram (`SNXSCH_FORMAT_TIMING_DIAGRAMS`,
`format/sch_token.rs`), refs-only or embedding, whatever else the sheet holds:
1.12 is 1.11 plus timing diagrams. A sheet without one keeps its token, byte
for byte, and removing the last diagram writes the lower token again. A
refs-only 1.12 sheet names its `body_table` as a 1.6 sheet does and is read
as one.

The rows are a key of `[extras.sheet]` and not a new `type` in `drawings`,
as images are (`SCHEMATIC_IMAGES.md`): a build that does not know them keeps
them as an unknown key and writes them back, where an unknown drawing type
would stop it reading the sheet. The token is still raised, so a build that
reads up to 1.10 or 1.11 opens such a sheet read-only and refuses its saves
instead of letting someone edit around an object it does not show.

## Load repair

A `rotation` outside 0 to 3 is taken modulo 4 and a `scale_percent` outside
10 to 1000 is clamped, each reported once in Messages
(`SheetLoadRepair::TimingValueRepaired`); the sheet opens marked modified.
A source over the renderer's input cap is kept as is and draws an error; it
is never cut.

## Tests

`signex-types` `format::timing_rows::tests::*`,
`format::body_storage_tests::a_project_sheet_with_a_timing_diagram_writes_1_12_with_refs_only`,
`schematic::sch_timing_tests::*`; `signex-engine` `timing_diagram_tests::*`.
