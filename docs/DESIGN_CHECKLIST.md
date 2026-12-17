# Design checklist

The design checklist (#1291, mockup row 206) holds the review items a project
closes before a release, grouped by stage: Schematic, Layout and Fabrication.
Each item is Open, Done, or Waived with a reason, has an owner, notes and a
history, and may link to a check whose result it shows or to a design object.
It is a page tab of its project, `<project> — Design Checklist` (see
[PROJECT_TAB.md](PROJECT_TAB.md), "Page tabs"), opened from Project ▸ Design
Checklist or from the project's row in the Projects panel (right-click ▸
Design Checklist).

## The tab

- **Empty.** The tab offers three templates: Release review (12 items),
  Prototype build (6 items) and Blank (no items), each with its item count per
  stage, then the user's own templates under "Your templates". Start from
  template adds the picked template's items. Each built-in item's title is
  written in the current language when the checklist starts and is then plain
  text of the item. Import from another project… picks a `.snxprj` and starts
  from its checklist's items (see "Import"). Nothing is written until the
  project is saved.
- **Started.** The bar shows the checklist's template, the item counts, the
  filter chips with how many items each shows (All, Open, Done, Waived, Mine),
  a filter box over titles, owners and links, Run checks, Add item and More
  (Save as template…, Export CSV…, Reset from template). Under it, one card per
  stage and the release total show closed of all and a bar: done is solid,
  waived is light, so a waived item counts as closed and stays visible. The
  items follow, grouped by stage, with their state, title, owner, link and the
  day of their last edit. A design object's link words cross-probe when
  clicked.
- **Mine.** The items whose owner is the user. The user is the git identity
  (`user.name`), read once off the UI thread when the tab opens, as a waiver's
  author is; case and surrounding spaces are ignored. Until it is known, or
  when git has none, Mine shows nothing.
- **Item pane.** A click on a row opens the item at the right: its title,
  Open, Done and Waived…, the owner, the stage, the link card, the notes, the
  history and Remove. A text box commits on Enter. Waived… asks for the reason
  and does not save without one; Open and Done drop the reason.
- **A narrow window.** The Item column keeps at least 144 px (12 ems), so a
  title takes two lines at most. Short of that, Owner leaves the table first
  (the item pane shows it), then Updated, then Linked to narrows to 96 px and
  wraps its words, pill and Mark done; State and Linked to always stay. The
  bar's buttons wrap onto more lines under the name and the counts instead of
  narrowing. The four stage cards share a line while each gets 168 px;
  narrower, they go two by two (one per line when even two do not fit), never
  three and one.
- **Unreadable.** A checklist written by a newer version that this one cannot
  read is kept as written. The tab says so and edits nothing.

Every edit is one step of the project's undo history (the one the Project tab
uses) and marks the `.snxprj` unsaved. Undo and redo show the stored values
again.

## Linked checks

An item may link to:

| Link | Text form | Passes when | Open |
|---|---|---|---|
| ERC | `erc` | the project's ERC run has no error finding | the ERC panel |
| DRC | `drc` | the DRC run of the project's board has no error finding | the DRC panel |
| Title block | `title_block` | the project parameters `title`, `document_number`, `rev` and `date` are set | the Project tab's Parameters |
| Requirement | `requirement:<id>` | the project's requirement with that id passes (`check_requirements`) | the Project tab's Requirements |
| Design object | `object:<what>` | nothing is checked | the sheet that holds it, with it selected |

Warning findings do not fail the ERC or DRC link; a run that did not cover
the whole design leaves a link incomplete (below). The title block is read at
once.
The other checks run when Run checks is pressed, off the UI thread, as the
requirement checks run (see [CLI.md](CLI.md), "Requirement checks"): the
requirements the items link to, and the checklist's own ERC and DRC checks
(`req::checklist::erc`, `req::checklist::drc` in the report). Before a run they
read "not run". The link card's Run check runs only that item's check and
keeps what the last run said of the others.

A linked check that passes on an open item shows **Check passes · Mark done**.
The item does not close by itself: the owner presses Mark done.

### When the run did not cover the whole design

A run can find nothing and still not have checked everything: a sheet it
could not read, a DRC rule it did not apply. The report lists that in its
`warnings` (see [CLI.md](CLI.md), "Checks on demand"). A run's other warnings
are cautions: they are about the rules it used (a clearance below the fab
floor), not a part it skipped (#3937).

- A finding fails the link first. Then a warning that says a part was
  skipped makes the link **incomplete**: it does not pass and offers no Mark
  done. The row and the link card say "incomplete", and the line under the
  title says "The check did not cover the whole design:" and the first such
  warning, as written. That line stays on one line and is cut at the Item
  column's edge. The link card in the item pane shows the warnings whole and
  wrapped under its pill: the first three, then "and N more" for the rest.
- Cautions alone leave the link passing, with Mark done. The line under the
  title says how many there are ("2 warnings"); on a waived item it is under
  the waived reason. The count shows, and the answer's `warnings` is given,
  only for a link that passes or is incomplete; a link that fails, has not
  run or runs nothing has none.
- Which warnings are a link's. The report names the ERC and DRC runs'
  warnings (`ERC: …`, `DRC: …`). Beside `warnings`, out of the JSON, it marks
  the requirement checks' own notes with the requirement each is about (a
  turned-off requirement, a waiver with no reason), what the BOM could not
  prepare, and what each requirement it checked reads (ERC, DRC, the BOM).
  - The ERC link reads only ERC's warnings and the DRC link only DRC's, never
    the requirements' notes.
  - A requirement link reads its own notes and those about no one
    requirement, and the warnings and cautions of what its kind uses: the
    runs and the BOM, as `signex_req::Needs::of_kind` decides for the run
    itself (one place for both). A requirement the report says nothing of
    reads every warning and caution.
  - A warning or caution of no known source counts for every link, ERC and
    DRC included, so a gap nobody can place never passes silently.
  - Every note still makes the whole report incomplete.
- What each kind uses, and why:

  | Kind | Uses | Why |
  |---|---|---|
  | `erc_clean` | ERC | it reads the ERC run |
  | `drc_clean` | DRC | it reads the DRC run (and the board, whose read failing is a finding, not a warning) |
  | `board_size`, `layer_count` | nothing | they read the board's outline and stack, read apart from DRC; no ERC or DRC warning changes them |
  | `net_class` | nothing | it reads the board's nets and the project's net classes itself, not the classes as DRC rules resolve them |
  | `parts_state`, `rail_budget` | the BOM | they read the parts the BOM buys (and the project's rails); the BOM reads the sheets itself and says its own gaps |
  | `bom_cost` | the BOM | it reads the grouped BOM and the cached prices |

- What is left of the limit: a warning of no known source and a note about
  no one requirement ("The project lists no requirements") count for every
  requirement link, and an unread sheet counts for every requirement that
  runs ERC. A `net_class` link does not show DRC's cautions, even one that
  lowers the clearance of the class it checks ("rule 'tight' lowers net
  class 'Hv' clearance 0.6 → 0.2 mm"): the requirement checks the class as
  the project sets it, and the caution stays on the DRC link, in Run DRC
  and in Validate.
- A one-item Run check replaces the warnings and cautions of every run it
  made (ERC for the ERC link or an `erc_clean` requirement, DRC for the DRC
  link or a `drc_clean` requirement, the BOM when it built it) and the notes
  of the requirements it checked, and keeps the others. A warning of no
  known source and a note about no one requirement stay until the next full
  Run checks.
- An item already done stays done. Only the pill and the line under the
  title change.

### Design objects

A design object's `<what>` is `part:<designator>`, `pin:<designator>.<pin>`,
`net:<name>`, `sheet:<file>` or `board`; any other text is matched as a
designator (the whole text, then its first word), then as a net name. Open
looks for it in the project's open sheets: a part or a pin selects the part's
symbol, a net its first label, a sheet opens the sheet and `board` opens the
project's board. An object no open document holds is not found, and the tab
says so.

### The link picker

"Link a design object or check…" opens the picker under the link card: a
filter box over the checks, the project's requirements, the parts and nets of
its open sheets, its sheets and its board. A row click links the item. Typed
text that matches no row offers "Link to …", which links the text as written
(a link's own text form, else a design object). Remove link clears it.

## History

Each change to an item adds a line to its `history`: what was done
(`created`, `imported`, `title`, `stage`, `owner`, `link`, `notes`, `open`,
`done`, `waived`), the new value where there is one, who (`by`, the git
identity) and the day (`on`). An edit that changes nothing adds nothing. An
item keeps its 50 newest lines. An event a newer version wrote is kept and
shown by its name.

## Templates

Save as template… writes the checklist's items, each with its stage, title and
link (never its state, owner, notes or history), under a name to
`checklist-templates.json` in the user's config folder, off the UI thread and
atomically; a template of the same name is replaced. A file this version
cannot read is never written over: the save is refused and says why. The
empty tab lists the saved templates, and a checklist started from one names it
`user:<name>` as its `template`.

Reset from template puts the items of the template the checklist started from
back in place of every item, numbered from 1 again, as one undo step; keys a
newer version wrote on the checklist are kept. A checklist that started from
no template (its first item was added by hand, or it was imported from one
that had none) has nothing to reset from.

## Export CSV

More ▸ Export CSV… writes one row per item, in list order, under a header of
the file's own key names: `id,stage,state,title,owner,link,reason,notes,updated`.
The header is the same in every language. Lines end in CRLF; a cell holding a
comma, a quote or a line break is quoted. A cell that starts with `=`, `+`,
`-`, `@`, a tab or a carriage return gets a leading `'`, so a spreadsheet
shows it as text and never runs it as a formula (#3250). The write is
reported in Messages.

`project_export_checklist_csv` writes by the export rule every command export
follows: `path` must name a `.csv` file, never a Signex document (`.snx*`) or
a place inside a `.git` folder; a file already there is replaced only with
`overwrite=true`; a folder, a device or a pipe is never replaced. A relative
`path` is taken from the project folder. The command is answered once the
file is written, or refused with why it was not.

## Import

Import from another project… reads the picked `.snxprj` off the UI thread and
starts this checklist from its checklist's items: each comes in open, with its
stage, title and link only, and its history says where it came from. The
checklist keeps the other one's `template`. It is refused when this project
already has a checklist, the picked project has none, or it cannot be read.

## Stored in the project

The checklist is the top-level `design_checklist` key of the `.snxprj`. It is
written only once a checklist exists, so a project without one saves
byte-identical, and no format token changes: a version that predates the
checklist keeps the key as it is. Keys a newer version wrote, on the
checklist, on an item or on a history line, are kept through every edit.
Keys inside an item's `link` are kept while an edit leaves that link as it
is; setting or clearing the link drops them with the old link (#3250).

```json
"design_checklist": {
  "template": "release_review",
  "items": [
    {"id": "1", "stage": "schematic", "title": "ERC passes with no errors",
     "state": "done", "link": {"kind": "erc"}, "updated": "2026-11-26",
     "history": [
       {"event": "created", "value": "release_review", "by": "j.berg", "on": "2026-11-18"},
       {"event": "done", "by": "j.berg", "on": "2026-11-26"}
     ]},
    {"id": "4", "stage": "schematic", "title": "Fitted and not fitted parts reviewed",
     "state": "waived", "reason": "Single variant", "owner": "jb",
     "link": {"kind": "object", "target": "part:U5"}}
  ]
}
```

An item id is a number written as text, one above the highest in use.
`updated` is the day of the item's last change.

## Commands

| Command | Operands | Answer |
|---|---|---|
| `open_design_checklist` | none | opens the tab of the active document's project, or of the Projects panel row's project (window only) |
| `project_checklist` | `document`, `filter` (`all`, `open`, `done`, `waived`, `mine`), `owner` | the checklist (below) |
| `project_start_checklist` | `document`, `template` (`release_review`, `prototype_build`, `blank`, `user:<name>`) | the checklist, `changed` |
| `project_add_checklist_item` | `document`, `stage`, `text` (the title) | the checklist, `changed`, `item` (the new id) |
| `project_set_checklist_item` | `document`, `item`, `field` (`title`, `stage`, `owner`, `link`, `notes`), `value` | the checklist, `changed` |
| `project_set_checklist_state` | `document`, `item`, `state` (`open`, `done`, `waived`), `reason` (needed for `waived`) | the checklist, `changed` |
| `project_remove_checklist_item` | `document`, `item` | the checklist, `changed` |
| `project_run_checklist` | `document`, `item` | runs the linked checks (or `item`'s, keeping the other runs' results and warnings) in the tab; `project_checklist` reads the results, `incomplete` ones included |
| `project_reset_checklist` | `document` | the checklist, `changed` |
| `project_import_checklist` | `document`, `path` (the `.snxprj`) | the checklist, `changed` |
| `project_checklist_templates` | `document` | `builtin` and `saved`: each `template` key, `items` and `stages` counts; a saved one also `name` and `saved_from` |
| `project_save_checklist_template` | `document`, `name` | `name`, `template` (`user:<name>`), `templates` (the saved ones) |
| `project_export_checklist_csv` | `document`, `path`, `overwrite` | `path`, `rows`, once the file is written |
| `project_checklist_link_choices` | `document` | `choices`: each `group` (`check`, `requirement`, `part`, `net`, `sheet`, `board`) and `link` (the text `project_set_checklist_item` takes) |
| `project_open_checklist_link` | `document`, `item` | `item`, `link`, `opens` (`requirements`, `erc`, `drc`, `parameters`, `sheet`, `board`, `not_found`), and `document` and `object` for a sheet; a sheet or board not open yet is answered once its read has been handled, and refused when the open or its read fails or the document is not opened (#3250) |

`document` names the project or any of its documents. The edits take the same
path as the tab and refuse with the reason (an unknown item, a blank title, a
waive without a reason, an unreadable checklist, a second start, a reset with
no template, an unknown saved template). The template, import, library and
CSV commands answer once their file work has run; when the project closes
before that, they are answered then (a template the library took as saved,
the others refused). A failed import, template save or library read is said
in Messages as well as in the tab. `project_save_checklist_template` writes
the person's own template library, shared by all their projects, so it is
not on the agent channel (`docs/AGENT_SOCKET.md`). A headless run has a config
folder of its own, so templates saved in one run are not there in the next.
On the CLI, `project_save_checklist_template` needs the `save` capability and
`project_export_checklist_csv` the `export` one; the import's `path` is
confined to the project folder like any path operand.

`project_checklist` answers with `project`, `last_run` (when the last run
finished, or `null`), `user` (who Mine is: `owner`, else the git identity)
and `started`; for a started checklist also `template`, `counts`, `chips`
(`all`, `open`, `done`, `waived`, `mine`), `filter`, `shown` (the ids the
filter shows) and `stages` (`open`, `done`, `waived`, `total`, the stages by
name), and `items`: each item as stored, with `result` (`passes`, `fails`,
`incomplete`, `not_run`, `no_check`, or `null` without a link), `findings`
for a failing link, `gap` for an incomplete link (the first warning of a part
the run skipped, as written), `warnings` when the last run has cautions about
a link that passes or is incomplete (their count), `check_passes`, true when
the link passes and the item is still open (never for an incomplete link),
and `mine`. An unreadable checklist answers `unreadable: true`.
