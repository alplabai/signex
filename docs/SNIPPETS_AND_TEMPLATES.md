# Snippets and templates

Design reuse on the schematic (#1283). Code: `signex_types::reuse` (where
each entry is kept, its name rules, what a template gives),
`signex_engine::placement_sources` (the sheet a selection is saved as) and
`signex-app/src/app/design_reuse/` (folders, file work off the update
thread, the commands). Board reuse blocks are a separate store
(`app/board_reuse/`, #2410).

## What each one is

- A **snippet** is a `.snxsch` holding a circuit fragment: parts, wires,
  buses, labels, junctions, no-connects, text and drawings, with the bodies
  its parts use. It is placed again the way a design block is: designators
  are numbered as a paste numbers them, and the placement is one undo step.
  Sheet symbols are not saved into a snippet.
- A **sheet template** is a `.snxsch` a new sheet starts from (#3456): its
  frame (paper size and font, border and title block, page settings, title
  block values, sheet parameters, its drawings and text with new ids) and
  its circuit (parts, wires, junctions, labels, no-connects, buses, bus
  entries, rule directives and the bodies its parts use). Every copied
  object and pin takes a new id and the parts drop their per-placement
  designators, so a sheet never shares an id with its template or with
  another sheet made from it. Each numbered part takes the next free
  number of its prefix in the project (open sheets with their unsaved
  edits, the rest from disk; the designators of every placement of a child
  sheet placed more than once count too); the units of one part keep one
  number, and `R?` and power ports keep theirs. Sheet symbols, harnesses
  and unions stay behind.
- A **project template** is a project folder holding one `.snxprj`. A new
  project takes the settings it sets (parameters, net classes, designator
  standard, schematic defaults, channel naming, harness and differential
  pair classes, sheet, board and profile defaults) and its files (#3456):
  its first sheet becomes the template's root sheet (else its first listed
  sheet) whole, the other listed sheets are copied under their names, each
  with a new sheet id (the objects on it keep theirs, as the root sheet's
  do), and listed, and the board is copied as `<project>.snxpcb`. A
  listed file that is missing or outside the template folder refuses the
  template. So does a project named after one of the template's other
  sheets, in any case (`feedback` for a `feedback.snxsch`): its own first
  sheet takes that name, so New Project says which sheet clashes and asks
  for another name, and nothing is left on disk (#3519).

## Where they are kept

Each entry is kept in one of two scopes:

| Scope | Folder |
|---|---|
| `project` | the folder of the project the sheet belongs to (the project in view when no sheet is named) |
| `library` | `library/` under the user's config folder, shared by every project |

Under either folder:

| Kind | Path |
|---|---|
| Snippet | `snippets/<name>.snxsch` |
| Sheet template | `templates/sheets/<name>.snxsch` |
| Project template | `templates/projects/<name>/` (library only) |

A name is trimmed and at most `MAX_NAME_CHARS` characters of letters,
digits, spaces, `-`, `_` and `.` inside; a name the operating system keeps
for itself is refused. No new file format: snippets and sheet templates are
ordinary sheets, a project template an ordinary project.

The extension is matched in any case: `snippets/ldo.SNXSCH` is listed as
`ldo`, and placing `ldo` by name reads that file (#3756).

## Writing and reading

- A snippet is written off the update thread. A name already taken is
  refused unless `overwrite=true`, which replaces the file atomically; a new
  file is created without clobbering one that appeared meanwhile.
- A sheet template is read when the new sheet is written. A template that
  cannot be read refuses the sheet: no file is written and the project does
  not list it.
- A project template is read before anything of the new project is made. A
  template that cannot be read refuses the project and nothing is made.

## Commands

All four are catalog rows reachable from the CLI (`docs/CLI.md`,
"Snippets and templates"):

- `save_snippet name=.. [scope=..] [ids=..] [document=..] [overwrite=..]`
- `place_snippet name=.. [scope=..] at=x,y [document=..]`
- `list_snippets`
- `list_templates [kind=sheet|project]`

`new_schematic_sheet` takes `template=.. [scope=..]` and
`new_project_with_profile` takes `template=..` (a library project template).

In a window, Save as Snippet saves the selection on the sheet in view to the
project, named after the designators of its parts (`snippet` when it holds
none); Place Snippet (`place_snippet`) opens a file dialog on the project's snippets
folder (else the library's) and puts the picked snippet on the cursor.

## The Snippets panel

View ▸ Panels ▸ Snippets (#3141, mockup row 212; code:
`signex-app/src/app/snippets_panel/` and `panels/snippets/`):

- It lists what `list_snippets` lists, from the same folders: the project
  in view's, then the user library's, one group per scope with its count.
  A group heading folds the group. A file that cannot be read is still
  listed, with why on its card. The title bar's Collapse all button folds
  every group (disabled once all are folded). The foot reads the snippet
  count on the left and the sources on the right ("project + 1 library",
  "project" or "1 library", by the scopes that list a snippet).
- The folders are read off the update thread when the panel is shown,
  when the project in view changes, and after a snippet is saved. Each file
  is read once per listing for its card: the part count (power ports left
  out), the wire count, the net label count (power labels left out) and the
  line art of its symbols and wires, the same lowering the Start screen's
  sheet tile uses (`project_thumbnail::snapshot::sheet`), drawn on the paper
  in the canvas inks of the theme.
- The search keeps the snippets whose name holds the text, in every group.
- A card pressed and dragged onto a schematic sheet in the main window puts
  the snippet on the cursor as soon as the pointer reaches the sheet; the
  release places it there as one undo step, numbered as a paste is (what
  `place_snippet` does). Released off the sheet, or Esc, places nothing. A
  release before the file was read places it when the read lands.
- A double click on a card puts the snippet on the cursor; the next click on
  the sheet places it, as Place Snippet's dialog pick does.
- With no snippet at all the panel shows the dashed empty card and the
  search field drawn disabled.

## The Reuse Block tool

Active Bar ▸ Sheet Symbol ▾ ▸ Reuse Block… and Place ▸ Ports & Connectors ▸
Reuse Block... (`place_reuse_block`, #3512, mockup row 229; code:
`app/snippets_panel/reuse_block.rs`, `panels/snippets/reuse_block.rs`,
`view/overlays/reuse_block.rs`). A reuse block is a snippet (Caner,
2026-12-03): there is one storage, the snippets folders, and no block
format or block library.

- Arming the tool on a schematic sheet in the main window opens a picker
  under the Sheet Symbol button: the Snippets panel's listing (the same
  folders, read the same way, with the same cards), its own search, one
  captioned group per scope, the note "Same list as the Snippets panel",
  Cancel and Place. A click picks a card; Place, or a double click on a
  card, closes the picker and reads the snippet onto the cursor, as a
  Snippets card's double click does (`read_snippet_for_cursor`). With no
  snippet at all it shows the dashed empty card, Close and a greyed Place.
- The block on the cursor is a paste session: it follows the pointer on the
  grid (the anchor snaps as a copy's does), Space turns it, X and Y mirror
  it, and a click places it as one undo step through the engine's
  `DocumentPatch`, then the tool ends. Esc closes the picker; with the block
  on the cursor it drops the block. A click outside the picker closes it, as
  does a switch to another sheet.
- Designators: always Keep unless taken, whatever the Designators on paste
  preference says (Caner, 2026-12-04): a designator already in use takes
  the next free number of its prefix, `R?` stays `R?`, so placing a block
  again never repeats a designator. The rule rides on the block's placement
  session (`PlacementSession::designators`); a plain paste, and a Snippets
  card, keep following the preference, also a plain paste armed while a
  block read that then went stale was running. The ghost shows the numbers
  the click will give.
- "In use" means on any sheet of the project, open or not (#3552): the
  block's read off the UI thread also reads the designators of every
  project sheet, as a paste's numbering read does (`PasteSeed`), before
  the block lands on the cursor. A Snippets card and Place Design Block
  read them too whenever the paste preference counts them (Keep unless
  taken, Next free). A sheet that cannot be read is named in Messages and
  its designators are not counted. The read is of one state of the project
  (#4445, `handlers/paste/settled.rs`): it waits, at most 30 seconds, while a
  branch switch or a reload of an open sheet runs. When the project changed
  after the read, the click places nothing, says so in Messages and reads the
  designators again.
- Nets: every label keeps its text, so the block's nets join the sheet's
  nets of the same name. A local net label joins same-named nets on this
  sheet; a global label and a power port (by its value) join their net
  across the project; a hierarchical label connects to the sheet symbol pin
  of its name on the parent sheet. Nothing is renamed: when the block's
  `SDA` should stay apart from the sheet's `SDA`, rename its label after
  placing.
- Not a reuse block: a sheet's sheet symbols are not placed (a snippet holds
  none). The Reuse Block tool in an undocked window says in Messages that it
  opens in the main window.

## Template pickers

Mockup row 216 (#3150, #3456). New Project has **Start from: Profile |
Template**. Template swaps the profile cards and Customize for template
cards: Built-in (Blank project) and Library templates. Create passes the
picked folder as the `template` of the plan, as `new_project_with_profile
template=..` does; Blank project, or Profile, passes none.

Add New to Project ▸ **Schematic from template...** opens the New
Schematic dialog with sheet cards instead of the profile cards and fields:
Built-in (Blank sheet), This project and Library templates. Create
("Create schematic", no file dialog) makes the sheet off the update thread
under the first free `Sheet<n>` name and opens it unsaved, listed in the
project, which is then unsaved too, as New PCB opens its board. The plain
New Schematic still asks where to save.

- **Library templates** are those of the user's library folder and of each
  open library's folder (`templates/projects/`, `templates/sheets/` under
  the folder that holds the `.snxlib`). A card from an open library names
  it ("· from sensor-node-r3").
- **Cards** show a thumbnail of the sheet the template starts at (its wires
  and parts, as a snippet card draws them) and what it brings: sheets and
  board for a project template, parts for a sheet template.
- **Search templates** keeps the cards whose name holds the text, the blank
  card included, in every group.
- **Preview** draws the picked card's thumbnail larger (an empty frame for
  the blank card), then lists the files a project template brings and its
  paper; a sheet template's says its designators continue from the next
  free number.
- **Save current as template…**, the save glyph before it, at the left of
  both footers: New Project's
  copies the project in view, as saved on disk (its `.snxprj`, listed
  sheets and board), into `templates/projects/<project name>/` of the
  user's library; the sheet picker's writes the sheet in view of that
  project, unsaved edits included, as `templates/sheets/<sheet name>.snxsch`
  of the project. A name already taken is refused; nothing is replaced. The
  picker is read again after it. Both footers show New Project's "Enter to
  create · Esc to cancel" hint beside the button, as the plain sheet and
  board setup dialogs do (#3573).

The folders are read off the update thread when a picker first shows
(`app/design_reuse/picker.rs`, `template_read.rs`); until then the
non-built-in groups say they are reading, and an empty group says it holds
none. A pick the next listing no longer holds falls back to the blank card.
Nothing of the new project or sheet is written until Create (New Project) or
Save (the sheet).

## Not drawn yet

- Reuse Block tool: mockup row 229's hint bar under the block on the
  cursor ("Click to place · Space rotates · Esc cancels" and the "R12, R13 ·
  renumbered from R1, R2" pill) is not built; the sheet has no placement
  hint bar yet, and the ghost shows the new designators. The picker's cards
  have no hover fill.
- Snippets panel: the card context menu (Rename, Delete, Show in folder) is
  not built (mockup row 212 draws none); a drag started in a panel of an
  undocked window places nothing.
- Template pickers: the circuit built-ins of mockup row 216 (Buck converter,
  MCU breakout, USB-C sink; Power entry, MCU core) do not ship; Built-in
  holds the blank card only (`docs/DECISIONS.md`, 2026-12-03, to confirm).
- Template pickers: a sheet card's caption gives its parts but not the sheet
  it was saved from (the mockup's "from power.snxsch · 7 parts": a template
  does not record its source), and the project preview's setup line gives
  the paper only (the mockup's "Standard tier · 4 layers · A4 landscape").
  Save current as template… does not let the user pick a library.
