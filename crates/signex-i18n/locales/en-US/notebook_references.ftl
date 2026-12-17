# Design Notebook references (mockup rows 196 and 197): the hover card of a
# reference, the stale causes and their fixes, the @ picker, the schematic's
# Notebook badges and their card, and Properties > Design notes.

## Hover card facts
notebook-card-footprint = Footprint
notebook-card-sheet = Sheet
notebook-card-sheets = Sheets
notebook-card-nets = Nets
notebook-card-net = Net
notebook-card-parts = Parts
notebook-card-connected = Connected
notebook-card-variants = Variants
notebook-card-used-in = Used in
notebook-card-last-measured = Last measured
notebook-card-fitted-all = Fitted in all { $count }
notebook-card-fitted-some = Fitted in { $count } of { $total }
notebook-card-uses = { $count ->
        [one] 1 use
       *[other] { $count } uses
    }
notebook-card-pin-of = Pin { $pin } of { $part }
notebook-card-net-summary = Net · { $pins ->
        [one] 1 pin
       *[other] { $pins } pins
    } on { $sheets ->
        [one] 1 sheet
       *[other] { $sheets } sheets
    }

## A stale reference: amber, a warning glyph and a wavy underline.
notebook-card-stale-title = Reference out of date
notebook-card-stale-renamed = { $old } was renamed to { $new } in the schematic
notebook-card-stale-deleted = { $name } is not in the design
notebook-card-stale-missing-pin = No pin { $pin } on { $part }
notebook-card-same-part = Same part, { $value }

## Card actions and fixes
notebook-action-cross-probe = Cross-probe
notebook-action-open-sheet = Open sheet
notebook-action-timeline = Timeline
notebook-action-highlight-net = Highlight net
notebook-action-copy-reference = Copy reference
notebook-action-show-in-source = Show in source
notebook-action-update-all = Update all { $count } stale…
notebook-action-update-to = Update to { $name }
notebook-action-remove-reference = Remove reference
notebook-action-keep-as-text = Keep as plain text
notebook-action-pick-pin = Pick another pin

## The status bar of the notebook
notebook-ref-summary-ok = { $count ->
        [one] 1 reference · all resolve
       *[other] { $count } references · all resolve
    }
notebook-ref-summary-stale = { $count ->
        [one] 1 reference
       *[other] { $count } references
    } · { $stale } stale

## The @ picker
notebook-picker-empty = No part, pin or net matches

## Notebook badges on the schematic and their hover card
notebook-badge-card-title = { $name } · { $count ->
        [one] 1 block
       *[other] { $count } blocks
    }
notebook-badge-tone-notes = Notes and calculations only
notebook-badge-tone-pass = All measurements pass
notebook-badge-tone-open-issue = An issue is open
notebook-badge-tone-failing = A measurement fails
notebook-badge-tone-hazard = A hazard is open
notebook-badge-card-hint = Click opens the notebook at the first block · Alt+click lists every block

## Properties > Design notes
properties-section-design-notes = Design notes
notebook-design-notes-open = Open in notebook

## Messages lines
notebook-ref-copied = Copied { $reference }
notebook-ref-needs-tab = This opens in the Design Notebook tab.
notebook-ref-open-first = Open { $file } in the Design Notebook first: a fix edits the notebook, which is written on Save.
notebook-ref-open-at = Design Notebook: { $file }, line { $line }

## Commands: why a notebook reference command is refused. $value is what
## was given, $file a notebook file inside notebook/, $name a reference.
notebook-ref-cmd-moved = the notebook read moved to another project before it landed; ask again
notebook-ref-cmd-unreadable = the project's notebook could not be read
notebook-ref-cmd-no-notebook = the project has no Design Notebook (no notebook/ folder)
notebook-ref-cmd-no-design = the project's design could not be read whole, so no reference is checked
notebook-ref-cmd-needs-name = needs the operand `name`: a designator, a pin (`U3.3`) or a net
notebook-ref-cmd-not-a-pin = `{ $value }` is not a pin: write it as `U3.3`
notebook-ref-cmd-bad-kind = `kind` is `component`, `pin` or `net`, not `{ $value }`
notebook-ref-cmd-bad-limit = `limit` is a count above 0, not `{ $value }`
notebook-ref-cmd-part-or-net = name a `part` or a `net`, not both
notebook-ref-cmd-update-needs-to = `update` needs the operand `to`: the reference is not renamed
notebook-ref-cmd-pick-needs-pin = `pick_pin` needs the operand `pin`
notebook-ref-cmd-bad-fix = `fix` is `update`, `remove`, `keep_text`, `pick_pin` or `update_all`, not `{ $value }`
notebook-ref-cmd-no-file = the notebook has no file `{ $file }`
notebook-ref-cmd-not-used = `{ $file }` does not use { $name }

## The @ picker at the cursor (#3100, mockup row 195)
# The group after the parts.
notebook-picker-pins-and-nets = Pins and nets
# A part's footprint or sheet after its value: "· 0402", "· power".
notebook-picker-detail = · { $detail }
## g3c: the References panel's groups (#3095, mockup row 196). $count is
## how many references a group holds; $names the ones a long group does
## not list, comma separated.
notebook-ref-group-stale = Stale · { $count }
notebook-ref-group-parts = Parts · { $count }
notebook-ref-group-pins = Pins · { $count }
notebook-ref-group-nets = Nets · { $count }
notebook-ref-group-more = + { $names }
## Beside a row's name: why it is stale, or a net's pin count.
notebook-ref-row-renamed = now { $name }
notebook-ref-row-deleted = not in the design
notebook-ref-row-missing-pin = no pin { $pin } on { $part }
notebook-ref-row-pins = { $count ->
        [one] 1 pin
       *[other] { $count } pins
    }
## g3c: Update all on a stale card in the notebook tab (#3094), in
## Messages: each stale reference, then how many uses changed.
notebook-ref-update-all-renamed = Update all: { $old } becomes { $new }
notebook-ref-update-all-left = Update all: { $name } waits for a choice on its card
notebook-ref-update-all-done = { $count ->
        [one] Updated 1 use; written on Save
       *[other] Updated { $count } uses; written on Save
    }
## From the schematic to the notebook and back (#3090, #3092, mockup row 197)
# Messages: the block a badge named is no longer in the notebook file; the
# tab opens at its first body line. $block is the block's title.
notebook-ref-block-gone = Design Notebook: "{ $block }" is no longer at line { $line } or anywhere in the notebook; it opens at the start
# The strip over a sheet a cross-probe from the notebook opened.
notebook-probe-from = From Design Notebook
# $section is the title of the notebook section the cross-probe came from.
notebook-probe-section = · { $section }
notebook-probe-back = Back to notebook (Alt+←)
## A badge's Alt+click menu of its blocks (#3211, mockup row 197)
# Over the rows: the part or net and how many blocks name it.
notebook-badge-menu-title = { $name } · { $count ->
        [one] 1 block
       *[other] { $count } blocks
    }
## Block ids, results and owners (#3470, mockup rows 196 and 197)
# A badge card's title for a part with a value: "C15 · 22 µF · 2 blocks".
notebook-badge-card-title-value = { $name } · { $value } · { $count ->
        [one] 1 block
       *[other] { $count } blocks
    }
# Who owns a block, in Properties > Design notes.
notebook-block-owner = owner { $owner }
# A stale card's Part row: the stored id, shortened, and the part's value.
notebook-card-part = Part
notebook-card-same-part-id = same part, id { $id }
notebook-card-same-part-id-value = same part, id { $id }, { $value }
# A stale card's uses on the shown preview page out of all of them.
notebook-card-in-this-page = In this page
notebook-card-page-uses = { $shown } of { $count ->
        [one] 1 use
       *[other] { $count } uses
    }
# The status bar on a sheet: the notebook blocks about the one selected
# part, and the sheet's badges while they show.
notebook-status-selection-blocks = Selected { $name } · { $count ->
        [one] 1 notebook block
       *[other] { $count } notebook blocks
    }
notebook-status-badges = Notebook badges on · { $parts ->
        [one] 1 part
       *[other] { $parts } parts
    } and { $nets ->
        [one] 1 net
       *[other] { $nets } nets
    } carry notes on this sheet
