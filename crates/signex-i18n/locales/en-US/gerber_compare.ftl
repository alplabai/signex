## The Gerber Viewer's Compare with board (mockup row 193d, #3311): the
## compare bar, the board row, the differences list, its detail and the
## layer matching. $board is a board file name, $file a package file name.

gerber-compare-tool = Compare with board
gerber-compare-tool-tip = Draw the source board over the files and list what differs

## The compare bar under the toolbar.
gerber-compare-bar-comparing = Comparing with { $board }
gerber-compare-bar-reading = Reading the board and comparing
gerber-compare-bar-saved = saved { $time }
gerber-compare-bar-tolerance = Tolerance
gerber-compare-bar-tolerance-tip = How far shapes may differ before a row is made. Press Enter to apply.
gerber-compare-bar-overlay = Board overlay
gerber-compare-bar-overlay-tip = Show or hide the board over the files (B)
gerber-compare-bar-differences-only = Differences only
gerber-compare-bar-differences-only-tip = Fade the Gerber layers so the marks stand out
gerber-compare-bar-again = Compare again
gerber-compare-bar-again-tip = Read the board from disk again and compare
gerber-compare-bar-stop = Stop comparing

## The prompt when no board is found, and a board that cannot be read. $why
## is the system's reason.
gerber-compare-pick-not-found = The board { $board } was not found.
gerber-compare-pick-unknown = These files do not say which board they came from.
gerber-compare-pick-button = Pick a board…
gerber-compare-pick-title = Pick the board to compare with
gerber-compare-failed-read = Gerber Viewer: the board { $board } could not be read ({ $why }); nothing was compared.
gerber-compare-failed-parse = Gerber Viewer: { $board } is not a board { -brand-name } can read ({ $why }); nothing was compared.
# #4383: a TrueType string's outlines are not drawn yet (the project's
# fonts are still being read, or the outlines are not worked out), so its
# copper and legend cannot be compared.
gerber-compare-failed-fonts = Gerber Viewer: { $board } has strings in a TrueType font whose outlines are not drawn yet, so nothing was compared.
# #4408: a board in no open project has no project fonts, so its TrueType
# strings would be compared as stroke text.
gerber-compare-failed-no-project = Gerber Viewer: { $board } is in no open project, so its strings in a TrueType font cannot be drawn and nothing was compared. Open its project, then compare again.
# #4012: the board's copper cannot be drawn; $pours is the list of
# fab-outputs-pour-not-filled items.
gerber-compare-failed-pours = Gerber Viewer: the copper of { $count } pour(s) of { $board } could not be computed, so nothing was compared: { $pours }. Fix each pour, then compare again.
# #4211: the same for solid zones; $zones is the list of
# fab-outputs-zone-not-held items.
gerber-compare-failed-zones = Gerber Viewer: the copper of { $count } solid zone(s) of { $board } could not be computed, so nothing was compared: { $zones }. Delete each zone by its id with signex-cli (delete_selection), or correct its corners in the board file, then compare again.
# #4288: the same for pads whose shape cannot be built; $pads is the list
# of drc-note-pad-unbuildable-item items.
gerber-compare-failed-pads = Gerber Viewer: the shape of { $count } pad(s) of { $board } cannot be built, so nothing was compared: { $pads }. Correct each pad's shape, or delete the pad, then compare again.
# #4328: the same for mask or paste openings that cannot be built; $openings
# is the list of fab-outputs-opening-unbuildable-item items.
gerber-compare-failed-openings = Gerber Viewer: { $count } mask or paste opening(s) of { $board } cannot be built, so nothing was compared: { $openings }. Reduce the shrink of each opening's expansion, then compare again.
# #4216: the same for copper on a layer name this build does not know;
# $items is the list of fab-outputs-unknown-layer-item items.
gerber-compare-failed-unknown-layers = Gerber Viewer: { $count } copper item(s) of { $board } are on a layer name this build does not know, so nothing was compared: { $items }. Move each to a layer { -brand-name } knows, or correct the layer name in the board file, then compare again.

## The blue banner when the board was saved after the package was written.
## $saved and $written are local times.
gerber-compare-stale = { $board } was saved at { $saved }, after this package was written ({ $written }). Most differences are edits made since.
gerber-compare-stale-hide = Hide

## The board row at the top of the layer list.
gerber-compare-board-row = Board: { $board }
gerber-compare-board-row-tip = The source board, drawn over the files. Keep-outs are pink. Press B to show or hide it.

## The differences tab, its filter chips and its rows.
gerber-compare-tab-differences = Differences { $count }
gerber-compare-chip-all = All
gerber-compare-chip-copper = Copper
gerber-compare-chip-drill = Drill
gerber-compare-chip-layers = Layers
gerber-compare-chip-not-readable = Not readable
gerber-compare-chip-mask-paste = Mask and paste
gerber-compare-chip-mask-paste-tip = Mask and paste differences stay out of the list until this is on, since small expansion changes can fill it
gerber-compare-kind-missing = Missing copper
gerber-compare-kind-missing-sub = On the board, not in the Gerber
gerber-compare-kind-extra = Extra copper
gerber-compare-kind-extra-sub = In the Gerber, not on the board
gerber-compare-kind-drill = Drill size mismatch
gerber-compare-kind-drill-sub = { $in_file } in the file, { $on_board } on the board
gerber-compare-kind-unmatched = Unmatched layer
gerber-compare-kind-unreadable = Not readable
gerber-compare-kind-unreadable-sub = The reader could not build it; not counted as missing
gerber-compare-list-none = No differences at this tolerance.
gerber-compare-list-filtered = No differences match the filter.

## The detail under the list.
gerber-compare-detail-zoom = Zoom to
gerber-compare-detail-show = Show on board
gerber-compare-detail-pick = Pick a board layer…
gerber-compare-row-file = File
gerber-compare-row-layer = Layer
gerber-compare-row-board-layer = Board layer
gerber-compare-row-net = Net
gerber-compare-row-pin = Pin
gerber-compare-row-at = At
gerber-compare-row-where = Where
gerber-compare-row-in-file = In the file
gerber-compare-row-on-board = On the board
gerber-compare-row-difference = Difference
gerber-compare-row-source = In the file at
gerber-compare-row-result = Result
gerber-compare-val-nothing = nothing
gerber-compare-val-copper = copper
gerber-compare-val-no-net = none (no X2 net)
gerber-compare-val-keepout = inside a board keep-out
gerber-compare-val-difference = { $delta } { $unit } (over { $tolerance } { $unit } tolerance)
gerber-compare-val-pin = { $reference } pin { $pin }
gerber-compare-val-at = { $x }, { $y } { $unit }
gerber-compare-val-no-match = no match
gerber-compare-val-drawn = drawn, not compared
gerber-compare-val-unreadable = an object the reader could not build
# What the object is and its size; lengths arrive in the toolbar's unit.
gerber-compare-row-what = What
gerber-compare-row-ends = From → to
gerber-compare-val-track = Track { $width } wide, { $length } { $unit } long
gerber-compare-val-track-length = Track { $length } { $unit } long
gerber-compare-val-pad = Pad { $width } × { $height } { $unit }
gerber-compare-val-region = Region { $width } × { $height } { $unit }
gerber-compare-val-hole = Hole { $size } { $unit }
gerber-compare-val-hole-unknown = Hole, size unknown
# A track's two ends, each a pin such as "U1 pin 5" or "no pad".
gerber-compare-val-ends = { $from } → { $to }
gerber-compare-val-no-pad = no pad

## The cards and words over the board.
gerber-compare-count = { $count ->
    [one] { $count } difference
   *[other] { $count } differences
}
gerber-compare-legend-board = Board
gerber-compare-legend-keepout = Keep-out
# A board keep-out's label; $number counts from 1, $layers names the copper it keeps clear.
gerber-compare-keepout-label = Keep-Out K{ $number } · { $layers }
gerber-compare-keepout-top = Top
gerber-compare-keepout-bottom = Bottom
gerber-compare-keepout-inner = Inner

## Layer matching: each file and the board layer it is compared with.
gerber-compare-match-title = Layer matching
gerber-compare-match-count = { $matched } of { $total } files matched
gerber-compare-match-not-compared = Not compared
gerber-compare-match-change = Change
gerber-compare-match-same = same
gerber-compare-match-drawing = drawing
gerber-compare-match-pick-head = Compare { $file } with
gerber-compare-match-drawing-choice = Leave as a drawing
gerber-compare-match-automatic = Match by its file function
