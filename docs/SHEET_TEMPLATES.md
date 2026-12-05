# Sheet frame templates (`.snxsht`)

A `.snxsht` file is a user sheet template: the page frame and title block a
sheet is drawn and printed with (#3510). It is not the `.snxsch` a new sheet
starts from, which [SNIPPETS_AND_TEMPLATES.md](SNIPPETS_AND_TEMPLATES.md)
calls a sheet template too; a `.snxsht` holds no sheet content.

The built-in templates (ISO A0 to A5, ANSI A to E) are in
`signex_output::template::builtin`. A user template has the same model,
`signex_output::template::Template`.

## Code

- `signex_types::format::SheetTemplateFile` is the file:
  `SheetTemplateFile::parse(&str)` and `write_string()`, pure text to data
  and back (`crates/signex-types/src/format/sheet_template.rs`, rows in
  `sheet_template_rows.rs`).
- `signex_output::template::{parse_template, emit_template}` map it to and
  from a `Template`: the page size token to `PageSize` and the font styles to
  `FontStyle`. A page size token this build does not know is
  `SnxshtError::UnknownPageSize`, naming the token.
- `parse_template(text, fallback_id)` gives the template the file's `id`, or
  `fallback_id` when the file's `id` is empty.

## Where templates are found, and picking one

Signex reads the `.snxsht` files in a `templates/frames/` folder, not
recursively, in two places (Caner, 2026-12-04, #3510):

- the folder of the project the active sheet belongs to;
- the folder of each open library.

This folder is kept apart from the circuit templates in `templates/sheets/`
([SNIPPETS_AND_TEMPLATES.md](SNIPPETS_AND_TEMPLATES.md)): the New Project and
New Schematic pickers never list a frame template. In code the folder is
`signex_types::reuse::ReuseKind::FrameTemplate`; a file whose name is not a
valid store name (`reuse::checked_name`) is skipped, as in the other store
folders.

The folders are read off the update thread (`app/sheet_templates`) when the
active sheet uses templates (its Format is Template, or it names one) and
the set of folders changed: a project opened, a library opened or closed.
They are read again each time the Template menu opens, so a file added on
disk shows. A file that cannot be read or parsed is said in Messages with the
file and the error, and the other files still load.

A template's id is the `id` in its file, else the file name without
`.snxsht`. An id is listed once, from the first group in the order Project,
Library, Built-in; Messages names the file (or built-in) it hides. This
duplicate rule is to be confirmed by Caner.

Page Options ▸ Format ▸ Template shows the list in groups: Built-in (led by
"Built-in default", which names no template), Library templates (one group
per library, by its name, when more than one library has templates) and
Project templates. An empty library or project group is not shown. Picking
a template is one undo step (`Command::ApplyPageTemplate`): the sheet names
it, Format becomes Template, and the paper size, orientation, border and
zone counts come from the template. A template without zone markers sets
both zone counts to 0; Show Title Block stays the sheet's. A custom page is
set at its millimetres as drawn. Picking "Built-in default" only clears the
id. A sheet naming a template nothing lists keeps its id; the menu shows it
as "<id> (missing)", and the frame is drawn with the built-in default.
`SheetTemplates::resolve(id)` answers which template an id names (a user
template, a built-in, or missing) for the drawn frame.

## Drawing and printing

The canvas, the cross-reference zones, the PDF export and the print preview
all draw a sheet with the template it names (Caner, 2026-12-04, #3510). One
helper decides it: `TemplateSet::for_sheet(sheet)`
(`app/sheet_templates/set.rs`) gives the named template, or
`Template::standard()` (the frame and title block every sheet drew before)
when the sheet names none or a missing one. `Template::sheet_frame` then
takes the template's margin and title block and the sheet's own border, zone
counts and Show Title Block (`Frame::with_sheet_settings`, #1134), and
`lower_sheet_frame` lowers it for every consumer.

- Canvas: `sheet_frame_for_path` borrows a user template; nothing is copied
  per redraw. The frame is lowered again when a template listing lands.
- Cross references: a partner's zone is read on its sheet's template frame.
  The net index jobs hold a shared copy of the templates (`TemplateSet`); a
  listing that lands later is used by the next index.
- PDF and print preview: `PdfOptions::sheet_templates` maps each printed
  page's file to its template, filled by the app (`pdf_sheet_templates`); a
  page not listed prints `Template::standard()`. Before #3510 the PDF always
  printed the standard frame (approved behaviour change).
- A missing id draws the standard frame and keeps the id. Messages says so
  once per id per session, after the folders in view were read: "<sheet
  file>: frame template '<id>' is not in the open libraries or the project;
  the default frame is drawn". The line is logged from `update`, never from
  a view.
- The New sheets preview of the project tab shows a new sheet, which names
  no template, so it draws the standard frame.

## Version

Token `snxsht/1` ([FORMAT_VERSIONS.md](FORMAT_VERSIONS.md)). A file without a
token, or of a newer major (`snxsht/2`), is refused. A newer minor
(`snxsht/1.1`) reads, and `SheetTemplateFile::is_newer_minor` /
`Template::is_from_newer_minor` say so; writing it is refused, so content this
build cannot represent is never lost.

## Layout

Signex writes a template one way only, so a file it wrote reads back and
writes again byte for byte. Every length is an integer number of nanometres,
as in `.snxsch` and `.snxpcb`.

```toml
format = "snxsht/1"
id = "acme_a4"
display_name = "Acme A4"

[page]
size = "iso_a4"
orientation = "landscape"

[frame]
border_margin = 10000000
show_border = true
show_zone_markers = true
horizontal_zones = 8
vertical_zones = 6

[title_block]
width = 110000000
height = 28000000

[title_block.cells]
content = """
x  y  w          h        caption  value     font_family  value_size  value_style
0  0  110000000  9000000  Title    ${TITLE}  Roboto       3500000     bold
"""

[title_block.fields]
content = """
name  x        y        font_family  font_size  font_style  default_text
Note  2000000  2000000  Roboto       2500000    italic      "Drawn by ${DRAWNBY}"
"""
```

### Manifest

| Key | Meaning |
|---|---|
| `format` | The token. |
| `id`, `display_name` | The template's id and the name shown for it; either may be empty. |
| `page.size` | `iso_a0` to `iso_a5`, `iso_b5`, `ansi_a` to `ansi_e`, `us_letter`, `us_legal`, `tabloid`, or `custom`. |
| `page.width`, `page.height` | A custom page's edges, nm, each from 10 to 5080 mm. Only a custom page has them. |
| `page.orientation` | `landscape` or `portrait`. |
| `frame.border_margin` | Page edge to drawing area, nm. |
| `frame.show_border`, `frame.show_zone_markers` | Booleans. |
| `frame.horizontal_zones`, `frame.vertical_zones` | Zone counts, 0 to 255. |
| `title_block.width`, `title_block.height` | The title block's size, nm. |

### TSV blocks

Each block is a table with one `content` key holding a header row and one row
per item, cells quoted and escaped as in `.snxsch`. Positions are from the
title block's top-left corner. A style is `normal`, `bold`, `italic` or
`bold_italic`.

| Block | Columns |
|---|---|
| `[title_block.cells]` | `x`, `y`, `w`, `h`, `caption`, `value`, `font_family`, `value_size`, `value_style` |
| `[title_block.fields]` | `name`, `x`, `y`, `font_family`, `font_size`, `font_style`, `default_text` |

A `value` or `default_text` may hold `${TOKEN}` substitutions.

### Limits

Every length is finite and no larger than a page edge, 5080 mm. Sizes (the
margin, the title block's size, a cell's `w` and `h`, text sizes) are not
negative; positions may be. Each block holds at most 4096 rows
(`MAX_TEMPLATE_CELLS`, `MAX_TEMPLATE_FIELDS`). The reader and the writer apply
the same limits, so a file Signex writes always reads back.

### Unknown content

A key this build does not know, at the top level or in `[page]`, `[frame]` or
`[title_block]`, is kept and written back, scalars and tables alike. A TSV
column it does not know is kept per row and written after the known columns.
A key beside `content` in a TSV block table is refused, since the writer has
no place to put it back.

### Errors

A file that cannot be read is a `SheetTemplateError`, shown to the user, never
a panic: the token (`Version`), invalid TOML (`Toml`), a manifest number out of
range (`BadNumber`, naming the key, such as `frame.border_margin`), an unknown
token (`BadToken`), a bad row (`BadRow`, naming the block and the row, counted
from 1 without the header), a bad block header (`BadBlock`) and a block over
its row limit (`TooManyRows`).
