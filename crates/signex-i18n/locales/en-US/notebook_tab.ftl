## The Design Notebook tab (#2795, mockup row 195): the project's notebook
## as Typst source beside its compiled pages, the side panel, the insert
## toolbar, the Problems strip, the status footer and the empty state.

notebook-tab-title = Design Notebook
notebook-tab-kind = NBK
notebook-tab-reading = Reading the notebook…
notebook-tab-read-failed = The notebook could not be read: { $why }

## Toolbar
notebook-tab-view-source = Source
notebook-tab-view-split = Split
notebook-tab-view-preview = Preview
notebook-tab-insert-reference = Insert reference
notebook-tab-insert-calculation = Calculation
notebook-tab-insert-measurement = Measurement
notebook-tab-insert-figure = Figure
notebook-tab-insert-block = Block
notebook-tab-block-note = Note
notebook-tab-block-issue = Issue
notebook-tab-block-decision = Decision
notebook-tab-block-bug = Bug
notebook-tab-block-hazard = Hazard
notebook-tab-block-warning = Warning
notebook-tab-export-pdf = Export PDF…
notebook-tab-export-pdf-tip = Export the notebook as a PDF, starting from the page in view
notebook-tab-save = Save
# $key is the shortcut as this system writes it (Ctrl+S, or ⌘S on macOS).
notebook-tab-save-tip = Save the notebook ({ $key })

## Side panel
notebook-tab-outline = Outline
notebook-tab-pages = Pages
notebook-tab-references = References
notebook-tab-outline-sections = Sections
notebook-tab-outline-figures = Figures and tables
notebook-tab-outline-blocks = Blocks
notebook-tab-outline-empty = No sections yet.
# $kind is figure or table; $number counts each kind on its own.
notebook-tab-figure-row = { $kind ->
    [table] Table
   *[figure] Figure
} { $number } · { $caption }
notebook-tab-pages-empty = No pages yet.
notebook-tab-page-row = Page { $number }
notebook-tab-references-empty = No references yet.
notebook-tab-kind-component = part
notebook-tab-kind-pin = pin
notebook-tab-kind-net = net

## Editor
# $file is the notebook file's name inside notebook/.
notebook-tab-editor-file = { $file } · Typst
notebook-tab-recompiles = Recompiles as you type
notebook-tab-errors = { $count ->
    [one] 1 error
   *[other] { $count } errors
}
# The header between the +++ lines, folded to one line.
notebook-tab-header-line = +++ header (TOML) · { $count ->
    [one] 1 reference
   *[other] { $count } references
} · managed by { -brand-name } +++
notebook-tab-go-to-error = Go to error
notebook-tab-problems = Problems
notebook-tab-last-good = last good compile { $time }
notebook-tab-no-problems = No problems.
# $file is the file inside notebook/, then the line and column of the problem.
notebook-tab-problem-at = { $file } { $line }:{ $column }
notebook-tab-problems-more = and { $count } more

## Reference picker
notebook-tab-picker-placeholder = Find a part or net
notebook-tab-picker-count = { $shown } of { $count }
# $call is what Enter writes, such as #component("R7").
notebook-tab-picker-hint = Enter inserts { $call } · ↑↓ choose · Esc closes

## Preview
notebook-tab-preview-page = page { $page } of { $count }
notebook-tab-previous-page = Previous page
notebook-tab-next-page = Next page
notebook-tab-compiling = Compiling…
notebook-tab-preview-none = The preview shows here once the notebook compiles.
notebook-tab-failed-banner = Compile failed at line { $line }. The preview shows the last good compile ({ $time }) until the error is fixed.

## Status footer
# The whole status line: the compile, the references, the blocks and the save state.
notebook-tab-status = { $compile } · { $references } · { $blocks } · { $saved }
notebook-tab-status-compiled = Compiled in { $ms } ms · { $pages ->
    [one] 1 page
   *[other] { $pages } pages
}
notebook-tab-status-failed = Compile failed · { $errors ->
    [one] 1 error
   *[other] { $errors } errors
} · preview from { $time }
notebook-tab-status-references = { $count ->
    [one] 1 reference
   *[other] { $count } references
}
notebook-tab-status-blocks = { $calculations ->
    [one] 1 calculation
   *[other] { $calculations } calculations
} · { $measurements ->
    [one] 1 measurement
   *[other] { $measurements } measurements
} · { $issues ->
    [one] 1 open issue
   *[other] { $issues } open issues
}
notebook-tab-status-open-hazards = { $hazards ->
    [one] 1 open hazard
   *[other] { $hazards } open hazards
}
notebook-tab-status-unsaved = Unsaved, written on Save
notebook-tab-status-saved = Saved
notebook-tab-status-saved-at = Saved { $time }
notebook-tab-status-saving = Saving…
notebook-tab-status-save-failed = Save failed: { $why }
notebook-tab-status-read-only = Read-only: a newer { -brand-name } wrote this notebook
notebook-tab-status-cursor = Ln { $line }, Col { $column } · Typst · UTF-8
notebook-tab-status-none = No notebook

## Empty state
notebook-tab-empty-title = This project has no Design Notebook yet
notebook-tab-empty-body = Keep calculations, bench measurements, issues and decisions next to the design, written in Typst. Parts, pins and nets are references that follow renames and cross-probe to the schematic.
notebook-tab-template-report = Design report
notebook-tab-template-report-body = Title block, contents, Introduction, Requirements, Design, Bring-up, Decisions, Change log
notebook-tab-template-lab = Lab notebook
notebook-tab-template-lab-body = Dated entries, measurements and attachments, no fixed sections
notebook-tab-create = Create from template
notebook-tab-generate = Generate from project…
notebook-tab-generate-tip = Build a design report from the project into its own notebook file
notebook-tab-import = Import .typ files…
notebook-tab-import-title = Import Typst files
notebook-tab-import-filter = Typst files
# Import .typ… from the Annotations panel while the notebook tab already
# holds a notebook, read or from a template; $file is the notebook file.
# The Messages panel cuts a line at 160 bytes, so the reason comes first
# and the text before the path stays short.
notebook-tab-import-has-notebook = Import .typ… not run, the tab already holds a notebook: { $file }
# Import .typ… while the notebook file could not be read; $file is the file.
notebook-tab-import-unreadable = Import .typ… not run, the notebook file could not be read (see its tab): { $file }
notebook-tab-empty-note = Creates notebook/design.snxnbk on Save; nothing is written to disk before that.

## Commands: why a Design Notebook command (notebook_*, list_annotations,
## export_notebook_pdf, the measurement commands) is refused. $command is
## the command id, $operand an operand name, $value what was given.
# A reason another part of Signex gave (a document that cannot be found).
notebook-tab-cmd-because = { $why }
notebook-tab-cmd-project-closed = the project is no longer open
notebook-tab-cmd-not-open = the project's Design Notebook is not open: open it with Project ▸ Design Notebook
notebook-tab-cmd-read-only = the notebook is read-only: a newer { -brand-name } wrote it
notebook-tab-cmd-compile-stopped = the compile did not finish: { $why }
notebook-tab-cmd-read-stopped = the notebook read stopped: { $why }
notebook-tab-cmd-files-unreadable = the notebook files could not be read: { $why }
notebook-tab-cmd-needs-operand = `{ $command }` needs the operand `{ $operand }`
notebook-tab-cmd-not-in-project = `{ $command }` reads a project's notebook, and { $name } is not part of an open one
notebook-tab-cmd-needs-name = `kind={ $kind }` needs the operand `name`
notebook-tab-cmd-not-a-pin = { $value } is no pin: write it as `U3.12`
notebook-tab-cmd-bad-kind = `kind` is component, pin, net or one of { $kinds }
notebook-tab-cmd-bad-line = `line` is a line number of the notebook file, from 1
notebook-tab-cmd-bad-view = `view` is source, split or preview
notebook-tab-cmd-bad-panel = `panel` is outline, pages or references
notebook-tab-cmd-needs-target = `{ $command }` needs one of the operands `net`, `part` or `pin`
notebook-tab-cmd-one-target = `{ $command }` takes one of `net`, `part` or `pin`, not several
notebook-tab-cmd-bad-pin = `{ $command }`: `pin` is a part and a pin, `U3.3`, not { $value }
notebook-tab-cmd-bad-reading = `{ $command }`: { $value } is not a block id such as MEAS-005
notebook-tab-cmd-needs-file-or-id = `{ $command }` needs one of the operands `file` (an attachment) or `id` (a reading)
notebook-tab-cmd-bad-pages = `pages` is all, current, a page or a range such as 3-7, not { $value }
notebook-tab-cmd-bad-paper = `paper` is document, a4 or letter, not { $value }
notebook-tab-cmd-bad-stale = `stale` is warn or fail, not { $value }
notebook-tab-cmd-bad-annotations = `annotations` lists note, calculation, measurement, issue, decision, bug, hazard and warning, not { $value }
notebook-tab-cmd-bad-block-id = `id` is a block id such as DEC-002 or CALC-2.1, not { $value }
notebook-tab-cmd-bad-block-kind = `kind` is note, calculation, measurement, issue, decision, bug, hazard or warning, not { $value }
# $file is a chapter (notebook/chapters/power.snxnbk): the open tab holds the
# notebook file, so a change written to a chapter behind it is refused.
notebook-tab-cmd-chapter-held = { $file } is a chapter of the notebook open in its tab: close the tab, or edit the chapter by hand
# $what is "the attachment scope/a.csv".
notebook-tab-cmd-not-found = { $what } is not in the notebook any more
notebook-tab-cmd-in-chapter = { $what } is in the chapter { $file }: edit it there
notebook-tab-cmd-bad-target-ext = `path` is a { $ext } file, not { $value }
notebook-tab-cmd-snx-target = `path` names a { -brand-name } document ({ $value }): pick another path
# #4287: an export folder below a document's name (`board.snxpcb/out`,
# `parts.snxlib/out`).
notebook-tab-cmd-snx-inside = `path` is inside a { -brand-name } document ({ $value }): pick another place
# #4287: a known library's own folder (`<Name>/` holding `<Name>.snxlib`)
# or a folder inside one of its kind folders (`symbols/`, `footprints/`, ...).
notebook-tab-cmd-library-folder = `path` is a place of the library { $library } ({ $value }): pick another place
notebook-tab-cmd-target-exists = { $value } exists: pass overwrite=true to replace it
# An export's target is a folder, a device or a pipe (#3250).
notebook-tab-cmd-target-not-file = { $value } is not a regular file, so it is not replaced
# A new notebook's first Save finds a file at its path (written meanwhile).
notebook-tab-cmd-file-appeared = { $path } was written since this notebook was started: it is not replaced
# Something else wrote the notebook file after it was read or saved.
notebook-tab-cmd-changed-on-disk = { $path } changed on disk since it was read: it is not replaced; choose Overwrite or Reload from disk on the File Changed on Disk card
# A headless or agent run writes only inside the project, through no link.
notebook-tab-cmd-write-outside = { $path } is outside the project or behind a link, so it is not written
# An export or output folder inside a `.git` folder (#2470).
notebook-tab-cmd-git-target = `path` is inside a .git folder ({ $value }): pick another place
# Windows: a name ending in a dot or a space, or holding `:` (#2470).
notebook-tab-cmd-reserved-name = `path` has a name Windows would change ({ $value }): no trailing dot or space, no `:`

## The preview's zoom (#3099, mockup row 195)
# The zoom readout over the preview page; `percent` is a whole number.
notebook-tab-zoom-percent = { $percent } %
notebook-tab-zoom-out = −
notebook-tab-zoom-in = +
# Back to the page as wide as the pane, the default zoom.
notebook-tab-zoom-fit = Fit width

## Tab chrome and editor (#3099, #3100, #3101, mockup row 195)
# The Block dropdown's row for a Python cell (mockup row 200).
notebook-tab-block-python = Python cell
# The find bar over the editor (Ctrl+F); no replace.
notebook-tab-find-placeholder = Find in notebook
# $current is the selected match, 1-based.
notebook-tab-find-count = { $current } of { $count }
notebook-tab-find-matches = { $count ->
    [one] 1 match
   *[other] { $count } matches
}
notebook-tab-find-none = No matches
notebook-tab-find-previous = ↑
notebook-tab-find-previous-tip = Previous match (Shift+Enter, Shift+F3)
notebook-tab-find-next = ↓
notebook-tab-find-next-tip = Next match (Enter, F3)
notebook-tab-find-close = ×
notebook-tab-find-close-tip = Close (Esc)
# The page an Outline row prints on, from the last good compile.
notebook-tab-outline-page = { $page }
# The toggle of the margin lane folded over the page on a narrow tab.
notebook-tab-lane-show = Show margin lane
notebook-tab-lane-hide = Hide margin lane
# The folded side panel's strip: one button per panel; the tooltip names it.
notebook-tab-strip-outline = ≡
notebook-tab-strip-pages = ▤
notebook-tab-strip-references = @
## Opened from a Notebook badge (#3092, mockup row 197)
# $part is the designator or net the badge is on; $block counts from 1.
notebook-tab-from-schematic = Opened from the schematic at { $part }: block { $block } of { $count }
# The same for a block with an id; $id is the block's id (DEC-001) (#3470).
notebook-tab-from-schematic-id = Opened from the schematic at { $part }: block { $block } of { $count } ({ $id })
notebook-tab-next-block = Next block
notebook-tab-back-to-schematic = Back to schematic
## The Annotations entry on the toolbar (#3386, mockup row 165)
notebook-tab-annotations = Annotations
notebook-tab-annotations-tip = Open the Annotations panel, which lists the notebook's blocks
## Fold per section in the code editor (#3213, mockup row 195)
# The tooltip of a heading's fold control in the gutter.
notebook-tab-fold-section = Fold section
notebook-tab-unfold-section = Unfold section
# At the end of a folded heading's line: the lines its fold hides.
notebook-tab-folded-lines = { $count ->
    [one] 1 line folded
   *[other] { $count } lines folded
}
## Timing blocks (#3522, mockup row 230)
# The Block dropdown's section heads and its Timing diagram ▸ row.
notebook-tab-block-annotations = Annotation blocks
notebook-tab-block-computed = Computed
notebook-tab-block-timing = Timing diagram
# The completion under `#wav…`: $typed is what was typed after the `#`.
notebook-tab-completion-head = Blocks "#{ $typed }" · { $count }
notebook-tab-completion-timing = Timing diagram (WaveJSON) block
notebook-tab-completion-register = Register diagram (reg) block
notebook-tab-completion-keys = Enter inserts · ↑↓ choose · Esc closes
# The right-click menu of a timing figure on the preview page.
notebook-tab-timing-copy-svg = Copy as SVG
notebook-tab-timing-save-svg = Save SVG…
notebook-tab-timing-show-in-source = Show in source
notebook-tab-timing-save-title = Save the timing diagram as SVG
notebook-tab-timing-svg-filter = SVG drawing
notebook-tab-timing-svg-saved = Saved the timing diagram { $label } to { $path }
notebook-tab-timing-svg-failed = The timing diagram { $label } was not saved to { $path }: { $why }
notebook-tab-timing-svg-none = The timing block { $label } has no drawing: { $why }
# A timing block that is not drawn, in the gutter peek and the Problems strip.
notebook-tab-timing-no-label = Not drawn: give the block a label.
notebook-tab-timing-label-not-text = Not drawn: the label is not quoted text, as in label: "rd-handshake".
notebook-tab-timing-duplicate-label = Not drawn: an earlier timing block already has the label { $label }.
notebook-tab-timing-no-source = Not drawn: the block holds no ```json raw block.
notebook-tab-timing-not-json = Not drawn: the raw block is { $language }; a timing block holds ```json.
notebook-tab-timing-unknown-argument = The argument { $argument } is ignored.
# $message is the WaveJSON reader's own text, as the page prints it.
notebook-tab-timing-error = JSON error, line { $line }, column { $column }: { $message }
notebook-tab-timing-warning = Line { $line }, column { $column }: { $message }
# The status footer, after the compile result.
notebook-tab-status-timing-errors = { $count ->
    [one] 1 timing block does not parse
   *[other] { $count } timing blocks do not parse
} · line { $line }
notebook-tab-status-timing-no-label = { $count ->
    [one] 1 timing block not drawn: no label
   *[other] { $count } timing blocks not drawn: no label
} · line { $line }
notebook-tab-status-with-timing = { $status } · { $timing }
# notebook_timing_svg refusals.
notebook-tab-cmd-timing-no-label = `label` names no timing block of the notebook: { $value }
notebook-tab-cmd-timing-not-drawn = The timing block { $label } does not read: { $why }
# notebook_insert kind=timing name=<template>: $templates lists the ids.
notebook-tab-cmd-bad-template = `name` is no timing template: { $value }; one of { $templates }
## The design report tab (#2978, mockup row 201): the report Generate made,
## unsaved until Save, with Regenerate, its sections, sources and preview.
notebook-tab-report-title = Design Report
notebook-tab-report-regenerate = Regenerate
notebook-tab-report-regenerate-tip = Generate the report again with the same options; it stays unsaved until Save
notebook-tab-report-regenerating = Regenerating…
# $path is the report's path in the project, $key the shortcut.
notebook-tab-report-save-tip = Save the report to { $path } ({ $key })
notebook-tab-report-sections = Generated sections
notebook-tab-report-sources = Sources
# $section is a report section, $from what it was read from.
notebook-tab-report-source = { $section } · { $from }
# $project is the project file's name, $revision its revision.
notebook-tab-report-project-revision = { $project } rev { $revision }
# $time is when the report was generated, $project the project file (with
# its revision), $variant the variant, $path the report's path.
notebook-tab-report-banner-unsaved = Generated { $time } from { $project }, variant { $variant }. Unsaved: Save writes { $path }. Regenerating replaces this file only.
notebook-tab-report-banner-saved = Generated { $time } from { $project }, variant { $variant }. Saved to { $path }. Regenerating replaces this file only.
# $saved is notebook-tab-report-unsaved or notebook-tab-report-saved.
notebook-tab-report-status = Generated { $time } · { $pages ->
    [one] 1 page
   *[other] { $pages } pages
} · { $saved }
notebook-tab-report-unsaved = unsaved
notebook-tab-report-saved = saved
notebook-tab-report-drawing = Drawing the pages…
notebook-tab-report-not-compiled = The report did not compile: { $why }
notebook-tab-report-page = Page { $page } of { $count }
notebook-tab-report-page-previous = Previous page
notebook-tab-report-page-next = Next page
notebook-tab-report-regenerate-failed = The design report was not regenerated: { $why }
notebook-tab-report-save-failed = The design report was not saved: { $why }
# Closing the tab of a report that is not saved.
notebook-tab-report-close-ask = The design report is not saved. Save writes { $path }.
notebook-tab-report-close-save = Save
notebook-tab-report-close-discard = Discard
notebook-tab-report-close-cancel = Cancel

## Outline attachments (#3469)
# The Outline group of the #attachment figures, with how many there are.
notebook-tab-outline-attachments = Attachments · { $count }
# The Outline's foot under the attachments: the project folder they are
# copied into ($folder, `notebook/attachments/`, drawn in mono).
notebook-tab-outline-attachments-folder = Files in { $folder }

## Design report Export PDF (#3469)
# The tooltip of Export PDF… on the design report tab's toolbar.
notebook-tab-report-export-pdf-tip = Export the report's pages as a PDF; nothing is written until you pick the file
# The export failure notice's detail when the report's PDF could not be
# made; $why is the PDF writer's or the worker's own words.
notebook-tab-report-export-failed = The PDF was not exported: { $why }
# The export failure notice's detail when the project was closed while
# Export PDF…'s save dialog was open.
notebook-tab-report-export-project-closed = The PDF was not exported because the project was closed.
