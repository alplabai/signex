# Project tab sections

The Project tab (Project ▸ Project Options...) edits the `.snxprj`
in memory. Every edit marks the project dirty, is written by Save, and is
one undo step of the project's history (Ctrl+Z in the tab, or `undo
document=<.snxprj>`). Storing ERC rules is a step of the project's rule
history, which the ERC dialog and the Rules tab share.

## Page tabs (#2523)

The Project, Rules, Layer Stack, Variant Manager, BOM Studio and Design
Checklist ([DESIGN_CHECKLIST.md](DESIGN_CHECKLIST.md)) tabs are page tabs:
document tabs that show one of a project's pages rather than a drawing. The
later page kinds (Length Matching, Polygon Manager, Export Job, Design
Notebook) join them. A BOM Studio tab (`app/bom_tab`, #2793) is one per
project, titled `<project> — BOM` with the kind code `BOM`, and opens from
Tools ▸ Reports ▸ Bill of Materials…, its panel row or the Variant Manager's
Open in BOM Studio, which picks that variant; the BOM template dialog is File
▸ Export ▸ BOM…. Two rules hold for every page tab, in
`app/page_tab.rs`:

- **Title.** `<project> — <page>`, for example `dcdc-buck — Rules` or
  `sensor-node — Layer Stack`. The project part is the project's name (the
  `.snxprj` file stem when the name is blank; for a Layer Stack tab of a board
  with no project, the board's file stem) and follows a project rename;
  the page part is a catalog message, read in the current language. The tab
  strip also shows the kind glyph and the close button.
- **Dirty.** A page tab has no unsaved state of its own. It shows the accent
  dot exactly when the file it saves into, its owner, has unsaved work: the
  `.snxprj` for Project and Rules, the board for a Layer Stack tab. The
  owner's path is the tab's path, so a page kind never adds a second dirty
  source (#661).

A Layer Stack or Polygon Manager tab (a board page; the Polygon Manager is in
[PCB_POLYGON_MANAGER.md](PCB_POLYGON_MANAGER.md)) shares its board's path,
and path lookups take the first tab, so it always sits after the board's tab
(`app/layer_stack_tab.rs`). It stays on the main strip while its board is
undocked, and closes with its board.

A symbol's Pin table tab (mockup row 122b, opened by the Pins tab's `Edit pins
in table…`) is a page of its symbol in the same way: its path is the
`.snxsym`, it sits after the symbol editor's tab, Save, Undo and the dirty dot
are the symbol's, and closing the symbol closes it (`app/pin_table_tab.rs`).
Its title is `<symbol> · Pin table`, the symbol's own name rather than a
project's. Its bulk edit, Delete selected and Paste rows are the catalog
command `edit_symbol_pins` for an agent or the CLI ([CLI.md](CLI.md),
"Symbol pins"); what the command writes shows in the tab, and the ticks
follow their pins.

A shared page shell, `signex_widgets::doc_tab_shell`, holds the Layer Stack
and Polygon Manager tabs; the Project and Rules tabs do not use it yet. It
draws, from the top, a toolbar row (items from the left, wrapping when the tab is
narrow, and an end group of totals or pills at the right), a strip of
sub-tabs (the active one in the ink colour with an accent underline; a
sub-tab may carry a tag such as "proposal" or a count), the body, and a
footer with a status line and an optional note at the right. The shell holds
no state: the caller passes the selected sub-tab and maps a press to its own
message. The chrome catalog draws a sample of it.

## Sections (#1689-#1693)

The section list at the left badges a row with its live state: the sheet,
variant and library counts (a dot when a listed library is missing), the
failed count of the last Requirements run, and on Version control the
repository the last probe found, a green On with one and a neutral Off
without (#2995). Commit every save does not change that badge, and it
shows nothing until the first probe answers.

- **Parameters** (#1080) — the values every sheet inherits, in one list
  with two groups, each folded shut by its header: Title block (the fifteen
  title-block fields: title, document number, revision, date, company,
  drawn by, checked by, approved by, author, engineer, organization and
  address 1 to 4; a sheet's own Title Block value overrides one) and
  Variables (every other parameter). The filter above keeps the rows whose
  shown name or value holds the typed text, ignoring case; the caption
  beside it counts all of them. A value box shows its outline on hover or
  focus; an empty value reads "Not set". A variable's name is edited in
  place: Enter renames it as one undo step, keeping its value. A name that
  is blank, is not a variable name (letters, digits and `_`, not starting
  with a digit, as Add requires, #1987), is a title-block key (`title`,
  `rev`, ...) or is already used (names are case-sensitive) is refused: the
  name stays in its box with the reason under the row and nothing changes.
  A rename moves only the project key: sheet text that uses `${OLD}` and a
  sheet value named OLD keep the old name and stop resolving to the project
  value, as after Remove; while a typed name would be accepted, a warning
  under the row says so before Enter. × on a hovered row removes the variable; Name and Add at the end of
  Variables add one with an empty value. The filter and the folded groups
  are tab state, not project data.
- **Sheets** — the project's sheets in list order (the Sheet N of M a
  sheet's title block shows on the canvas, and the project tree order):
  page, name, file. The root sheet carries a `root` pill and a page whose
  file the last probe found absent (and no open or unsaved document holds)
  a `missing` pill. Move up / Move down are two icon buttons shown while the
  pointer is over the row, dimmed at the ends of the list. A project that
  lists no sheets shows that in a line with **Add New ▸ Schematic**, which
  opens the project tree's New Schematic setup for the project. Under the
  list, the New sheets card holds what a new sheet starts from (size,
  orientation, title block), edited with the Project setup fields, beside a
  preview of that sheet in the schematic canvas colours: the outline, the
  zone border and title block of the canvas's own frame, and the size in
  mm. Its expand button opens the sheet in a larger window, which Close, Esc
  or a press beside it closes. An undo puts the order back for the sheets it names; a sheet added or
  renamed since keeps its page. The PDF export does not follow this list:
  it numbers pages by the sheet hierarchy (the root sheet, then the other
  pages by file key), and changing that would renumber the nets of an
  exported netlist.
- **Variants** — a link: the row opens the project's Variant Manager tab
  (mockup row 32), `<project> — Variants`, and does not change the Project
  tab's section; the project tree's Variant Manager row opens the same tab,
  and opening it again focuses it. The tab saves into the `.snxprj` and its
  edits are undo steps of the project's General history. It sits in the
  shared document-tab shell (`signex_widgets::doc_tab_shell`): the top bar
  is the shell's toolbar and the status line its footer. Its layout (#1293):
  the top bar holds the
  Active variant select (Base or a definition), the parts filter (designator,
  value as written or value shown; terms split at commas and spaces, `U*` a wildcard over the whole
  text, a plain term such as `10k` anywhere in it) and Only rows that differ
  with its count. The list on the left shows Base and each definition with
  how many parts it fits and how many it fits differently from Base, and the
  active pill. A click selects a variant (the selection is not the active
  variant); a double-click or Rename opens its name in place (Enter renames;
  the active variant follows), Delete removes it (removing the active one
  makes Base active). Base cannot be renamed or deleted. `+` (and New
  variant from Base when the project has Base only) adds the first free
  "Variant N" and opens its name. The default variant (Base until another
  is set; not the active one) has a star and a default pill on its row and
  card. Under the list, Duplicate adds "<name> copy" (then "<name> copy 2",
  ...) carrying what the source changes and the fits its sheets give it, and
  opens its name; it waits for a parts read that holds. Set as default moves
  the star. The top bar ends with Settings..., Compare variants... and Open
  in BOM Studio (#2949, #3238). Settings... shows the not-fitted style
  picker of mockup row 59 ("Not-fitted parts on the canvas") in place of
  the cards and the matrix, and closes Compare variants: seven cards
  (Hidden, Greyed, Cross, Grey + cross, Outline only, Fitted, marked and
  Normal + Δ), each with a small preview of a resistor not fitted. The
  project's style (#3393; Grey + cross, #1294, until another is chosen) is
  the selected card, outlined in the accent; a click on another card
  chooses it for the project, one step of the General history, stored in
  the `.snxprj` (`variant_settings.not_fitted_style`). Sheets, the board
  and SVG and PDF export draw in it (`docs/RENDERING_RULES.md`,
  "sch-not-fitted"); a note says the look follows "Cross out not-fitted
  parts" in Preferences. While the variant settings are unreadable no card
  can be chosen. Close brings the matrix back; opening and closing the
  picker changes nothing in the project.
  Compare variants... shows two variants side by side in place of
  the cards and the matrix (mockup row 59, view d): Base on the left, the
  selected variant on the right (the first one while Base is selected), a
  select per side with a swap button between them, one line per difference
  (a part one side fits and the other does not; else each value, footprint
  or field the two fitted sides give another value, the right side as a
  pill), and a footer with the count of differences, the fitted parts on
  each side and Close. It reads the parts read with the project's variant
  settings over it (`VariantMatrix::compare`), as the matrix and the BOM
  do, and changes nothing. Open in BOM Studio opens the BOM preview of the
  project's sheets (its root sheet when open, else its first open sheet)
  with the variant selected in the list picked; with no sheet of the
  project open, Messages says so and nothing opens. The centre shows a
  card per variant
  (parts fitted, cost "—" while no prices are known, changes against Base)
  and the parts matrix: one row per part, a column per variant, Fitted or
  Not fitted, only cells that differ from Base coloured. A value, footprint
  or the Value · Footprint heading too long for its column ends in an
  ellipsis and shows in full on hover (#3238). A cell whose part
  uses an alternate shows its part number on the info tint (mockup row
  208), and a cell with a value of its own shows the value and what it
  replaces (value, footprint, override); hovering either says what the
  variant sets. A click selects a cell and the right pane shows that part in
  that variant: a Fitting switch (Fitted, Not fitted; Alternate… opens the
  canvas's Alternate part picker for the part, see "Alternate part and
  variant value on the canvas"; As on the sheets drops the cell's own fit; picking the fit
  the sheets already give records nothing), the parameter overrides
  (Parameter, Base and variant columns: Value, Footprint and the part's
  fields with Base's value, the variant's value typed in place and stored on
  Enter or when the typing moves to another parameter or cell, an empty one
  or the reset arrow back to Base; greyed while the part is not fitted) and
  the part in the other variants. A cell whose part is not fitted shows Not
  fitted, never a value of its own. Base's cells are the sheets: shown, not
  edited. These settings are stored in the `.snxprj` (`variant_settings`,
  see `docs/architecture/snxprj-format.md`) on the placed part, so they stay
  on it through a re-annotation, and laid over the read as it is shown, so
  an edit shows without reading the sheets again; the BOM lists a variant
  with the same settings. A part on a repeated sheet is one row for every
  channel's copy (fold chevron, its designator on the sheet, the number of
  channels; per variant Fitted, Not fitted or "mixed · 1 of 3 not fitted")
  that a click opens into one row per copy, each set on its own; the right
  pane of a copy also sets every channel's copy at once, one undo step
  (`docs/MULTI_CHANNEL.md`, "Per-channel variant state"). No sheet preview
  of the part yet. Its
  parts are read off the UI thread from every sheet of
  the project, open ones with their unsaved edits, each child sheet once per
  placement as the BOM counts it, with the BOM's own fit rule
  (`signex_output::variant_fit`) and the value the BOM lists (an `=` value
  evaluated on its sheet, #1986); after a sheet edit or a change of the
  project parameters the footer says so and the top bar offers Read again. Names are trimmed, at most 64 characters, no control
  characters, unique ignoring ASCII case, and never `Base`; a refused edit
  shows its reason and changes nothing. The schematic canvas, SVG, PDF and
  print draw a part's value as the active variant (on paper, the printed
  variant) gives it; Base, or a cleared value, draws the sheet's value
  again (#2948). Alternate parts, the cell menu and the sheet preview are
  not built yet.
  The parts read is stale only when what it was read from changes (#3135):
  a sheet's content (`DocumentState::sheet_content_epoch`, which every sheet
  edit moves and a project history step does not), or a project input of
  the read (its parameters, name, sheet list, root sheet or channel naming).
  Set as default, a fit pick, a parameter override and their undo edit the
  variant settings, which the views lay over the read as it is shown, so
  they never offer Read again; ERC still counts them through
  `sheet_edit_epoch`. Compare variants' footer adds the cost of a board on
  each side (#3136, "cost 4.86 EUR → 3.71 EUR"): the fitted parts grouped
  into purchase lines and priced from the BOM price book (the open
  libraries' cached prices, as BOM Studio) at the board quantity, then
  divided by it; the board quantity is the first enabled BOM cost
  requirement's, else one board, and the line says "cost per board at N
  boards" when it is more than one. Parts priced in more than one currency
  read "mixed" and are not added up; parts with no cached price are left
  out and counted ("+ 2 parts unpriced"), and a side with no price at all
  says "no prices" (`VariantMatrix::cost`). A line's click selects the part
  on its sheet and zooms to it, as a reference jump does; a channel's copy
  of a part on a repeated sheet opens on its channel's tab (the first
  channel when the sheet no longer has that channel), never on Editor. A
  part found on no sheet of the project is said in Messages.
- **Libraries** — the project's libraries in list order, with the path as
  stored (cut from the start so the file name stays visible; Name takes
  three parts of the free width to Location's two, so a typical name shows
  whole, #2994), the kind (in
  the project, shared, global) and the mount state read from the app as a
  pill (mounted, mounted read-only with a lock, missing at the last probe,
  not mounted); a missing library shows a warning glyph before its name.
  Move up / Move down are icon buttons on row hover, as in Sheets, and a
  grip in front of each row (Sheets too) drags it: a drop is one undo step,
  Esc cancels. A missing library offers Locate…, the Library Missing
  dialog's repoint: the picked file mounts, the project's entry follows and
  the project is left unsaved. Adding, removing and renaming stay in the
  project tree; a line under the table says where.
- **ERC and annotation** — two cards. The ERC rules card names where the
  rules come from in a header pill (User Default for this machine's
  Preferences, Stored in project, or Newer version for an unreadable set
  from a newer Signex). With machine rules, "Store ERC rules in this
  project" sits on the same line as the message. For a readable rule set,
  four tiles count how many rules are set to Error, Warning, Info and off
  (how the rules are set, not ERC results), and "Open Electrical Rules
  Check…" opens the ERC dialog for this project, where severities are
  edited. The Annotation card holds the Annotate undo choice, stored in the
  project (`annotation.annotate_undo`) or following Preferences.
- **Version control** — the Repository card shows the last probe of the
  project folder as a pill (Present, None, Checking…). With a repository it
  gives the status, the Branch button with the branch switcher it shares
  with the History panel (`app/project_git`), the last commit and "Open
  History panel"; without one, Enable Version Control… (the project tree's
  dialog) is the primary button. Both surfaces run one switch
  (`app/project_git/switch.rs`). It is refused, naming why, while a document
  has unsaved edits or a save or commit runs, when it would overwrite a file
  changed since its last commit, when an open library differs, when the
  branch's `.snxprj` does not parse, and when a Git LFS file's content is not
  in `.git/lfs/objects`; a refused or failed switch leaves the project and the
  working tree as they were. When the branch's `.snxprj` differs, unsaved
  edits offer Save and switch, and the project closes and reopens from the new
  file with its tabs. LFS content is restored from `.git/lfs/objects`. Clean
  documents reload; a document edited during the switch keeps its edits and
  raises the File Changed on Disk card. Below it,
  "Commit every save" (`enable_git`) is a switch with its help under the
  label: turning it on needs a repository, turning it off keeps the
  repository, and a note says so when it cannot be turned on. "Commits in
  progress" shows only while commits run. **Author** shows the identity git
  resolves; Enter writes `Name <email>` to the repository's own git config,
  and an empty field removes it there so the user-level identity applies. It
  is never stored in the project file. Remotes are not shown yet. The Enable Version Control
  dialog's own "Commit every save" switch (on by default) decides whether a
  successful Enable turns `enable_git` on, as the same General step.
- **Schematic defaults** (#2026, mockup row 36) — two cards side by
  side. **Lines**: Wire width, Bus width, Symbol line and pin width, Shape
  stroke (mm), then Wire line style. **Text and markers**: Text size (pt),
  Font, Junction diameter (mm), then New shape fill. A number box carries
  its unit as a suffix and shows the built-in value in grey while empty.
  An edited field has an accent border and a reset button, which clears the
  override exactly as emptying the field does. The button's room is kept
  beside every number box and the font box, empty while the field is
  built-in, and a label wraps in a narrow card so the box and its button
  always fit (#2996). A typed value is never
  clamped: one that is not a usable number or is outside the field's range
  is refused, the stored default stays and the box keeps the text, with an
  error border, a tinted fill and a warning icon; a number outside the range
  also gets a note under the field naming the allowed range. A value already
  in a `.snxprj` is not rewritten and resolves into the range. The two
  pickers show "Built-in (…)" while unset. Under the cards a live preview
  draws a small schematic in the canvas colours with the values in effect
  (power port, wires with a junction, a resistor, a net label, a bus with
  entries, a shape) and writes each value beside its item, grey italic while
  the field is empty. A click on a value opens it for typing on the drawing:
  Enter commits, Tab commits and moves to the next value, Esc cancels, and
  an emptied value returns to the built-in one. It is the field's own edit
  and one undo step; a refused value keeps the label open and shows the
  field's refusal. Handles on the junction and the bus drag their value
  (one undo step; Esc puts the value back). The expand button opens the
  drawing in a larger window, which Close, Esc or a press beside it closes.

Each section but Variants shows its title and help line over its content in
a column that scrolls inside the tab. Variants (mockup row 32) opens the
Variant Manager tab instead; the Variant Manager fills that tab.

## Requirements (#2339)

The project's requirements list (the `.snxprj` `requirements` key; kinds and
fields in [CLI.md](CLI.md), "Requirement checks"), one card per entry. Run
checks is the section header's primary button. Under the header, a summary
row shows the last run's counts (Passed, Failed, and Not checked when there
are any), when it finished, and Add requirement…, which picks a kind and
adds an entry with starting values (`board_size` 100 × 100 mm, `net_class`
all nets with 0.15 mm minimums, `bom_cost` 100 boards at 10 USD each) and
the kind's name as its id, made unique.

A card's header row holds the Enabled switch, the kind, its kind id, the
requirement's id (read-only; `project_set_requirement` with `field=id`
changes it), a one-line summary of its values, the outcome pill, Remove and
an expand button. A passed card is closed to that row and every other
card is open; a card holding a typed value or a refusal stays open. The
expand button flips a card; the flip follows its entry through an add or a
remove of another, like a typed value, and goes with a removed entry. An open card shows the severity, Allow warnings and the
kind's fields three to a row with the caption above each, then each finding
of the last run with its measured values. A field box commits on Enter; a
value that is not valid (a length or cost that is no number above 0, a count
below 1, an unknown lifecycle state, a `net_class` with neither a class nor a
minimum) stays in its box, which turns to the error colours, with the reason
under it, and changes nothing. While an extension's lease hook holds the
project file, every edit is refused the same way: a typed value stays in its
box, and the reason shows under the field, on the card, or under the section
header for an add. An empty box clears an optional field. A
requirement switched off is dimmed, its fields take no input, its pill reads
Off and the counts leave it out. An entry this build cannot read is shown
with the reason and can only be removed; a `requirements` value that is not
a list is not edited at all.

Run checks runs the same job as `check_requirements` over the project as it
is in memory, off the UI thread, and shows each requirement as passed,
failed (with each finding's message and measured values) or not checked,
the run's notes under the summary row, and when it finished. It writes
nothing and says nothing in Messages. Edits are General undo steps; a run is
not an edit. An entry with no id takes its verdict from the run under its
place in the list (`req::#1` for the first), the name the check gives it.

A Part lifecycle card (#2686, mockup row 38) has a Variant pick (the active
variant, shown with its name and stored as no value; Base; then each of the
project's variants; a stored name the project no longer has stays shown) and
a Fitted parts only box, on by default. Both commit at once as one General
step, as `project_set_requirement` with `field=variant` or
`field=fitted_only` does; a variant the project does not have is refused. A
failed card checking fitted parts only says "N of M fitted parts". A net
class card that shows a verdict of the last run says "last run · edits not
checked yet" beside its pill once its fields differ from the values that
run checked, or hold a typed value or a refusal, until the next run.

The Board size card's Measured from names the board outline, the one
reference the check measures, and its preview is read-only: the limits are
typed in their fields (DECISIONS 2026-11-24, #2815). After a run its header
caption reads the limit and the measured size as one line, "≤ 50 × 40 mm ·
measured 48.5 × 36 mm"; a card's value summary that does not fit beside the
ids moves whole to a line under them (#3151).

## Fonts (#1178)

Font files carried with the project (mockup row 205), under Rules and
defaults after Schematic defaults. The `.snxprj` `fonts` key lists one entry
per family: `family`, `files` (each `path` relative to the project folder,
`style`, `embedding`) and the `license` the person typed (an SPDX id or a
license file name). A text still stores only its family name.

Add font file... (the section header's button) picks a `.ttf`, `.otf` or
`.ttc` file. Off the UI thread the file is read, checked and copied to
`assets/fonts/<sha256>.<ext>`: the same bytes are one file however often
they are added. Only then is the file listed under each family it holds,
as one General undo step; the `.snxprj` is unsaved until Save, the copied
file is on disk at once. Undo and Remove only change the list; the file
stays in the folder. Messages says what was added, its embedding permission
and the license the font names, if any.

Every change of the list reads the listed files again: an add, a removal
(the last one too) and an undo or redo of either. A rename of the project
folder carries what the reads found to the new folder and reads again.

The copy goes through the document store, for the subject that asked. In a
project folder that is not bound it is refused with Save Project As as the
way out, and an add asked while the folder is being bound waits for it
(#2326). A copy that the project then does not list is removed the same way,
and only while it still holds the bytes that were copied; if the project
closed meanwhile, the file is removed directly.

A project font arrives with someone else's project, so the file is read as
untrusted: only the pure-Rust font reader opens it, a file over 32 MiB is
refused before it is read, and one that does not parse is refused. The
`OS/2.fsType` embedding bits are read before the copy: a font with
Restricted license embedding (or a permission value the specification does
not allow) is refused and nothing is copied; Preview & print, Editable and
Installable are copied and shown in the Embedding column. A stored path is
only ever read when it is a file directly in `assets/fonts/` with a font
extension. WOFF2 is not taken: the font reader cannot open it.

The list is read when used and otherwise kept as written, so a `fonts`
value this build cannot read is saved back unchanged and the section
refuses edits to it. The project's managed `.gitattributes` block marks the
font extensions binary, and puts `assets/fonts/**` in Git LFS when LFS is
on.

When a project opens, and after every add or remove, the files named in the
list are read off the UI thread (`fonts/load.rs`; a file already loaded is
only checked, not read again) and handed to iced's font system and to the
text measurer; the family names are registered in
`crate::fonts::project_fonts`. The one resolver (`fonts::resolve`), the
missing-font report (`fonts::document_report`) and the Properties font
picker read that registry, so a project-only family draws, measures and is
not reported missing while its file is on disk. Closing the project drops
its names; iced cannot unload a face, so the glyphs stay in the font system
until the app closes. A listed file that is not on disk is marked "missing"
on its family row, with a line saying the stand-in drawn instead, which is
the bundled Iosevka (DECISIONS 2026-12-01, #3358).

Because a face cannot be unloaded, a file loads only when it passes these
tests, on the worker, against the names the font database registers for it,
read by the database's rule (cosmic-text's fontdb 0.24,
`pcb_geom::font_system_families`) but within the bounds board strings read
them (#4393: at most 256 bytes per record, 256 records and 32 names per
face, through `pcb_geom::bounded_family_names`). A file whose family records
go past a bound is refused, since the database would register names the
read never saw; a face whose names go past a bound gives board strings no
family (#4473, `docs/PCB_TOOLS.md`). Every
family name the font database registers for the file (not one name per
face) is neither the bundled
default, nor a family the machine has, nor one another open project
registered; a face names at least one family the project lists for the
file (a style-qualified second name is allowed), and from a collection only
such faces are registered, the others skipped (#3401 Q12). A collection is
loaded face by face (#3453): each listed face is cut out as a standalone
font, so an unlisted sibling family never reaches the font system, and only
the listed faces' names are judged. A second project listing another family
of the same file loads that family's faces too, and is not refused: a file
already loaded is read again whenever a family the project lists for it is
missing from what was loaded, and whether it is a collection is read from
its content (the `ttcf` tag), not its extension, since Add font file keeps
the source's extension. Loaded faces are remembered face by face, not by
family name, so a face sharing a name with a loaded one still loads. One
collection loads at most 16 faces (header entries that point at one table
directory are one face); a collection header that counts more faces than
the file has room for, or more than 256 entries, is refused as unreadable
before the font reader parses it. The file is named by
the SHA-256 of its content, as Add font file... names it. A file that fails,
or is not a readable font, is refused with a Messages line naming it and is
not read again until the project is reopened. Only names the file really
contains are registered for a project: a family the project lists for a file
that does not hold that name is left out, with a Messages line.

The verdict on one file (named by its hash, names within the bounds, no
reserved name, a listed family in a face, a collection cut within the
budget) is `signex_output::project_font_check::judge_font_file`, which reads
nothing; the fonts tab and `signex-batch` both take it (#4480), and both
ask the caps in one order, `project_font_check::cap_step`: the file cap,
then the byte cap, then the size of one file. A headless schematic PDF or
PNG (`signex-batch pdf`, and the pages of `signex-batch outjob`) reads the
listed files through its file port in the list's order, judges each file
so, and draws from the accepted ones as the app's export does
(`signex-batch`'s `export_fonts.rs`). A file the app would refuse, and a
file gone from the folder (the fonts tab marks it missing), is said once
per run on standard error, in the app's Messages words after
`signex-batch: `. Three things differ:

- What is reserved: a headless run has no installed fonts and no other
  open project, so only the bundled families
  (`signex_types::font::BUNDLED_FAMILIES`) are.
- A file reached through a link that leaves the project folder is not
  read, as for board strings, and that is said; the app follows the link.
- Of a file over 32 MiB the port gives no size: it reads one byte past
  32 MiB to find out, and the batch charges that read, one file and
  32 MiB, toward the caps, so a project cannot make a run read without
  bound. It names the 64 MiB cap when even 32 MiB more would pass it, and
  otherwise says the file is too large; so a second such file reaches the
  cap, where the app, which knows the size unread, charges nothing and
  says each is too large.

What was handed to the font system is remembered for the run
(`fonts::project_fonts`), keyed by that hash name: closing and reopening a
project, or another project listing the same file, does not load or read it
again. Content already loaded is checked for reserved names again each time
a project lists it: a name another open project registered from different
content refuses it, so a project cannot take a name that way either, while
the same file under the same name in two open projects (a shared company
font) loads for both, as the glyphs are identical. Known limitation: two projects whose reads run at the
same moment can each see a name as free, because the claim is made when the
read lands, not while it runs. A project loads at most 64 font files and 64 MiB of them. A file
already in the font system counts toward both for every project that lists
it, and a file read from disk counts whether it was accepted or not, so
reopening resets nothing; the first file past a cap is named once and the
rest are left unloaded. The faces cut out of a collection count toward the
64 MiB on top of the file: on the read that cuts them, and the same again
on every later read that keeps the file loaded, so a font past the budget
when the project opened is still past it after a font is added or removed.

A family row carries the Schematic default badge when it is the Schematic
defaults font (`font_family`, no new key), and Use for new text on the
other rows sets it through the same General edit as typing it in Schematic
defaults, so undo and Save behave alike. The default applies to text placed
afterwards; placed text keeps its own font. In Properties the Font list
puts the project fonts first under a Project fonts header, then the
installed ones under On this computer; a text whose family is neither shows
"Not installed, drawn with Iosevka" under the row.

A family row also offers Use for board text, which makes it the board text
font (`board_text_font`, #3379) as one Fonts step of the General history;
that row then wears a Board default badge with Clear board default beside
it, and a line under the table names the family. A board string stores its
own font (#4383) and is drawn from the project's fonts; the setting is the
project's choice only, and new strings still start in the built-in stroke
font (the line says so). Used by counts the sheet texts and the board
strings drawn in a family; while the project's board is closed its strings
are not counted, so a family no counted text uses then shows no line
instead of Not used.

A missing font (#3401) is reported in Messages once per family across the
project, with its count ("14 texts on 3 sheets"), counted on the project's
sheets off the UI thread (`app::font_notices`); a sheet in no project is its
own scope. Its three actions apply to the project: Locate font files... (the
Add font file... picker of the project), Replace with another font... (a
list of the project and installed families; every text naming the family,
and each sheet default naming it, change on every sheet as one grouped undo
step, all or nothing: the lease hook is asked for every sheet first, and a
sheet not open is changed in a tabless engine and left unsaved; a read a
save or a disk write overtook is read again, up to three times, and never
applied; a sheet also part of another open project refuses it, as the rail
rename does) and Show texts (selects the texts that ask for it, on the
active sheet when it holds some). On the canvas each text drawn in the
stand-in has a dashed warning outline, the first of each family a pill
naming it, and resting the pointer on one names the family. The Font list
in Properties ends with Add installed font... (a small picker of this
machine's font families, scanned off the UI thread, with a filter box),
Add font file... (the same picker for the active sheet's project) and
Manage project fonts... (this section); while it shows an installed font,
Add <family> to project comes first. Either installed-font add copies the
family's own files into `assets/fonts/` off the UI thread and lists only
that family's faces as one undo step, all or nothing. On this machine the
installed copy keeps drawing the family (#3358); the copied files travel
with the project. At a copy's content-addressed name, a file the project
lists with other content is never overwritten (the add is refused and says
so), and one it does not list is a leftover, replaced atomically. One walk
of a sheet's texts, `signex_engine::font_uses`, feeds the report, the marks
and the actions. Decisions: DECISIONS 2026-12-02 (Caner, Q1, Q3, Q6 to Q9,
Q11 to Q14).

A schematic PDF export (File ▸ Export PDF, and its print preview) and an
Export Job's PDF and PNG outputs draw a text in a project family from the
file this section accepted for it; a PDF embeds the subset of the face it
uses (#4410). An export prints such text
in the bundled default, and says why in the export's warnings, for a file
without TrueType outlines, one whose embedding bits forbid a subset of its
outlines, a damaged one, past 16 faces or 64 MB of font data in one
export, and when the project's font read has not landed yet, or a read of
its changed font list is still out (#4480; the export says the fonts were
not read yet, as the board strings wait for the same read). A file this
section refused is never drawn. An export draws a variable font at its
default weight only, so text the canvas draws at another weight (bold, or
plain text in a file whose default is thin) prints in the bundled cut of
its style, said. Bold text in a family whose files hold no bold face
prints in the face nearest bold, as the canvas draws it, said. Text is
sized by the face's cap height, else the top of its `H`, the rule the
canvas sizes it by (`signex_types::font::cap_height_per_em`).

The print preview bounds the outline work of each page as well as of each
glyph (#4480). A page walks at most 400 000 outline points from project
faces (`signex_output::MAX_PREVIEW_PAGE_POINTS`), the budget one board
glyph pass keeps to (`pcb_geom::MAX_BOARD_GLYPH_POINTS`), so both bound a
project font's work by one number. Each text is charged for its
characters before any glyph is walked. A character costs its glyph's parts
plus points, as `pcb_geom::glyph_cost_within_bounds` counts them, and at
least 1 point, so empty or missing glyphs still count. A glyph past the
per-glyph bounds is not drawn, but costing it was work, so it costs
`pcb_geom::MAX_GLYPH_POINTS` (50 000): 8 of them use up a page. Costing a
text stops at the first glyph past what is left. That text, and every
later text in a project face on that page, draws in the bundled cut of its
weight and slant. Messages says so once per layout, with the
count the drawn pages hold; the PDF, and a PNG export, still draw every
text in its font. Text in a bundled face is not charged, so a page without
project text draws as before.

Not built yet: installed fonts in a schematic export (the command line PDF
draws the project's fonts, #4480), variable font instances other than the default in an export, SVG
export in a project font (not checked here), silkscreen outlines, and
board strings placed and drawn in the board text font.

## Preferences and the project

The Preferences values seed a new project (its ERC rules and its Annotate
undo choice) and are the default of a project that stores none. They never
overwrite a value the project stores.

## Alternate part and variant value on the canvas

Right-click one placed part in a variant ▸ In variant ▸ Alternate… (mockup
row 208) opens the Alternate part picker over the editor; Edit value for
this variant… (mockup row 209) opens a popover where the menu opened. Both
are greyed in Base, without one part selected and on a repeated sheet
before a compile. Behind a branch switch Apply, OK and Reset are refused as
the commands are: the card stays open with the reason and what was picked or
typed. Fitted, Not fitted, `Shift+N` and the channel rows say why in Messages.
Code: `crates/signex-app/src/app/variant_part_edit/`.

- **Picker.** The Base part on top (MPN, manufacturer, value, footprint,
  pins, and "Fitted in <variant>" or "Not fitted in <variant>": the
  variant's own fit, else the sheets'). Candidates: the manufacturer alternates of the library row the part
  was placed from, then a search over the project libraries for the typed
  words (part numbers, manufacturer, description, value, internal number;
  the part's own part number left out; the first 20 shown with the count).
  The libraries are read off the update thread on open and on each change of
  the search; a read the picker no longer waits for is dropped. A row shows
  MPN, manufacturer, value, footprint (amber when it differs from Base),
  stock ("—" when unknown), a lifecycle and "used in <variant>" when another
  variant already uses that part number for the part. A search result's
  stock comes from its cached prices and its lifecycle is the row's state
  (Draft, Released, ...). A library alternate's stock and lifecycle (Active,
  NRND, EOL) are the ones entered by hand in the editor's Supply tab, else
  what Refresh All Pricing fetched for its MPN (#3046); hovering either says
  which, from which distributor and when. An alternate approved only as
  Conditional or Disqualified shows that beside its MPN. For a picked
  alternate the compare strip adds a fourth cell, Stock and lifecycle, with
  the same tooltips. Each cell stays on one line inside its column, cut
  with an ellipsis, and shows its whole text on hover; the columns sit
  `SP.m` apart, MPN and manufacturer share what the fixed value,
  footprint, stock and lifecycle columns leave, stock reads right-aligned,
  and the captions use the same widths (#3138). Same
  footprint only hides the rest. The compare strip of the picked row: pins
  (numbers and names), footprint, and what the variant gets: the part
  number, and the value and footprint where they differ from the placed
  part's. A difference warns and Apply stays live (DECISIONS 2026-11-26).
  Pins that differ name the pin whose wiring changes: a wired pin the
  candidate lacks ("pin 2 (K) loses its wire"), else a candidate pin no
  wire reaches ("pin 3 (GND) has no wire"). The part's wired pins come from
  its sheet's netlist (`signex_net::build_netlist`), worked out in the
  picker's first candidates read, off the update thread.
- **From the Variant Manager.** Alternate… in the right pane opens the same
  picker for the selected cell's part in the cell's variant: the part's
  first placed unit on the project's open sheets, and for a channel's copy
  that channel's placement, shown as the channel tab with the scope.
- **Popover.** Parameter (Value by default; the list holds the part's Base
  parameters, an override already set shown in orange), Base read-only, the
  variant's value, then Reset to base, Cancel and OK. An empty field is not a
  value: OK is greyed and says so (DECISIONS 2026-11-26).
- **Scope.** On a channel tab: This channel only or All channels, All
  channels by default. On Editor the edit sets every channel's copy; on a
  sheet that is not repeated, the part.
- **Applying.** Apply, OK and Reset to base build the section command the
  catalog commands `project_set_variant_alternate` and
  `project_set_variant_override` build (`variant_parameters_command`): one
  part is `SetVariantPartParameters` or `SetVariantPartParameter`, every
  channel's copy `SetVariantPartsParameters`. Each is one step of the General
  history. A refusal keeps the card open with its reason; Esc and a click
  outside cancel. After an Apply, Messages names the part the variant now
  uses by its part number ("R1 uses ERJ-2RKF1002X in Variant 1."); a row
  without one by its value and the row's internal number ("R1 uses 10k (row
  RES-0402-10K) in Variant 1."), else by its value alone, else as "the alternate part" (#3139).
- **Canvas marks.** In the active variant a part with an alternate draws a
  small `alt` tag by its designator, and a part with a value of its own a
  `Δ` by its value; the value itself draws in the chrome accent (the theme's
  accent text, #3140) in place of the sheet's, on the CPU replay and the GPU
  path from the one content scene. Hovering a mark names the variant, what it sets and the Base
  value. The marks are a layer of widgets over the canvas, placed through
  the live camera; Base marks nothing.

- **Toast with Undo (#3051).** Apply, OK and Reset to base that change the
  project also show the Messages line in a toast on the shared toast surface
  (`docs/TOASTS.md`), with Undo. Undo takes back that one step of the General
  history while it is still the newest; after a later edit it is greyed, and
  an undo of the step by other means closes the toast. It names no key:
  Ctrl+Z on a sheet steps the sheet.

Not built: the stock and lifecycle of a manufacturer alternate (the library
keeps them per row).

The active variant on screen (#3152, mockup row 59 a): the status bar of a
project's sheet or board reads "Variant: <name>" after the variants glyph
(#3373); its popover opens above the segment, the card's left edge at the
segment's (#3374), picks the active variant (the Variant Manager's Active
variant select), and opens Compare variants… and the Variant Manager. Each
variant in it shows its
fitted parts out of all ("42/48") while the Variant Manager's parts read
holds, and no count otherwise. While a variant other than Base
is active the canvas carries a tag with its name in the top-left corner, and
Print Preview and the PDF print the same tag (`docs/PDF_EXPORT.md`, "Variant
tag"). The board draws a footprint the active variant leaves out faint under
a cross (`docs/RENDERING_RULES.md`, "pcb-not-fitted"). Code:
`crates/signex-app/src/status_bar/variant/` (the card's anchor in
`anchor.rs`),
`crates/signex-app/src/app/view/variant_tag.rs`,
`crates/signex-app/src/app/runtime/board_not_fitted.rs`.

Fitted and Not fitted (#3137, mockup rows 208 and 209) set the selected
part's fit in the active variant on a sheet that is not repeated: the
section command `SetVariantPartFit`, the Variant Manager's fit cell's, one
step of the General history (`variant_part_edit/fit.rs`). The rows only set
one part. The catalog command `toggle_part_fit` (`Shift+N` in Signex
Standard on a sheet; Classic keeps `Shift+N` for Previous Grid and binds no
fit key) toggles every selected part with `SetVariantPartsFit`, one step:
fitted or mixed, all leave the variant; all not fitted, all come back
(Caner, 2026-11-30). The Not fitted row shows the key the active profile
binds; Fitted has none. In Base or without one part selected the rows are
greyed with the reason; there, off a project or with no part selected, the
key changes nothing and says why in Messages. On a repeated sheet the key
toggles, for each selected part, what the first Not fitted row of the
flyout sets (`docs/MULTI_CHANNEL.md`, "Per-channel variant state"). On a
board the key toggles the parts of the selected footprints by the same rule,
one step (#3371): each footprint names its part by its link to the sheet,
else by its designator, so a repeated sheet's copy toggles that channel's
part; its fit now is the one the board draws (`variant_part_edit/board_fit.rs`).

## Commands

`project_settings document=<project or any of its documents>` answers every
section as one object: `sheets` (`page`, `name`, `file`, in page order),
`variants` (`defined`, `active`, `default`; `Base` when none is), `libraries` (`name`,
`path` as stored, `kind` `project_local` / `shared` / `global`, `state`
`mounted` / `read_only` / `missing` / `not_mounted`), `annotation`
(`annotate_undo` `project` / `per_sheet` / null for the Preferences
default, `annotate_undo_effective`, `numbering` `continuous` /
`page_hundreds` / `page_thousands` (#1292) / `sheet_prefix` (#3458), `erc_rules` `project` /
`preferences` / `unreadable`) and `version_control` (`commit_on_save`, `repository`
`present` / `absent` / `unknown`, `pending_commits`) and the requirements:
`requirements` (each entry as stored), `unreadable` (`index`, `reason` of
each entry this build cannot read) and `list_unreadable`, and the fonts:
`fonts` (the list as stored) and `fonts_unreadable`. A run attached to the
app is told only the `libraries` whose path is inside its folders (#4054,
[CLI.md](CLI.md)).

Each edit runs the tab's own commit path and answers with its section plus
`changed` (false when nothing changed, as for a move at the end of the
list):

| Command | Operands |
|---|---|
| `project_move_sheet` | `sheet` (file as listed), `direction` `up` / `down` |
| `project_add_variant` | `name` |
| `project_rename_variant` | `name`, `value` (the new name) |
| `project_remove_variant` | `name` |
| `project_set_active_variant` | `name`, optional; none or `Base` is Base |
| `project_set_default_variant` | `name`, optional; none or `Base` is Base (Set as default, #2949) |
| `project_move_library` | `library` (path as stored), `direction` |
| `project_set_annotate_undo` | `value` `project` / `per_sheet`, optional; none follows Preferences |
| `project_set_annotate_numbering` | `value` `continuous` / `page_hundreds` / `page_thousands` / `sheet_prefix`, optional; none is continuous (#1292, #3458). The per-sheet prefixes are set in the Annotate dialog only (no command yet) |
| `project_set_version_control` | `on`; on is refused without a repository |
| `project_set_board_coordinate_limit` | `coordinate_limit` in mm, optional, at most 5000; none clears it, so the default 1000 mm is in use (#4227). No row of the tab sets it yet. Its answer lists the open boards with items past it (`docs/PCB_TOOLS.md`, "Board coordinate limit") |
| `project_add_requirement` | `kind`, `id` optional (the kind's name, made unique) |
| `project_set_requirement` | `requirement` (its id), `field` (as the file names it), `value` as typed, never blank, so the command does not clear a field: an optional field is cleared by emptying its box in the tab, and a waiver, which has no box yet, by editing the file. `field=waiver` sets the waiver's reason on any kind (#3066) |
| `project_remove_requirement` | `requirement` |
| `project_enable_requirement` | `requirement`, `on` |
| `project_add_font` | `path` (the font file); answered once it is copied |
| `project_remove_font` | `family` (compared without case) |
| `project_set_font_license` | `family`, `value` as typed; empty clears it |

A font edit answers with the fonts (as `project_settings` does) plus
`changed`; `project_add_font` adds `added` (`file`, `path`, `faces`,
`embedding`, `license_hint`, `copied`). It writes a file, so a CLI run
needs `--save`, and it takes a path, so it is not on the agent channel.

A requirement edit answers with the requirements (as `project_settings`
does) plus `changed`; an id that names no entry, or more than one, is
refused. On a project file an extension's lease hook holds
([EXTENSION_API.md](EXTENSION_API.md), "Document lease hook") a requirement
edit, like `project_set_rail`, is refused with the reason, also when it would
change nothing; `changed` false only says there was nothing to change.
`project_run_requirements` runs the tab's Run checks and answers at
once; the results land in the tab. `check_requirements` is the query that
answers with the report.

The Variant Manager's top bar actions are queries (#2949); both need an
open sheet of the project and change nothing.
`compare_variants document=<…> from=<variant>? to=<variant>?` (`from`
defaults to Base, `to` to the active variant, the first one while Base is
active) answers `project`, `from`, `to` (names as defined; `Base`),
`from_fitted`, `to_fitted` and `parts`: each part the two differ on, in
designator order, with `designator`, `from` and `to` (`fitted`,
`parameters` by name: `Value`, `Footprint`, fields) and `changes`
(`{"kind": "fit"}` or `{"kind": "parameter", "parameter": <name>}`).
`start_page` and `root_declared` say which sheet the project was read from
and whether it is the declared root; without one it is the first page.
`variant_bom document=<…> name=<variant>?` (none is the active variant,
`Base` is Base) answers `project`, `variant`, `parts` (the fitted count)
and `lines` (`designators`, `quantity`, `name`, `value`, `footprint`), with
`start_page` and `root_declared` as above. In a project that declares its
root sheet these are the lines Open in BOM Studio opens on. A project with no
variant besides Base, an unknown name or no open sheet is refused with the
reason. Both queries are also refused over a sheet of the project that was
not read
([Queries that need every sheet](CLI.md#every-sheet)).

The Variant Manager's part edits and Duplicate are commands too (#3038).
A part is named by `designator` as the Variant Manager lists it (`CH2_R5`
for a channel's copy of R5); the project's parts are read from its sheets
as the tab reads them, so the setting lands on the placed part the matrix
links. Each runs the same section command as the tab's click, one step of
the General history, and answers with the Variants section, `changed` and
`parts` (each part set: `designator`, `fitted` as the variant now sets it,
null for as on the sheets, and its `parameters`):

| Command | Operands |
|---|---|
| `project_set_variant_fit` | `variant`, `designator`, `fitted` optional (none is as on the sheets), `scope` `part` (default) or `channels` (every channel's copy of a part on a repeated sheet) |
| `project_set_variant_alternate` | `variant`, `designator`, `mpn`, `value`, `footprint`, each optional; one left out is the part's own again, none is the part itself again; a value or footprint needs `mpn`; `scope` as for the fit |
| `project_set_variant_override` | `variant`, `designator`, `field` (`Value`, `Footprint` or a field name), `value` optional; none is the Base value again; `scope` as for the fit |
| `project_duplicate_variant` | `name` (the variant to copy, or `Base`), `value` optional (the copy's name; none is the first free "<name> copy") |

Picking the fit the sheets already give a part that sets none records
nothing (`changed` false), as the Fitting switch does. An alternate part is
its part number (the `MPN` field), value and footprint set together as one
step. On the canvas, In variant ▸ Alternate… and Edit value for this
variant… make the same edits through the same section commands; see
"Alternate part and variant value on the canvas" below.
`project_duplicate_variant` answers `name`, the copy's name. Set as default
is `project_set_default_variant`. A part the read does not list, a `scope`
of `channels` on a part that is not on a repeated sheet, Base and an
unknown variant are refused with the reason.

The commands read a sheet that is not open through the bound project folder,
as the queries do ([Queries that need every sheet](CLI.md#every-sheet)): an
edit waits while the folder is being bound or moved, a branch switch over it
runs or an open document is read again, at most 30 seconds, and then runs in
one step. When every sheet is open, and for a copy of Base, nothing is read.
In a project whose folder is not bound, a part on an open sheet is still set;
a part that is on no open sheet, `scope` `channels` and a copy of another
variant are refused, and the refusal names the sheet and says that the folder
is not bound. A sheet larger than 64 MiB counts as not read, and so do one
whose symbol bodies did not load and one outside the project folder; the
refusal gives the reason, for a large one its size and the limit.
The reason is one of the words in [Why a file was not
read](CLI.md#unread-reasons), in brackets after the file. What the system or
the reader itself said about the file is not in the refusal. It is a warning
in Messages and in the log.

A part that is not found while a sheet was not read is refused with the name
of each such sheet and why, because it may be on one of them. "The project has
no part" is said only when every sheet was read.

A part on an open sheet can also be refused while a closed sheet is still to
be read: when the folder is still being bound after 30 seconds, when it is no
longer there or was replaced, and when the read itself fails. Open the other
sheets, and nothing has to be read.

All four commands are refused behind a branch switch: while an open sheet was
not read again after it, and while the project was kept open as it was before.
Close the sheet or reload it from disk, or close the project and open it
again.

The window refuses the same edits for the same reasons: the fit, a value, its
reset, Duplicate and every channel in the Variant Manager, which says why
under the variant list, and the edits on the canvas (above). It does not wait
as a command does: while a switch runs or a document is read again it says to
try again in a moment. `Shift+N` on a board is also refused while an open
board of the project was not read again after the switch.

The fit, a value, its reset and every channel name their part by the link of
the row shown. An ordinary change of the sheets therefore refuses none of
them, and the parts are read again after the edit. After a branch switch that
changed files, one click is refused when nothing has read the parts since; it
starts that read. Without any parts list they are refused too.

A refused value is kept, its cell stays selected, and a line under the
refusal names it. It is stored once the sheets as they are have been read.
Esc drops it and writes nothing; while its box has the cursor, the first Esc
only leaves the box. A value is stored only on the part it was typed for:
when the parts read since show another part or none under its designator, it
is refused and kept.

The Variant Manager still reads the sheets itself. The other edits of the
project settings are not refused behind a switch. A project kept open as it
was before the switch is not saved until it is closed and opened again.

A project sheet the parts read cannot take (#4221: damaged, missing, saved
by a newer version, or placed from outside its folder) leaves its parts,
and the sheets placed only under it, out of the read. The Variant Manager
names each such sheet with why under the variant list. While any is,
Duplicate of a variant and `scope` `channels` (the fit, an alternate or a
value for every channel's copy) are refused, in the window and as
commands, naming the sheets: the copy would take Base's fit for the
unread parts, and the unread channels' copies would differ. Nothing is
changed and no undo step is added. A refusal in the window starts a new
parts read, so once the sheet is repaired on disk the next try is allowed
without closing the tab. A copy of Base takes no sheet fit and
is still made; an edit of one part the read lists stays allowed. The
Alternate part picker opened from the Variant Manager then sets only the
copy shown and offers no every-channel scope. The canvas takes a part's
channel copies from the last compile, which drops such sheets too: while
it could not read one, the In variant "All channels" rows are greyed with
the reason, the fit key on Editor changes nothing and says why in
Messages, and the Alternate part picker and Edit value popover offer no
every-channel scope on a channel tab and do not open on Editor. "This
channel only" still sets the shown copy.

A refused edit changes nothing and says why. The edits are on the agent
channel and refused inside `apply_edits`: they write the project file, which
no sheet's undo step covers. From the palette or a key, without operands,
they point to the Project tab.

## Variants panel (#3153)

View ▸ Panels ▸ Variants is the slim dock panel of mockup row 59, beside
the Variant Manager tab rather than in its place. It is offered whenever a
project is open, with no schematic needed, and follows the project in view
(the active document's project, else the active project, as Compiled Design
does). At the top a card holds the Active select and, for a project
with variants, the active variant's fitted parts, its cost per board and its
changes against Base. Below it the variant list shows Base and each
definition (Base with its fitted count, a variant with its changes, the
default and active pills); a click on a row, like the select, makes that
variant active through the Variant Manager's own switch. The active
variant's changes follow, one row per part (Not fitted, Fitted, the
alternate part number, or the value as `from → to`); a click opens the
part's sheet through its placement and selects it; a copy on a repeated
sheet opens on its own channel's tab, or the first channel's when the sheet
no longer has that channel. Open Variant Manager
closes the panel's foot. A project with Base only shows the Only Base card
with New variant… and Open Variant Manager; no project in view shows the
no-project card.

The counts and changes come from the Variant Manager's parts read: while
the panel is open it starts that read when the last one no longer holds,
and shows the variants without counts until it lands. The cost line prices
the fitted parts from the BOM's price book at the board quantity (each part
number bought for the whole build at that quantity's break, the sum divided
over the boards); parts in more than one currency read "mixed" and are not
added up, no cached price reads "no price", and parts with no price are
counted after the sum. Code: `panels/variants/` (the view and its facts)
and `app/handlers/dock/variants_panel.rs` (the feed and the messages).
