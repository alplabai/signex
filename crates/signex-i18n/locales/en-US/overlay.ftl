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

# Badge over the canvas of a sheet written by a newer Signex, which opens
# read-only.
overlay-read-only-badge = Read-only: written by a newer { -brand-name }

# Over a window that a dialog in its own window has locked.
overlay-locked-window-hint = A dialog is open: click to show it, Esc to cancel

# Tooltip of the read-only badge: why the sheet cannot be edited and what to
# do about it.
overlay-read-only-badge-tooltip = This sheet was saved by a newer { -brand-name }. Edits are off so nothing it wrote is lost. Update { -brand-name } to edit it.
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
