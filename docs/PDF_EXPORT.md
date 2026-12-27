# PDF export: watermark, layers, bookmarks and links

This page describes four groups of schematic PDF options in
`signex_output::PdfOptions`: the watermark, the PDF layers, the bookmarks and
the links (issue #1298). The Print Preview / Export PDF dialog sets them; the
exporter itself chooses nothing. The first three keep today's output when left
at their defaults; links are on by default (see "Links").

PDF text is locale-invariant (docs/DECISIONS.md, 2026-11-07). The watermark
presets, the layer names and the bookmark group names are written in English
whatever the UI language.

## Defaults

| Option | Default | Effect of the default |
|---|---|---|
| `watermark` | `None` | No watermark. |
| `layers` | `None` | A flat PDF, byte-identical to the export before these options existed. |
| `bookmark_sheets` | `true` | One bookmark per exported sheet. |
| `bookmark_parts` | `true` | One bookmark per part, under its sheet. |
| `part_bookmark_order` | `BySheet` | Parts are listed under the sheet they are on. |
| `generate_nets_info` | `true` | The "one bookmark per net" option, unchanged. |
| `global_bookmarks` | `false` | The Components and Nets groups sit under each sheet. |
| `links` | `true` | Link annotations as described in "Links". A sheet with nothing to link writes none, so its PDF is byte-identical to one written with `links` off. |

The domain defaults keep the watermark and the layers off, and so does the
Export PDF dialog ("Write PDF layers" is off by default, Caner 2026-11-20).

## Variant

`variant` names the variant the PDF prints. The Export PDF dialog always
names one, Base included: it opens on the project's active variant, and Base
picked in the dialog prints Base even while the project's active variant is
another one (#2430). The preview follows the same rule (one helper,
`apply_printed_variant`, serves the preview and the export) and is redrawn
when the variant changes, so it shows what the PDF prints. With Use Physical
Structure on, `${VARIANT}` and the sheet bookmarks show a named variant
("Sheet 1: Top [Lite]"). Base prints no variant name: `${VARIANT}` is empty
and the sheet bookmarks carry no tag (Caner, 2026-11-20). The helper hands
the renderer `variant: None` for Base, after it has taken the project's
active variant out of the title-block fields.

### Per-variant PDF goldens

The Advanced Schematic exit criterion "a 4-channel design with two variants
exports a correct per-variant BOM and PDF" is pinned by
`handlers::menu::export::tests::variant_pdf`. It exports the variant-BOM
fixture (a top sheet placing a channel sheet as `Repeat(CH, 1, 4)`, the
variants Full and Lite) through the Export PDF dialog once per variant, Base
included, with Use Physical Structure on and a note that prints
`${VARIANT}`, and compares each file with
`src/app/handlers/menu/export/tests/testdata/variant_pdf/<variant>.pdf.txt`.

The golden is the PDF as text, so a review can read what changed:

- `pages N`, the page count;
- one `outline <title>` line per bookmark, as the file writes the title;
- one `text …` line per text-showing operator (`Tj`, `TJ`), in order;
- `drawing N lines, fnv1a <hash>`: the count and the 64-bit FNV-1a hash of
  every other drawing operator line.

Numbers are written to two decimals; font programs, object numbers and
anything that is not printable ASCII are left out. Each variant is
exported twice from two fixtures built the same way and must match before
the golden is read, so an export that depends on a hash order fails as
such. Regenerate with `UPDATE_GOLDEN=1 cargo test -p signex-app
variant_pdf`; a diff is a behaviour change of the PDF.

What differs between the variants: the variant name (the `${VARIANT}` text
and the " [Full]" or " [Lite]" sheet bookmark tag), a variant's changed
values, and the parts a variant leaves out, drawn greyed and crossed out
(#1294) and, in a layered PDF, in the Not-fitted parts group (#2610). The
goldens are written with the "Cross out not-fitted parts" preference on, its
default.

A part that is not fitted in the printed variant (or marked DNP) prints
greyed with a cross over its body while `draw_not_fitted` is on: the user's
"Cross out not-fitted parts" preference, on by default (#1294). The rule is
`docs/RENDERING_RULES.md`, "sch-not-fitted".

### Variant tag

A page printed for a named variant carries the variant's name in a tag in
its top-left corner (#3152, mockup row 59 a), as the canvas corner tag shows
it on screen. The tag is an outlined box 5 mm tall over the paper colour,
with a 1.6 mm dot and the name at 2.5 mm, in the sheet border's ink. Its top
sits in the middle of the top margin and its left edge at the left margin;
on a page whose margins have no room it stays 2 mm from the corner. It is in
no PDF layer. Base prints no tag, as it prints no variant name. The PDF page
and the print-preview raster draw it from one function,
`signex_output::pdf::variant_tag::variant_tag_elements`. The per-variant
goldens above print it on every page of Full and Lite.

## Watermark

`Watermark` holds the text (`Draft` prints "DRAFT", `Confidential` prints
"CONFIDENTIAL", `Custom` prints the typed text), the opacity in percent, the
angle, the colour, the pages and an optional revision line. The default is
"DRAFT" at 18 %, 45°, colour `#C0392B`, on every page, with no revision line.

- **Pages.** `All` puts the watermark on every exported page. `FirstOnly`
  puts it on the first exported page only (index 0 among the exported pages,
  whatever the sheet's number).
- **Opacity.** `opacity_percent` above 100 prints as 100. The text is filled
  through an `/ExtGState` with `/ca` set to the opacity. 100 % needs no
  graphics state and writes none.
- **Colour.** The colour goes through the page's colour mode like any other
  text: Greyscale prints its luma, Black and White prints it black (still at
  the chosen opacity, so it reads as grey). The Export PDF dialog picks it
  (#2609): a typed `#RRGGBB` code or one of four quick swatches, the default
  red, a neutral grey, black and white. The dialog remembers the colour for
  the document with the page setup, for the session.
- **Font.** The bold sans face embedded for the rest of the page. A custom
  text that face cannot show falls back to the embedded face that covers
  most of it. Its glyphs are added to the font subset.
- **Order.** The watermark is drawn last on the page, over the drawing,
  inside its own `q ... Q`.
- **Revision line.** The caller builds it with
  `Watermark::revision_line_for(revision, date)`, which gives fixed English
  ("Rev B · 2026-11-18", the date alone without a revision); the exporter
  reads no clock. It is drawn only when set.

### Placement rule

`Watermark::placement(page_w_mm, page_h_mm)` is the one rule for size and
position. The export and the dialog's live preview both use it. All values
are in millimetres, measured from the page's top-left corner with y down.

1. The centre of the main text is the centre of the page.
2. The angle is the watermark's angle, counter-clockwise. A non-finite angle
   is treated as 0°.
3. The main text's cap height is the smaller of:
   - 15 % of the page's short edge, and
   - the height at which the text spans 80 % of the line through the page
     centre at that angle, between the two page edges it meets. The text
     width comes from the embedded face's advances.
4. The revision line's cap height is 16 % of the main cap height, at least
   3 mm, and never more than the main cap height.
5. The main text's cap is centred on the centre point. The revision line's
   baseline sits below the main baseline by 30 % of the main cap height plus
   the revision cap height.

On A4 landscape (297 × 210 mm) "DRAFT" is held by rule 3's first limit: a
31.5 mm cap height, centred at (148.5, 105). A long custom text is held by
the second limit and gets smaller.

## PDF layers

With `layers: Some(PdfLayerVisibility)` the export writes optional content:

- the catalog's `/OCProperties`, with `/OCGs` and a default configuration
  `/D` whose `/Order` lists the groups in `PdfLayer::ALL` order and whose
  `/OFF` lists exactly the groups in `hidden_on_open`;
- one `/OCG` object per group, named as in the table below;
- a `/Properties` resource on every page naming the groups;
- marked content `/OC /<name> BDC ... EMC` around each run of drawing in one
  group. The runs never nest.

| `PdfLayer` | Group name | What it holds |
|---|---|---|
| `WiresAndBuses` | Wires and buses | Wires, buses, bus entries, junctions |
| `SignalHarnesses` | Signal harnesses | Harness wires, harness connectors with their entries and type names, and harness-typed sheet entries (#2690) |
| `Parts` | Parts | Part bodies, pins and their designator and value text |
| `NetLabelsAndPorts` | Net labels and ports | Net, global and hierarchical labels (ports) |
| `PowerPorts` | Power ports | Power port symbols and power labels |
| `TitleBlockAndBorder` | Title block and border | The sheet border, the template frame and the title block |
| `TimingDiagrams` | Timing diagrams | The sheets' timing diagrams, drawn last on the page (#3522) |
| `NotFittedParts` | Not-fitted parts | Parts not fitted in the printed variant or marked DNP: their bodies, pins, body fills and text (#2610) |
| `Watermark` | Watermark | The watermark |

A part goes in Not-fitted parts when it is not fitted in
`PdfOptions::variant` (Base for `None`), by the rule the not-fitted look
reads (`svg::not_fitted::not_fitted_on_page`, the project's placed fits when
the caller gives them); the group follows the variant whatever
`draw_not_fitted` says.
Power ports never do. The group is written whenever layers are, like the
other drawing groups, and it is visible on open unless the dialog's
"Not-fitted parts (variant)" row is unticked; switched off in the reader it
hides those parts and leaves every fitted part as it was.

The group names in the file are English whatever the UI language (output is
locale-invariant, DECISIONS 2026-11-07); the Export PDF dialog names each
layer row from the message catalog (`pdf-layer-*`). The Signal harnesses
group is written like the other drawing groups, harness or not: on a page
with no harness it holds no drawing.

Not in any group, so always visible: the page's paper fill, free drawings
(Bezier curves, dimensions and tables included), notes, no-connect and No-ERC
markers, and sheet symbols (a repeated sheet's stack and its ×N pill
included).

The Watermark group is written only when the export has a watermark. It
carries `/Usage << /Print << /PrintState /ON >> >>`, and the default
configuration has an `/AS` print event for it, so the watermark always
prints, even when the reader opened it hidden.

With `layers: None` none of this is written: no `/OCProperties`, no
`/Properties`, no marked content.

## Timing diagrams

A sheet's timing diagrams (#3522) print above everything else on the page,
as vector paths with their text as outlines, the same drawing the canvas
shows, in the print palette (`docs/architecture/snxsch-timing-diagram.md`,
"Drawing"). Schematics include ▸ Timing diagrams
(`PdfOptions::include_timing_diagrams`, on by default) leaves them out of
the export, the print preview and the SVG. A diagram whose source does not
read prints its last good drawing greyed, from
`PdfOptions::timing_last_good` (what the canvas last drew), or its empty
frame when it never drew; the export goes on, and
`PdfOutput::broken_timing_diagrams` lists each with its sheet and error for
the Messages line after the export (Caner, 2026-12-05).

## Pages

The Pages field takes All, Current or Specific. Specific reads sheet numbers
and ranges such as `1-2, 4` (mockup row 111); text it cannot read stays in
the box, marked, and Export refuses it. The preview shows the pages the file
prints: both resolve the range by the export's rule, whose sheet numbers
`printed_sheet_numbers` names (#2787). Switching
away from Specific and back keeps the list in the box and prints it.

## From the command line

`export_schematic_pdf document=<sheet> path=<file.pdf> [pages=..] [layers=..]
[variant=..] [watermark=..] [links=..]` writes the PDF the dialog would,
starting from the options the dialog opens with (the sheet's paper, the
theme's colours, the project's active variant). `pages` is `all`, `current`
or the Pages list; `layers` is `all` or the ids of the groups visible on open
(`wires`, `harnesses`, `parts`, `net_labels`, `power_ports`, `title_block`,
`timing_diagrams`, `not_fitted`,
`watermark`) and writes a flat PDF when left out; `variant` is Base or a
variant the project defines. The watermark and link operands are under
"Links" and in `docs/DECISIONS.md`. The command is answered once the PDF is
written, and refused with the reason when the write fails. A file already at
`path` is replaced; a `path` that names a Signex document or lies in a
`.git` folder is refused, and so is one that is not a `.pdf` file (any
letter case). The answer names the sheet count, the sheet numbers printed, the variant, the groups written, the watermark and
whether links are written, and the printed pages' files and the table rows
written as links ("Table of contents links"). In a window the command opens
the dialog, as File ▸ Export ▸ PDF does.

## Bookmarks

- `bookmark_sheets` writes one item per exported sheet, pointing at the
  page's top-left corner.
- `bookmark_parts` writes one item per part (each symbol with a designator)
  in a Components group.
- `generate_nets_info` writes the Nets group, with net labels, ports and
  pins as chosen by `bookmark_net_labels`, `bookmark_ports` and
  `bookmark_pins`.
- With every one of `bookmark_sheets`, `bookmark_parts` and
  `generate_nets_info` off, the PDF has no `/Outlines`.

### Where the groups sit

| Setting | Components group | Nets group |
|---|---|---|
| Default (sheets on, `BySheet`, not global) | Under each sheet | Under each sheet |
| `global_bookmarks` | Top level, parts in sheet order | Top level |
| `part_bookmark_order: Alphabetical` | Top level, parts A to Z | Under each sheet unless `global_bookmarks` |
| `bookmark_sheets` off | Top level | Top level |

The rule for A to Z: `Alphabetical` always means one top-level Components
group in natural designator order (R2 before R10, the order the BOM and the
board report use, `signex_types::designator::compare_references`). With
`Alphabetical`, `global_bookmarks` decides only where the Nets group goes.
So the two options never both decide the Components group. A designator that
appears on several pages keeps its pages in page order. Each part item still
jumps to its own page and position.

With `bookmark_sheets` off there is no sheet item to nest under, so every
group sits at the top level, as in global mode.

## Links

With `links: true` (the default) each page lists `/Link` annotations in its
`/Annots` array. A link has no border and no appearance of its own; the
reader shows a hand cursor over it. Annotation objects are numbered after
the PDF layer groups, so a page with no link writes nothing new.

| Clickable area | Goes to |
|---|---|
| A sheet symbol's box | The top-left corner of the page that prints its child sheet. |
| A sheet entry (a square one text height round the entry point) | The child page's port of the same name, else that page's top-left corner. |
| A port (hierarchical label) on a child page | The entry of the same name on the sheet symbol that places the page, else that symbol's corner. |
| A global label | The same-named global label on the next exported page that has one, wrapping round to the first page. |
| A part whose datasheet is a web address | The datasheet, as a URI action, over the part's body. |
| A `[label](address)` link in text | The address, as a URI action, over the label as printed. |

- **Partner pages.** The child page is the exported page at the sheet
  symbol's placement (`InstancePath`), else the exported page of the file the
  symbol names, next to the parent sheet's file. A partner that is not among
  the exported pages (left out by the page range or the sheet picks) gets no
  link.
- **Where a page link lands.** `/XYZ` at the target point, keeping the
  reader's zoom.
- **Addresses.** Only `https://`, `http://` and `mailto:` addresses become
  links, and only plain ASCII ones with no space or control character
  (`links::linkable_uri`). A file path, a `~` placeholder or any other scheme
  prints as text with no link, so a PDF never asks a reader to open a local
  file or run a script.
- **Areas.** The area is the axis-aligned box of what is printed: a label's
  text box with half a text height round it, a part's body box, a text link's
  run from its ascent to its descent (turned text gets the box round the
  turned run).
- **Order.** Sheet symbols, then their entries, then parts, then ports and
  global labels, then text links, then cross-reference entries (see "Cross
  references"), so the smaller area wins where two overlap.

The headless and CLI command `export_schematic_pdf` writes the same PDF; its
`links=false` operand turns them off. The dialog has no switch for them yet
(no mockup row draws one).

## Cross references

Beside each Global label whose net continues on another page, the canvas,
the print preview and the PDF print where it continues: `[2/B3, 4/A1]`, the
page number and frame zone of each partner (#1273).

- A partner is another Global label on the same net of the stitched project
  (`signex_net::NetIndex::port_cross_refs`), printed on another page. A
  label on the same page is not a partner. Hierarchical labels, sheet
  entries and power ports carry no cross reference.
- The page is the project's page number (#1081), the one the title block
  prints, so a sheet placed twice is two pages and each copy lists the
  other.
- The zone is the partner's frame zone, row letter then column number, on
  the standard frame with the partner sheet's own zone counts. A partner
  page that draws no zones prints the page number alone. Two partners in
  the same zone of one page print once.
- Entries are ordered by page, then left to right.
- The text sits past the far end of the label's flag, on the side the flag
  points to, in the frame's regular face and ink, at 0.8 of the label's
  size.
- In the PDF each entry is a link to its page, landing 15 mm above and left
  of the partner label, written by the rules of "Links": in the page's one
  `/Annots` array after its other links, and none with `links: false` (the
  text still prints). An entry whose page is not in the export is printed
  but not linked.
- A loose sheet is one page, so its labels have none.
- The canvas shows the index it has until the rebuild an edit asked for
  lands; the sheet in view asks for one when it has a Global label.

`query_cross_references document=<sheet>` answers the same table for an
open sheet: each Global label with, per placement, the printed text and its
targets (page, zone, position).

## Table of contents links

A table row that opens a sheet (a contents table's row,
`docs/SCHEMATIC_TABLES.md`) is a link in the PDF (#2663): a borderless
`/Link` annotation over the whole row whose GoTo action shows the page that
prints that sheet, fitted in the window. The row's link is resolved from the
folder of the sheet holding the table, the same way a double-click on the
canvas resolves it.

- A row whose sheet no exported page prints (a page range that leaves it
  out, a sheet the project does not reach) stays plain text.
- When several pages print one file (the channels of a repeated sheet), the
  table's first row naming that file goes to the first such page, the second
  to the second, and a row past the last goes to the first.
- The row links go in the page's one `/Annots` array after the links of
  "Links" and the cross-reference entries, numbered after them, and are left
  out with `links: false`, as every other link is.

Headless and CLI: `export_schematic_pdf document=<sheet> path=<file.pdf>` (the
command of "Links" above, with all its operands) also answers with
`page_files`, the sheet file of each printed page in print order, and
`table_links`, each entry `{"page", "row", "link", "target_page"}`, pages and
rows counted from 1 (empty with `links=false`). In a window the command opens
Export PDF on the sheet, the sheet Print Preview.
