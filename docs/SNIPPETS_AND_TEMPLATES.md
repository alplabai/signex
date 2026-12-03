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
- A **sheet template** is a `.snxsch` whose frame a new sheet starts from:
  paper size and font, border and title block, page settings, title block
  values, sheet parameters, and its drawings and text (with new ids). Parts,
  wires and labels in the template stay behind; a circuit is a snippet.
- A **project template** is a project folder holding one `.snxprj`. A new
  project takes the settings it sets (parameters, net classes, designator
  standard, schematic defaults, channel naming, harness and differential
  pair classes, sheet, board and profile defaults); its first sheet takes
  the frame of the template's root sheet (else its first listed sheet).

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

## Template pickers

Mockup row 216 (#3150). New Project has **Start from: Profile | Template**.
Template swaps the profile cards and Customize for template cards: Built-in
(Blank project) and Library templates (the project templates of the user's
library). Create passes the picked folder as the `template` of the plan,
as `new_project_with_profile template=..` does; Blank project, or Profile,
passes none.

Add New to Project ▸ **Schematic from template...** opens the New
Schematic dialog with sheet cards instead of the profile cards and fields:
Built-in (Blank sheet), This project and Library templates. The picked file
becomes the `SheetChoice` template, read when the sheet is written.

The folders are read off the update thread when a picker first shows
(`app/design_reuse/picker.rs`); until then the non-built-in groups say they
are reading, and an empty group says it holds none. A pick the next listing
no longer holds falls back to the blank card. Nothing is written until
Create.

## Not drawn yet

- Snippets panel: the card context menu (Rename, Delete, Show in folder) is
  not built (mockup row 212 draws none); a drag started in a panel of an
  undocked window places nothing.
- Template pickers: the search field, the thumbnails and Save current as
  template... of mockup row 216 are not built yet.
