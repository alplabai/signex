# Timing diagrams (WaveJSON)

The crate `signex-wavedrom` draws timing diagrams written in WaveJSON, the
text format of the WaveDrom project, as SVG (#3522). It is a Rust port of
the WaveDrom renderer, kept under its MIT licence (`THIRD_PARTY_NOTICES.md`,
"WaveDrom and bit-field"). It is UI-free and does no IO: text in, SVG text
out, the same bytes for the same text and theme. The notebook block and the
schematic sheet object both draw through it.

```rust
let rendered = signex_wavedrom::render(source, &Theme::light(), &RenderOptions::default())?;
// rendered.svg, rendered.width / height, rendered.lanes (bands for hit testing),
// rendered.warnings
```

`parse` reads once; `render_document` then draws with any theme and cannot
fail.

## What is read

The source is JSON5 literal data: unquoted keys, single or double quotes,
trailing commas, `//` and `/* */` comments, hexadecimal numbers. WaveDrom
itself evaluates the text as JavaScript; Signex adds no JavaScript engine, so
a function or an expression is a syntax error.

Drawn now:

- `signal`: lanes with `name`, `wave`, `data`, `node`, `phase`, `period`;
  nested arrays are groups (a leading string or number names the group);
  `{}` and `null` are spacer rows.
- Every wave character: `0 1 x z u d h l H L p n P N = 2`..`9 . |`, and
  `<…>` sub-cycles. An unknown character draws as `x` with a warning.
- `edge`: every sharp and spline connector, arrowheads, tee, labels;
  lowercase node letters are written at their nodes.
- `head` / `foot`: `text`, `tick`, `tock`, `every`.
- `config`: `hscale`, `vscale` (Signex), `hbounds`, `marks`,
  `arcFontSize`. `skin` is ignored with a warning: colours come from the
  theme.
- `reg` (bit-field register diagrams, ported from bit-field): fields with `bits`, `name`, `attr` (rows; numbers drawn in binary), `type` (2..7 take `Theme::reg_fills`), `rotate`; `config` `hspace`, `vspace`, `lanes`, `bits`, `fontsize`, `fontweight`, `compact`, `hflip`, `vflip`, `sparse`, `uneven`, `trim`, `offset`, `legend`, `margin`, `label`. Out-of-range values are errors; caps: 1024 bits, 256 lanes, 64 attribute rows per field, 65 536 drawn labels, 4 MiB of drawn label text (a name or row counts once per lane it is drawn in), 256 legend entries. `rect`, `fontfamily` and `skin` are ignored with a warning.

- Rich text in lane names, data labels, `head`/`foot` text and edge labels
  (see below).
- `over` / `under` on a lane: bars on its high and low rail, one character
  per cycle; `1`..`8` start a bar in `Theme::bar_colours` (any other
  character but `.` and `0` in the first), `.` continues it, `0` ends it. An
  `over` bar ends in a serif. Bars follow the lane's period and phase,
  `hscale` and `hbounds`, like its bricks.
- The root `gaps` string: one word per cycle, drawn half a cycle in across
  every lane: `0` (backdrop only), `1` or `|`, `2`, `3` (lines), `[` `]`
  (square brackets), `(` `)` `)(` `((` `))` (round brackets) on a backdrop
  of `surface` at 80 %, and `s` (the break mark on every lane whose wave
  reaches that cycle). `.` draws nothing; another word is left out with an
  `UnknownGapMark` warning.
- Piece-wise analog lanes: `wave: ["pw", {d: …}]`, SVG path data (a string,
  or an array of commands and numbers) with x in cycles of the lane and y in
  lane heights up from the low rail. The path follows the lane's period and
  phase, `hscale`, `vscale` and `hbounds`. The diagram widens to the path's
  right-most point, and grows down to its lowest and up to its highest point
  (at most 1000 units each way; growth up moves everything, lane bands
  included, down). `d` that is not path data is an `InvalidPath` error: it
  must start with `M`/`m`, use only path commands, give each command whole
  steps of numbers (none after `Z`), arc flags 0 or 1, and numbers within
  ±1 000 000. SVG's packed forms read as in SVG (`l.5.5` is two numbers,
  arc flags may be written together, `a1 1 0 011 1`). A mirrored arc's
  rotation and sweep are flipped; a rotated arc under unequal x and y scales
  keeps its rotation, as upstream. Another wave array is left out with a
  warning.
- Bars, gap marks and piece-wise paths are clipped to the wave area (from
  the waves' left edge to the last cycle shown, `RenderOptions::id_prefix`
  + `-waves` names the clip): nothing of theirs draws over the lane names
  or left of an `hbounds` start, and one lying wholly outside is left out.

Read but not drawn yet (a warning says so): rich text in tick labels (drawn
as its plain text). `assign` diagrams are an `UnsupportedDiagram` error.

## Rich text

Lane names, data labels, `head`/`foot` text and edge labels take rich text in
the stock WaveDrom forms:

- **String markup:** `<b> <i> <o> <ins> <s> <sub> <sup> <tt>` and their
  closing tags (`"t<sub>su</sub>"`, `"<o>CS</o>"`). A closing tag clears its
  property, whichever tag set it. Any other `<` is text.
- **JsonML:** `["tspan", {attributes}, children…]`, nested. Strings inside an
  array are text, not markup.

Attributes are an allowlist, each with fixed values: `class` (`h1`..`h6`,
`error`, `warning`, `info`, `success`, `muted`), `fill` (`#rgb` or
`#rrggbb`), `font-weight` (`bold`, `normal`), `font-style` (`italic`,
`normal`), `text-decoration` (`overline`, `underline`, `line-through`,
`none`), `baseline-shift` (`sub`, `super`, `baseline`), `font-family`
(`monospace`). Anything else (`style`, `href`, `on…` handlers, other values)
is left out with a `DroppedAttribute` warning, an unknown class with
`UnknownTextClass`, and any element other than `tspan` (with its text) with
`UnsupportedMarkup`. No value from the source is written as an attribute:
classes resolve through the theme into `fill`, `font-size` and
`font-weight`. On one element a class wins over `fill` / `font-weight`, as a
class rule does in SVG. Rich text nests at most 8 arrays deep
(`RichTextTooDeep`).

A `head` or `foot` text ending in `muted` runs draws them on a line of their
own under the title (the subtitle), in the head and the foot alike; the row
grows by that line. `LaneInfo::name` and Signal:Cell edges use a name's plain
text. Group names and tick labels stay plain text.

## Signex additions

- **Extended edge syntax.** An edge end may be `signal:cell` (Signal:Cell),
  the cell being the 0-based index of a character in that signal's wave:
  `"req:1~>ack:3 t_ack"`. A signal name of letters, digits, `_` and `#` is
  written bare; any other name goes in double quotes:
  `"\"D[3]\":2~>ACK:4"`. The other end may stay a node letter. The syntax is
  recognised when the edge starts with `"` or its first word holds a `:`;
  spaces may then surround the connector.
- **Node letters.** Signal:Cell ends get letters a–z, then A–Z, skipping
  every letter a hand-written `node` string uses or a stock edge names. A
  stock-edge letter no node defines stays an `UnknownNode` warning (the
  edge is not drawn). Hand-written nodes are kept; a cell that already has a
  hand-written letter reuses it. When the edges need more letters than are
  free, the diagram is a `TooManyNodes` error.
- **Edge objects.** An edge may be `{"edge": "vout:1~>vout:3 t_r",
  "thresholdHigh": 90, "thresholdLow": 10}`. A level outside 0..100 (or
  `NaN`) is an `OutOfRange` error at the value, never clamped. Each level is
  a dashed line across the waves of every lane the edge names (a
  Signal:Cell end or a node letter's lane; a lane named by both ends gets
  one line), placed between the lane's rails: 0 % on the low rail, 100 % on
  the high rail, so `vscale` moves it with the bricks. `thresholdHigh` uses
  `Theme::threshold_high` with dashes 6,3 and the label `TH↑n%`;
  `thresholdLow` uses `Theme::threshold_low`, dashes 3,4, `TH↓n%`. Equal
  lines (same lane, level and direction, from any edges) are drawn once.
  Labels, at the edge-label size, stay level with their line and start
  right of the waves and of every node letter and edge label. A label
  closer than 1.2 label sizes to one already placed goes into the next
  column to the right (each column as wide as its widest label, 4 apart),
  so labels never overlap; the diagram widens to fit. An edge that is not
  drawn (an end names no node) draws no
  levels. Plain string edges still work, and stock tools ignore the extra
  keys.
- **`config.vscale`** (0.25..4) scales lane pitch and brick height; text stays
  upright and its size does not change.

Behaviour that differs from WaveDrom on purpose: a string `tick` is not
concatenated with the `hbounds` offset; `every` with a label list counts from
0; a wave ending in `<` or `>` draws nothing more; a `null` lane is a spacer.
In register diagrams: labels (names, attribute rows, lane labels) are plain
text, so markup in a string is drawn literally and a JsonML array is drawn
as its text with a warning; a text attribute row is shortened with `…` to
its field's width in the lane; a number is drawn one binary digit in each
bit's own cell (also with `vflip`, and only the cells in that lane); legend
items keep source order (JavaScript puts integer-like keys first), are
spaced by their measured width and wrap onto more rows; and the drawing
widens (and, for text left of it, shifts right) so every text is inside it.
A `head` or `foot` text wider than the waves is never clipped: it stays
centred over the waves while it fits, else it starts 4 units inside the left
edge, and the SVG widens so it ends 4 units inside the right edge; a rich
caption is placed by its widest line, title or muted subtitle. A data
label whose run starts past the last brick `hbounds` shows is not drawn.

## Timing templates

`signex_wavedrom::templates()` lists the timing templates: ready-made
sources the notebook's Block menu (Timing diagram) and the sheet's Place
menu both offer, so the two menus stay one list. Each `Template` has an `id`
(the file stem under `crates/signex-wavedrom/templates/`), a `group` (the
submenu, in menu order), an English `title` and the WaveJSON `source`.
Inserting one adds a new diagram with a copy of the source; it never
replaces an existing one.

| Group | Templates |
|---|---|
| Basic | SPI transaction (mode 0), I2C start/stop, UART byte (8N1), handshake (four-phase request/acknowledge) |
| Bus protocols | AXI4 read, AXI4 write, CAN frame, I2S audio, SDIO CMD |
| Memory | DDR read, DDR4 write |
| Debug and test | JTAG TAP, PWM output |
| Annotations | arrows (spline connectors), sharp lines, grouped signals, head/foot ticks, threshold levels |

The sources use plain JSON syntax. Sixteen of them are stock WaveJSON. Two
use this crate's extensions and do not draw the same in stock tools:
`handshake` (extended edge syntax: its Signal:Cell edges draw nothing
there) and `threshold_levels` (edge objects with `thresholdHigh` /
`thresholdLow`, where stock tools expect every edge to be a string).

## Errors and limits

`parse` and `render` return `Error { kind, span }`. The span gives line and
column (1-based, columns count characters; LF, CR, CR LF and, as JSON5
specifies, U+2028 and U+2029 each end a line) and the byte offset. The app turns `ErrorKind` into a catalog sentence; `Display` is
English for logs. Syntax errors point at the offending character, semantic
errors at the offending value (the edge string, the `period` number).

Caps (each over-run is `TooLarge`, never a silent cut): 1 MiB of source,
nesting 64, 1024 lanes, 1024 groups, 16 384 half-cycle bricks per lane,
262 144 in the diagram, 4096 edges. A `|` break mark counts as a brick
against both brick caps. 4096 characters in one `over` or `under` string
and 65 536 bars in the diagram (each character but `.` and `0` starts one);
16 384 marks from the root `gaps` string (an `s` counts once per lane it
marks), with the first 16 distinct unknown words warned about one by one
and the rest in one `MoreUnknownGapMarks` warning; 4096 commands and numbers in one piece-wise path and 65 536 in all
of them. Ranges: `hscale` 1..100 (rounded),
`vscale` 0.25..4, `period` above 0 up to 64, `phase` within ±4096,
`arcFontSize` 4..72.

## Theme and output

`Theme` carries every colour (foreground, surface, hatch, grid, muted, accent,
node label and its box, highlight, info / success / warning / error,
threshold high and low, the eight data fills, the clock arrows, the register
fills, the eight `over`/`under` bar colours) and the font. `background:
None` leaves the diagram transparent; `surface` is still used where a mark
must hide what is under it (the `|` break, and the backdrop of `gaps` marks
at 80 %).

The SVG uses inline presentation attributes only: no CSS, no
`foreignObject`. Brick shapes sit once in `<defs>` and are placed with
`<use>`; every id starts with `RenderOptions::id_prefix`, so several diagrams
can share an HTML page. Text widths come from the font's metrics in the
theme, never from a font file; v1 uses DejaVu Sans Mono's fixed advance
(1233/2048 em), the monospace face the notebook embeds.

`Rendered::lanes` gives each lane's name, group path, band (in SVG user
units) and source span, for hit testing and net cross-probing;
`RenderOptions::highlight_lanes` draws chosen lanes on a highlight band.

## In the notebook

A Design Notebook holds a diagram as a timing block (`signex_notebook::timing`):

````typst
#wavedrom(label: "rd-handshake", caption: [Read handshake])[```json
{ "signal": [ { "name": "clk", "wave": "p......." } ] }
```]
````

- The WaveJSON is the raw block's text, byte for byte; nothing else is
  stored. The label names the block, as a Python cell's does; a block with
  no label, a second block with a label already used, or a raw block that
  is not `json` is not drawn. `caption:` is the figure caption. An inserted
  block uses a fence one backtick longer than any run of backticks in its
  source, so the WaveJSON cannot close it.
- A file whose body calls `#wavedrom` is written as `snxnbk/1.1`
  (`docs/FORMAT_VERSIONS.md`).
- Each compile draws the blocks in Rust and serves each drawing as
  `derived/timing/<n>.svg` with the manifest `derived/timings.json`; the
  package's `wavedrom()` prints a TIMING or REGISTER frame with the label
  and the lane count, then the drawing as a numbered figure. A
  `TimingCache` draws a block again only when its source changed. A source
  that does not read keeps its last good drawing, greyed, with the error
  under it in file lines and columns (columns count characters); with no
  good drawing yet, only the error prints. Its header then reads "JSON
  error, line N" (the file line of the error) in place of the lane count.
  The WaveJSON prints above the drawing only with the export's "print block
  source" option (`ExportOptions::print_block_source`, read from a setting
  saved as `python_source` too), the one Python cells use.
- The PDF export draws the blocks with the tab's `TimingCache` when it has
  one (`ExportCells::timings`), so a broken block prints its greyed last
  good drawing and its error line; the export is not refused, and its
  summary lists the block (`ExportSummary::broken_timing_blocks`: label,
  line, message). Without a cache only the error prints.
- In the preview each drawing is a link `signex-timing:<label>`, so a click
  on it is `PageHit::Timing { label }` (`CompiledNotebook::timings_on`
  gives the areas); the PDF has no such link. The outline lists a labelled
  block as a figure of kind `timing`, numbered with the figures as Typst
  numbers it; a Python cell's plots are not listed, since their count is
  known only once the cell has run.
- One print theme (`timing::page_theme`), not a light and a dark one: the
  preview draws the page black on white and recolours its grey pixels to
  the app theme's paper and ink (`PageColours`), so every fill is a grey
  within that recolour's spread and every colour reads at 3:1 or better on
  white and on both Graphite papers. Threshold-low (`#A66300`) also labels
  its level in small text, so it reads at 4.5:1 on white (4.77:1) and on
  the light paper (4.65:1); on the dark paper it is 3.83:1. A colour keeps
  its pixels in the dark preview, and no colour reaches 4.5:1 on both a
  light and a dark paper (the best is about 4.2:1). The background is
  transparent.
- `timing::timing_svg(source, label)` draws one block of a file's text as a
  standalone SVG in the print theme on a transparent background: what Copy
  as SVG, Save SVG… and `notebook_timing_svg` give.
- `#wav` completes to a timing or a register block (`block_completions`);
  nothing is completed inside the WaveJSON. A completed or inserted block is
  labelled `timing-<line>` or `register-<line>`, with `-2`, `-3`, … added
  when the notebook already has that label.

## Tests

- `tests/golden.rs`: one golden SVG per feature (`testdata/features/`) and per
  WaveDrom test input (`testdata/upstream/`). Regenerate with
  `UPDATE_GOLDEN=1 cargo test -p signex-wavedrom --test golden` and review
  the diff.
- `tests/templates.rs`: every timing template reads without warnings (other than
  for a feature it shows that is not drawn yet) and
  has a light and a dark golden (`tests/golden/templates/`); the table and
  the files agree.
- `tests/errors.rs`: error kinds and positions.
- `tests/robustness.rs`: thousands of seeded mutations of every fixture never
  panic and give a well-formed SVG or an error inside the source.
- `tests/api.rs`: lane geometry, warnings, ids, themes.
