# Compare Board with Schematic (#2462): Project ▸ Compare Board with
# Schematic…, the board right-click menu and the palette.

compare-board-title = Compare Board with Schematic
# Subtitle: the root sheet, the board and when they were compared (local time).
compare-board-subtitle = { $schematic } ↔ { $board } · compared { $time }
# Subtitle while the first comparison is read.
compare-board-subtitle-reading = { $schematic } ↔ { $board }
compare-board-again = Compare again

# Kind chips (filter the rows); the count follows each.
compare-board-all = All
compare-board-kind-missing = Missing on board
compare-board-kind-extra = Extra on board
compare-board-kind-nets = Net differences
compare-board-kind-footprints = Footprint mismatches
compare-board-kind-values = Value changes
# Group rows of the table, in capitals.
compare-board-group-missing = MISSING ON BOARD
compare-board-group-extra = EXTRA ON BOARD
compare-board-group-nets = NET DIFFERENCES
compare-board-group-footprints = FOOTPRINT MISMATCHES
compare-board-group-values = VALUE CHANGES
compare-board-group-notes = NOTES

# Before the segmented control that sets every shown row.
compare-board-set-shown = Set shown rows:
compare-board-update-pcb = Update PCB
compare-board-update-schematic = Update schematic
compare-board-skip = Skip

compare-board-column-object = Object
compare-board-column-schematic = Schematic
compare-board-column-board = Board
compare-board-column-jump = Jump
compare-board-column-action = Action

compare-board-not-in-schematic = not in schematic
compare-board-not-on-board = not on board
# A pad on no net.
compare-board-no-net = no net
# Board side of a footprint that is on the board but not linked to its part.
compare-board-not-linked = not linked
# A part: its value and footprint.
compare-board-part = { $value } · { $footprint }
# One pin of a part.
compare-board-pin = { $part } pin { $pin }
# Jump links.
compare-board-jump-schematic = Schematic
compare-board-jump-board = Board

# What the chosen direction does to a row.
compare-board-action-add-to-board = Add to board
compare-board-action-link-footprint = Link to its part
compare-board-action-remove-from-board = Remove from board
compare-board-action-add-net = Add net
compare-board-action-remove-net = Remove net
compare-board-action-rename-net = Rename net
compare-board-action-move-pin = Move pin to net
compare-board-action-connect-pin = Connect pin
compare-board-action-disconnect-pin = Disconnect pin
compare-board-action-swap-footprint = Swap footprint
compare-board-action-take-footprint = Take board footprint
compare-board-action-set-value = Set value
compare-board-action-take-value = Take board value
compare-board-action-set-designator = Set designator
compare-board-action-take-designator = Take board designator
# Update schematic on an Extra on board row: the part goes on the root sheet,
# by the page's right edge, for the person to move.
compare-board-action-add-to-schematic = Add to schematic
# Update schematic on a Missing on board row: the part is deleted.
compare-board-action-remove-from-schematic = Remove from schematic
compare-board-action-skip = No change
# An Update PCB row that needs another row the user skipped.
compare-board-action-waits = Skipped: a row it needs is skipped
# Tooltips of a direction that cannot be chosen.
compare-board-unavailable-no-board-change = Update PCB has nothing to change for this row.
# Tooltips of an Update schematic that cannot be made on a Missing on board,
# Extra on board or pin row.
compare-board-take-board-not-annotated = The board designator is empty or holds ?.
# $designator: the board designator a schematic part already carries.
compare-board-take-duplicate-designator = A part of the schematic is already { $designator }. Link the footprint to it instead.
compare-board-take-no-root-sheet = The project's root sheet could not be read.
compare-board-take-shared-sheet = The sheet is placed more than once or reached by another open project, so the change would reach every placement.
compare-board-take-part-not-read = The part could not be read back from its sheet.
compare-board-take-locked = A part, wire or label this would delete is locked.
compare-board-take-pin-not-found = No pin of the part lands on this pad.
compare-board-take-several-pins = Several pins of the part land on this pad.
compare-board-take-pads-on-several-nets = The pin lists several pads, and the board puts them on different nets.
compare-board-take-pin-hidden = The pin is hidden, so no label can go on it.
compare-board-take-pin-wired = The pin's wire or label also connects other pins. Rewire it on its sheet.
# $net: the board's net, which the schematic has elsewhere.
compare-board-take-net-not-on-sheet = Net { $net } has no label on the pin's sheet. Place one there, then compare again.
# Tooltip of Update schematic on a footprint mismatch: it opens a dialog.
compare-board-assign-footprints-tip = Opens Assign Footprints with this part ticked. Pick the footprint there and apply.
# Messages line when Assign Footprints opened from a footprint mismatch could
# not tick the row's part; $part is its designator.
compare-board-assign-footprints-not-ticked = Assign Footprints did not tick { $part }: it cannot be edited here (its sheet is closed or read-only, its library is not open, or its row offers one footprint only).
compare-board-unavailable-no-schematic-change = Back Annotate has nothing to change for this row; the notes below say why.
# Why Update schematic cannot be chosen on a row with no schematic change.
compare-board-unavailable-link-on-board = The link is kept on the board, so the schematic has nothing to change. Update PCB links the footprint to its part.
compare-board-unavailable-net-labels = A net's name comes from the labels on the sheets. Rename or place them there, or take each of its pin rows to the schematic.
compare-board-unavailable-no-take = Comparing found no schematic change for this row; the notes below say why.
compare-board-unavailable-not-opted-in = Tick "Remove from schematic" first: a removal is opt-in per row.
# The tick a row that removes a part from the schematic needs before its
# Update schematic can be chosen; $part is the part's designator.
compare-board-remove-opt-in = Remove from schematic
compare-board-remove-opt-in-tip = Opt in to removing { $part } from its sheet
# The line under a row set to Update schematic: what Apply writes there.
compare-board-staged-designator = Staged: designator { $from } → { $to }
compare-board-staged-value = Staged: { $part } value { $from } → { $to }
compare-board-staged-add-part = Staged: { $part }, { $value }, { $footprint } goes on the root sheet by the page's right edge, its pins unconnected
compare-board-staged-remove-part = Staged: { $part } is deleted from its sheet
compare-board-staged-pin-net = Staged: { $part } pin { $pin } goes on net { $net }
compare-board-staged-pin-disconnected = Staged: { $part } pin { $pin } is disconnected

compare-board-export = Export report…
# Title of the save dialog.
compare-board-export-title = Export the comparison report
# Footer caption: how many changes go each way.
compare-board-footer = { $to_pcb } to PCB · { $to_schematic } to schematic
compare-board-footer-skipped = { $to_pcb } to PCB · { $to_schematic } to schematic · { $skipped } skipped
compare-board-footer-shown = { $shown } of { $total } shown · { $to_pcb } to PCB · { $to_schematic } to schematic
compare-board-footer-shown-skipped = { $shown } of { $total } shown · { $to_pcb } to PCB · { $to_schematic } to schematic · { $skipped } skipped
compare-board-close = Close
compare-board-apply = Apply { $count ->
    [one] 1 change
   *[other] { $count } changes
}

compare-board-in-sync-title = Board and schematic match
compare-board-in-sync-body = { $parts } parts, { $nets } nets and { $footprints } footprints compared. No differences.
compare-board-reading = Comparing the board with the schematic…
compare-board-filtered-empty = No rows of this kind.
compare-board-stale = The board or a sheet changed since this comparison. Compare again.

# The confirmation before Apply when a chosen row deletes from the board or
# a part from the schematic.
compare-board-confirm-title = Apply { $count ->
    [one] 1 change
   *[other] { $count } changes
}?
compare-board-confirm-removes = Removes { $object } from the board
compare-board-confirm-removes-net = Removes net { $net } from the board
compare-board-confirm-removes-from-schematic = Removes { $object } from the schematic
compare-board-confirm-cancel = Cancel
compare-board-confirm-apply = Apply

compare-board-not-in-project = The document in view is not part of a project.
compare-board-no-board = This project has no board to compare with.
compare-board-no-schematic = This project has no schematic to compare with.
compare-board-project-closed = The project is no longer open.
# Messages panel lines.
compare-board-failed = Compare Board with Schematic could not compare: { $why }
compare-board-refused = Compare Board with Schematic: nothing more was changed: { $why }
compare-board-disk-changed = { $path } changed on disk since the comparison. Compare again.
compare-board-schematic-refused = The schematic could not be updated, so the board change was taken back: { $why }
compare-board-schematic-refused-kept = The schematic could not be updated, and the board change could not be taken back, so the board keeps it: { $why }
compare-board-links-refused-kept = The board links could not be made, and the board change could not be taken back, so the board keeps it: { $why }
compare-board-done = Compare Board with Schematic: { $pcb } changes to { $board }, { $schematic } to the schematic.
compare-board-library-not-opened = Compare Board with Schematic: library { $library } could not be opened ({ $why }); its parts have no footprint.
compare-board-report-saved = Comparison report saved to { $path }.
compare-board-report-failed = The comparison report could not be written: { $why }
# Update schematic on a footprint row hands it to Assign Footprints; when that
# cannot open, Compare stays open and Messages says why.
compare-board-assign-open = Update schematic for { $designator }: Assign Footprints is already open. Close it and try again.
compare-board-assign-no-schematic = Update schematic for { $designator }: the project's schematic could not be found, so Assign Footprints did not open.
# A `check_board_against_schematic` or `apply_board_schematic_differences`
# run that answered nothing; $why is the reason in words.
compare-board-command-refused = Board against schematic did not run: { $why }
