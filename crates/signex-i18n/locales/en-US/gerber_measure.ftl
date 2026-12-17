# Measure on the Gerber Viewer's board (#3310, mockup row 193c). Lengths
# arrive formatted in the toolbar's unit; $unit is that unit's label.

## The toolbar button and the measure bar.
gerber-measure-tool = Measure
gerber-measure-tool-tip = Measure on the board ({ $key })
gerber-measure-mode-point = Point to point
gerber-measure-mode-object = Object to object
gerber-measure-snap = Snap to centres and edges
gerber-measure-snap-tip = Snap to the centres and edges of pads and holes and to track corners, on visible layers only
gerber-measure-clear-all = Clear all
gerber-measure-done = Done
gerber-measure-hint-point-first = Click the first point.
gerber-measure-hint-point-second = Click the second point, or right-click to cancel.
gerber-measure-hint-object-first = Click the first object. Planes cannot be picked: pick a pad or a track in them.
gerber-measure-hint-object-second = Click the second object, or right-click to cancel.

## The Measurements list in the right column.
gerber-measure-title = Measurements
gerber-measure-empty = Nothing measured yet. Click two points on the board.
gerber-measure-name = M{ $number }
gerber-measure-row-points = { $distance } { $unit }
gerber-measure-row-objects = { $first } ↔ { $second }
gerber-measure-row-objects-gap = { $first } ↔ { $second } · gap { $gap } { $unit }
gerber-measure-live = dX { $dx } · dY { $dy } · { $distance } { $unit } · { $angle }
gerber-measure-label-gap = gap { $gap } { $unit }
# A pinned dimension's label: its name and its value, "M1 2.540 mm".
gerber-measure-label = { $name } { $value }
# A row's head, "M1 · Point to point"; $mode is the mode's name.
gerber-measure-row-head = { $name } · { $mode }
gerber-measure-row-ends = { $from } → { $to }
gerber-measure-kept = Kept in this tab only. Nothing is written to a file.
gerber-measure-details = { $name } details
# The row's trash button removes that row. The Delete key removes the
# selected row, which may be another, so the tip names no key.
gerber-measure-remove-tip = Remove this measurement

## The readout in the board's top-left corner.
gerber-measure-readout-live = Live
gerber-measure-readout-centres = Centres

## The names of the points and objects measured. $name is a pin such as
## J1-1, or what the object is.
gerber-measure-end = { $name } · { $xy }
gerber-measure-pin = { $component }-{ $pad }
gerber-measure-subject-centre = { $name } centre
gerber-measure-subject-corner = { $name } corner
gerber-measure-subject-edge = { $name } edge
gerber-measure-subject-free = Free point

## The selected measurement's facts, and what Copy puts on the clipboard.
gerber-measure-fact-from = From
gerber-measure-fact-to = To
gerber-measure-fact-dx = dX
gerber-measure-fact-dy = dY
gerber-measure-fact-distance = Distance
gerber-measure-fact-angle = Angle
gerber-measure-fact-gap = Edge to edge
gerber-measure-fact-centres = Centre to centre
gerber-measure-fact-object-a = First object
gerber-measure-fact-object-b = Second object
gerber-measure-angle = { $degrees }°
gerber-measure-no-centre = No centre
gerber-measure-copy = Copy
gerber-measure-delete = Delete

## measure_gerber, as its refusals.
gerber-measure-command-bad-mode = Gerber Viewer: mode must be point or object.
gerber-measure-command-bad-clear = Gerber Viewer: clear must be all or selected.
