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

Read but not drawn yet (a warning says so): rich text (JsonML `tspan`
arrays are drawn as their plain text), threshold levels, `over`/`under`,
`gaps`, piece-wise waves. `reg` and `assign` diagrams are an
`UnsupportedDiagram` error until they are drawn.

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
  "thresholdHigh": 90, "thresholdLow": 10}`. A level outside 0..100 is an
  error. When drawn, the levels sit on the low (0 %) and high (100 %) rails of
  the lanes the edge names. Plain string edges still work, and stock tools
  ignore the extra keys.
- **`config.vscale`** (0.25..4) scales lane pitch and brick height; text stays
  upright and its size does not change.

Behaviour that differs from WaveDrom on purpose: a string `tick` is not
concatenated with the `hbounds` offset; `every` with a label list counts from
0; a wave ending in `<` or `>` draws nothing more; a `null` lane is a spacer.
A `head` or `foot` text wider than the waves is never clipped: it stays
centred over the waves while it fits, else it starts 4 units inside the left
edge, and the SVG widens so it ends 4 units inside the right edge. A data
label whose run starts past the last brick `hbounds` shows is not drawn.

## Errors and limits

`parse` and `render` return `Error { kind, span }`. The span gives line and
column (1-based, columns count characters; LF, CR, CR LF and, as JSON5
specifies, U+2028 and U+2029 each end a line) and the byte offset. The app turns `ErrorKind` into a catalog sentence; `Display` is
English for logs. Syntax errors point at the offending character, semantic
errors at the offending value (the edge string, the `period` number).

Caps (each over-run is `TooLarge`, never a silent cut): 1 MiB of source,
nesting 64, 1024 lanes, 1024 groups, 16 384 half-cycle bricks per lane,
262 144 in the diagram, 4096 edges. A `|` break mark counts as a brick
against both brick caps. Ranges: `hscale` 1..100 (rounded),
`vscale` 0.25..4, `period` above 0 up to 64, `phase` within ±4096,
`arcFontSize` 4..72.

## Theme and output

`Theme` carries every colour (foreground, surface, hatch, grid, muted, accent,
node label and its box, highlight, info / success / warning / error,
threshold high and low, the eight data fills, the clock arrows) and the font.
`background: None` leaves the diagram transparent; `surface` is still used
where a mark must hide what is under it (the `|` break).

The SVG uses inline presentation attributes only: no CSS, no
`foreignObject`. Brick shapes sit once in `<defs>` and are placed with
`<use>`; every id starts with `RenderOptions::id_prefix`, so several diagrams
can share an HTML page. Text widths come from the font's metrics in the
theme, never from a font file; v1 uses DejaVu Sans Mono's fixed advance
(1233/2048 em), the monospace face the notebook embeds.

`Rendered::lanes` gives each lane's name, group path, band (in SVG user
units) and source span, for hit testing and net cross-probing;
`RenderOptions::highlight_lanes` draws chosen lanes on a highlight band.

## Tests

- `tests/golden.rs`: one golden SVG per feature (`testdata/features/`) and per
  WaveDrom test input (`testdata/upstream/`). Regenerate with
  `UPDATE_GOLDEN=1 cargo test -p signex-wavedrom --test golden` and review
  the diff.
- `tests/errors.rs`: error kinds and positions.
- `tests/robustness.rs`: thousands of seeded mutations of every fixture never
  panic and give a well-formed SVG or an error inside the source.
- `tests/api.rs`: lane geometry, warnings, ids, themes.
