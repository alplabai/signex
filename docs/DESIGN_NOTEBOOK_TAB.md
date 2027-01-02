# The Design Notebook tab

The project's Design Notebook as a document tab (#2795, mockup row 195):
the Typst source of `notebook/design.snxnbk` in a code editor beside its
compiled pages. The file format is in
[NOTEBOOK_ANNOTATIONS.md](NOTEBOOK_ANNOTATIONS.md) and
[FORMAT_VERSIONS.md](FORMAT_VERSIONS.md); the decisions are the 2026-11-25
Design Notebook rows of [DECISIONS.md](DECISIONS.md).

Code: `crates/signex-app/src/app/notebook_tab/` (state, tasks, view) over
`crates/signex-notebook` (file, outline, highlighting, insert text,
compile, page colours, templates).

## The tab

- One tab per project, titled `<project> — Design Notebook`, on the main
  window. It is not undocked and History does not restore it.
- The tab's state stays with the project while the project is loaded.
  Closing the tab keeps unsaved text: the tab shows it again when it
  reopens, and Save All and the close and quit prompts list and save it.
- With no notebook file the tab shows the empty state. Nothing is written
  to disk before Save.

## Layout

From the top: the toolbar, then the side panel, the editor and the
preview, then the status footer.

**Toolbar.** Source | Split | Preview. Insert reference, Calculation,
Measurement, Figure, Block (a dropdown under the button: Note, Issue,
Decision, Bug, Hazard, Warning (#3398), Python cell; a Python cell is written even before a runtime can
run it, and its page says it has not run). At the end: Annotations,
Export PDF… and Save. Annotations opens the Annotations panel, as View ▸
Panels ▸ Annotations does; it is shown on a read-only notebook too
(#3386). Export PDF… opens the PDF export dialog (`docs/NOTEBOOK_PDF.md`)
on the page in view; it is greyed until the notebook is saved, since the
export reads the file on disk. With no
notebook the view switch is greyed and the insert buttons are hidden. A
file a newer Signex wrote opens read-only: no insert buttons, Save greyed.

**Views.** The tab opens in Split. Source shows the editor alone, Preview
the pages alone. The view is kept per project while it is loaded.

**Narrow tabs.** The editor and the page each keep at least 26 em. When
the side panel (17 em), the editor, the page and the margin lane (22 em)
do not fit, the lane folds first: a Hide margin lane / Show margin lane
toggle at the end of the preview's header row, beside the page navigator,
with the lane over the right side of the page under that row while it is
shown, so it covers neither the navigator nor a failed compile's banner;
the page keeps a strip beside it (#3388). A new card or timeline shows it
again. The lane's and the side panel's scrollbars keep their own gutter,
so a scrollbar never draws over Close or the Outline's page column. When
the side panel and the two panes still do not fit, the side panel folds
to a strip of three
buttons (Outline, Pages, References); a button opens that panel over the
editor and Esc or the same button closes it. At 1440 x 900 with the
default docks the lane folds and the side panel stays. The editor's
header strip wraps "Recompiles as you type" in the room it has, and each
pane clips what it draws.

**Side panel.** Outline, Pages or References. The notebook has no object
properties: with the tab in front, the Properties dock says so and points
here (#3186, mockup row 60b).

- Outline: the sections, numbered as the report numbers them (`2.1`), then
  figures and tables (each numbered on its own), then the annotation blocks
  with their ids, then "Attachments · N": each `#attachment` figure by its
  number (counted with the figures, as it prints) and caption, or its file
  when it has no caption (#3469, mockup row 199). It is read from the
  source, so it is there while the notebook does not compile; chapters
  show where they are included. A row
  in the notebook file moves the cursor to its line. A reading written
  inside a Measurement block is a row of that block and is not listed.
  Each row shows, at its right, the page it prints on in the last good
  compile (from the page map), greyed while the newest compile failed.
  With an attachment listed, the panel ends in a foot on a rule, "Files
  in `notebook/attachments/`" (the folder in mono), under the scrolling
  list. It is plain text: the mockup draws no action on it, and the tab
  has no reveal-folder action to wire it to.
- Pages: a thumbnail of each page of the last good compile; a press shows
  that page in the preview.
- References: each part, pin and net the notebook names, once, grouped
  as the "Margin lane" section says.

**Editor.** The header between the `+++` lines is one folded line that
Signex owns: `+++ header (TOML) · 31 references · managed by Signex +++`.
The body follows, with line numbers in the file's own numbering, Typst
colours (headings, functions, references, strings, numbers, math, labels,
comments, raw text) and a band on the cursor's line. A line with an error
has a red dot in the gutter and a red wash; a warning is amber. The first
error's peek (its message, its hints and Go to error) is drawn under its
line and scrolls with the code, so it leaves the view when its line does;
under the editor the Problems strip lists every problem as `file
line:column message`. The peek's place comes from the line height, since
the text editor reports no positions; the picker takes the place of the
peek while it is open.

**Fold per section (#3213).** A heading whose section has a line under it
has a chevron after its line number. Pressed, the section folds: the lines
up to the next heading of the same or a higher level leave the editor, and
the heading's line ends in `12 lines folded`. A problem on a hidden line
marks the heading's line. Folding changes no text: the file is not marked
unsaved and nothing compiles. The fold state is per notebook while the
project is loaded; it survives a recompile and is not saved.

The text editor cannot hide lines, so while a section is folded it is
handed a second text, the body without the hidden lines, with a map from
each shown line to its body line (`signex_notebook::fold::FoldedText`).
Cursor moves, clicks and selections land on the shown text and are copied
to the body. Every edit, undo and redo lands on the body, which keeps the
one undo history, and the shown text is made again after it. Which folds
an edit keeps is one rule (`SectionFolds::edited`): a fold whose heading
or hidden lines the edit touched unfolds, one below the edit moves with
its lines, and one whose heading text or section end changed unfolds, so
no edit hides a line it did not hide before. Going to a hidden line (an
Outline, Problems or References row, Go to error, a Find match, a badge's
landing) unfolds its section. The risks this leaves: a copy or cut of a
selection across a folded heading copies the shown lines only (the cut
still deletes the hidden ones, and Undo brings them back), and the shown
text is made again on every edit while a section is folded.

**Find.** Ctrl+F opens a bar over the editor: the text to find, the match
count (`2 of 7`), previous and next, and close. Matching ignores case.
Every match is coloured through the editor's highlighter and the line of
the selected match gets the neutral `selected` band (#3245); F3 selects
the next match and Shift+F3 the previous one, wrapping, and in the find
field Enter and Shift+Enter do the same; the preview follows the
selection. Esc closes the bar. There is no replace.

**Preview.** The page under the page navigator (`page 3 of 12`, Previous
page, Next page). The page follows the theme: under Graphite Dark it is
the theme's paper with its text as ink; a coloured mark keeps its colour.
The PDF always prints black on white. When a compile fails the preview
keeps the last good compile under a red banner: "Compile failed at line
56. The preview shows the last good compile (14:02:18) until the error is
fixed." with Go to error.

**Footer.** The compile result (`Compiled in 41 ms · 12 pages`, or
`Compile failed · 1 error · preview from 14:02:18`), the references, one
count per kind (`3 calculations · 9 measurements · 2 open issues`, the
Measurement blocks and the Issue, Bug and Warning blocks marked open, as a
badge card's open-issue status reads them), then `· 1 open hazard` when a Hazard block is
marked open (#3398), then `· 1 fail` when
a reading fails and `· 1 stale attachment` when there are any (the
readings are not counted again), the save state (`Unsaved,
written on Save`, `Saved 14:02`, read-only), and `Ln 48, Col 45 · Typst ·
UTF-8`.

**Empty state.** "This project has no Design Notebook yet", two template
cards (Design report: title block, contents, Introduction, Requirements,
Design, Bring-up, Decisions, Change log; Lab notebook: dated entries, no
fixed sections), Create from template, Generate from project… (the
Generate options, `docs/DESIGN_NOTEBOOK_GENERATE.md`) and Import .typ files…, which starts a notebook from the
picked files.

## Compiling

Each edit asks for a compile. One runs at a time, off the UI thread; an
edit made while it runs asks for one more compile when it lands, so the
preview is never more than one compile behind. The compile reads the text
as typed and the chapter files as read when the tab opened. `datetime.today()`
is today's date in the preview. The preview compiles with the preview style
of references (`docs/NOTEBOOK_PDF.md`, "What the export passes to the
page"): the stale names come from the References report.

A compile still running after 60 s is reported as stopped, but Typst cannot
be interrupted, so its thread runs on until its loop ends. While that thread
runs the tab starts no other compile: an edit meanwhile is owed, as while a
compile runs, and the owed compile starts when the thread ends. So a looping
notebook holds one core per tab, not one more per edit (#3080). Stopping the
loop itself (a compile in a child process that can be killed) is not done;
an agent's `notebook_compile` is not held this way.

## Preview zoom and the page map

The preview's readout shows the zoom as a percentage of the printed size
(100 % is the page at its size on a 96 dpi screen). Fit width, the default,
fits the page to the pane; − and + step through 25 % to 400 %, and
Ctrl+wheel over the page does the same. The zoom is kept per tab for the
session only. A percentage zoom draws the page at twice its shown scale, so
it stays sharp; Fit width draws at 2 pixels per point.

The page map is `signex_notebook::CompiledNotebook`'s: `hit` (what a point
on a page shows: a reference, or the file, line and column the text was
written at), `page_of` (the page and point a file line prints at),
`references_on` (every reference on a page and its area) and `bounds_of`
(the area a run of lines prints in, one per page) and `page_of_attachment`
(the page of the nth `#attachment`, read from a marker the bundled
package puts in its figure and checked against its file, so a plot the
Outline does not count never gives it another figure's page, #4016).
Pages are 0-based and
lengths are points from the page's top left. Point to source and line to
page are typst-ide's jump functions; the reference areas are the links the
preview style draws round each reference, so a compile without the preview
style (the PDF) has none. Text the bundled package prints by itself (a
block's header) maps to no line.

- The preview follows the cursor's page: an edit or a cursor move shows the
  page the cursor's line prints on. Previous page, Next page or a thumbnail
  hold the page until the next edit or cursor move. A scroll of the editor
  is not a cursor move.
- A click on text in the page moves the cursor to the line it was written
  on, switching Preview to Split.
- A click on a reference, or the pointer resting on it for 300 ms (mockup
  row 196), opens its card in the margin lane; the tab keeps the
  reference's area (`PreviewState::card_anchor`) so the card can sit level
  with it.
- A right-click on a reference opens its menu (Cross-probe, Open sheet,
  Timeline, Show in source, Copy reference); Esc or a click on the page
  closes it.

## Keys

On the tab: Ctrl+S saves the notebook, Ctrl+\ cycles Source, Split and
Preview, F8 moves to the next problem (wrapping), Ctrl+Shift+M inserts a
measurement. Typing `@` opens the reference picker instead of typing an
`@` (Typst reads `@` as a label reference); in the picker Up and Down move,
Enter inserts the stored call (`#component("R7")`), Esc closes it. Ctrl+F
opens the find bar; while it is open F3 and Shift+F3 step through the
matches, and Enter and Shift+Enter do in the find field only. Shift+Enter
with the cursor in a Python cell runs the cell, the find bar open or not
(`docs/NOTEBOOK_CELLS.md`). Esc closes, one at a time: the picker, the
page's reference menu, the find bar, the side panel opened over the
editor, the Block menu, the banner a badge click shows; only with none of
them open does it stop running cells (DECISIONS 2026-11-29).

## Opened from the schematic

A badge click or Open in notebook lands the cursor on the block, also when
the tab was still reading its file, and rings the block for two seconds in
the editor and on the page. After a badge click a banner names the part and
the block ("block 1 of 2") with Next block and Back to schematic. A
cross-probe from the tab leaves it where it was: Back to notebook (Alt+Left)
returns to the same cursor line, page and preview scroll. The rules are in
`docs/NOTEBOOK_ANNOTATIONS.md`, "From the schematic to the notebook" and
"Cross-probe from the notebook".

## Inserts

- A reference is the markup call: `#component("R7")`, `#pin("U3", "12")`,
  `#net("+3V3")`.
- A block gets the next free id of its kind. A Calculation is numbered
  within the top-level section of the cursor (`CALC-2.1`, `CALC-2.2`); the
  other kinds are numbered straight through (`MEAS-010`, `ISS-005`,
  `DEC-001`, `NOTE-001`). An Issue starts `open`, a Decision `proposed`.
- A block or a figure starts on a line of its own.

The picker opens at the cursor, under the line being typed (mockup row
195). It lists the parts, then the pins and nets under their own heading,
of the design the project's last notebook read built (mockup row 196),
filtered as you type; `U3.` lists the pins of U3. A part row reads its
value, footprint and sheet (`R7 100 kΩ 1 % · 0402 · power`). The count
and the keys are under the list. The read starts when the tab opens.

## Timing blocks

#3522, mockup row 230. The block, its drawing and the page are
`signex_notebook::timing` (`docs/WAVEFORMS.md`, "In the notebook"); the
tab's side is `notebook_tab/timing/`.

- **Block ▾** has two sections, Annotation blocks and Computed. Computed
  holds Python cell and Timing diagram ▸, whose cascade (`kit::menu`) lists
  `signex_wavedrom::templates()` in the crate's order, one head per
  `TemplateGroup`, names from `timing.ftl` by template id. A row inserts
  `Insertion::Timing { template }`; the insert closes both menus.
- **Completion.** `#` and two or more letters of `wavedrom` open a card
  under the line (`signex_notebook::block_completions`) with the timing
  and the register skeleton. ↑↓ move, Enter or Tab writes the highlighted
  row over what was typed as one edit, Esc closes it; the editor leaves
  those keys to the card while it is open. Any cursor move closes it.
  Nothing completes inside the WaveJSON (Q-N5).
- **Drawing and cache.** Each compile draws the blocks with the tab's
  `TimingCache`, moved into the job and returned with the outcome, so only
  a changed source is drawn again and a broken block keeps its last good
  drawing greyed (Q-N7). The PDF export gets the same cache.
- **Problems.** A source that does not read is a red gutter dot, a wavy
  underline at its column (`kit::squiggle`) and a peek with the reader's
  text; a block with no label (Caner #3), a duplicate label, a raw block
  that is not `json` and an ignored argument are amber. They are their own
  list in the Problems strip, never Typst diagnostics: the compile has not
  failed. The footer adds "1 timing block does not parse · line 217" and
  "1 timing block not drawn: no label · line 212".
- **Figure menu.** A right-click on a timing figure in the preview
  (`PageHit::Timing`) opens Copy as SVG, Save SVG… and Show in source; a
  click moves the cursor to the block. The SVG is drawn from the text as
  typed in the print theme on a transparent background (Q-N8). Copy goes
  through the clipboard port, Save through the save dialog and the atomic
  write; a block whose source does not read has no SVG and Messages says
  why.

## Margin lane

Beside the preview (Split or Preview; opening it from Source switches to
Split), the lane shows the card of a reference picked in References, the
timeline of a net, part or pin opened from a card, a notebook badge or a
timeline tab (mockup row 199: its tabs, export CSV and Close; one quantity
at a time, see `docs/NOTEBOOK_MEASUREMENTS.md`, "The timeline"), and the card
of each stale attachment: Re-measure… inserts a Measurement block at the
cursor, Mark still valid writes the current part values into the text (an
edit, written on Save), Show change cross-probes the part. The status
footer adds the failing readings and the stale attachments.

- A card's buttons, and a stale attachment card's, wrap onto more rows
  when they do not fit the lane's 22 em (question 14).
- Close is at the lane's right edge, away from the preview's Next page.
- A card opened from the page sits level with its reference: its top is
  the reference's top at the shown zoom, less how far the page is scrolled
  (`view/place.rs`; the page's top in the pane is estimated from the rows
  above it). A card opened from a References row sits at the lane's top.
- When the lane would leave the preview narrower than 20 em, a card opened
  from the page is drawn over the page just below its reference, at most
  the lane's width, and the lane does not open for it (question 16).
- Show in source moves the cursor to the reference's first use in the
  notebook file as typed now, switching Preview to Split; from the page's
  menu too (question 19). Update all says each stale reference and what
  happens to it in Messages, updates the renamed ones in the tab's text
  (written on Save) and closes the card. The other buttons act as they do
  from the schematic.

**References panel** (#3095, mockup row 196, question 17). Under "31
references · 3 stale", the references the read resolved, in groups:
Stale (why: "now R17", "not in the design", "no pin 14 on U3"), Parts (the
value, or the description when there is none), Pins (the pin's name) and
Nets (how many pins), each with its uses, in first-use order, a group
heading with its count ("Parts · 9"). Parts, Pins and Nets list their first
five rows and name the rest on one line ("+ C9, C14, C16, R9"); every stale
reference is listed. Before the read lands the panel lists the references
the compile found, by kind.

## State

The notebook document (the path, where its read stands, the file, the body
as typed, the header lines, the chapters, the save state) is a
`signex_notebook::NotebookDocument` in `DocumentState::notebooks`; the
editor, the view, the panels, the compile and preview, the picker, the
lane, the find bar, what was opened of the folded panes and the Outline's
page numbers are the tab's state in `UiState::notebook_tabs`; none of them
is written to the notebook file.

## Saving

Save writes the notebook file through the document store, for the person
or agent that asked, and makes the `notebook/` folder when it is missing;
the project folder itself is never made again. An unchanged header is
written back byte for byte. Every save runs off the UI thread. A project
folder that is not bound is refused with Save Project As as the way out,
and a save whose answer is lost leaves the notebook unsaved: the next
save reads the file first.

The file changed on disk (#3019, #3082). Save does not replace a file
something else wrote after the notebook read or saved it, nor, on a new
notebook's first Save, a file written at its path meanwhile. That refusal
raises the File Changed on Disk card every other document uses, with two
choices beside Cancel:

- **Overwrite** writes the text as typed over the version the card was
  about; a file changed again since then raises the card again.
- **Reload from disk** reads the file and drops the unsaved text. The text
  goes only once the read succeeded and the file opens as a notebook, and
  only when nothing was typed or saved while it was read; otherwise the
  text stays, unsaved, and Messages says why.

The disk poll that watches open sheets and boards also reads each open
notebook's file, off the UI thread. A notebook with no unsaved text whose
file changed is read again. One with unsaved text keeps it and raises the
card, once per change of the file; a card already up keeps the slot, and a
later tick asks. A running branch switch is not polled: the switch reads
a clean notebook again itself. Save All lists a notebook it could not
write under the notebook's own reason.

## Recovery copies

With autosave on, a tick keeps the unsaved text of each held notebook, its
tab open or closed, in a recovery copy (#2326), through the recovery store
the other documents with a copy use; the notebook file is never written.
The copy holds the file a Save would write. Text back to what the file
holds, a Save, a Discard and a Reload from disk each remove it; a Save that
was refused keeps it.

An earlier run's copy is looked for when the read that opens the notebook
lands. One that differs from the file is offered as for a sheet, and so is
the copy of a notebook that was never saved, which has no file to differ
from and is filed by its project too. The copy of a notebook with a file is
matched by its full path and kind. When such a notebook gets its file
from elsewhere, the copy of the file is looked for then. A notebook that
takes no edit (a newer Signex wrote it, or it cannot be read) is not offered
its copy, and the copy stays. A copy a newer Signex wrote is refused with
that reason, and stays too. "Decide later" keeps the copy until the tab is
closed and opened again. Text typed before the answer stays: the restore is
refused, and the copy is on offer again.

**Restoring runs no cell and allows none.** Restore puts the copy's text in
the editor as unsaved text, and its cells start as in a notebook just
opened: a run going on is stopped, a question waiting before a run is
dropped, and Allow once and Don't run given this session no longer count.
The answers kept in Preferences are neither changed nor read by a restore;
each is held against the restored cells when the person runs them. The cells
show as not run, but for one whose result an earlier run stored in the
project: it shows that result and its date. A copy whose text is the file's
changes nothing and is removed.

Renaming the project's folder moves the notebook's path and its copy with
it, also while the tab is closed.

Code: `NotebookKind`'s `RecoveryCopies` in
`state/document_kinds/project_pages.rs`; the decisions are in
`state/recovery_landing.rs` and `state/recovery_install.rs`.

## Commands

Each names the project with `document` (the `.snxprj`, or any document of
the project). JSON shapes:

- `notebook_compile {document}` compiles the notebook (the text as typed
  when the tab holds it, else the file) and answers with `notebook` (the
  path), `exists`, `unsaved`, `compiled`, `compile_ms`, `pages` (number and
  size in points), `problems` (`severity`, `file`, `line`, `column`,
  `message`, `hints`), `errors`, `warnings`, `outline` (`sections`,
  `figures`, `blocks`, `attachments`), `references` and `blocks` (counts
  per kind: `notes`, `calculations`, `measurements`, `issues`, `decisions`,
  `bugs`, `hazards`, `warnings`, then `open_issues`, the open Issue, Bug and
  Warning blocks, and `open_hazards`). With
  no notebook file: `{"notebook": "...", "exists": false}`. A headless or
  agent compile reads and compiles only files inside the project, through
  no link out of it; with the tab open, a chapter the tab's read took from
  outside the project, or whose file is gone since, is left out, and a
  notebook file that is itself a link out of the project is refused
  (#3080). While an agent is served, a cell run runs only the cells of such
  files too. An include or attachment path holding a drive (`C:`), a
  stream (`a:b`), a segment of dots and spaces only (`.. `) or a Windows
  device name (`con.snxnbk`) leaves the notebook folder and is not read.
- `notebook_insert {document, kind, name?, line?}` writes what an insert
  button writes into the open tab: `kind` is `calculation`, `measurement`,
  `figure`, `note`, `issue`, `decision`, `bug`, `hazard`, `warning` or
  `timing` (with `name` a template id, `axi4_read`, or the skeleton
  without), or `component`, `pin` or `net`
  with `name` (`R7`, `U3.12`, `+3V3`). `line` (from 1, in the file) moves
  the cursor there first. Answers `inserted`, `id` and `line`.
- `notebook_timing_svg {document, label, path?}` (#3522) draws the timing
  block `label` as SVG in the print theme on a transparent background.
  Without `path` it answers `label` and `svg`; with it, it writes the file
  (relative to the project folder, an `.svg`, replacing one that is there,
  as Save SVG… does) and answers `label`, `path` and `bytes`. Refused when
  no block has the label or its source does not read. A `reports` row: the
  export capability.
- `notebook_view {document, view?, panel?, next_problem?}` picks the view
  (`source`, `split`, `preview`) and the side panel (`outline`, `pages`,
  `references`), and with `next_problem=true` moves the cursor to the next
  problem. Answers `view`, `panel`, `page`, `cursor` and `problem`. A CLI
  run with no window is refused.

`notebook_insert` and `notebook_view` act on the open tab and are refused
while it is not open. None of the three is run from a key or a menu
without its operands.

## Confined file access

A headless or agent run reads and writes notebook files only inside the
project (#3080). A path check alone leaves a gap: a folder or file swapped
for a link between the check and the open would redirect the open. So the
decision is taken on what was opened (#3443,
`document_ids/confined_fs/`):

- The place is checked first: links followed, it must resolve inside the
  project folder. The path check of #3080 still runs before it, so the
  reasons it gives are unchanged.
- The folder holding the file is then opened. On Linux and macOS the
  opened folder is walked up through `..` handles until it meets the
  project folder's device and inode (inside) or the top of the tree
  (outside). On Windows the folder is held without delete sharing, so it
  cannot be renamed or replaced while it is held, and the system's final
  path of the opened handle must lie inside the project.
- The file is opened through that folder: on Linux and macOS with
  `openat(O_NOFOLLOW | O_NONBLOCK)`, on Windows with
  `FILE_FLAG_OPEN_REPARSE_POINT` and a final-path check. A link at the
  file's name is refused. On Windows only a name-surrogate reparse point
  (a symbolic link, a junction) is a link: a cloud-file placeholder (a
  OneDrive folder) or a deduplicated file is opened again normally, so
  the system serves its bytes, and the final-path check of that handle
  decides. The opened handle must be a regular file within the headless
  size cap, and no more than the cap is read.
- A write goes through a temporary file made in the opened folder,
  checked the same way before anything is written to it, then renamed
  over the name. A link, a folder or a read-only file at the name is
  refused, and `New` refuses anything there.

The notebook files, chapters and attachments, the board notes, the cell
results cache, the generated report, Mark still valid, Attach and an
agent's export go through it. So do the design's sheets that the
annotations scan and the notebook's measurement inputs read from disk
(`project_sheets::assemble_project_sheets_confined_from`).

What it does not close:

- A link that stays inside the project is still followed, because the
  check resolves it first.
- Folders a confined write makes are made by path before the folder is
  opened. A folder swapped in there gets at most an empty folder made
  outside, and no file is written into it.
- The platforms are not equivalent. Windows holds the opened folder, so
  it cannot be renamed while it is used. Linux and macOS do not: a folder
  renamed out of the project after the walk up has passed is still used
  by the `openat` or `renameat` that follows, so that window remains.
- A hard link inside the project to a file outside is read like any
  file; the agent journals refuse a file with more than one link, the
  confined notebook access does not.
- The fabrication outputs folder and the ERC, DRC, BOM and power-tree
  sheet reads still check the path only.

## Not yet

- Fold per section (#3213) has no key, no command and no Fold all /
  Unfold all, and the TOML header's folded line cannot be unfolded.
- On a reference in the page: Ctrl+click to open its sheet in a new tab,
  and Tab through the page's references (question 15, follow-up #3212).
- A card drawn over the page is not yet moved aside from an equation it
  would cover (follow-up #3218).
