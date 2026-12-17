## Remove Unused Pad Shapes and Restore Pad Shapes (#3499).

# Messages line per copper layer after a run; $tool is its menu name,
# $layer the layer, $vias and $pads the rings it took off or put back.
pcb-board-tool-pad-shapes = { $tool }, { $layer }: { $vias } via rings, { $pads } pad rings
# $count locked vias and pads of locked parts the run left as they are.
pcb-board-tool-pad-shapes-locked = { $tool }: { $count } locked vias or pads left as they are
# $count vias and pads whose net's copper could not be read, left as they are.
pcb-board-tool-pad-shapes-unreadable = { $tool }: { $count } vias or pads left as they are, as the copper of their net could not be read
pcb-pad-shapes-remove-title = Remove Unused Pad Shapes
pcb-pad-shapes-restore-title = Restore Pad Shapes
# $board is the board's tab name.
pcb-pad-shapes-subtitle = On { $board }
pcb-pad-shapes-remove-intro = Takes the copper ring off vias and through-hole pads on the layers where nothing of their net connects. The plated hole and its clearance stay, and Restore Pad Shapes puts the rings back.
pcb-pad-shapes-restore-intro = Puts back the removed rings of vias and through-hole pads.
pcb-pad-shapes-scope = Scope
pcb-pad-shapes-scope-board = Whole board
pcb-pad-shapes-scope-selection = Selection
pcb-pad-shapes-scope-nets = Chosen nets
pcb-pad-shapes-kinds = Items
pcb-pad-shapes-kinds-vias = Vias
pcb-pad-shapes-kinds-pads = Through-hole pads
pcb-pad-shapes-kinds-both = Both
pcb-pad-shapes-outer = Include outer layers (vias)
pcb-pad-shapes-nets = Nets
pcb-pad-shapes-no-nets = The board has no nets
# Restore's layer pick; none ticked is every layer.
pcb-pad-shapes-layers = Layers (none ticked: every layer)
pcb-pad-shapes-preview-remove = Rings that would be removed
pcb-pad-shapes-preview-restore = Rings that would be put back
pcb-pad-shapes-col-layer = Layer
pcb-pad-shapes-col-vias = Vias
pcb-pad-shapes-col-pads = Pads
pcb-pad-shapes-nothing-remove = Nothing to remove: every ring in scope is in use, locked or removed already
pcb-pad-shapes-nothing-restore = No removed ring in scope
pcb-pad-shapes-footer-note = One undo step
pcb-pad-shapes-cancel = Cancel
# $count is the number of rings.
pcb-pad-shapes-remove-ok = Remove { $count }
pcb-pad-shapes-restore-ok = Restore { $count }
pcb-pad-shapes-read-only = The board is open read-only, so nothing can change
pcb-pad-shapes-stale = The board changed; the preview was made again from it
# $reason is why the board engine refused the run.
pcb-pad-shapes-refused = Nothing changed: { $reason }
pcb-pad-shapes-board-gone = The board is no longer open, so nothing changed
