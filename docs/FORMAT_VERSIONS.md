# Format versions

Every native file Signex writes starts with a format token,
`<kind>/<major>[.<minor>]` (`snxsch/1.1`). The symbol and simulation files
spell the major with a `v` (`snxsym/v3`). One policy, `FormatVersion` in
`signex_types::format_version` (#2207), checks the token of every format; a
format declares only its own table row below.

## The rules

- **Save** writes the format's current token. The exceptions are `.snxsym`,
  `.snxfpt`, `.snxsch`, `.snxpcb`, `.snxprj`, `.snxnbk` and `.snxlib`: each writes the lowest token the content needs. A
  library stays `snxlib/2`, byte for byte, and writes `snxlib/2.1` while a
  manufacturer part carries a hand-entered stock or lifecycle (#3046). A
  notebook file stays `snxnbk/1`, byte for byte, and writes `snxnbk/1.1`
  while its own body holds a `#wavedrom` timing block (#3522). A
  symbol file without polygons, De Morgan bodies, the `v4` shapes, a No fill shape or a picture (table below) stays `snxsym/v1`; a
  schematic stays `snxsch/1.1`, byte for byte, unless a No-ERC directive
  names the rules it silences, which writes `snxsch/1.2` (#1699), or it holds
  any Schematic Refinement content (a harness object, a union, a Bezier,
  dimension or table drawing, a Net Parameters directive, or a Blanket or
  Differential Pair using a field added with them), which writes
  `snxsch/1.3` (`docs/architecture/snxsch-refinement-objects.md`), or a bus
  with its own width or colour, which writes `snxsch/1.4`
  (`docs/architecture/snxsch-wire-color.md`), or an ellipse, elliptical arc
  or round rectangle drawing (#1267), which writes `snxsch/1.5`, or an
  embedded library body with a shape marked No fill, which writes
  `snxsch/1.7` (#2511), or a Net Blanket asking for a board pour, which
  writes `snxsch/1.8` (#2664), refs-only project sheets included, or an
  embedded library body with a pin that carries a second inside-edge mark
  (`inside_mark`), which writes `snxsch/1.9` (#3229), or a Net Parameters,
  Differential Pair or Net Blanket directive whose Display is not Box,
  which writes `snxsch/1.10` (#3397), refs-only project sheets included, or
  a net with a name/value parameter, which writes `snxsch/1.11` (#3482), or
  a timing diagram, which writes `snxsch/1.12` (#3522), or a sheet symbol
  linked to a library device schematic, which writes `snxsch/1.13` (#3511),
  or a part with a parameter text on the sheet, which writes `snxsch/1.14`
  (#4070), or a Net Parameters directive or Differential Pair with a colour
  of its own, or a Net Parameters flag that points other than up, which
  writes `snxsch/1.15` (#4358), refs-only project sheets included, or an
  embedded library body with a picture, which writes `snxsch/1.16` (#4367),
  or a text note with a colour or an author of its own, which writes
  `snxsch/1.17` (#4368), or a bold or italic designator, value, parameter
  text, net label or text note, which writes `snxsch/1.18` (#4394), or a
  sheet symbol name, file name or sheet entry with a font of its own, which
  writes `snxsch/1.19` (#4400), refs-only project sheets included, or an
  embedded symbol body text with its own font family, which writes
  `snxsch/1.20` (#4401; the three numbers are set at merge), or a sticky
  note, an image border with its own width or colour, or a Net Blanket with
  its own colour, fill or line style, which writes `snxsch/1.21` (#4423),
  refs-only project sheets included, or an embedded library body with a pin
  that lists several pads (`1,10`), which writes `snxsch/1.22` (#4424),
  whatever else the sheet holds.
  A board
  stays `snxpcb/1.4`, byte for byte, writes `snxpcb/1.5` when a layer has a
  colour of its own, `snxpcb/1.6` when it has rooms (#2457) and `snxpcb/1.8`
  when its stackup has a name (#2833), a board sketch pattern repeats a baked
  target (#2517) or an array has a numbering sweep other than row by row
  (mockup row 126), `snxpcb/1.9` when a pour is shelved (#2738),
  `snxpcb/1.10` when its stackup carries a finish or a layer's loss tangent
  (mockup rows 176 and 177), `snxpcb/1.11` when it has a pour cutout
  (#2871), a dimension with a non-default look (#2868) or of a kind other
  than aligned (#2507), a drawing or
  string on a copper layer (#2883) or an unfilled pour (#2506),
  `snxpcb/1.12` when it has a layout plan (#2942), a length-matching group
  (#2797), a teardrop rule other than the default
  (`[board_options.teardrops]`) or a pour with corners other than Sharp
  (#2578) or a hatched fill (#2579), `snxpcb/1.13` when its board
  sketch has a linear pattern with a suppression list (#2688) or a pour
  with corners other than Sharp (#2598), `snxpcb/1.14` when a board
  sketch cutout is a pocket with a depth or a bottom side (#2595),
  `snxpcb/1.15` for any content of the P1 batch: a pour Update PCB made
  from a Net Blanket (#2664), a via plating in the stack's finish
  (#2587), stored via types or a via's fill, plug side or cap (#2576), a
  locked arc, string, dimension, drawing or copper area (#2582), or a
  track, arc or board line that ends Square or Flat (#2575),
  `snxpcb/1.16` when a placed footprint carries a cutout or pocket of its
  own (#3201) or a pad has an exact slotted drill (#3128), and
  `snxpcb/1.17` when a track is tented on either side (#2581), or when the
  board has a pad mask or paste expansion rule or a placed pad sets its own
  expansion (#3228), and `snxpcb/1.18` when a board sketch pattern numbers
  counter-clockwise from pin 1 (mockup row 221), and `snxpcb/1.19` when the
  board sets a pour clearance (#3479), `snxpcb/1.20` when a board
  dimension is a diameter, angular, baseline, datum, leader or centre mark
  dimension or sets one of their keys (#2906), `snxpcb/1.21` when a via
  or through-hole pad has a ring removed (#3499), `snxpcb/1.22` when
  the board angle step is on (#3672), `snxpcb/1.23` when a board
  drawing is filled (#4324), `snxpcb/1.24` when a length-matching
  group sets a skew (#4365), `snxpcb/1.25` when a pour sets a neck
  width (#4371), `snxpcb/1.26` when a pour sets its own board-edge
  clearance (#4380), `snxpcb/1.27` when a board string sets a
  font, bold, italic or inverted key (#4383), `snxpcb/1.28` when a
  keepout says what it keeps out or a footprint owns a keepout (#4355),
  `snxpcb/1.29` when the board sets a legend clip or its clearance
  (#4426), `snxpcb/1.30` when a pour holds its source file's fill
  (#4540), `snxpcb/1.31` when a board pad has a connect style of
  its own (#4559), `snxpcb/1.32` when a footprint's designator or
  comment sets a face key (#4383), `snxpcb/1.33` when a board string
  sets its own mirror (#4503), `snxpcb/1.34` when a footprint's free
  text sets a face, inversion or mirror key (#4582), and `snxpcb/1.35`
  when any text face saves an inverted box size (#4585). A
  footprint file writes `snxfpt/1.5` for any of the 1.5 content listed in
  its row below, `snxfpt/1.7` when a footprint has graphics on other board
  layers (#3133), `snxfpt/1.8` when a footprint sketch has a suppressed
  constraint (#2687), `snxfpt/1.9` when it holds 1.9 content (a Close up
  pattern, #3257; a named sketch pad, #3255), `snxfpt/1.10` when the Grid
  Manager's list differs from the defaults (#3284), `snxfpt/1.11` for
  such a pocket, whatever else it holds, `snxfpt/1.12` when a pattern
  numbers counter-clockwise from pin 1, and `snxfpt/1.13` when a Pin 1
  marker names its pad (#4219). A sheet saved
  as part of its project writes `snxsch/1.6` with its library symbol bodies
  left in the project's table (#2212). A project stays `snxprj/1`, byte for
  byte, writes `snxprj/1.1` when it has variant settings, `snxprj/1.2`
  when a requirement has a waiver (#3066), `snxprj/1.3` when it holds
  library symbol bodies, `snxprj/1.4` when one of those bodies has a
  shape with an explicit No fill (#2511), `snxprj/1.5` when one has a
  pin with an inside mark (#3229), `snxprj/1.6` when it numbers by
  sheet prefix or stores one (#3458), `snxprj/1.7` when it holds a
  To-Do list (#3505) and `snxprj/1.8` when a BOM line keeps a pick rule, a
  fixed cell, a variant override (#2793) or an overage, or the project
  keeps a BOM overage or Build quantity (#3715), `snxprj/1.9` when one
  of its library symbol bodies holds a picture (#4367), `snxprj/1.10`
  when a body in its table has a text with its own font family (#4401;
  number set at merge) and `snxprj/1.11` when one has a pin that lists
  several pads (#4424). A build that
  reads only the lower token opens such a sheet or board read-only, with three
  exceptions. A build that reads up to `snxsch/1.4` has no curve drawing
  type, so it refuses a sheet that holds a curve drawing outright, a 1.5
  sheet or a 1.6 project sheet with curves alike (see `snxsch/1.5` below);
  nothing is read or overwritten either way. Likewise a build that reads up
  to `snxsch/1.15` or `snxprj/1.8` has no picture body graphic, so it
  refuses a `snxsch/1.16` sheet or `snxprj/1.9` project outright (#4367).
  And `snxsch/1.7` shipped
  before the `snxsch/1.6` it is numbered after: a build that reads 1.7 but
  not 1.6 refuses a 1.6 sheet by name (see "Numbers this build skips"). A
  project
  is different: a released build refuses a `snxprj/1.1` project on load; see
  the `.snxprj` variant settings row below.
- **Load** reads every token in the format's readable list. `snxsch/1` and
  `snxsch/1.0` are the same version.
- **A newer token** is refused on load with an error that names the token,
  says a newer Signex wrote it and lists what this build reads. The caller
  adds the file name (`parse schematic <path>`, `project file <path>`).
- **A newer minor** of `.snxsch` / `.snxpcb` / `.snxprj` opens for viewing instead: the
  document remembers the token and every save, Save As included, is refused,
  so content this build cannot represent is never dropped (#977, #1402). A
  read-only project shows a banner on its Project tab, gets no recovery copy,
  and changes to its file list are refused before any file moves. Close
  Project and Exit still save every other file with Save All, skipping it,
  and offer a discard that drops only its unsaved settings (#2904). The one
  write of such a project is File ▸ Save Project As… (#2908): a copy in a new
  folder whose `.snxprj` is written in this build's format. Unknown keys are
  kept where the object holding them has a bag for them, and a setting
  whose value this build cannot read (`fab_outputs`, `router_tool_diameter`,
  `rules.min_slot`) is kept as read and not listed (#4210). A key the copy
  would still leave out or change (a field of an object with no such bag,
  such as an unknown field inside a readable `fab_outputs`) is listed in the
  dialog, and nothing is written until the person agrees to go without it
  (`docs/PROJECT_SETUP.md`, "Save Project As"). A newer-minor sheet or board
  is copied byte for byte, so it stays read-only in the copy.
  The original file is never written.
- **An older or foreign token** that is not in the list, or a garbled one
  (`snxsch/01`, `snxsch/1.`, a number in a `.snxprj`), is refused naming it.
- **No token** is refused, except in `.snxprj`, where a file with no token
  predates it and reads as `snxprj/1` (#788).

## Formats

| File | Writes | Reads | Newer minor | No token |
|---|---|---|---|---|
| `.snxsch` | `snxsch/1.1`, `1.2` with a No-ERC rule list, `1.3` with Schematic Refinement content, `1.4` with a bus's own width or colour, `1.5` with a curve drawing (an ellipse, elliptical arc or round rectangle, #1267), whatever else it holds | `snxsch/1`, `1.1`, `1.2`, `1.3`, `1.4`, `1.5` | opens read-only | refused |
| `.snxsch`, sheet of a project | `snxsch/1.6` when the sheet is saved as part of its project, holds at least one library symbol body and the project file on disk holds every one of them (#2212; DECISIONS 2026-11-27): the bodies are left out, each symbol names its body by `body_ref` and the manifest's `body_table` names the `.snxprj`, relative to the sheet's folder (`format::BodyStorage::Project`). Otherwise, and for a standalone sheet, the tokens above with the bodies embedded, byte for byte. A 1.6 sheet with a part, read without its project, stays read-only, its parts drawn as missing bodies; one with no part needs nothing from it and opens for editing. A build that reads up to 1.5 would draw every part without pins, and a build that reads 1.7 but not 1.6 refuses the sheet by name | adds `snxsch/1.6` | opens read-only | refused |
| `.snxsch`, explicit No fill | `snxsch/1.7` while an embedded library body has a shape marked No fill (`authored_fill = "no_fill"` on a `lib_symbols` graphic, #2511; `format::sch_token`; DECISIONS 2026-11-27), whatever else the sheet holds; else the tokens above, byte for byte. A build before it would give the shape the default body fill. A shape's own fill colour (`authored_fill = { color = [r, g, b, a] }`, #2512) takes no token: an older build reads the shape as filled, draws the theme fill and drops the colour on save. Numbered after the `1.5` (curves) and `1.6` (project bodies, #2212); 1.6 landed after 1.7 was on trunk (neither is in a release yet), so a build that reads 1.7 but not 1.6 refuses a 1.6 sheet by name rather than opening it read-only | adds `snxsch/1.7` | opens read-only | refused |
| `.snxsch`, Net Blanket board pour | `snxsch/1.8` while a Net Blanket carries `board_pour` (its net, copper layer tokens and priority, #2664; `SchDirective::needs_board_pour_format`; DECISIONS 2026-11-29), whatever else the sheet holds and whether its bodies are embedded or left in the project (a refs-only 1.8 sheet names its `body_table` as a 1.6 sheet does and is read as one); else the tokens above, byte for byte, and taking the last pour off writes the lower token again. A build that reads up to 1.7 would drop `board_pour` on save | adds `snxsch/1.8` | opens read-only | refused |
| `.snxsch`, pin inside marks | `snxsch/1.9` while an embedded library body has a pin with `inside_mark` (#3229; `LibSymbol::has_pin_inside_marks`, one of the `snxsch_token` rules, checked right after the 1.10 rule), whatever else the sheet holds; else the tokens above, byte for byte, and the key is written only when set, so clearing the last mark writes the lower token again. The key holds the second inside-edge mark a pin's `shape_style` has no room for: `schmitt` beside a clock or a bubble, or one of `analog`, `digital`, `shift_right`, `shift_left`, `pi`, `sigma`, `open_collector`, `open_emitter`, `hi_z`; `shape_style` keeps the bubble and the clock or loop it always held, so a build that does not know the key still draws those. A refs-only sheet holds no body and keeps 1.6 (or 1.8); its project says it in `snxprj/1.5`. A build that reads up to 1.8 ignores the key and would drop it on save, so it opens 1.9 read-only. The mark is a key and not a new `shape_style` word on purpose: an older build refuses a word it does not know (the body fails to parse) instead of opening the sheet read-only | adds `snxsch/1.9` | opens read-only | refused |
| `.snxsch`, directive Display | `snxsch/1.10` while a Net Parameters, Differential Pair or Net Blanket directive has a Display other than Box (`display = "tag"` or `"glyph"`, #3397; `SchDirective::needs_display_format`, the `snxsch_token` rule right after net parameters), whatever else the sheet holds bar net parameters, and whether its bodies are embedded or left in the project (a refs-only 1.10 sheet names its `body_table` as a 1.6 sheet does and is read as one); else the tokens above, byte for byte: Box writes no key, so setting the last directive back to Box writes the lower token again. A build that reads up to 1.9 would drop the style on save, so it opens 1.10 read-only. Tests that need a newer minor than this build's use `snxsch/1.99` | adds `snxsch/1.10` | opens read-only | refused |
| `.snxsch`, net parameters | `snxsch/1.11` while any net has a name/value parameter (`[extras.sheet.net_parameters]`, #3482, DECISIONS 2026-12-03, Caner; `SchematicSheet::net_parameters`, `format::sch_token`, the `snxsch_token` rule right after timing diagrams, refs-only saves included), whatever else the sheet holds: 1.11 is 1.10 plus net parameters, so a sheet with both writes 1.11; else the tokens above, byte for byte, and the table is written only while a net has a parameter, so removing the last one writes the lower token again. The table is keyed by net name; each net holds an ordered array of `{ name, value }` tables with unique names. An entry whose net is not on the sheet is kept, never pruned on save. A build that reads up to 1.10 would not show or edit the table, so it opens 1.11 read-only; this build reads both 1.10 and 1.11 | adds `snxsch/1.11` | opens read-only | refused |
| `.snxsch`, timing diagrams | `snxsch/1.12` while the sheet holds a timing diagram (one `[[extras.sheet.timing_diagrams]]` row each: `uuid`, `name`, `position`, `rotation`, `scale_percent`, `size_mm`, `locked`, `source`, `bindings`; #3522, DECISIONS 2026-12-04, Caner; `SchTimingDiagram`, `format::timing_rows`, `format::sch_token`, the `snxsch_token` rule right after device sheet links, refs-only saves included), whatever else the sheet holds but a device sheet link: 1.12 is 1.11 plus timing diagrams, so a sheet with net parameters and a diagram writes 1.12, and one with a diagram and a device sheet link writes 1.13; else the tokens above, byte for byte, and removing the last diagram writes the lower token again. A refs-only 1.12 sheet names its `body_table` as a 1.6 sheet does and is read as one. The rows are a key of `[extras.sheet]`, not a drawing `type`, so a build that does not know them keeps and writes them back; a build that reads up to 1.10 or 1.11 still opens 1.12 read-only, as it would not show or edit the diagram. A turn or scale out of range is repaired on load and reported. Fields and rules: `docs/architecture/snxsch-timing-diagram.md` | adds `snxsch/1.12` | opens read-only | refused |
| `.snxsch`, device sheet links | `snxsch/1.13` while a sheet symbol links its child sheet to a library device schematic (a `library_sheet` table with `library`, `path` and `sheet_uuid` on a `[extras.sheet] child_sheets` entry, #3511, DECISIONS 2026-12-04, Caner; `ChildSheet::library_sheet`, `LibrarySheetLink`, `format::sch_token`, the `snxsch_token` rule right after parameter texts, refs-only saves included), whatever else the sheet holds (1.13 is 1.12 plus device sheet links, so a sheet with a diagram and a link writes 1.13); else the tokens above, byte for byte: the key is written only when set, so removing the last link writes the lower token again. A device schematic is a `.snxsch` file under the `devices/` folder of an open library; `path` is relative to the library, `/`-separated, and `sheet_uuid` is that file's `schematic_id`. A refs-only 1.13 sheet names its `body_table` as a 1.6 sheet does and is read as one. A sheet symbol is read with plain serde, so a link missing a field or holding a bad uuid refuses the sheet with a load error at that line. A build that reads up to 1.12 drops unknown keys of a typed sheet symbol on save, so it opens 1.13 read-only. The build that added 1.13 refused a `snxsch/1.12` file by name while 1.12 was reserved for timing diagrams; this build reads 1.12 (#3522) | adds `snxsch/1.13` | opens read-only | refused |
| `.snxsch`, parameter texts | `snxsch/1.14` while a part carries a parameter text (`[[extras.symbols.<uuid>.field_texts]]`, one table each: `uuid`, `name`, `show_name` when set, and `text`, a text property like `ref_text`'s with its `font_family` inside; #4070; `Symbol::field_texts`, `SymbolFieldText`, `format::sch_token`, the `snxsch_token` rule right after directive flag look, refs-only saves included), whatever else the sheet holds (1.14 is 1.13 plus parameter texts); else the tokens above, byte for byte: the key is written only when a part has a text, so taking the last one off writes the lower token again. A hidden text keeps its place and is still written. `name` is the parameter the text shows; a text whose parameter is gone draws nothing and is kept. A text's size is clamped on load as the designator's is. A refs-only 1.14 sheet names its `body_table` as a 1.6 sheet does and is read as one. A build that reads up to 1.13 keeps the key as an unknown key of the symbol's table but would not draw or move the texts, so it opens 1.14 read-only | adds `snxsch/1.14` | opens read-only | refused |
| `.snxsch`, directive flag look | `snxsch/1.15` while a Net Parameters directive or a Differential Pair has a colour of its own (`color`, a table of `r`, `g`, `b`, `a`) or a Net Parameters flag points other than up (`direction`: `right`, `left` or `down`), both in its `[[extras.sheet.directives]]` table (#4358; `SchDirective::color`, `SchDirective::flag_direction`, `format::sch_token`, the `snxsch_token` rule right after pictures in library bodies, refs-only saves included), whatever else the sheet holds (1.15 is 1.14 plus the flag look); else the tokens above, byte for byte: Theme (no colour) and up are not written, so taking the look off writes the lower token again. A refs-only 1.15 sheet names its `body_table` as a 1.6 sheet does and is read as one. A build that reads up to 1.14 would drop the keys on save, so it opens 1.15 read-only. Design note: [SCHEMATIC_DIRECTIVES.md](SCHEMATIC_DIRECTIVES.md#flag-look) | adds `snxsch/1.15` | opens read-only | refused |
| `.snxsch`, pictures in library bodies | `snxsch/1.16` while an embedded body of `lib_symbols` holds a picture (a body graphic of `type = "image"` with the sheet image's fields in library space; #4367; `LibSymbol::has_images`, `format::sch_token`, the `snxsch_token` rule right after note colours and author; maintainer decision 2026-12-27, "Library file + copy, v6"), whatever else the sheet holds (1.16 is 1.15 plus body pictures); else the tokens above, byte for byte, and a sheet whose last body with a picture goes writes the lower token again. A refs-only sheet keeps its bodies in the project, which says it in `snxprj/1.9`, and writes the token of its own content. The picture's file is the project's `assets/images/` path, copied there when the part is placed (`docs/SCHEMATIC_IMAGES.md`, "Images in library symbols"). A build that reads up to 1.15 takes 1.16 as a newer minor, but its body graphics have no `image` type, so it refuses to open the sheet at all rather than opening it read-only, as for a 1.5 curve (#3251); nothing is read or overwritten either way. Renumbered from 1.15 at integration, as #4358 took 1.15 first; no release wrote either | adds `snxsch/1.16` | opens read-only | refused |
| `.snxsch`, note colours and author | `snxsch/1.17` while a text note has a colour or a non-blank author of its own (the optional keys `fill`, `border_color`, `text_color` and `author` of its row in `[[extras.sheet.text_notes]]`; #4368; `TextNote::fill`, `border_color`, `text_color`, `author`, `format::sch_token` (`SNXSCH_FORMAT_NOTE_STYLE`), the `snxsch_token` rule right after text styles, refs-only saves included), whatever else the sheet holds (1.17 is 1.16 plus note colours and author); else the tokens above, byte for byte: a key is written only when set, so clearing the last one writes the lower token again. A colour is `#rrggbbaa` on write and `#RRGGBB` or `#RRGGBBAA` on read, as a bus colour is; any other value refuses the file and names the value. `author` is plain text. A refs-only 1.17 sheet names its `body_table` as a 1.6 sheet does and is read as one. A build that reads up to 1.16 drops the unknown keys of a typed note on save, so it opens 1.17 read-only. Renumbered from 1.15 at integration, as #4358 took 1.15 first; no release wrote either. Fields and rules: `docs/architecture/snxsch-note-format.md`, "Colours and author" | adds `snxsch/1.17` | opens read-only | refused |
| `.snxsch`, text styles | `snxsch/1.18` while a part's designator, value or parameter text, a net label or a text note is bold or italic (#4394; `schematic::TextStyle`, one value with `bold` and `italic`, shared by `TextProp`, `Label` and `TextNote`; `format::sch_token`, the `snxsch_token` rule right after sheet symbol text fonts, refs-only saves included), whatever else the sheet holds (1.18 is 1.17 plus text styles). Where it is written: `ref_style` / `val_style` tables in `[extras.symbols.<uuid>]` beside `ref_font_family` / `val_font_family` (the nested `ref_text` / `val_text` carry no style); a parameter text's `style` table inside its `text`; `[extras.sheet.note_styles]` by note uuid beside `note_font_families`; and an optional `text_style` column of the label rows (cells `bold`, `italic`, `bold italic`, empty for a plain label), the way the label `font_family` column is written. Each is written only for a text that is not plain, so setting the last text plain again writes the lower token, byte for byte. A `text_style` cell with a word this build does not know is kept as a foreign cell and the label reads plain. Font rotation is not a field: an import folds it into the text's rotation. Underline is not held. A refs-only 1.18 sheet names its `body_table` as a 1.6 sheet does and is read as one. A build that reads up to 1.17 keeps the keys and the column as unknown but would draw the texts plain, so it opens 1.18 read-only. Renumbered from 1.15 at integration, as #4358, #4367 and #4368 took 1.15 to 1.17 first; the final number is set when the change lands | adds `snxsch/1.18` | opens read-only | refused |
| `.snxsch`, sheet symbol text fonts | `snxsch/1.19` while a sheet symbol's name or file name, or a sheet entry, has a font family, size, bold or italic of its own (#4400; `schematic::SheetTextFont` on `ChildSheet::name_font`, `ChildSheet::filename_font` and `SheetPin::font`; `format::sch_token`, the rule right after symbol body text family on both token paths, refs-only saves included), whatever else the sheet holds (1.19 is 1.18 plus these fonts). Where it is written: `[extras.sheet.sheet_name_fonts]` and `[extras.sheet.sheet_file_fonts]` by sheet symbol uuid and `[extras.sheet.sheet_entry_fonts]` by entry uuid, beside the typed `child_sheets` rows, which carry none. Only a set font is written, so taking the last one off writes the lower token again, byte for byte. An entry whose uuid names nothing is ignored on load. A build that reads up to 1.18 would keep the maps as unknown keys but draw the texts in the default font, so it opens 1.19 read-only. Renumbered from 1.16 at integration, as #4367 took 1.16 first; the final number is set when the change lands | adds `snxsch/1.19` | opens read-only | refused |
| `.snxsch`, symbol body text family | `snxsch/1.20` while an embedded symbol body has a text with a font family of its own (#4401; `font_family` of a `Graphic::Text` in `lib_symbols`; `format::sch_token`, the rule right after the sheet looks on both token paths, embedding saves only: a refs-only save carries no body, and its project's table writes `snxprj/1.10`, as with body pictures), whatever else the sheet holds (1.20 is 1.19 plus this key). The key is written only when set, so a sheet with none keeps its token, byte for byte. A library graphic keeps no unknown keys, so a build that reads up to 1.19 would drop the family on save; it opens 1.20 read-only. Renumbered from 1.17 at integration, as #4368 took 1.17 first; the final number is set when the change lands | adds `snxsch/1.20` | opens read-only | refused |
| `.snxsch`, sheet looks | `snxsch/1.21` while a rich note has the sticky frame (`frame = "sticky"` in `[extras.sheet.note_layouts]`), an image has a border width or colour of its own (the optional `border_width_mm` and `border_color` keys of its `[[extras.sheet.images]]` row), or a Net Blanket has a colour, fill or line style of its own (the optional `color`, `fill` and `line_style` keys of the directive); #4423; `format::sch_token` (`SNXSCH_FORMAT_SCH_LOOKS`, `has_sch_looks`), the first rule of both token paths after pins with several pads, refs-only saves included), whatever else the sheet holds (1.21 is 1.20 plus the sheet looks); else the tokens above, byte for byte: each key is written only when set, so clearing the last look writes the lower token again. A border width that is not above 0 mm and at most 10 mm reads as unset. A refs-only 1.21 sheet names its `body_table` as a 1.6 sheet does and is read as one. A build that reads up to 1.20 does not draw these looks, so it opens 1.21 read-only. Renumbered from 1.18 at integration, as #4394, #4400 and #4401 took 1.18 to 1.20 first; no release wrote either. Fields and rules: `docs/architecture/snxsch-note-format.md`, "Sticky frame"; `docs/SCHEMATIC_IMAGES.md`, "File format"; `docs/SCHEMATIC_DIRECTIVES.md`, "Blanket look" | adds `snxsch/1.21` | opens read-only | refused |
| `.snxsch`, pins with several pads | `snxsch/1.22` while an embedded body of `lib_symbols` has a pin whose `number` lists several pads: split at commas, each part trimmed, empty and repeated parts dropped, at least two left (`1,10`, `A6, B6`; #4424; `schematic::pad_list`, `LibSymbol::has_pin_pad_lists`, the first `snxsch_token` rule, embedding saves only; Caner, 2026-12-30), whatever else the sheet holds (1.22 is 1.21 plus pad lists); else the tokens above, byte for byte. The number keeps the list as written, so the drawn number shows it; the netlist makes a terminal per pad, so Update PCB puts the pin's net on each pad. A refs-only sheet keeps its bodies in the project, which says it in `snxprj/1.11`, and writes the token of its own content. A build that reads up to 1.21 would read the list as one pad no footprint has, so it opens 1.22 read-only. Renumbered from 1.18 at integration, as #4394, #4400, #4401 and #4423 took 1.18 to 1.21 first | adds `snxsch/1.22` | opens read-only | refused |
| `.snxpcb` | `snxpcb/1.4`; `1.5` with layer colours; `1.6` with rooms | `snxpcb/1` to `snxpcb/1.6` | opens read-only | refused |
| `.snxpcb`, board sketch targets | `snxpcb/1.7` while the board sketch carries a slot, pour, mechanical drawing or component anchor (decision 2, 2026-11-20), or a reference dimension, pattern link, pattern mirror or pad override (decisions 5, 9, 10), rooms or not; else the token above, byte for byte | adds `snxpcb/1.7` | opens read-only | refused |
| `.snxpcb`, stackup name, patterned targets, numbering sweep | `snxpcb/1.8` while `[stackup]` carries `stack_name` (mockup row 105, #2833), an array or mirror repeats a baked target (a source on or connected to one; #2517), or an array's numbering sweep is not row by row (mockup row 126), whatever else the board holds; else the tokens above, byte for byte | adds `snxpcb/1.8` | opens read-only | refused |
| `.snxpcb`, shelved pour | `snxpcb/1.9` while any pour is shelved (#2738, DECISIONS 2026-11-23), whatever else the board holds; else the tokens above, byte for byte | adds `snxpcb/1.9` | opens read-only | refused |
| `.snxpcb`, stack materials | `snxpcb/1.10` while `[stackup]` carries a `finish` table (solder mask, silkscreen, surface finish; mockup row 176) or a stack row carries `loss_tangent` copied from the material library (mockup row 177), whatever else the board holds; else the tokens above, byte for byte. A 1.9 build would drop the row's Df on save | adds `snxpcb/1.10` | opens read-only | refused |
| `.snxpcb`, pour cutouts, dimension look | `snxpcb/1.11` while the board has a pour cutout (`[[pour_cutouts]]`, #2871) or a `[[free.dimensions]]` row writes a look key or a `kind` key (`format::board_uses_dimension_style`, #2868, #2507; DECISIONS 2026-11-24), whatever else the board holds; else the tokens above, byte for byte. A 1.10 build would drop the look and kind keys on save | adds `snxpcb/1.11` | opens read-only | refused |
| `.snxpcb`, drawn copper | `snxpcb/1.11` while a board drawing (`graphics`) or board string (`texts`) sits on a copper layer (`format::board_has_drawn_copper`, #2883; DECISIONS 2026-11-25), whatever else the board holds; else the tokens above, byte for byte. A 1.10 build would not count it as copper | `snxpcb/1.11`, as above | opens read-only | refused |
| `.snxpcb`, unfilled pour | `snxpcb/1.11` while a pour that is not shelved carries `unfilled = true` (`Zone::is_unfilled_pour`, #2506; DECISIONS 2026-11-25), whatever else the board holds; else the tokens above, byte for byte, and the key is written only when on. A 1.10 build would flood the pour and export copper the author cleared | `snxpcb/1.11`, as above | opens read-only | refused |
| `.snxpcb`, layout plan | `snxpcb/1.12` while `[board_options.layout_plan]` sets anything (`LayoutPlan::is_empty`, #2942; DECISIONS 2026-11-25), whatever else the board holds; else the tokens above, byte for byte, and clearing the last setting writes the lower token again. A 1.11 build would drop the plan on save | adds `snxpcb/1.12` | opens read-only | refused |
| `.snxpcb`, length-matching groups | `snxpcb/1.12` while `[[board_options.length_groups]]` holds a group (#2797, [PCB_LENGTH_MATCHING.md](PCB_LENGTH_MATCHING.md)), whatever else the board holds; else the tokens above, byte for byte. A 1.11 build would drop the groups on save | `snxpcb/1.12`, as above | opens read-only | refused |
| `.snxpcb`, pour corners, hatched fill | `snxpcb/1.12` while a polygon pour carries `corners` other than `sharp` (#2578) or `fill_mode = "hatched"` (#2579) (`Zone::has_pour_shape`), whatever else the board holds; else the tokens above, byte for byte. `corner_size`, `hatch_width` and `hatch_gap` are written only when not 0 and raise nothing on their own. A 1.11 build keeps the keys but would fill the pour solid with sharp corners and export copper the author did not ask for. An unknown corner or fill token is a load error | `snxpcb/1.12`, as above | opens read-only | refused |
| `.snxpcb`, teardrop rule | `snxpcb/1.12` while `[board_options.teardrops]` holds a rule other than the default: which pads and vias take teardrops, their width and length shares, and per-pad overrides keyed by pad uuid (`TeardropRule`, `docs/PCB_TOOLS.md`, "Teardrop rule"), whatever else the board holds; else the tokens above, byte for byte, and the table is written only when not the default. A 1.11 build would drop the rule on save | `snxpcb/1.12`, as above | opens read-only | refused |
| `.snxout`, Export Job | `snxout/1` (the outputs one run writes, its run profiles with their triggers, and its run history, #1299; `docs/OUTPUT_JOBS.md`). Unknown keys are kept, at the top level and in each output, profile, profile's triggers and history row | `snxout/1` | refused | refused |
| `.snxout`, legend clip | `snxout/1.1` while a job's output sets `gerber_clip_legend` or `gerber_legend_clearance` (#4426; `output_job::snxout_token`), whatever else the job holds; else `snxout/1`, byte for byte: each key is written only when set, so taking both off writes the lower token again. A build that reads only `snxout/1` would keep the keys as unknown, write the legend unclipped and report a complete run, so it refuses 1.1 as a newer minor | `snxout/1.1` | refused | refused |
| `.snxpcb`, linear suppression, sketch pour corners | `snxpcb/1.13` while any 1.13 content is present, whatever else the board holds: a board sketch linear pattern with a suppression list (`depopulation`, `SketchData::has_linear_suppression`, #2688; DECISIONS 2026-11-27), or a board sketch pour with corners other than Sharp (`SketchData::has_pour_corners`, #2598; DECISIONS 2026-11-27). The zone such a pour bakes needs 1.12 (`Zone::has_pour_shape`) on its own; 1.13 wins while the sketch holds the corners. One rule lists every 1.13 trigger (`pcb_token::needs_1_13`). Else the tokens above, byte for byte, and restoring the last suppressed instance writes the lower token again. A 1.12 build would bake the suppressed pads and drop the list, or re-bake the pour sharp and drop its corners, on save | adds `snxpcb/1.13` | opens read-only | refused |
| `.snxpcb`, pocket depth | `snxpcb/1.14` while a board sketch cutout is a pocket with a depth or a bottom side: the baked `[[board_sketch.cutouts]]` row's `depth` / `side` keys or the sketch attribute's `depth_expr` / `side` (#2595; DECISIONS 2026-11-27), whatever else the board holds; else the tokens above, byte for byte, and the keys are written only when set (`side` only when `Bottom`). A 1.13 build would drop them on save and cut the pocket through | adds `snxpcb/1.14` | opens read-only | refused |
| `.snxpcb`, 1.15 content | `snxpcb/1.15` while any 1.15 content is present and no 1.16 content, whatever else the board holds; one token for every board addition of the P1 batch (Caner, 2026-11-29), each with its own predicate in one rule (`pcb_token::needs_1_15`), checked after the 1.16 rule. Its triggers: (1) a pour Update PCB made from a Net Blanket (the zone's `blanket` key, `<sheet path>#<directive uuid>`, written only when set; `Zone::is_blanket_pour`, #2664); a `blanket` value this build cannot read (malformed, or a wider form a later minor writes) reads as no link and is kept as a foreign key, so the board still opens (read-only when it is a newer minor) and a save writes the value back. (2) A via plating thickness, `plating_thickness` in `[stackup.finish]`, written only when set (#2587); `[stackup.finish]` keeps no unknown keys. (3) Via protection (#2576): the stack stores via types (`[[stackup.via_types]]`: `kind`, `from`, `to`, `diameter_mm`, `drill_mm`, and a `protection` table written only when not open), or a via has a fill, plug side or cap (the `via_fill` = `plugged` / `resin` / `conductive`, `plug_from` = `bottom` / `both` and `capped` = `true` via columns, written only when set; an unknown word stays a foreign cell); tenting alone keeps the lower token, as it has since #2378. (4) Item locks (#2582; `format::pcb_token::board_has_item_locks`): a locked arc (`[[free.arcs]]` `locked = true`), dimension (`[[free.dimensions]]`), string or drawing (`[[extras.board.texts]]`, `[[extras.board.graphics]]`) or copper area (`[[zones]]`, `[[pour_cutouts]]`), the key written only when on. (5) End caps (#2575): a track's optional `end_cap` column (`square` or `flat`; absent for Round, an unknown value kept as a foreign cell), an arc's `end_cap` key in `[[free.arcs]]` and a board drawing's `end_cap` key, each written only when not Round. Key order where several of these share a table: `blanket` then `locked` in `[[zones]]`; `locked` then `end_cap` in `[[free.arcs]]` and `[[extras.board.graphics]]`. Else the tokens above, byte for byte, and removing the last such content (or setting the last cap back to Round) writes the lower token again. A 1.14 build would drop the content on save (it keeps the via cells and a track's `end_cap` cell as foreign ones without acting on them, so a type pick there would leave a stale fill; it would let a locked item be moved and edited, and draw the ends round) | adds `snxpcb/1.15` | opens read-only | refused |
| `.snxpcb`, footprint cutouts and pockets, exact slots | `snxpcb/1.16` while any placed footprint carries a cutout or pocket of its own: a `cutouts` array in its `[extras.footprints.<uuid>]` table, each row a `PcbCutout` (uuid, boundary in the footprint's frame in mm, `edge_radius`, `through`, and `depth` / `side` as in the board sketch row, `side` the board face) (#3201; DECISIONS 2026-11-30), or while a pad has an exact slotted drill: the optional `drill_slot` pad cell (a free pad's `drill_slot` key), `<length in whole nm>;<rotation in degrees>`, written only when some pad has one, the length at least the drill's width; a cell that does not read, or a slot on a pad without a drill, is a load error (#3128; DECISIONS 2026-12-01), whatever else the board holds, 1.15 content included; else the tokens above, byte for byte, and the array is written only when the part has one. One rule lists every 1.16 trigger (`pcb_token::needs_1_16`), checked after the 1.17 rule. A build that reads up to 1.15 would keep the array and the slot cell on save as unknown ones but cut none of the cutouts and cut each slot as long as its pad, so it opens 1.16 read-only | adds `snxpcb/1.16` | opens read-only | refused |
| `.snxpcb`, track tenting | `snxpcb/1.17` while any track is tented on either side: the optional `tented_top` / `tented_bottom` track columns, `true` or empty, written only when set (#2581; DECISIONS 2026-12-02); a value other than `true` or empty stays a foreign cell and reads as not tented. Whatever else the board holds, 1.16 content included; else the tokens above, byte for byte, and untenting the last track writes the lower token again. One rule lists every 1.17 trigger (`pcb_token::needs_1_17`), checked first. A tented side has no mask opening: DRC (sliver and expansion range), the 3D board and the mask fixes read one rule, `Segment::mask_opening_mm`; tenting the side the track's copper does not face changes nothing. A build that reads up to 1.16 would keep the cells on save as unknown ones but open the mask over the track, so it opens 1.17 read-only | adds `snxpcb/1.17` | opens read-only | refused |
| `.snxpcb`, via tenting | No token of its own (#4469; DECISIONS 2026-12-31): a via is covered on both sides unless a side is marked open. The optional `tented_top` / `tented_bottom` via columns hold `false` for an open side, the only value written; an empty cell or none covers the side, and `true` (what builds before #4469 wrote for a tented side) covers it and stays as a foreign cell, so the file re-saves byte for byte until the side is opened, which writes `false` over it; another value stays a foreign cell and reads as covered. A stored stack via type (`[[stackup.via_types]]`) reads the same way: no `protection` table, or no tenting key in it, is covered; a type read from a file writes its table back as read while its protection is what the table held, and a type made or changed in this build writes no table when covered on both sides with no fill, plug or cap, any other both tenting keys. A build before #4469 keeps a `false` cell as a foreign one and reads that side open, as meant, but reads a via or a stored type with no tenting as open where this build covers it | the board's other tokens | as for those tokens | as for those tokens |
| `.snxpcb`, pad mask and paste expansion | `snxpcb/1.17`, the same token as track tenting (both landed in one change), while the board holds a pad expansion (#3228; `pcb_pad_mask::board_has_pad_mask`, one of the `pcb_token::needs_1_17` triggers): a value rule in `[board_options.mask_expansion]` (`solder` and `paste` keys, each a length in whole nm such as `"50000"` or a percentage of the pad such as `"-40%"`, a key left out being no expansion, the table written only when the rule is not none), or a placed pad's own value in the optional `mask_expansion` pad cell (`<solder>;<paste>`, each part spelled as in the table or empty to follow the rule, written only when some pad sets one), whatever else the board holds; else the tokens above, byte for byte. A percentage is from -100% to 100%; a cell or key that does not read is a load error naming it. A free pad has no such key: its own value is refused on save. A build that reads up to 1.16 would drop the rule on save and make every opening the copper's size, so it opens 1.17 read-only | adds `snxpcb/1.17` | opens read-only | refused |
| `.snxpcb`, counter-clockwise numbering sweep | `snxpcb/1.18` while a board sketch pattern's numbering sweep is Counter-clockwise from pin 1 (`SketchData::has_counter_clockwise_sweep`, mockup row 221; DECISIONS 2026-12-02), whatever else the board holds, 1.17 content included; checked first (`pcb_token::needs_1_18`); else the tokens above, byte for byte, and the `sweep` key keeps its value only when not row by row. The other sweeps keep `snxpcb/1.8`. A build that reads up to 1.17 cannot read the new value, so it opens 1.18 read-only | adds `snxpcb/1.18` | opens read-only | refused |
| `.snxpcb`, pour clearance | `snxpcb/1.19` while `[stackup.setup]` carries `pour_clearance` (`PcbSetup::has_pour_clearance`, the Rules tab's Pour – Any, #3479; DECISIONS 2026-12-03), whatever else the board holds, 1.18 content included; checked first (`pcb_token::needs_1_19`); else the tokens above, byte for byte, and the key is written only while set, so clearing it writes the lower token again. It is the distance a pour keeps from other copper when the pour sets none of its own: zone, then `pour_clearance`, then `clearance`, then the default (`Zone::pour_clearance_mm`, read by the fill and so by DRC). A build that reads up to 1.18 would drop the key on save and fill the pours at the board clearance, so it opens 1.19 read-only | adds `snxpcb/1.19` | opens read-only | refused |
| `.snxpcb`, dimension kinds of #2906 | `snxpcb/1.20` while a `[[free.dimensions]]` row has `kind` `diameter`, `angular`, `baseline`, `datum`, `leader` or `center_mark`, or sets one of their keys: `measures_2` (an angular dimension's second edge), `vertex` (its vertex, `"<x>,<y>"` in nm), `text` (a leader's note), `points` (baseline points, datum features or leader elbows, `"<x>,<y>;<x>,<y>;.."` in nm), `origin` (a datum's origin, `"<x>,<y>"` in nm), `axis` (`x` or `y`) or `mark_size` (a centre mark's arm, whole nm above zero) (`board_dimension::dimension_uses_1_20_keys`; DECISIONS 2026-12-06), whatever else the board holds, 1.19 content included; checked right after 1.21 (`pcb_token::needs_1_20`); else the tokens above, byte for byte, and each key is written only while set. A key that does not read (a malformed point or point list, a size not above zero, a `kind` that is not a lower-case token, an `axis` other than `x` or `y`) is a load error naming the row. A `kind` that is a well-formed token this build does not know (a later build's kind) loads: the dimension keeps the token (`BoardDimension::unknown_kind`), draws and measures nothing, and the board opens read-only; its save is refused naming the row. A shipped 1.19 build has no such fallback: it refuses a board using any of the six kinds at load ("unknown variant"), accepted by the maintainer as there is no released build to protect (DECISIONS 2026-12-06) | adds `snxpcb/1.20` | opens read-only | refused |
| `.snxpcb`, removed pad shapes | `snxpcb/1.21` while a via, footprint pad or free pad has a ring removed (`pcb_pad_rings::board_has_removed_rings`, Remove Unused Pad Shapes, #3499; DECISIONS 2026-12-06), whatever else the board holds, 1.20 content included; checked after the 1.22 rule. The optional `removed_rings` via and pad column (a free pad's `removed_rings` key) holds the copper layer tokens joined by `;`; it is written only when some item uses it and an empty cell is none, so a board without one keeps its token and bytes. A malformed cell (bad syntax, a token that is not a copper layer token, or a layer twice) is a load error naming the row, never an empty list, and the writer refuses such a list. A well-formed copper token outside the item's span (a surface or unplated pad has none), on an outer layer of a pad (a pad keeps its outer rings) or on a layer the stack no longer has is stale: it loads, saves back byte for byte and takes no effect on geometry, the unused decision or the exports. A list holding only stale tokens still writes `snxpcb/1.21`, as it keeps the data. A stack edit drops from every list, in the same undo step, the tokens of the copper layers it takes off and every token of a layer the board does not have, before it renames the rest; a paste onto another board drops the tokens of layers that board lacks. A save of a list the reader would refuse is refused before anything is written, naming the block, row, item and token. A build that reads up to 1.20 would keep the cells as foreign columns but draw, check and export the rings, so it opens 1.21 read-only | adds `snxpcb/1.21` | opens read-only | refused |
| `.snxpcb`, board angle step | `snxpcb/1.22` while the board angle step is on (`[board_options] angle_step`, whole degrees: 1, 5, 15, 30, 45 or 90; `pcb_token::needs_1_22`, #3672; DECISIONS 2026-12-08), whatever else the board holds, 1.21 content included; checked after the 1.23 rule. The key is written only while a step is on, so a board with the step Off (the default) keeps its token and bytes, and turning the step off writes the lower token again. A value this build does not offer, in a file of a newer minor token, loads as Off and the board opens read-only with its save refused (a later preset comes with a later token, so nothing is dropped); in a file of this build's token or an older one any other value (`0` included: Off is no key) is damage and a load error naming `angle_step`. The token is one constant, `pcb_token::SNXPCB_FORMAT_V1_22`. A build that reads up to 1.21 would drop the step on save, so it opens 1.22 read-only | adds `snxpcb/1.22` | opens read-only | refused |
| `.snxpcb`, filled board drawing | `snxpcb/1.23` while a board drawing carries `filled = true` in its `[[extras.board.graphics]]` table (`BoardGraphic::filled`, `pcb_token::needs_1_23`, #4324), whatever else the board holds, 1.22 content included; checked after the 1.24 rule. The key is written only while set, so a board with no filled drawing keeps its token and bytes, and a file written before it reads every drawing as unfilled. A rectangle, circle or polygon off copper, the board outline and its margin is drawn and exported filled (`BoardGraphic::drawn_filled`); elsewhere the key is kept and ignored. The token is one constant, `pcb_token::SNXPCB_FORMAT_V1_23`. A build that reads up to 1.22 would drop the key on save and export the drawing as an outline, so it opens 1.23 read-only | adds `snxpcb/1.23` | opens read-only | refused |
| `.snxpcb`, length-matching skew | `snxpcb/1.24` while a `[[board_options.length_groups]]` group carries `skew` (whole nm, zero or more: how far apart its longest and shortest routed member may be; `LengthGroup::skew_mm`, `pcb_token::needs_1_24`, #4365, [PCB_LENGTH_MATCHING.md](PCB_LENGTH_MATCHING.md#skew)), whatever else the board holds, 1.23 content included; checked after the 1.25 rule. The key is written only while set, so a board whose groups set none keeps its token and bytes, and a file written before it reads every group without a skew. A negative skew is a load error naming the row, and the writer refuses one. A group with a skew may leave out `target` and `tolerance` together (a skew-only group, #4365 item 1); one with only one of them, or with neither and no skew, is a load error naming the row. A group with a target keeps both keys, byte for byte. The token is one constant, `pcb_token::SNXPCB_FORMAT_V1_24`. A build that reads up to 1.23 would drop the key on save and check no skew, so it opens 1.24 read-only; a skew-only group it reads as missing its target and refuses the file | adds `snxpcb/1.24` | opens read-only | refused |
| `.snxpcb`, pour neck width | `snxpcb/1.25` while a `[[zones]]` table carries `neck_width` above 0 (`Zone::neck_width`, mm; `pcb_token::needs_pour_necks`, #4371), whatever else the board holds, 1.24 content included; checked after the 1.26 rule. The key is written only while set, so a board with no neck width keeps its token and bytes, and a file written before it reads every pour with no neck cut. The fill cuts copper narrower than the width before islands go (`docs/PCB_TOOLS.md`, "Polygon Pour"). The token is one constant, `pcb_token::SNXPCB_FORMAT_POUR_NECKS`. A build that reads up to 1.24 would keep the key as a foreign one without acting on it and fill the pour with its necks, so it opens 1.25 read-only. Renumbered from 1.24 at integration, as #4365 took 1.24 first; no release wrote either | adds `snxpcb/1.25` | opens read-only | refused |
| `.snxpcb`, a pour's own edge clearance | `snxpcb/1.26` while a zone carries `edge_clearance` (mm, from 0) in its `[[zones]]` table (`Zone::edge_clearance`, `pcb_token::needs_1_26`, #4380), whatever else the board holds, 1.25 content included; checked after the 1.27 rule. Code and tests name it only through `pcb_token::SNXPCB_FORMAT_V1_26`. The key is written only while set, so a board with no such pour keeps its token and bytes, and clearing the last one writes the lower token again. A pour fills with it, and the design rule check holds the pour to it, in place of the board edge rule's gap (`Zone::pour_edge_clearance_mm`: a negative value is kept and read as unset; a non-finite one loads and is read as unset, but a save is refused by the finite-value guard until the field is set or cleared); on other areas it is kept and ignored. A build that reads up to 1.25 would drop the key on save and fill the pour with the rule's gap, so it opens 1.26 read-only | adds `snxpcb/1.26` | opens read-only | refused |
| `.snxpcb`, board string face | `snxpcb/1.27` while a board string sets any face key in its `[[extras.board.texts]]` table: `font` (the family name, trimmed; none is the stroke font), `bold`, `italic`, `inverted`, `inverted_margin` (mm; none is 0.2 of the text height) (`BoardText::face`, `pcb_token::needs_1_27`, #4383), whatever else the board holds, 1.26 content included; checked after the keepout rule. Each key is written only while set, so a board whose strings set none keeps its token and bytes. The drawn glyphs (`BoardText::drawn_glyphs`) are derived from the project's font files when the board is open and are never written. A margin that is not a finite number of at least 0 is drawn as unset (`BoardTextFace::inverted_margin_mm`); the Properties row and `set_board_string` refuse one. The number is the next free one after the tokens other open changes plan; the final number is set at merge, and code and tests name it only through `pcb_token::SNXPCB_FORMAT_V1_27`. A build that reads up to 1.26 would drop the keys on save and write the strings back in the stroke font, so it opens 1.27 read-only | adds `snxpcb/1.27` | opens read-only | refused |
| `.snxpcb`, mechanical layer pairs | No new token (#4331): `[[extras.board.mechanical_pairs]]`, one table per pair with `first` and `second` mechanical layer numbers, lower first, in layer order, written only when the board has a pair (`format::mechanical_pairs`), so a board without one keeps its token and bytes. A build that does not know the key keeps it among the `[extras.board]` keys it does not recognise and writes it back on save, so the pairs are not lost (that build flips footprints without them). A number that is not a mechanical layer, a pair of one layer, a layer in two pairs or a key in a pair row this build does not know (#4209's rule for rooms) is a load error naming the row ([PCB_BOARD_OPTIONS.md](PCB_BOARD_OPTIONS.md), "Mechanical layer pairs"). This build holds mechanical layers 1 to 32, and a higher number refuses the whole board, so a later build may raise the mechanical layer count only together with a token bump | unchanged | unchanged | unchanged |
| `.snxpcb`, keepout restrictions and footprint keepouts | `snxpcb/1.28` while a keepout zone carries `keepout_forbids` in its `[[zones]]` table, a board sketch keepout forbids `no_smd_pads` or `no_th_pads`, or a placed footprint owns a keepout (a `keepouts` array in its `[extras.footprints.<uuid>]` table, outlines in the footprint's frame, layers as the board reads them) (`pcb_token::needs_keepout_kinds`, #4355), whatever else the board holds, 1.27 content included; checked after the legend clip rule. Every key is written only while set, so a board with none keeps its token and bytes, and a file written before it reads every keepout zone as all copper. The token is one constant, `pcb_token::SNXPCB_FORMAT_KEEPOUT_KINDS`. It was 1.24 on its branch; at integration it became 1.28, the lowest number free after 1.24 (#4365), 1.25 (#4371), 1.26 (#4380) and 1.27 (#4383), and the number is settled at merge; no release wrote it. A build that reads up to 1.27 would read a partial keepout as all copper and would not see a footprint's keepout at all, so it opens 1.28 read-only | adds `snxpcb/1.28` | opens read-only | refused |
| `.snxpcb`, legend clip | `snxpcb/1.29` while the board's `[board_options.legend_clip]` table is written: `clip = true` (each legend Gerber image cut at its side's solder mask openings) or a `clearance` (whole nm, 0 to 10 mm, left out at 0; how far past each opening the cut reaches) (`BoardOptions::legend_clip`, `pcb_token::needs_legend_clip`, #4426), whatever else the board holds, 1.28 content included; checked after the source fill rule. Code and tests name it only through `pcb_token::SNXPCB_FORMAT_LEGEND_CLIP`. The table is written only while the clip is on or the clearance is not 0, so a board without one keeps its token and bytes, and turning it off with no clearance writes the lower token again. A clearance outside 0 to 10 mm refuses the file and its save. An Export Job's Gerber output that leaves `gerber_clip_legend` or `gerber_legend_clearance` out takes the board's (`docs/OUTPUT_JOBS.md`, "Gerber settings"). A build that reads up to 1.28 would drop the table on save and write the legend whole, so it opens 1.29 read-only. Renumbered from 1.28 at integration, as #4355 took 1.28 first; no release wrote either | adds `snxpcb/1.29` | opens read-only | refused |
| `.snxpcb`, a pour's source fill | `snxpcb/1.30` while a zone carries `source_fill` in its `[[zones]]` table: the copper its source file stored, an array of pieces, each an `outline` and optional `holes` of `{ x, y }` points in mm like the zone's own outline and holes (`Zone::source_fill`, `zone_source_fill::SourceFillPiece`, `pcb_token::needs_source_fills`, #4540; maintainer decisions 2027-01-01), whatever else the board holds, 1.29 content included; checked before every token but 1.31, 1.32 and 1.33. An empty array is a stored fill with no copper. The importer writes it; Signex keeps it, fills the pour with it as it is and drops it at a Repour or an edit that reaches the pour (`docs/PCB_TOOLS.md`, "Fill from the source file"). The key is written only while set, so a board with none keeps its token and bytes, and dropping the last one writes the lower token again. The token is one constant, `pcb_token::SNXPCB_FORMAT_SOURCE_FILLS`. A build that reads up to 1.29 would keep the key as an unknown one but pour the copper itself, and a save would write the stale stored copper back, so it opens 1.30 read-only. Renumbered from 1.29 at integration, as #4426 took 1.29 first; no release wrote either | adds `snxpcb/1.30` | opens read-only | refused |
| `.snxpcb`, a pad's connect style | `snxpcb/1.31` while a footprint pad's `thermal` cell has a 4th part, `relief` or `direct` (`PadThermal::connect`, `pcb_token::needs_pad_connect`, #4559), whatever else the board holds, 1.30 content included; checked before every token but 1.32 and 1.33. The style is set on board pads only: a footprint pad always inherits. An inheriting pad writes no 4th part, so a board with none keeps its token and bytes, and dropping the last one writes the lower token again. The token is one constant, `pcb_token::SNXPCB_FORMAT_PAD_CONNECT`; the number is settled at merge. A build that reads up to 1.30 would refuse the 4th part as a cell error, so the token marks the board as newer to it | adds `snxpcb/1.31` | opens read-only | refused |
| `.snxpcb`, footprint text face | `snxpcb/1.32` while a footprint's designator or comment sets any face key in its property table under `[extras.footprints.<uuid>]` (`PcbProperty::face`, the same keys as a board string's), whatever else the board holds, 1.31 content included; checked after the board string mirror rule (`pcb_token::needs_footprint_text_faces`, #4383). Each key is written only while set, so a board whose footprint texts set none keeps its token and bytes, and a board whose only face keys are its strings' stays 1.27. The drawn glyphs (`PcbProperty::drawn_glyphs`) are derived and never written. A margin out of bounds is refused by `set_footprint_text` and drawn as unset, as a string's. A build that reads up to 1.31 would drop the keys nested in a footprint's property table on save, so it opens 1.32 read-only. The token is one constant, `pcb_token::SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES`; the number is settled at merge | adds `snxpcb/1.32` | opens read-only | refused |
| `.snxpcb`, board string mirror | `snxpcb/1.33` while a board string carries `mirrored` (`true` or `false`) in its `[[extras.board.texts]]` table (`BoardText::mirrored`, `pcb_token::needs_board_text_mirror`, #4503; maintainer decision 2027-01-02), whatever else the board holds, 1.32 content included; checked after the footprint free text rule. Without the key a string follows its layer's side, mirrored on a bottom-side layer, as before; with it the string reads mirrored or not whatever the side. The one rule is `pcb_geom::board_text_placement`: the canvas, the 3D view, the design rule check, the pour fill, the Gerber, ODB++ and PDF output all read it there. The key is written only while set, so a board whose strings follow their sides keeps its token and bytes, and returning the last one to its side writes the lower token again. A build that reads up to 1.32 would drop the key on save and mirror the string by its side again, so it opens 1.33 read-only. The token is one constant, `pcb_token::SNXPCB_FORMAT_BOARD_TEXT_MIRROR`; the number is settled at merge | adds `snxpcb/1.33` | opens read-only | refused |
| `.snxpcb`, footprint free text | `snxpcb/1.34` while a footprint's free text (a text drawing of its own in its `graphics` under `[extras.footprints.<uuid>]`, not its designator or comment) sets any of a board string's face keys (`font`, `bold`, `italic`, `inverted`, `inverted_margin`) or `mirrored`, in the drawing's own table (`FpGraphic::text_style`, `pcb_text_face::FreeTextStyle`, `pcb_token::needs_footprint_free_text`, #4582; maintainer decision 2027-01-02), whatever else the board holds, 1.33 content included; checked after the saved inverted box rule. The keys mean what they mean on a board string: without `mirrored` the text follows its footprint's side, mirrored on the bottom side, as before; with it the text reads mirrored or not whatever the side. Each key is written only while set, so a board whose free texts set none keeps its token and bytes, and clearing the last one writes the lower token again. The drawn glyphs (`FreeTextStyle::drawn_glyphs`) are derived and never written. A build that reads up to 1.33 would drop the keys nested in a footprint's drawing on save, so it opens 1.34 read-only. The token is one constant, `pcb_token::SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT`; the number is settled at merge | adds `snxpcb/1.34` | opens read-only | refused |
| `.snxpcb`, saved inverted box | `snxpcb/1.35` while any text face carries `inverted_box`, a table of `width` and `height` in mm along the text's own axes (width along the line), on a board string, a footprint's designator or comment, or a footprint's free text (`BoardTextFace::inverted_box`, `pcb_text_face::InvertedBox`, `pcb_token::needs_inverted_box`, #4585; maintainer decision 2027-01-02), whatever else the board holds, 1.34 content included; checked first. On an inverted text the knockout is that box, centred on the ink's bounds and turned and mirrored with the text, instead of the ink grown by the margin; a box smaller than the ink is drawn as given, and the ink outside it is not drawn. The one rule is `pcb_geom`'s knockout (`board_text_shape::inverted_knockout`): the canvas, the 3D view, the design rule check, the pour fill, the pick box and the Gerber, ODB++ and PDF output all read it there. A side that is not finite, not above 0 or over 1000 mm is refused, as an out-of-bounds margin is; a key missing or unknown inside the table is a load error. The key is written only while set, so a board without one keeps its token and bytes, and clearing the last one writes the lower token again. A build that reads up to 1.34 would drop the key on save and draw the knockout from the margin, so it opens 1.35 read-only. The token is one constant, `pcb_token::SNXPCB_FORMAT_INVERTED_BOX`; the number is settled at merge | adds `snxpcb/1.35` | opens read-only | refused |
| `.snxmat`, user material library | `snxmat/1` (`materials.snxmat` in the config folder: the person's own cores, prepregs, copper foils and masks, mockup row 177) | `snxmat/1` | refused | refused |
| BOM template | `snxbomt/1` (a BOM column preset with computed columns, #1988; `docs/BOM_COLUMNS.md`). An unknown key is refused, so a newer template is never rewritten without it | `snxbomt/1` | refused | refused |
| `.snxbom`, BOM Studio snapshot | `snxbom/1`, new in trunk, in no release yet (#2793; `signex_types::bom_snapshot`, `docs/BOM_SNAPSHOT.md`; DECISIONS 2026-12-06): the lines, offers, picks and column layout of BOM Studio, as JSON. Unknown keys are kept at the top level, in each line and in each offer; a newer token, none, or a missing required field is refused by name | `snxbom/1` | refused | refused |
| `.snxsht`, sheet frame template | `snxsht/1` (a user page frame and title block, #3510; `signex_types::format::SheetTemplateFile`, `docs/SHEET_TEMPLATES.md`). Unknown keys and TSV columns are kept | `snxsht/1` | opens read-only | refused |
| `.snxprj` | `snxprj/1` | `snxprj/1` | opens read-only | read as `snxprj/1` |
| `.snxprj`, variant settings | `snxprj/1.1` while `variant_settings` is not empty (a default variant or a part entry, a channel's copy of a part on a repeated sheet included, #2662; `project::snxprj_token`; DECISIONS 2026-11-25); else `snxprj/1`, byte for byte. A `snxprj/1` build would keep the section but not follow a variant rename or removal. Builds released before this policy (v26.11.0 and earlier) refuse any newer minor on load, so they refuse a 1.1 project rather than open it read-only | adds `snxprj/1.1` | opens read-only | read as `snxprj/1` |
| `.snxprj`, requirement waivers | `snxprj/1.2` while any entry of `requirements` has a `waiver` key, readable or not (#3066; `project::snxprj_token`), whatever else the project holds; else the tokens above, byte for byte, and removing the last waiver writes the lower token again. A requirements list alone keeps the lower token. A 1.1 build would read a waived entry as unreadable and report it not checked | adds `snxprj/1.2` | opens read-only | read as `snxprj/1` |
| `.snxprj`, library symbol bodies | `snxprj/1.3` while `lib_symbols` holds a body (one table per project: every version keyed by body ref, and the current version of each library symbol; #2212; `project::snxprj_token`; DECISIONS 2026-11-27), whatever else the project holds, and while an unreadable `lib_symbols` value is kept as written; else the tokens above, byte for byte. A 1.1 build would keep the key but never add a body a sheet needs | adds `snxprj/1.3` | opens read-only | read as `snxprj/1` |
| `.snxprj`, explicit No fill in a body | `snxprj/1.4` while a body of `lib_symbols` has a shape marked No fill (`authored_fill = "no_fill"` on a body graphic, #2511; `ProjectLibSymbols::has_explicit_no_fill`; DECISIONS 2026-11-29), whatever else the project holds; else the tokens above, byte for byte. A library graphic keeps no unknown keys, so a build that reads up to 1.3 would read the shape as filled and drop the No fill on save; it opens 1.4 read-only. A fill colour (#2512) takes no token here either | adds `snxprj/1.4` | opens read-only | read as `snxprj/1` |
| `.snxprj`, pin inside marks in a body | `snxprj/1.5` while a body of `lib_symbols` has a pin with `inside_mark` (#3229; `ProjectLibSymbols::has_pin_inside_marks`, checked in `project::snxprj_token` after the sheet prefix rule), whatever else the project holds; else the tokens above, byte for byte. A library pin keeps no unknown keys, so a build that reads up to 1.4 would drop the mark on save; it opens 1.5 read-only | adds `snxprj/1.5` | opens read-only | read as `snxprj/1` |
| `.snxprj`, sheet prefix numbering | `snxprj/1.6` while `annotation.numbering` is `sheet_prefix` or `annotation.sheet_prefixes` holds an entry, used or not (#3458; `ProjectData::holds_sheet_prefix_numbering`, checked in `project::snxprj_token` after the tasks rule; Caner, 2026-12-02), whatever else the project holds; else the tokens above, byte for byte, and clearing both writes the lower token again. A build that reads up to 1.5 reads `sheet_prefix` as an unknown scheme and keeps the section unapplied, but its next annotation edit would replace the section and drop the prefixes; it opens 1.6 read-only | adds `snxprj/1.6` | opens read-only | read as `snxprj/1` |
| `.snxprj`, To-Do list | `snxprj/1.7` while the top-level `tasks` key is present, readable or not (#3505; `ProjectData::holds_tasks`, checked first in `project::snxprj_token`; Caner, 2026-12-03), whatever else the project holds; else the tokens above, byte for byte, and deleting the last task removes the key and writes the lower token again. A build that reads up to 1.6 opens 1.7 read-only; see "`snxprj/1.7` and older builds" below | adds `snxprj/1.7` | opens read-only | read as `snxprj/1` |
| `.snxprj`, BOM pick rules | `snxprj/1.8` while any `bom_alternates` line keeps a `pick` other than `preferred_first`, a `fixed` cell (`{mpn, distributor}`) or a `variants` override (`{<variant name>: {rows, pick, fixed}}`; #2793; `ProjectData::holds_bom_picks`, checked first in `project::snxprj_token`; decided by the Laptop for Caner 2026-12-06, Caner to confirm), whatever else the project holds; else the tokens above, byte for byte: each key is written only when set, so a line at the default rule with no override saves as it did, and putting the last rule back to the default writes the lower token again. `pick` is `preferred_first` (never written), `cheapest_in_stock` or `fixed`; `fixed` is kept while another rule is on and when its MPN or distributor is no longer offered (the line then warns "Fixed pick not offered" and buys nothing until a person picks again); an override replaces the line's rows, rule and cell as a whole for its variant, starts as a copy of them when a pick is first made in that variant, and stays saved when the project loses the variant (the Sourcing pane names it). A build that reads up to 1.7 keeps the keys in the line's unknown-key bag but never follows them, so it opens 1.8 read-only | adds `snxprj/1.8` | opens read-only | read as `snxprj/1` |
| `.snxprj`, BOM Studio settings | `snxprj/1.8`, no new token (#3715; Caner 2026-12-09), while a `bom_alternates` line keeps an `overage` (hundredths of a percent, 0 to 10000; `holds_bom_picks`) or the project keeps the top-level `bom_overage` (hundredths of a percent; 200, 2 %, is the default) or `bom_build_quantity` (at least 1; 1 is the default; `ProjectData::holds_bom_settings`), whatever else the project holds; else the tokens above, byte for byte: each is written only when set or not the default, so putting the last one back writes the lower token again. A line keyed `refs:<designators>` (no library row, no MPN) keeps only an `overage`; alternates and picks are refused under such a key. The two top-level keys live in the project's key bag (as `board_text_font`), so a value this build cannot read is kept byte for byte and is not edited over. A build that reads up to 1.7 opens the project read-only, as for pick rules | adds `snxprj/1.8` | opens read-only | read as `snxprj/1` |
| `.snxprj`, pictures in bodies | `snxprj/1.9` while a body of `lib_symbols` holds a picture (a body graphic of `type = "image"`, #4367; `ProjectLibSymbols::has_symbol_images`, checked right after symbol body text family in `project::snxprj_token`; maintainer decision 2026-12-27, "Library file + copy, v6"), whatever else the project holds; else the tokens above, byte for byte, and a project whose last body with a picture goes writes the lower token again. A build that reads up to 1.8 takes 1.9 as a newer minor but has no `image` body graphic, so it refuses the project rather than open it read-only, as `.snxsch` 1.15 does. Tests that need a newer minor than this build's use `snxprj/1.99` | adds `snxprj/1.9` | opens read-only | read as `snxprj/1` |
| `.snxprj`, symbol body text family | `snxprj/1.10` while a body in the project's `lib_symbols` table has a text with its own `font_family` (#4401; `ProjectLibSymbols::has_text_family`, checked right after pins with several pads in `project::snxprj_token`), whatever else the project holds (1.10 is 1.9 plus that family); else the tokens above, byte for byte. A build that reads up to 1.9 would drop the family on save; it opens 1.10 read-only. Renumbered from 1.9 at integration, as #4367 took 1.9 first; the final number is set when the change lands | adds `snxprj/1.10` | opens read-only | read as `snxprj/1` |
| `.snxprj`, pins with several pads in bodies | `snxprj/1.11` while a body of `lib_symbols` has a pin whose `number` lists several pads (`1,10`; #4424; `ProjectLibSymbols::has_pin_pad_lists`, checked first in `project::snxprj_token`; Caner, 2026-12-30), whatever else the project holds (1.11 is 1.10 plus pad lists); else the tokens above, byte for byte, and a project whose last such pin goes writes the lower token again. A build that reads up to 1.10 would netlist the list as one pad, so it opens 1.11 read-only. Renumbered from 1.10 at integration, as #4401 took 1.10 first | adds `snxprj/1.11` | opens read-only | read as `snxprj/1` |
| `.snxlib` | `snxlib/2` | `snxlib/2`, `2.1` | refused | refused |
| `.snxlib`, hand-entered alternate supply | `snxlib/2.1` while a `primary_mpn` or `alternates` part carries `manual_stock` or `manual_lifecycle` (`LibraryFile::format_token`, #3046; DECISIONS 2026-11-27), whatever else the library holds; else `snxlib/2`, byte for byte, and clearing the last value writes `snxlib/2` again. A `snxlib/2` build would drop the values on save, so it refuses the file by name. The fetched values (`[tables.<name>.alternate_supply]`, `docs/LIBRARY_FORMAT.md` 2.6) take no token: an older build keeps them as unknown keys | adds `snxlib/2.1` | refused | refused |
| `.snxfpt` | `snxfpt/1.1`, `1.2` with sketch links (reference dimensions, pattern sources and mirrors, per-instance pad overrides), or `1.3` with generated features (silkscreen outline, pad clearance, pin 1 marker, assembly outline; mockup row 124, #2834) or a pattern numbering sweep other than row by row (mockup row 126), whatever else it holds; `1.4` while a pad or a sketch pad sets its own thermal relief air gap, spoke width or spoke count (#2593: the `thermal_air_gap`, `thermal_spoke_width` and `thermal_spokes` pad columns, the sketch pad's `stack.thermal`), whatever else it holds. A 1.3 build refuses the pad columns and would drop the sketch pad's values on save | `snxfpt/1`, `1.1`, `1.2`, `1.3`, `1.4` | refused | refused |
| `.snxfpt`, embedded 3D models | `snxfpt/1.4` while the file embeds a 3D model a footprint attaches, STEP or VRML, read as the format its bytes start with, else as its attached name says (`[[models]]`, #3107/#3108; DECISIONS 2026-11-26 and 2026-12-24), whatever else it holds; else the tokens above, byte for byte, and removing the last model writes the lower token again. A 1.3 build would ignore the section and drop the models on save | `snxfpt/1.4`, as above | refused | refused |
| `.snxfpt`, 1.5 content | `snxfpt/1.5` while the file holds any 1.5 content, whatever else it holds (models included): a sketch linear pattern with a suppression list (`depopulation`, `SketchData::has_linear_suppression`, #2688; DECISIONS 2026-11-27), or a sketch pour with corners other than Sharp (`corners`, `SketchData::has_pour_corners`, #2598; DECISIONS 2026-11-27; a `corner_size` alone, with Sharp corners, shapes nothing and raises nothing). One rule lists every 1.5 trigger (`FootprintFile::needs_1_5`), so later 1.5 content joins it rather than taking a new token. Else the tokens above, byte for byte, and restoring the last suppressed instance or setting the last pour back to Sharp writes the lower token again. A 1.4 build would bake the suppressed pads and drop the list, or bake the pour sharp and drop its corners, on save, so it refuses the file by name | adds `snxfpt/1.5` | refused | refused |
| `.snxfpt`, other-layer graphics | `snxfpt/1.7` while any footprint has a graphic in `layer_graphics`, the list for graphics on board layers other than the silkscreen and fabrication lists (mechanical, assembly, courtyard, documentation; each keyed by the board's own layer id, #3133; DECISIONS 2026-11-27), whatever else the file holds (1.5 content and models included). One rule lists every 1.7 trigger (`FootprintFile::needs_1_7`). Else the tokens above, byte for byte: no migration, the four silkscreen and fabrication lists stay as they are, and removing the last such graphic writes the lower token again. A 1.5 build would ignore the list and drop the graphics on save, so it refuses the file by name | adds `snxfpt/1.7` | refused | refused |
| `.snxfpt`, suppressed constraint | `snxfpt/1.8` while any footprint sketch has a suppressed constraint (`suppressed = true` on the constraint, written only while set; `SketchData::has_suppressed_constraint`, #2687; DECISIONS 2026-11-28), whatever else the file holds (1.7 and 1.5 content and models included). One rule lists every 1.8 trigger (`FootprintFile::needs_1_8`), checked before `needs_1_7`. Else the tokens above, byte for byte: no migration, and switching the last suppressed constraint on again writes the lower token again. A 1.7 build would solve and bake the constraint and drop the flag on save, so it refuses the file by name. A board sketch does not store the flag: the `[board_sketch]` section strips it on read and never writes it, so `.snxpcb` keeps its token | adds `snxfpt/1.8` | refused | refused |
| `.snxfpt`, 1.9 content | `snxfpt/1.9` while any footprint sketch holds 1.9 content, whatever else the file holds: a pattern that closes up the numbers of its suppressed instances (`suppressed_pads = "CloseUp"` on the array, written only then; `SketchData::has_close_up_pattern`, #3257), and a sketch pad with a name (`PadAttr.name`, #3255). One rule lists every 1.9 trigger (`FootprintFile::needs_1_9` over `SketchData::has_1_9_content`), checked before `needs_1_8`; later 1.9 fields join that one predicate, not a new token. Else the tokens above, byte for byte: no migration, and putting the last Close up pattern back to Skip writes the lower token again. A 1.8 build would drop the key on save and bake the gap, so it refuses the file by name; a 1.9 build refuses a file newer than 1.9 (the next token is 1.10, #3284, row below). A board sketch never holds Close up: the `[board_sketch]` section strips it on read and never writes it, so `.snxpcb` keeps its token (DECISIONS 2026-11-28, #3257) | adds `snxfpt/1.9` | refused | refused |
| `.snxfpt`, footprint grids | `snxfpt/1.10` while the file's stored grid list differs from the defaults, whatever else the file holds (#3284, DECISIONS 2026-11-29, Caner): the footprint editor's Grid Manager list, written as top-level `[[grids]]`, one table per grid in priority order (first highest; the last is the footprint's base grid) with `name`, `step_mm`, `fine_display` and `coarse_display` (`lines`, `dots` or `hidden`), `coarse_multiplier`, `color` (`#rrggbbaa`) and `origin` (`[x, y]` mm). The defaults are the one base grid (`Global Snap Grid`, 1 mm, lines and lines, multiplier 5, first mark colour, origin 0,0); a list equal to them is written as nothing (`FootprintFile::has_custom_grids`), so an older file re-saves byte for byte. One rule (`FootprintFile::needs_1_10`), checked before `needs_1_9`; later 1.10 fields join that predicate, not a new token. The minor compares as a number: 1.10 is above 1.9; 1.11 is pocket depth (row below), and a file newer than 1.11 is refused. A 1.9 build would ignore the list and drop it on save, so it refuses the file by name | adds `snxfpt/1.10` | refused | refused |
| `.snxfpt`, pocket depth | `snxfpt/1.11` while a cutout is a pocket with a depth or a bottom side: the baked `[[footprints.cutouts]]` entry's `depth_mm` / `side` or the sketch attribute's `depth_expr` / `side` (#2595; DECISIONS 2026-11-27 and 2026-11-29), whatever else the file holds (1.10, 1.9, 1.8, 1.7 and 1.5 content and models included: pockets are checked first); else the tokens above, byte for byte, and removing the last depth writes the lower token again. Builds from before pockets (trunk builds; 1.7 to 1.10 are in no release yet) read at most 1.10, so they refuse the file by name rather than drop the depth on save and cut the pocket through. A through cutout's leftover side is cleared on save and its leftover depth is no pocket, so neither writes 1.11 (#3320; DECISIONS 2026-11-30). `snxfpt/1.6`, its first number, is retired: never written, refused by name. `snxfpt/1.9` and `1.10` are L5+L6's (#3296, rows above); 1.11 stays above them | adds `snxfpt/1.11` | refused | refused |
| `.snxfpt`, counter-clockwise numbering sweep | `snxfpt/1.12` while a footprint sketch pattern's numbering sweep is Counter-clockwise from pin 1 (`sweep = "CounterClockwise"` on the array's `LinearIncrement` numbering; `SketchData::has_counter_clockwise_sweep`, mockup row 221; DECISIONS 2026-12-02), whatever else the file holds, pockets included; checked first (`FootprintFile::needs_1_12`); else the tokens above, byte for byte, and changing the last such pattern to another sweep writes the lower token again. The other sweeps keep `snxfpt/1.3`. A 1.11 build cannot read the value, so it refuses the file by name. Set by one constant (`SNXFPT_FORMAT_V1_12`). `.snxlib` stores no pattern sweep and takes no token | adds `snxfpt/1.12` | refused | refused |
| `.snxfpt`, Pin 1 pad | `snxfpt/1.13` while a footprint's Pin 1 marker names the pad it sits beside (`generated.pin_one_pad`, #4219), whatever else the file holds, the sweep included; checked first (`FootprintFile::needs_1_13`); else the tokens above, byte for byte. Pad `1` is the default and is stored as unset, so choosing pad 1 again writes the lower token. A 1.12 build would ignore the key, draw the dot beside pad 1 and drop the key on save, so it refuses the file by name. Set by one constant (`SNXFPT_FORMAT_V1_13`). A board stores the footprint's sketch, not its generated features, so `.snxpcb` takes no token | adds `snxfpt/1.13` | refused | refused |
| `.snxblk`, block diagram | `snxblk/1` (mockup row 171, #2796; `docs/architecture/snxblk-format.md`) | `snxblk/1` | opens read-only | refused |
| `.snxsym` | `snxsym/v1`, `v2` or `v3` by content; `v4` while any graphic is a Bezier, Pie Chart, Elliptical Arc or Round Rectangle (#2838); `v5` while any graphic is marked No fill (`unfilled = true`, #2511; DECISIONS 2026-11-27); `v6` while any graphic is a picture (`kind = "image"`, #4367; maintainer decision 2026-12-27, "Library file + copy, v6"; `docs/LIBRARY_FORMAT.md` 3.4); `v7` while any body text has a `font_family` of its own (#4401; renumbered from v6 at integration; number set at merge), whatever else it holds; `v8` while any pin's `number` lists several pads (`1,10`, #4424; Caner, 2026-12-30; renumbered from v7 at integration, as #4401 took v7 first), whatever else it holds; else the tokens before, byte for byte. A v7 build refuses a v8 file by name rather than open it and netlist the list as one pad. A v6 build refuses a v7 file by name rather than drop the family on save. A v5 build refuses a v6 file by name rather than open it and drop the picture. A v4 build refuses a v5 file by name; it would otherwise give the shape the default body fill and drop the key on save | `snxsym/v1` to `v8` | refused | refused |
| `.snxsim` | `snxsim/v1` | `snxsim/v1` | refused | refused |
| `.snxnbk`, Design Notebook | `snxnbk/1`, the lowest its content needs: the `format` key of the TOML header between the file's two `+++` lines (`signex_notebook::NOTEBOOK_FORMAT`; mockup rows 195-202, #2795). The header also stores each reference's id; there is no sidecar file. A file saved with no change is written back byte for byte, header text included; a file with no header keeps none until it stores a reference id. Chapter files a notebook `#include`s are `.snxnbk` files with their own header | `snxnbk/1`, `snxnbk/1.1` | opens read-only | read as `snxnbk/1` |
| `.snxnbk`, Python cells | `snxnbk/1`, unchanged: a `#python(label: "...")[```python ... ```]` cell is plain Typst over the bundled package (mockup row 200, `docs/NOTEBOOK_CELLS.md`) | `snxnbk/1` | as above | as above |
| `.snxnbk`, Bug, Hazard and Warning blocks | `snxnbk/1`, unchanged: `#bug(...)`, `#hazard(...)`, `#warning(...)` and `#annotation(kind: "bug" \| "hazard" \| "warning", ...)` are plain Typst over the bundled package (#3398, `docs/NOTEBOOK_ANNOTATIONS.md`). The body is kept as written, so a file holding them saves back byte for byte (`signex-notebook` `tests_kinds::a_notebook_with_the_new_kinds_saves_back_byte_for_byte_and_reads_the_same`). An older build keeps the text unchanged; it lists the earlier form as a skipped block of an unknown kind and its package does not print the three functions | `snxnbk/1` | as above | as above |
| `.snxnbk`, timing blocks | `snxnbk/1.1` while the file's own body calls `#wavedrom` (`#wavedrom(label: "...")[```json ... ```]`, WaveJSON drawn by `signex-wavedrom`; #3522, `docs/WAVEFORMS.md`), whatever else it holds; else `snxnbk/1`, byte for byte, and removing the last block writes `snxnbk/1` again (`NotebookFile::written_token`, `NOTEBOOK_FORMAT_TIMING`). Each file decides by its own body: a chapter that holds a block takes 1.1, the main file does not (DECISIONS 2026-12-04, Q-N2). A file whose token must change has its header written in canonical form, so a comment in the header is not kept; a file with no header gets one. A build that reads only `snxnbk/1` opens a 1.1 file read-only and saves nothing; its package has no `wavedrom`, so its preview stops at the first block with the source and the error, no pages (Q-N3) | adds `snxnbk/1.1` | opens read-only | read as `snxnbk/1` |
| `.signex/notebook-cells.json`, cell result cache | `notebook-cells/1`, the `format` key of the JSON (`signex_notebook::cell::CELL_CACHE_FORMAT`). A cache, not a document: the same results write the same bytes | `notebook-cells/1` | set aside: the cells show as not run until they run, and the next run writes this build's token | set aside, as a newer token |

`.snxrules` profiles carry a numeric `schema` key instead of a token
(`docs/architecture/snxrules-format.md`); a newer schema is refused there too.
It is content-driven: `3` while the `fab` block names a `min_slot`, else `2`
while it names a `router_tool_diameter` (mockup row 179d), else as read; this
build reads `1` to `3`.
The project's copy, the top-level `.snxprj` key `router_tool_diameter`, is a
declared `ProjectData` field and needs no token: an older build keeps it as an
unknown key, as `fab_outputs`. No `.snxpcb` content is added for it.

The project's min slot is stored with the rules, `rules.min_slot`, and steps
the `rules` section's own `schema` to `2` while it is present (`1` again once
it is cleared; `ProjectRules::written_schema`). A build that reads only rules
schema `1` keeps a `2` section verbatim and does not apply it, so the value
is never dropped. The `.snxprj` token stays `snxprj/1`.

The project's net drawing policies and sheet rules are stored with the rules,
`rules.layout` (#3666), and step the section's `schema` to `3` while they hold
anything, whatever else the section holds; else `2` or `1` as above, byte for
byte, and removing the last policy or sheet rule writes the lower schema
again (`ProjectRules::written_schema`, `RULES_SCHEMA_V3`). This build reads
rules schema `1` to `3`. A build that reads up to `2` keeps a `3` section
verbatim and does not apply it, so nothing is dropped. The `.snxprj` token
stays `snxprj/1`.

The project's modules, the top-level `.snxprj` key `layout` (#3666), are a
declared `ProjectData` field and need no token: a build without the field
keeps the key in its unknown-key bag and writes it back, and a project with
no modules writes no `layout` key.

**`snxsch/1.3` and older builds.** A build that reads up to `snxsch/1.2`
opens a 1.3 sheet read-only and refuses its saves. A build older than the
new drawing kinds and directive fields may refuse to parse the sheet instead
(an unknown drawing or directive `type`); either way nothing is dropped.

**`snxsch/1.4` and older builds.** A build that reads up to `snxsch/1.3`
drops unknown keys of a typed `buses` row on save, so it opens a 1.4 sheet
read-only and refuses its saves. A sheet with no styled bus keeps its lower
token, byte for byte.

**A pad's `thermal` values need no `.snxpcb` token; its connect style does.**
A board pad's own thermal relief values (#2593) ride the optional `thermal`
cell of the `pads` rows, `<gap>;<width>;<spokes>`, written only when some pad
sets one. A build that does not know the column keeps it as a foreign cell and
writes it back unchanged, and it draws no thermal relief spokes at all, so it
reads nothing differently because of the cell. A pad's connect style (#4559)
is an optional 4th part, `relief` or `direct`, written only when the pad does
not inherit, and it needs `snxpcb/1.31`: a build that knows up to 1.30 reads
the cell but refuses a 4th part as a cell error, so the token is what marks
the board as newer and read-only to it. A 3-part cell inherits. A free pad has
no such key: its own values are refused on save.

**`snxsch/1.6` and `snxprj/1.3`.** A build that reads up to `snxsch/1.5`
opens a 1.6 sheet read-only: it finds no bodies, so it would draw every part
without pins. A build that reads up to `snxprj/1.1` opens a 1.3 project
read-only. Migration writes nothing on open: a 1.1-1.5 sheet's bodies join
the project's table when the sheet is saved. That save writes the sheet with
its bodies still embedded and, in the same Ctrl+S, the `.snxprj` with the
table; a later save of the sheet leaves its bodies out, since only then does
the project file on disk hold them (`docs/architecture/snxprj-format.md`,
"Library symbol bodies").

**Numbers this build skips.** `snxprj/1.2`, reserved on trunk for requirement
waivers (#3066), is now this build's waiver token (its row above) and is read
in full. A trunk build from before the waivers landed does not list it, so it
refuses a 1.2 project by name, never reads it as something it is not.
`snxsch/1.5` (curve drawings, #1267), `snxpcb/1.13`
and `snxfpt/1.5` (linear suppression and sketch pour corners, #2688, #2598)
are this build's own tokens, each in its row above. `snxsch/1.7` landed on
trunk before the `snxsch/1.6` below it, so a trunk build that reads 1.7 but
not 1.6 refuses a 1.6 sheet by name; a refs-only sheet is always written
1.6. `snxfpt/1.6` is retired (it was the pockets token until Caner moved
pockets to `snxfpt/1.11`, 2026-11-29: `snxfpt/1.7` to `1.10` landed on
trunk without pockets, none of them in a release yet, so a trunk build from
before pockets would have read a pocket file carrying them as its own and
saved it without the depth). It is not in this build's
readable list, so a file carrying it is refused by name. `snxfpt/1.9` and
`1.10` are L5+L6's (#3296) and are read here. Each of the project
bodies and pocket tokens is set by one constant
(`SNXSCH_FORMAT_PROJECT_BODIES`, `SNXPRJ_FORMAT_LIB_SYMBOLS`,
`SNXPCB_FORMAT_POCKETS`, `SNXFPT_FORMAT_POCKETS`).

**`snxprj/1.7` and older builds (#3505).** Caner (2026-12-03): the To-Do
panel's tasks are saved in the project, as the top-level `tasks` list (each
task an `id`, its `text`, `done` when checked off and an optional `target`:
the `document` relative to the project folder, the `object` uuid and the
`label` it had when linked; `docs/architecture/snxprj-format.md`, "To-Do
tasks"). The key is in the project's unknown-key bag, so a build that knows
no tasks would keep it and write it back unchanged; it would still show
none, never mark a link whose object is gone, and Save Project As would copy
the list unread. To keep any older build from silently going past the tasks,
a project with a task writes `snxprj/1.7`: a build that reads up to 1.6 (or
up to 1.5) takes it as a newer minor and opens the project read-only, every
save refused, so its file and the tasks in it are never written over; its
Save Project As copy keeps the `tasks` key from the bag as written. Builds
released before the newer-minor policy (v26.11.0 and earlier) refuse the
project on load, as they refuse any newer minor. A project without tasks
writes the token its other content needs, byte for byte, and deleting the
last task removes the key, so the lower token comes back. The rule is
checked first in `snxprj_token`. `snxprj/1.6` was taken by sheet prefix
numbering (#3458) before this change, so the To-Do list takes the next
number; tests that needed a "newer than this build" example moved from
`snxprj/1.7` to `snxprj/1.8`.

**`snxfpt/1.12` and `snxpcb/1.18` (mockup row 221, 2026-12-02).** Counter-
clockwise from pin 1 is a fourth `GridSweep` value. Decided for Caner
(2026-12-02), to confirm: it is a stored value, so the token rises only when
a pattern uses it, `snxfpt/1.12` for a footprint (next above pockets'
`1.11`) and `snxpcb/1.18` for a board sketch (next above `1.17`); every
other file keeps its token and bytes. `.snxlib` stores no sweep and keeps
`snxlib/2.1`. An older `.snxfpt` build refuses a 1.12 file by name (the
`.snxfpt` policy); an older `.snxpcb` build opens a 1.18 board read-only.

**`snxfpt/1.13` (#4219, 2026-12-31).** A footprint's Pin 1 marker can name
its pad. The key is written only while it names a pad other than `1`, so
the token rises only then, to the next one above the sweep's `1.12`; every
other footprint keeps its token and bytes. Tests that needed a "newer than
this build" example moved from `snxfpt/1.13` to `snxfpt/1.14`.

**`snxsch/1.9`, `snxprj/1.5` and older builds (#3229).** Maintainer decision
2026-12-02: the combined pin marks are a symbol format change with a bump
and older builds open such symbols read-only. A minor bump is the kind that
does it (see "Changing a format"): the older build of the same major can
show the symbol but not save it, and `FormatVersion` opens a newer minor
read-only (`NewerMinor::ReadOnly`, `format_version.rs`). The new data is
therefore a key, `inside_mark` on the pin, and not a new `shape_style` word:
a build that does not know a key skips it and draws the pin from
`shape_style`, but one that does not know an enum word fails to parse the
body and refuses the whole file, as an unknown drawing `type` does (see
`snxsch/1.5` below). `shape_style` keeps the value an older build draws; a
file saved by this build before it holds a combined pin is unchanged. History:
`snxsch/1.8` and `snxprj/1.4` were the last tokens before it.

**`snxsch/1.5` and older builds.** A curve drawing is a new drawing `type`,
`curve`, whose `shape` table names its kind (`ellipse`, `elliptical_arc` or
`round_rect`) and geometry in mm and degrees. A build that reads up to
`snxsch/1.4` takes the 1.5 token as a newer minor, but its drawing list has
no `curve` type, so it refuses to open the sheet at all (`unknown variant
curve` on `extras.sheet.drawings`) rather than opening it read-only. Nothing
is read or overwritten either way. A sheet with no curve drawing keeps its
lower token, byte for byte. A build has no fallback for an unknown drawing
`type`, so the same holds for any drawing type added later (#3251).

**Images need no token.** Placed images (#1116) are `[[extras.sheet.images]]`
rows, a key of `[extras.sheet]` written only when the sheet has an image, not
entries of `drawings`. An older build keeps the key as an unknown key and
writes it back, so a sheet with images keeps its token
(`docs/SCHEMATIC_IMAGES.md`, "File format").

**Rich text notes need no token.** A note's format and its Frame and Size
(#1114) are `[extras.sheet.note_formats]` and `[extras.sheet.note_layouts]`,
keys of `[extras.sheet]` written only when a note is rich or has a layout. An
older build keeps them as unknown keys and writes them back, so a sheet with
rich notes keeps the token its other content needs
(`docs/architecture/snxsch-note-format.md`).

**The sheet grid needs no token.** The header key `grid_mm` (#2874) is written only when not 1.27 mm; an older build keeps it as an unknown header key and writes it back.

**`.snxprj` stays `snxprj/1`.** The Schematic Refinement project settings
(`schematic_design`: channel naming, harness definitions, differential pair
classes) are one new top-level key, omitted at the defaults. An older build
keeps an unknown top-level key and writes it back unchanged, so the key
needs no new token (`docs/architecture/snxprj-format.md`). The annotation
numbering scheme (`annotation.numbering`, #1292) is the same: an older build
keeps the key in the section's unknown-key bag and numbers continuously, and
the continuous default is never written.

The Part lifecycle requirement's `variant` and `fitted_only` keys (#2686)
take no token either. They sit inside a `requirements` entry and are left
out at their defaults (the active variant, fitted parts only), so a project
that does not set them writes as before, byte for byte. An older build reads
an entry with one of them as an entry it cannot read: it keeps the entry as
written, writes it back unchanged and reports it as not checked, so nothing
is dropped.

**`snxfpt/1.4`, embedded models.** A footprint file carries the 3D
models (STEP or VRML) its footprints attach, so one file is self-contained. The optional
`[[models]]` section is written last, one entry per distinct hash, sorted by
hash, and only for hashes a footprint in the file attaches (an entry no
footprint uses is dropped on save):

```toml
[[models]]
hash = "<SHA-256 hex of the raw model bytes>"  # the StepAttachment content_hash
filename = "SOIC-8.step"                        # STEP or VRML (.wrl, .vrml)
encoding = "deflate+base64"
size = 482113                                   # raw bytes
data = '''
<base64 of the raw-deflated bytes, 76 columns per line>
'''
```

Deflate is raw (RFC 1951). A model Signex embeds is compressed at level 6
(`MODEL_DEFLATE_LEVEL`) and wrapped at 76 columns, so the same model embeds
as the same text. An entry read from a file keeps its `data` exactly as
stored on every re-save, whatever level and line width wrote it, and so
does one that fails to decode. The compressed bytes are not part of the
format contract: conformance compares the inflated bytes (their SHA-256).
`data` may hold only base64 characters and whitespace. A model is inflated
only when it is read (the board 3D view); its `size` and SHA-256 are checked
then, and a mismatch is an error naming the footprint. Libraries written before 1.4 keep models in
`step/<hash>.step` beside the library: readers fall back to it, and saving a
footprint whose model is only there embeds it, leaving the `step/` file in
place; Save As into another library also embeds a model the origin library
keeps only in `step/`. `attach_step` (the editor's attach helper) embeds the
model, but the editor's attach flow is not wired yet. Boards never embed models; their footprints read the model through
their library reference. `signex-cli library textconv` prints a file with
each `data` block summarised, for diffs (`docs/CLI.md`).

An embedded model reads by its bytes first, then by the footprint's
attached file name (`step_attachment.filename`;
`signex_3d_model_importer::model_text`). Text that starts with
`ISO-10303-21` reads STEP and text that starts with `#VRML` reads VRML,
whatever the name, after an optional UTF-8 byte order mark and white space.
Text with neither header reads by its name: a `.wrl` or `.vrml` name reads
VRML, any other name STEP. An embedded model that gives no triangles (a
VRML of only primitives, `Inline` or `PROTO` instances) is refused with its
reason, like one that does not parse. A `step/<hash>.step` side file is
read by its attached name alone: a `.wrl` or `.vrml` name reads VRML, any
other STEP. A side file without supported geometry reads as an empty
model, but fails with its reason once embedded. A VRML read, a side file or
an embedded model, is refused over 16,000,000 tokens or 10,000 warnings. A
side file whose name and content disagree reads by its name; once a save
embeds it, by its content. A `.wrl` side file that starts with a `#VRML`
header, or has neither a header nor a byte order mark, and gives
triangles, reads the same model once embedded.

## Wire format of `.snxsch` and `.snxpcb`

Moved from the `signex_types::format` module comment. Both are a TOML
envelope with TSV bulk blocks, the same pattern as `.snxlib` / `.snxsym` /
`.snxfpt` from the v0.9 library refactor. The first lines of every file are a
TOML manifest (`format`, IDs). For each bulk entity type, a single TOML table
emits a `content` key whose value is a literal multi-line TSV string: the
first row is the column header, later rows are data, and columns are
whitespace-separated. Hierarchical or rare-field data (zone polygons, the
stackup, custom properties) lives in regular TOML sub-tables beside the TSV
blocks.

When `SnxSchematic` writes its extras, the whole extras tree goes through one
serializable struct, so `toml::to_string_pretty` emits the nested table
headers (`[extras.symbols.<uuid>]`, `[extras.symbols.<uuid>.fields]`,
`[extras.sheet]`, …). Writing each section by hand breaks: the inner maps
render as `[fields]` sub-tables of their own and attach to the wrong parent
path.

`.snxprj` (project) is the one native format that is not TOML+TSV: it is
pretty-printed JSON (`crate::project`). Why, and its history:
`docs/architecture/snxprj-format.md`.

## Changing a format

A change an older build would misread takes a new token: add it as the
format's current token, keep the old one in the readable list while files
in it still load, and add a row to `docs/DECISIONS.md`. A minor bump suits
an addition the older build of the same major can show but not save; a
major bump suits a change it cannot show at all.
