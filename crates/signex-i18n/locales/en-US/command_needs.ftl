# Why a command has nothing to act on (ADR-0006 slice 7): the reason an
# agent reply refuses with, and the Messages line of a menu row that did
# nothing. The en-US text is byte-identical to the English it replaced.

command-needs-planned = Planned, not available yet
command-needs-save-target = Save needs a schematic or editor document, or a project with unsaved changes
command-needs-save-as-target = Save As needs a schematic, symbol or footprint document
command-needs-print-target = Print needs an open schematic or PCB
command-needs-document = No document is open
command-needs-undo = Nothing to undo
command-needs-redo = Nothing to redo
command-needs-copy-target = Nothing is selected to copy
command-needs-cut-target = Nothing is selected to cut, or the selection is locked
command-needs-paste-target = Nothing to paste here: no schematic is open, or the clipboard holds no board objects
command-needs-schematic-or-pcb = No schematic or PCB is open
command-needs-drawing-selection = No drawing is selected
command-needs-selected-object = No object is selected
command-needs-schematic = No schematic is open
command-needs-parent-sheet = The active sheet has no parent sheet
command-needs-delete-target = Nothing is selected to delete, or the selection is locked
command-needs-vertex-target = Nothing is selected and no wire is being drawn
command-needs-draw-in-progress = No wire, bus or polyline is being drawn
command-needs-sheets = No schematic or project is open
command-needs-active-sheet = No sheet is open
command-needs-footprint-editor = No footprint editor is open
command-needs-symbol-editor = No symbol editor is open
command-needs-pcb = No PCB is open
command-needs-editable-pcb = No PCB is open, or the board is read-only
command-needs-measure-target = No schematic or PCB is in view
command-needs-turned-pcb-view = The board view is not rotated
command-needs-turn = Nothing is selected or in hand to turn, or the selection is locked
command-needs-move-selection = Nothing is selected to move, or the selection is locked
command-needs-similar-seed = Nothing is selected on a sheet to find similar objects to
command-needs-unlocked-footprint = No unlocked footprint is selected on a PCB
command-needs-pcb-selection = Nothing is selected on the PCB in view
command-needs-pad-pair = Select two pads of one unlocked component on a PCB
command-needs-reuse-source = Nothing is selected on a PCB to save as a reuse block
command-needs-reuse-anchor = Select one unlocked component of the channel to place the block on
command-needs-probe-target = Nothing is selected on the sheet or board to cross probe
command-needs-pcb-sync = No schematic or PCB of an open project is in view
command-needs-open-project = No project is open
command-needs-pcb-in-project = No board of an open project is in view, or it is read-only
command-needs-library = No library is open
command-needs-project-sheet = No sheet of a project is open
command-needs-tileable-windows = Tile needs two documents in the main window, or a document in its own window
command-needs-tiled = The documents are not tiled
command-needs-full-window-surface = No full-window view is on screen
command-needs-unsaved-work = Nothing is unsaved

# board-3d-keys-screenshot
command-needs-board-3d-view = This needs the board's 3D view

# Agent permission modes (#2274): why an agent's request is refused or waits,
# in its reply. $command is the command id, $document the document's name.
command-needs-agent-plan-mode = `{ $command }` is refused: the agent permission mode here is Plan, so an agent only reads and proposes. The person can change the mode in Preferences.
command-needs-agent-approval-waiting = Waiting for the person's approval
command-needs-agent-approval-denied = The person denied `{ $command }` on { $document }. Nothing changed.
command-needs-agent-approval-timed-out = No answer from the person within { $seconds } s, so `{ $command }` did not run. Nothing changed.
command-needs-agent-approval-no-document = `{ $command }` needs the person's approval and names no document to ask about.
command-needs-agent-approval-closed = The connection closed before the person answered, so `{ $command }` did not run. Nothing changed.
# A request whose `mode` field names no permission mode.
command-needs-agent-bad-mode = `mode` is `{ $mode }`, which is not a permission mode (plan, manual, auto-edit or full-auto).
# Admission (ADR-0008 D7) denied the request. $rule is the rule id, as the
# ADR names it (for example no-ceiling); it is not translated.
command-needs-admission = `{ $command }` is refused by the admission rule `{ $rule }`. Nothing changed.
# Admission (ADR-0008 D7) denied the person's answer to an agent's request,
# so it was not recorded and the request still waits. $rule as above.
command-needs-admission-answer = Your answer to `{ $command }` was not recorded: admission rule `{ $rule }`. The request still waits.
# The check after a run (ADR-0008 D10) found documents the command changed
# and its catalog row does not admit. $class is the row's class (named,
# named+board or project) and is not translated; $documents is how many. The
# line names none: a request's reply carries it to a command client.
command-needs-wider-class = `{ $command }` changed documents outside the class it declares (`{ $class }`): { $documents }, named in the program's log at debug level. Nothing was undone. Not compared: work that lands after the run, files written straight to disk (an edit of a closed job, notebook or diagram is one), and runs outside the request path.
# `view_rotate` on the agent channel (#2550): the named board must be in a
# window.
command-needs-board-view-not-shown = No window shows { $document }; open it in a window first.
command-needs-board-view-not-a-board = { $document } is not a board; `view_rotate` turns a board view.
# A full-window view hides the documents an edit would change (#3175).
command-needs-documents-shown = A full-window view hides the documents; leave it to edit them.
# A sketch move whose solve was still owed (ADR-0008 D9, #3720). $reason is
# why admission denied its issuer when it met it again.
command-needs-owed-move-denied = The move was taken back before its solve landed: { $reason }
command-needs-owed-move-closed = The footprint closed before the move's solve landed.
command-needs-owed-move-rejected = The sketch's constraints refused the move, and it was taken back.
# A footprint sketch whose settle ended with its solve still owed was put
# back (ADR-0008 D11, #3806). $document is the footprint's path; $rule is
# the admission rule id (sketch-unsolved), not translated.
command-needs-sketch-unsolved = Sketch: { $document } ended its settle unsolved and was put back to its last solved state (rule `{ $rule }`)
# A canvas drag on a footprint sketch whose operands did not parse (#3806).
# $reason is the operand refusal.
command-needs-sketch-drag-not-run = Sketch: the drag on { $document } did not run: { $reason }
# Bring to Front / Send to Back with every selected item already in place.
command-needs-nothing-to-reorder = The selected items are already in that place; nothing was changed.
# A query that needs a file which is not open (#2326). $file is that sheet or board
# and $folder the project's folder. Both stay in backticks, and no other path
# goes in these texts: the command line judges each path it shows. $why is
# the reason the folder was not bound, in English. $word is a fixed word for a
# program, the same in every language.
command-needs-read-not-bound = `{ $file }` is not open and was not read: the project folder `{ $folder }` could not be bound safely ({ $word }: { $why }). Open it first with `open_document`, or copy the project to a local drive and open the copy.
command-needs-read-never-bound = `{ $file }` is not open and was not read: the project folder `{ $folder }` was not bound ({ $word }). Close the project and open it again.
command-needs-read-still-binding = The project folder `{ $folder }` is still being bound, so the sheets that are not open were not read; try again in a moment.
command-needs-read-still-changing = The project is still being read again after its files or open documents changed, so the query was not answered; try again in a moment.
command-needs-read-behind-files = Files in `{ $folder }` changed while the project stayed open as it was, so the query was not answered; close the project and open it again.
command-needs-read-sheet-behind-switch = `{ $file }` is open as it was before the branch switch, because it was not read again, so the query was not answered; close the document, or reload it from disk.
command-needs-read-folder-changed = The project folder `{ $folder }` changed since the project was opened; close the project and open it again.
command-needs-read-folder-gone = The project folder `{ $folder }` is not there.
command-needs-read-project-closed = The project is no longer open.
# $why is the reason, in English.
command-needs-read-not-answered = The query was not answered: { $why }
# The same for an edit that needs sheets which are not open (#3038).
command-needs-edit-still-changing = Nothing was changed, because the project is still being read again after its files or open documents changed; try again in a moment.
command-needs-edit-not-read = Nothing was changed, because the sheets of the project were not read: { $why }
command-needs-edit-behind-files = Nothing was changed, because files in `{ $folder }` changed while the project stayed open as it was; close the project and open it again.
command-needs-edit-sheet-behind-switch = Nothing was changed, because `{ $file }` is open as it was before the branch switch: it was not read again; close the document, or reload it from disk.
# $sheets is each sheet's path in backticks with the word for why it was not
# read, as in `unread_sheets`.
command-needs-read-sheets-unread = The query was not answered, because these sheets of the project were not read: { $sheets }.
# An export that would have joined documents of two states of its project
# (#4445). $file is the document concerned, in backticks as above.
command-needs-export-still-changing = Nothing was written, because `{ $file }` is still being read again after a branch switch or a reload from disk; try again in a moment.
command-needs-export-behind-files = Nothing was written, because `{ $file }` changed on disk while the project stayed open as it was; close the project and open it again.
command-needs-export-sheet-behind-switch = Nothing was written, because `{ $file }` is open as it was before the branch switch and was not read again; close the document, or reload it from disk.
command-needs-export-project-closed = Nothing was written, because the project `{ $file }` is no longer open.
command-needs-export-agreed-before = Nothing was written, because the branch changed after this command was sent, and the file at `{ $file }` may not be the one you agreed to replace; look at it and send the command again.
# The same for a change of documents; the last one is for a list in a dialog
# that was made before.
command-needs-change-still-changing = Nothing was changed, because `{ $file }` is still being read again after a branch switch or a reload from disk; try again in a moment.
command-needs-change-behind-files = Nothing was changed, because `{ $file }` changed on disk while the project stayed open as it was; close the project and open it again.
command-needs-change-sheet-behind-switch = Nothing was changed, because `{ $file }` is open as it was before the branch switch and was not read again; close the document, or reload it from disk.
command-needs-change-project-closed = Nothing was changed, because the project `{ $file }` is no longer open.
command-needs-change-read-before = Nothing was changed, because `{ $file }` was read before a branch switch or a reload from disk; read the project again first.
# The same for a command that carries ids its caller chose from an earlier
# answer: they may stand for something else now.
command-needs-choice-still-changing = Nothing was changed, because `{ $file }` is still being read again after a branch switch or a reload from disk; check again in a moment and choose from the new answer.
command-needs-choice-behind-files = Nothing was changed, because `{ $file }` changed on disk while the project stayed open as it was; close the project and open it again, then check again.
command-needs-choice-sheet-behind-switch = Nothing was changed, because `{ $file }` is open as it was before the branch switch and was not read again; close the document, or reload it from disk, then check again.
command-needs-choice-read-before = Nothing was changed, because `{ $file }` was read before a branch switch or a reload from disk; check again and choose from the new answer.
command-needs-choice-switch-running = Nothing was changed on `{ $file }`, because a branch switch was running; check again once it has ended and choose from the new answer.
# The same for an edit at a point or a pin.
command-needs-place-read-before = Nothing was changed, because `{ $file }` changed with a branch switch after the points or pins of this edit were read; read the document again and take them from there.
# A copy whose next free designators were read before a change of the project.
command-needs-paste-numbers = Nothing was placed, because the designators in use in the project of `{ $file }` are not read as they are now; try again in a moment.
# A Save As that waited while the files changed: another one may have the name
# picked.
command-needs-save-as-picked-before = Nothing was written, because a branch switch changed the files after `{ $file }` was picked; choose Save As again.
# The same for a command that replaces its target.
command-needs-save-as-asked-before = Nothing was changed, because a branch switch changed the files after this command was sent, and `{ $file }` may be another file now; look at it again and send the command again to replace it.
