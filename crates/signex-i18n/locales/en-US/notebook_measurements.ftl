# Design Notebook measurements (mockup row 199): the timeline of a net, part or pin in
# the notebook's margin lane, the card of a stale attachment, and the status strip's
# measurement counts.

## Timeline
notebook-timeline-title = Timeline
# The tabs of the timeline: what its readings were taken on.
notebook-timeline-target-net = Net { $name }
notebook-timeline-target-part = Part { $name }
notebook-timeline-target-pin = Pin { $name }
# Over the chart: the limit and the calculated value, with their unit.
notebook-timeline-limit = limit { $value }
notebook-timeline-computed = computed { $value }
# In a reading's first line: the design revision and the board serial.
notebook-timeline-rev = rev { $rev }
notebook-timeline-board = board { $board }
notebook-timeline-fail = fail, limit { $limit }
# A reading taken with another value of a part than the schematic holds now.
notebook-timeline-stale = stale: taken with { $part } { $was }
notebook-timeline-empty = No readings of { $name } yet.
notebook-timeline-summary =
    { $readings ->
        [one] 1 reading
       *[other] { $readings } readings
    } · { $fails } fail · { $stale } stale
# A link under the list: write it as a CSV file.
notebook-timeline-export = export CSV
notebook-timeline-export-title = Export the timeline as CSV
notebook-timeline-exported = Design Notebook: the timeline was written to { $path }
notebook-timeline-export-failed = Design Notebook: the timeline could not be written to { $path }: { $why }
# Another target tab or quantity was picked and the compile reading it has
# not landed yet. $quantity is "none" when no quantity was picked.
notebook-timeline-export-unread = Design Notebook: the timeline's target or quantity is still being read; export again when it shows { $quantity ->
        [none] { $target }
       *[other] { $quantity } of { $target }
    }.
notebook-timeline-close = Close

## Stale attachment
notebook-stale-title = { $name } is stale
notebook-stale-why = a part it depends on changed after it was taken
notebook-stale-taken = Taken { $date }
notebook-stale-taken-rev = Taken { $date }, rev { $rev }
notebook-stale-changed = Changed { $part } { $was } → { $now }
notebook-stale-gone = Changed { $part } { $was } → no longer in the design
# Followed by the ids of the readings taken with the attachment.
notebook-stale-also = Also stale
notebook-stale-remeasure = Re-measure…
notebook-stale-mark-valid = Mark still valid
notebook-stale-show-change = Show change
notebook-stale-note = Each attachment stores the values of the parts named in its target when it was added.

## Status strip
# The failing readings, after the block counts (Q27: readings are not
# counted again beside the Measurement blocks).
notebook-strip-fail = { $fail } fail
notebook-strip-stale-attachments =
    { $count ->
        [one] 1 stale attachment
       *[other] { $count } stale attachments
    }

## Rows and failing measurements (#3096, #3097)
# After a reading's id when its block holds several readings: its row in the block.
notebook-timeline-row = row { $row }
# The title of the Issue a failing Measurement opens, from its failing row.
notebook-failing-above = { $quantity } above limit
notebook-failing-below = { $quantity } below limit
# In Messages when the notebook tab wrote that Issue into the notebook text.
notebook-failing-opened = Design Notebook: { $measurement } fails, so { $issue } was opened after it (written on Save)

## One quantity at a time (#3390)
# In the timeline header's quantity pick list: readings whose block names no quantity.
notebook-timeline-quantity-unnamed = unnamed quantity

## Chart axes (#3469)
# A reading date under the timeline chart: $month is 1 to 12, $day the day of the month.
notebook-timeline-date = { $month ->
        [1] Jan
        [2] Feb
        [3] Mar
        [4] Apr
        [5] May
        [6] Jun
        [7] Jul
        [8] Aug
        [9] Sep
        [10] Oct
        [11] Nov
       *[12] Dec
    } { $day }
