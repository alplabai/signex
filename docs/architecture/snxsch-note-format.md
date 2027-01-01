# `.snxsch` text note format (#1114)

A text note is plain or rich. A plain note is the note of mockup row 47,
drawn through the Signex markup. A rich note (mockup row 203) holds Typst
source as its text. Either way the text is the note's source: it is stored as
text in the note's own sheet, next to its position, and switching the format
never changes it. No rendered output is ever stored.

## On disk

| What | Where it lives |
|---|---|
| The text (plain text or Typst source) | `text` of the note's row in `[[extras.sheet.text_notes]]`, as before |
| The format | `[extras.sheet.note_formats]`, note uuid to format word |

**`note_formats`.** A table in `[extras.sheet]` from note uuid to a format
word. Only a rich note is written, as `"typst"`; a plain note has no entry,
and the table is omitted when no note is rich. A sheet with only plain notes
therefore re-saves byte-identical. Neither table takes a format token: the
sheet writes the token its other content needs (`docs/FORMAT_VERSIONS.md`).

The format is kept beside the notes rather than as a key in the typed
`text_notes` array, for the reason the note font family and the lock are
(`snxsch-font-family.md`, `snxsch-object-lock.md`): a build that predates it
drops unknown keys nested in that array on re-save, but keeps unknown keys of
the extras table.

The source goes through the TOML string escaping of the `text` key, so
newlines, tabs, `#`, `$`, quotes and backslashes round-trip exactly
(`format::note_format_tests`).

## Reading

- An entry whose note no longer exists matches nothing and is not written
  back.
- A word this build does not know (from a newer build) reads as plain. The
  entry is kept and written back while its note exists and stays plain;
  choosing a format for that note replaces it.

## Older builds

An older build keeps `note_formats` as an unknown key and writes it back, so
the format survives a round trip through it. It draws the note as plain text.

## Editing

The Format row of a text note in Properties (Plain / Rich text) and the
catalog command `set_text_note_format` set it, one undo step each, through
`Command::UpdateTextNoteProps`. A locked note refuses the change. A new note
starts plain.

## Frame and Size

A rich note's Frame and Size sections (mockup row 203) are kept in
`[extras.sheet.note_layouts]`, note uuid to a key table, beside the notes for
the reason the format is:

| Key | Value | Default (not written) |
|---|---|---|
| `frame` | `none`, `border`, `filled` or `sticky` | `none` |
| `border_mm` | outline width in mm | Auto: the sheet's line width |
| `padding_mm` | space inside the frame, mm | `0` |
| `size` | `fit_text`, `fixed_width` or `fixed_box` | `fit_text` |
| `width_mm` | box width of Fixed width and Fixed box | unset: 50.8 mm |
| `height_mm` | box height of Fixed box | unset: 25.4 mm |

An entry holds only what differs from the default, in key order, and a note
with nothing set has none, so the table is absent until a section is used.
A key this build does not know, or a word it does not read, is kept for its
note and written back in place; a length that is not a finite number at or
above zero reads as unset. The sections are kept when the note goes back to
plain, which ignores them (`format::note_layout_tests`).

### Sticky frame

`frame = "sticky"` (#4423) is a Filled frame drawn as a note card: the box's
lower-right corner is cut at 45 degrees, 2.54 mm along each edge (never more
than the box's shorter edge), the cut corner is drawn turned up over the text
as a small triangle (the fold), and a soft shadow sits 0.508 mm right of and
below the body. The canvas, the SVG and the PDF draw it from one geometry
(`signex_notebook::note::PlacedNote::sticky_body`, `sticky_fold`,
`sticky_shadow`) and one set of tints (`StickyTints`), in this order: the
shadow, the body, the text, the fold.

The body is filled and outlined as a Filled frame is: the note's own fill and
border colour where set, else the paper tone and the theme's note colour. The
tints come from those two colours and the paper, per channel in 0 to 255:
`shade(a, b, s)` is the lower of `a` and `b` plus `s` of the step between
them, rounded, and `fade(p, c, paper)` moves `c` `p` percent of the way to
the paper, truncated.

| Piece | Fill | Line |
|---|---|---|
| Fold | `fade(75, shade(fill, black, 0.8), paper)` | `fade(75, shade(line, black, 0.2), paper)` |
| Shadow | `fade(85, shade(fill, black, 0.2), paper)` | as the fold's line |

The shadow is drawn at 125 of 255 opacity; a page has no opacity, so the SVG
and the PDF print it already mixed into the paper. That mix is opaque, so on
a note whose own fill is not solid (alpha below 255, clear included) the page
prints the shadow at the back, under the circuit, with the body's
see-through box, and what the note lies over still shows, as on the canvas.
The fold takes the body's alpha, as on the canvas: on a see-through note the
page prints the fold's fill at the back too and only its line over the text,
and a clear note's fold has no fill.

A sheet with a sticky note writes `snxsch/1.21` (`docs/FORMAT_VERSIONS.md`).

## Colours and author

A note of either format may have colours and an author of its own (#4368).
They are optional keys of the note's row in `[[extras.sheet.text_notes]]`,
written only when set:

| Key | Value | Unset means |
|---|---|---|
| `fill` | `#rrggbbaa`, the box fill | no fill (a Filled frame keeps the paper tone) |
| `border_color` | `#rrggbbaa`, the frame line | the theme's note colour |
| `text_color` | `#rrggbbaa`, the text | the theme's text colour |
| `author` | plain text | no author |

A sheet whose notes set none keeps its token and its bytes; a note that sets
one writes `snxsch/1.17` (`docs/FORMAT_VERSIONS.md`), which a 1.16 build opens
read-only because it would drop these keys on save. A blank `author` (empty
or spaces) read from a file is kept and written back byte for byte, but it
does not count: a sheet whose only one is a blank author keeps its lower
token (`TextNote::has_own_style`). The colour codec is the
bus colour's: a value that is not `#RRGGBB` or `#RRGGBBAA` refuses the file.

**Where each applies.** A set colour draws what it colours whatever the
frame, on the canvas, in the SVG export and in the PDF export:

- `text_color` replaces the theme's text colour for the note (a rich note's
  glyphs drawn in the note's ink, a plain note's text).
- `fill` fills the note's box. A rich note's box is its frame box; a plain
  note's box is its text box with 0.5 mm around it. A set fill wins over a
  Filled frame's paper tone.
- `border_color` strokes the box in that colour. A rich note with frame
  None and a set border colour or fill draws the box too (the line only when
  a border colour is set); a plain note has no frame, so a set border colour
  draws an outline around its text box.
- The exports have no alpha for a fill or a line. A fill at alpha 0 prints
  no fill (and so no Filled frame paper either: the set fill wins). A fill
  between alpha 1 and 254 prints as its colour laid over the paper by its
  alpha, at the back under the circuit, so the circuit over it stays
  visible; this holds for a rich note's box too. A solid fill (alpha 255)
  prints as before. A line's alpha is not printed.
- In a Black & White export a note's own fill prints as paper, never black,
  so the black text over it stays readable; its border line and text print
  black as every line and text does.

**Stacking.** One rule for the canvas and the SVG and PDF export: a plain
note's own box (fill and border) is at the back, under the circuit, with
the drawings placed Behind (on the canvas the `SceneBucket::Drawings`
bucket); its text is above the circuit. A rich note, its frame box with
it, draws above the circuit, as a rich note always has; in the exports
only the box of a see-through fill of its own goes at the back, as above.
The export decides how each note prints (rich drawing or text) before it draws the circuit, so
a rich note that does not compile gets its box at the back as a plain note
does.

**Box size.** A plain note's box is measured on the text it draws, with
`${...}` special strings resolved, on the canvas as in the export; its
hit and selection box is measured on the same text. A text with no `${`
that does not start with `=` is drawn as stored and is not resolved.

`author` is not drawn on the canvas or in an export; it is shown and edited
in Properties.

**Editing.** Properties shows an Appearance section for a selected note: Fill,
Border color and Text color (each a colour field with its preset popover, a
typed hex code and Default, which sends the colour back to the theme's) and
Author. Each change is one undo step through `Command::UpdateTextNoteProps`
(`TextNoteProps::fill`, `border_color`, `text_color`, `author`; a blank author
clears it). A locked note refuses the change.

## Drawing

A rich note compiles in the Design Notebook's Typst world
(`signex_notebook::note`): Typst 0.15.1, the fonts bundled with Typst, the
`@signex/notebook` package, the bundled `@preview` packages
(`docs/NOTEBOOK_PACKAGES.md`, #3030) and nothing else. No file, package
download or system font is read, so a note draws the same on every machine;
`#import` of any other package (refused with a message that lists the
bundled set) and `#read` or `#image` of a file are compile errors. The
compile lays the source out on a page as wide as the Size section's width
(less the padding), or as wide as its longest line for Fit text, at the
note's text size (its capitals, as every sheet text) and with its Justify H.
The result is lowered to vector paths in mm (glyph outlines and shapes); the
canvas, the SVG export and the PDF export all draw those paths. Typst's
default black draws in the note's ink, any other colour as written.

The box (the drawing plus the padding, or the set width and height) is placed
against the note's position by Justify H and V and turned with the note. A
Fixed box leaves out every glyph or shape that reaches past it and carries a
small corner mark.

**Cache.** A compile is keyed by a hash of the source, the width, the text
size, Justify H, the Typst release and the bundled package version. The app
compiles in a task every rich note of the open sheets whose key it has not
seen, once; an unchanged note never compiles again and the same text on many
sheets compiles once. The editor's typing compiles after a 150 ms pause.
Past 512 entries the least recently used compile goes, never one a note of
an open sheet shows, so many notes never compile again in a loop (#3248).

**Time limit.** Typst has no step counter and does not cap a `for` loop, so
every note compile (the sheet's, the editor's, `compile_rich_note`'s and the
exports') runs on a large-stack thread of its own and is reported as stopped
after 20 s; the loop is left to end on its own. At most two compile threads
run at once, stopped ones included: a compile takes a slot before its thread
starts and gives it back when the thread ends. A compile that finds both
slots taken waits for one while a holder is still within its limit, and is
refused as busy at once when both holders are past it. So a looping note
holds at most two cores, however often the editor's typing pauses, and
Export PDF, Print Preview and a headless run still finish (#3248, the note
side of #3020). The app and the exports share the two slots. A source whose
stopped compile still runs is answered as stopped at once, with no thread,
until that thread ends, so one looping note holds one slot and the notes of
other sheets still compile (#3275). A compile that panics is an error at
once, not a stopped compile (#3080).

A stopped compile is cached like an error until the text changes. A busy
refusal is not cached and the note is not marked as failing: the sheet asks
again on the next update after a slot frees, and the editor on its next
typing pause. Messages says once for each note that it is not drawn yet, on
its sheet with Show (#3275); it says so again only after the note's text
changes, the note leaves the open sheets, or its text compiles and is
refused again later. The PDF export prints such a note as its source and
says in Messages how many notes it printed that way. Print Preview does the
same once per layout, counting the notes on the pages drawn so far (#3275).

The limit is on time only, not on memory: a stopped compile that keeps
allocating keeps growing until its loop ends, as an unbounded compile did
before the limit.

**Errors.** A note that does not compile keeps its last good drawing on the
sheet with a red corner mark, and its first error goes to Messages once per
text, with Show on the note. A note that never compiled draws its source as
plain text. The SVG and PDF export compile each rich note as they write it
and print the source as text when it does not compile.

## The in-place editor

Double-click a rich note, choose Edit… beside its Text in Properties, or
choose a search hit inside its source: the editor opens over the sheet above
the note (below it when there is no room), drawn in Graphite Dark in both
themes (mockup row 203, decided as drawn). The source has line numbers and
the notebook editor's colours; the preview beside it is the note as it will
draw, recompiled as you type, the last good drawing kept under an error.
The toolbar wraps the selection in bold, italic, a heading, a list, math, a
link or a table (the empty markup when nothing is selected). Ctrl+Enter or
Apply makes the typed text the note's in one undo step; Esc or Cancel drops
it, whatever has the focus; a toolbar press gives the focus back to the
source. A search hit opens the editor with the cursor on the match.

**Links.** Ctrl+click on a link of a rich note, on the sheet or in the
preview, opens it: an `http(s)` address in the browser, or a document or
picture under the project folder in its viewer. A file opens only when its
extension is `.pdf`, `.png`, `.jpg`, `.jpeg`, `.gif`, `.webp`, `.bmp`,
`.tif`, `.tiff`, `.txt`, `.md` or `.csv`; in the task, before the viewer is
asked, it must not be a symbolic link, must resolve under the project folder,
must be a regular file and must not be marked executable, and a PDF or
picture must start with that type's signature, since a launcher may pick the
viewer by content; the viewer gets the canonical path the checks read
(#3248). A path that
leaves the project folder or names another scheme is refused. A link a Fixed
box clips is not drawn and does not take the click. A plain click selects
the note.

**Commands.** `set_text_note_frame`, `set_text_note_size`,
`apply_rich_note_edit`, `edit_rich_note`, `cancel_rich_note_edit`,
`wrap_rich_note_selection`, `open_rich_note_link` and `compile_rich_note`
(`docs/CLI.md`, "Rich text notes").

## Typst release

A sheet records the Typst release its rich notes were written for (#3029),
as `typst_version` in `[extras.sheet]`:

```toml
[extras.sheet]
typst_version = "0.15.1"
```

- **Recorded** in the same undo step as the edit when a note is made rich,
  when a rich note's source changes (the editor's Apply, the Text box,
  `apply_rich_note_edit`: any edit of the note's text), and by Re-render. Opening,
  drawing or saving a sheet records nothing, so a sheet is never changed by
  being looked at.
- **Written** only while a note of the sheet is rich, so a sheet without rich
  notes writes the bytes it always did. No format token: a key of the extras
  table, kept and written back by a build that predates it, as
  `note_formats` is.
- **Read**: a string is the release. Any other value is kept as an unknown
  key and written back as read. A sheet with rich notes and no key (written
  before #3029) records nothing until a note is edited.
- **Notice.** When the selected rich note's sheet recorded another release
  than the build's, Properties shows a quiet line under Edit… ("Rendered
  with Typst 0.14.2; drawn now with 0.15.1.") with Re-render. The note is
  already drawn with this build's Typst; Re-render records this build's
  release, one undo step, and the line goes. A locked note's Re-render is
  greyed, as its other rows are.

## Not yet built

A PDF link annotation for a note's link (the PDF draws the link text only),
images inside a note, and a persistent cache across sessions.
