# Canvas overlays.

# Placement Paused banner: Esc resumes placing without the panel edits.
overlay-placement-paused-esc-hint = Esc back to placing

## Graphite views (#2225)
overlay-placement-paused-title = Placement Paused
overlay-placement-paused-body = Editing properties in the panel.

## Command palette (#2057)
# Key caps of the palette's hint line.
palette-key-esc = Esc
palette-key-enter = Enter
# Row that opens a panel. { $panel } is the panel's name.
palette-open-panel = Open Panel: { $panel }
# An installed extension's command in the palette and the keyboard
# shortcuts: { $extension } is the extension's name, { $command } the
# command's own label.
extension-command-label = { $extension }: { $command }
# A shortcut kept for an extension command no installed extension adds:
# { $command } is the command id. The binding stays and does nothing.
extension-command-unavailable = { $command } (unavailable: extension not installed)

## Command palette. The group headings are shown in capitals, so they are
## written in capitals here.
overlay-palette-group-commands = COMMANDS
overlay-palette-group-components = COMPONENTS
overlay-palette-group-nets = NETS
overlay-palette-group-sheets = SHEETS
overlay-palette-group-files = FILES
overlay-palette-group-rules = RULES
# A design rule row's limit: $value is the limit as written in the rule text
# (a number with its unit, "0.50mm"); $bound is "min" for a lower limit and
# "max" for an upper one.
overlay-palette-rule-limit = { $value } { $bound ->
    [min] min
   *[max] max
}
# Shown when nothing matches the typed query.
overlay-palette-no-results = No results
# Placeholder of the search field of a palette opened in its own window.
overlay-palette-window-search = Search files, symbols, commands…
# Footer note: matches beyond the rows shown. $count is a whole number.
overlay-palette-more-results = { $count } more results — refine query
# Footer note when every match is shown: how many rows matched. $count is a
# whole number.
overlay-palette-result-count = { $count ->
    [one] 1 result
   *[other] { $count } results
}
# Footer key hints: the arrow keys move the selection, Enter runs it.
overlay-palette-navigate = Navigate
overlay-palette-run = Run

## Hover card of a placed symbol: the field names under its designator
overlay-symbol-card-value = Value
overlay-symbol-card-footprint = Footprint
overlay-symbol-card-library = Library
overlay-placement-paused-resume = Resume Placement

## Hover card of a net
# $class is the name of the net's net class.
overlay-net-card-class = Class: { $class }
# The card lists a few pins; $count is how many more it leaves out, a whole
# number.
overlay-net-card-more = +{ $count } more
# Pill beside the net's name: how many pins the net has; $count is a whole
# number.
overlay-net-card-pin-count =
    { $count ->
        [one] { $count } pin
       *[other] { $count } pins
    }
# A hovered Differential Pair directive (#3397): $pair is the pair's name,
# $positive and $negative its two nets, e.g. "Differential pair USB ·
# USB_P / USB_N".
overlay-net-card-pair = Differential pair { $pair } · { $positive } / { $negative }
# A hovered Differential Pair directive the netlist makes no complete pair
# from (no pair suffix, a class that does not pair by it, a missing half).
overlay-net-card-pair-unnamed = Differential pair
# A hovered Net Parameters directive; $class is the net class it sets.
overlay-net-card-parameters = Net Parameters · { $class }
overlay-net-card-parameters-no-class = Net Parameters

# Badge over the canvas of a sheet written by a newer Signex, which opens
# read-only.
overlay-read-only-badge = Read-only: written by a newer { -brand-name }

# Over a window that a dialog in its own window has locked.
overlay-locked-window-hint = A dialog is open: click to show it, Esc to cancel

# Tooltip of the read-only badge: why the sheet cannot be edited and what to
# do about it.
overlay-read-only-badge-tooltip = This sheet was saved by a newer { -brand-name }. Edits are off so nothing it wrote is lost. Update { -brand-name } to edit it.
# The read-only badge of a library device sheet opened from a device sheet
# symbol (#3511, mockup row 230 state 4), and its tooltip. $library is the
# library's name.
overlay-read-only-badge-library = Read-only: library device sheet ({ $library })
overlay-read-only-badge-library-tooltip = This sheet belongs to the { $library } library and is shared by every project that places it. Edit it in the library.
# Key hint above the in-place text editor, shown for its first few uses.
overlay-text-edit-hint = Enter apply · Esc cancel
# The same hint on a part's field that has a next field to Tab to.
overlay-text-edit-hint-next-field = Enter apply · Esc cancel · Tab next field
# The agent approval line at the bottom of the window (#2274): an agent's
# request waits for the person's answer without a dialog. $client is the
# agent's name or process, $command the command id, $document the document's
# name.
overlay-agent-approval = Agent { $client } wants to { $command } { $document }
overlay-agent-approval-allow = Allow
overlay-agent-approval-allow-session = Allow for this session
overlay-agent-approval-deny = Deny
# How many more requests wait behind the one shown.
overlay-agent-approval-more = +{ $count } waiting
# An agent that gave no name, by its process id.
overlay-agent-approval-pid = pid { $pid }
# An agent that gave no name and no process id.
overlay-agent-approval-unnamed = an agent
# The Messages line when an agent's request starts to wait; $seconds is the
# time it waits before it is refused.
overlay-agent-approval-asked = Agent { $client } wants to { $command } { $document }: answer Allow, Allow for this session or Deny at the bottom of the window. It is refused after { $seconds } s.
# The rich text note editor over the sheet (#1114, mockup row 203). Its title
# names the sheet file and the note's position in mm.
overlay-rich-note-title = Typst · { $sheet } note at { $x }, { $y }
# Above the live preview: the width the note draws at, in mm.
overlay-rich-note-preview = As drawn on the sheet · { $width } mm wide
overlay-rich-note-compile-ms = { $ms } ms
overlay-rich-note-compiling = Compiling…
# The first compile error, under the source: its line and the compiler's words.
overlay-rich-note-error = Line { $line }: { $message }
# The key hint under the editor; $apply and $click are this OS's key names.
overlay-rich-note-hint = { $apply } apply · Esc cancel · links open on { $click }
overlay-rich-note-apply = Apply
overlay-rich-note-cancel = Cancel
# The toolbar: each wraps the selection in Typst markup.
overlay-rich-note-wrap-bold = Bold
overlay-rich-note-wrap-italic = Italic
overlay-rich-note-wrap-heading = Heading
overlay-rich-note-wrap-list = List
overlay-rich-note-wrap-math = Math
overlay-rich-note-wrap-link = Link
overlay-rich-note-wrap-table = Table
# A Messages line: a rich note whose source does not compile. The sheet keeps
# its last good drawing with a red corner mark.
overlay-rich-note-compile-error = The rich text note at { $x }, { $y } does not compile: line { $line }: { $message }
# A Messages line, once per note: a rich note is not drawn because notes
# that did not finish compiling still hold every compile slot.
overlay-rich-note-compile-busy = The rich text note at { $x }, { $y } is not drawn yet: notes that did not finish compiling hold every compile slot, and it compiles once one ends
# A Messages line: a note's link did not open.
overlay-rich-note-link-failed = The link { $target } did not open: { $why }
# Why a note's link is not opened: a Messages line or a command's refusal.
# $target is the link as the note writes it; $extensions lists the file name
# extensions a link opens.
overlay-rich-note-link-not-a-link = `{ $target }` is neither a web address nor a file of the project
overlay-rich-note-link-leaves-project = `{ $target }` leaves the project folder
overlay-rich-note-link-not-viewable = `{ $target }` is not a document or picture a note opens (it opens { $extensions })
overlay-rich-note-link-missing = `{ $target }` is not in the project folder
overlay-rich-note-link-symlink = `{ $target }` is a link to another file or folder, which a note does not open
overlay-rich-note-link-outside-project = `{ $target }` leads outside the project folder
overlay-rich-note-link-not-a-file = `{ $target }` is not a file
overlay-rich-note-link-executable = `{ $target }` is marked as a program, which a note does not open
overlay-rich-note-link-not-its-type = `{ $target }` does not hold the kind of file its name says, which a note does not open
# The refusal of apply_rich_note_edit from a CLI or agent call without
# `source`: such a call never takes the person's typing in the editor.
overlay-rich-note-needs-source = `apply_rich_note_edit` needs the operand `source`, the note's full text; a command never applies the typing in the note editor
# A Messages line after a PDF export: rich notes whose compile was stopped at
# its time limit, or not started while earlier ones still ran, are printed as
# their Typst source. $count is how many.
overlay-rich-note-export-unfinished = { $count ->
    [one] PDF export: a rich text note did not finish compiling and was printed as its source
   *[other] PDF export: { $count } rich text notes did not finish compiling and were printed as their source
}
# A Messages line, once per Print Preview layout: rich notes on the pages
# drawn so far are shown as their Typst source because their compile was
# stopped or not started. $count is how many.
overlay-rich-note-preview-unfinished = { $count ->
    [one] Print Preview: a rich text note is shown as its source because it did not finish compiling
   *[other] Print Preview: { $count } rich text notes are shown as their source because they did not finish compiling
}
# The Undo of a shell toast (#3350, mockup row 208). It names no key: the
# edit was made away from the history it steps.
overlay-toast-undo = Undo
# The link of the toast a board made from the project setup shows (#3475).
overlay-toast-change = Change…
overlay-toast-change-tip = Open the project's rules
# A grip or handle drag (a resize, a Bezier point, an image box, a timing
# scale) was released after the object it held was deleted by another edit:
# the drop changed nothing.
overlay-grip-drop-gone = Grip drop not applied: the object was deleted while its grip was held
# Another edit changed what the grip drag changes (a moved corner, a moved
# point, a polygon with another vertex count, another scale) while the grip
# was held: the drop changed nothing.
overlay-grip-drop-changed = Grip drop not applied: the object was changed while its grip was held
