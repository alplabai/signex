# BOM Studio tab (#2793, mockup row 113).

# Top bar, first row.
bom-studio-variant = Variant
bom-studio-variant-base = Base
bom-studio-build-qty = Build qty
bom-studio-overage = Overage
# A value the tab cannot show: no project, no price, no manufacturer.
bom-studio-none = —
# Beside the Build qty box, before the Overage box, and after it.
bom-studio-times = ×
bom-studio-plus = +
bom-studio-percent = %
# The grip of a column row in the chooser.
bom-studio-grip = ⋮⋮
bom-studio-stat-lines = Lines
bom-studio-stat-parts = Parts
bom-studio-stat-per-board = Per board
# $boards is the build quantity.
bom-studio-stat-total = Total for { $boards }
# $time is the time the prices were cached, "09:12".
bom-studio-cached = Prices cached { $time }
bom-studio-export = Export

# Top bar, second row.
bom-studio-filter-lines = Filter lines
bom-studio-chip-all = All
bom-studio-chip-issues = Issues
bom-studio-chip-no-price = No price
bom-studio-chip-dnp = DNP
bom-studio-group-by = Group by
bom-studio-group-value-footprint = Value + Footprint
bom-studio-columns = Columns
# $shown columns ticked of $total in the chooser.
bom-studio-columns-count = { $shown } / { $total }
bom-studio-columns-hint = drag the grip to reorder
bom-studio-columns-note = Ticked columns show in the table and in CSV / XLSX. A supplier row adds or removes that supplier's whole group.
bom-studio-columns-reset = Reset to default
bom-studio-columns-save = Save as column preset…
bom-studio-group-part = Part
bom-studio-group-sourcing = Sourcing
bom-studio-group-per-supplier = Per-supplier
bom-studio-group-status = Status

# Column headings.
bom-studio-col-index = #
bom-studio-col-value = Value
bom-studio-col-designators = Designators
bom-studio-col-qty = Qty
bom-studio-col-footprint = Footprint
bom-studio-col-mpn = MPN
bom-studio-col-manufacturer = Manufacturer
bom-studio-col-description = Description
bom-studio-col-supplier = Supplier
bom-studio-col-supplier-pn = Supplier PN
# $currency is the currency's symbol, "€".
bom-studio-col-unit-price = Unit price { $currency }
bom-studio-col-line-total = Line total { $currency }
bom-studio-col-stock = Stock
bom-studio-col-buy-qty = Buy qty
bom-studio-col-price-age = Price age
bom-studio-col-status = Status
# The arrow of the column the table is sorted by.
bom-studio-sort-ascending = ▲
bom-studio-sort-descending = ▼

# Status column and rows.
bom-studio-pill-ok = OK
bom-studio-issue-no-mpn = No MPN
bom-studio-issue-no-footprint = No footprint
bom-studio-issue-no-price = No price
bom-studio-issue-short-stock = Short stock
# The pick is not the line's preferred MPN (decision 10): a status, not a fault.
bom-studio-issue-alternate = Alternate
# The preferred MPN is NRND or EOL (decision 9); allowed, never refused.
bom-studio-issue-preferred-lifecycle = Preferred part is NRND/EOL
# The Value cell of a part row under its expanded line.
bom-studio-kid-part = part

# The status line under the table. $shown of $total lines, $filter the chip,
# $group the grouping, $column the sort column and $arrow its direction.
bom-studio-status-line = { $shown } of { $total } lines · filter { $filter } · grouped by { $group } · sorted by { $column } { $arrow }
# $distributors lists the distributors the cache holds; $when is "2026-11-18 09:12".
bom-studio-footer-prices = Prices from { $distributors } · cached { $when }
bom-studio-footer-no-prices = No prices cached
bom-studio-footer-nothing = Nothing to show

# Empty states.
bom-studio-no-project-title = No project open
bom-studio-no-project-text = BOM Studio builds the bill of materials from the open project's schematics. Open a project, or open a saved .snxbom.
bom-studio-open-project = Open Project…
# $variant is the variant's name.
bom-studio-dnp-empty = No DNP lines in variant { $variant }. Parts marked Do Not Populate in a variant are listed here and left out of the totals.
bom-studio-no-match = No lines match the filter.
bom-studio-building = Reading the project's parts…
# $why is the reason in words.
bom-studio-build-failed = The BOM could not be built: { $why }

# Details column.
# $line is the line's number, $per its parts per board, $need what the build
# buys, $boards the build quantity.
bom-studio-detail-line = Line { $line } · { $per } per board · { $need } for ×{ $boards }
bom-studio-cross-probe = Cross-probe to schematic
bom-studio-parameters = Parameters
bom-studio-param-value = Value
bom-studio-param-footprint = Footprint
bom-studio-param-description = Description
bom-studio-param-mpn = MPN
bom-studio-param-manufacturer = Manufacturer
bom-studio-param-sheets = Sheets
bom-studio-param-missing = Missing
bom-studio-no-mpn-note = This line has no MPN, so it has no price or stock. Type one in the MPN cell, or search the suppliers.
bom-studio-search-suppliers = Search suppliers…
bom-studio-no-line-title = No line selected
bom-studio-no-line-text = Pick a line to see its parameters.

# Messages lines. $why is the reason in words.
bom-studio-setting-refused = BOM setting not changed: { $why }
bom-studio-preset-title = Save column preset
bom-studio-preset-not-saved = The column preset was not saved: { $why }

# Refresh prices (#2793, live prices unit).
bom-studio-refresh = Refresh prices
bom-studio-refreshing = Refreshing…
# Messages lines. $count is a number of parts, $updated and $failed too.
bom-studio-refresh-done = Prices refreshed for { $count } parts. Fixed picks keep their cell.
bom-studio-refresh-partial = Prices refreshed for { $updated } parts; { $failed } could not be refreshed and keep their old price.
bom-studio-refresh-none = No price was refreshed. The old prices and their time stay.
bom-studio-refresh-nothing = No line has a library part whose price can be refreshed.
# $distributor is the distributor's name, $count the parts, $why the reason.
bom-studio-refresh-failed = Prices from { $distributor } were not refreshed ({ $count } parts): { $why }
# $library is the library's name, $why the reason.
bom-studio-refresh-library-failed = Prices of library { $library } were not refreshed: { $why }
bom-studio-refresh-not-run = Prices were not refreshed: { $why }
bom-studio-refresh-busy = Prices were not refreshed: another pricing refresh is still running.
# In-place edits, Add MPN and Find alternates (#2793, unit ln2-bs-edits).
bom-studio-add-mpn-cell = Add MPN
bom-studio-type-mpn = Type an MPN
bom-studio-type-supplier = Type a supplier
# $field is the cell's name, $parts how many parts, $sheets how many sheets.
bom-studio-edit-done = BOM Studio: { $field } changed on { $parts ->
    [one] 1 part
   *[other] { $parts } parts
} on { $sheets ->
    [one] 1 sheet
   *[other] { $sheets } sheets
}; save the sheets to keep it.
bom-studio-edit-no-parts = BOM Studio: the line's parts are not on a sheet of this project; nothing changed.
bom-studio-add-no-key = BOM Studio: this line has no library part or MPN to keep approved MPNs under; give it an MPN first. Nothing changed.
# $why is the reason in words.
bom-studio-alternates-refused = BOM Studio: the approved MPNs were not changed: { $why }
bom-studio-selected-count = { $count ->
    [one] 1 line selected
   *[other] { $count } lines selected
}
bom-studio-find-alternates = Find alternates
bom-studio-clear = Clear
bom-studio-ctx-add-mpn = Add MPN…
bom-studio-ctx-show-approved = Show approved MPNs
bom-studio-ctx-copy-mpn = Copy MPN
bom-studio-add-title = Add MPN
bom-studio-add-mode-mpn = MPN
bom-studio-add-mode-parametric = Parametric
bom-studio-add-search = Search MPN or parameters
bom-studio-add-matches = Suggested equivalents match:
bom-studio-add-note = Tick one or more. They join the end of the approved list.
bom-studio-add-none = No equivalents match all the parameters. Search by MPN instead.
bom-studio-add-cancel = Cancel
bom-studio-add-selected = Add selected
# $value is what the line has.
bom-studio-match-value = Value { $value }
bom-studio-match-footprint = Footprint { $value }
bom-studio-match-rating = Rating ≥ { $value }
bom-studio-review-caption = Equivalents matching value, footprint and ratings
bom-studio-review-note = Accepted parts join the end of each line's approved list.
bom-studio-review-close = Close
bom-studio-accept-all = Accept all
bom-studio-accept = Accept
bom-studio-reject = Reject
bom-studio-accepted = Accepted
bom-studio-rejected = Rejected
bom-studio-no-proposal = No equivalent found
bom-studio-approved-title = Approved MPNs
bom-studio-approved-none = No approved MPNs yet.
# $old and $new are the MPNs (or line keys) the approved list moved between.
bom-studio-list-moved = BOM Studio: the approved list moved with the MPN: { $old } → { $new }
# $mpn is the MPN the list is kept under.
bom-studio-stranded = Approved list for { $mpn } has no line
bom-studio-move-to-line = Move to line…
bom-studio-move-pick = Pick the line it belongs to:
# Export popover, CSV / XLSX and .snxbom (#2793, export unit).
bom-studio-export-csv = CSV…
bom-studio-export-xlsx = XLSX…
bom-studio-export-snapshot = Save as .snxbom…
bom-studio-export-note = CSV and XLSX use the visible columns, sort and filter. .snxbom keeps the lines, offers and edits for later.
bom-studio-export-alternates = Approved MPNs in CSV / XLSX
bom-studio-export-alt-preferred = Preferred MPN only
bom-studio-export-alt-columns = Alternates as extra columns
bom-studio-export-alt-columns-detail = MPN 2, Manufacturer 2, MPN 3…
bom-studio-export-alt-rows = Alternates as extra rows
bom-studio-export-alt-rows-detail = One row per MPN under its line
# $n is the place in the approved list, from 2.
bom-studio-export-mpn-n = MPN { $n }
bom-studio-export-manufacturer-n = Manufacturer { $n }
bom-studio-snapshot-save-title = Save BOM snapshot
bom-studio-snapshot-open-title = Open BOM snapshot
bom-studio-snapshot-filter = BOM snapshot
bom-studio-snapshot-open = Open .snxbom…
# The tab's page name: "<file> — BOM (snapshot)".
bom-studio-snapshot-page = BOM (snapshot)
# $why is the reason in words.
bom-studio-export-not-made = The BOM was not exported: { $why }
# A branch switch closed and opened the project while the file was on its way.
bom-studio-export-tab-closed = The BOM was not exported, because its project was closed or opened again; open BOM Studio and export it again.
bom-studio-snapshot-not-saved = The BOM snapshot was not saved: { $why }
# $file is the full path, $why the typed reason.
bom-studio-snapshot-not-opened = The BOM snapshot { $file } was not opened: { $why }
# $count is how many approved MPNs were not found in an open library.
bom-studio-export-unresolved = { $count ->
    [one] One approved MPN is in no open library, so its row key stands in its place.
   *[other] { $count } approved MPNs are in no open library, so their row keys stand in their place.
}
# Pick rules, Compare suppliers and the Sourcing pane (#2793, sourcing unit).
# (The Alternate and NRND/EOL-preferred issue words are with the other issues above.)
bom-studio-issue-fixed-gone = Fixed pick not offered
bom-studio-src-mode-chosen = Chosen supplier
bom-studio-src-mode-compare = Compare suppliers
# The Supplier heading in Compare suppliers mode.
bom-studio-src-col-chosen = Chosen
bom-studio-src-cmp-stock = Stock
# $currency is the currency's symbol, "€".
bom-studio-src-cmp-price = { $currency } @ qty
bom-studio-src-cmp-pn = Supplier PN
bom-studio-src-not-carried = not carried
bom-studio-src-rule-preferred = Preferred MPN first
bom-studio-src-rule-cheapest = Cheapest in stock
bom-studio-src-rule-fixed = Fixed
bom-studio-src-pane = Sourcing
bom-studio-src-collapse = Collapse or expand. Double-clicking the divider does the same.
# $mpns approved parts, $suppliers distributor columns.
bom-studio-src-counts = { $mpns ->
        [one] { $mpns } MPN
       *[other] { $mpns } MPNs
    } × { $suppliers } distributors
bom-studio-src-overage-project = project
bom-studio-src-overage-line = line
bom-studio-src-add-mpn = Add MPN
bom-studio-src-add-distributor = + Distributor
bom-studio-src-price-breaks = Price breaks
bom-studio-src-head-mpn = Approved MPN · priority
# $currency is the currency's symbol.
bom-studio-src-head-cell = stock · { $currency } @ break · extended
bom-studio-src-preferred = Preferred
bom-studio-src-remove = Remove from the approved list
bom-studio-src-stock-in = { $stock } in stock
bom-studio-src-stock-short = { $stock } < { $need }
bom-studio-src-none-selected-title = No line selected
bom-studio-src-none-selected-text = Select a line in the table to see its sourcing matrix.
bom-studio-src-selected-lines = { $count } selected lines, one block each
# $value is the line's value.
bom-studio-src-no-approved-title = { $value } has no approved MPN yet
bom-studio-src-no-approved-text = Add one to see stock and prices at every distributor.
bom-studio-src-legend-cheapest = cheapest in stock
bom-studio-src-legend-pick = current pick
bom-studio-src-legend-short = not enough stock
bom-studio-src-legend-note = Each cell uses the break that fits the order quantity (after MOQ and order multiple). A saving note shows only when the next break costs less in total. Hover a cell, or turn on Price breaks, for every break. Click a cell to make it the line's pick (the rule becomes Fixed). Drag rows to set priority.
bom-studio-src-legend-stored = Stored on the components in the project, the same list as schematic Properties ▸ Part ▸ Manufacturer parts. Project default rule: Preferred MPN first (BOM Studio settings).
# $qty is a price break's quantity.
bom-studio-src-tier = { $qty }+
bom-studio-src-pick-cheapest = Pick cheapest in stock
# $variant is the name of a variant the project no longer has.
bom-studio-src-stale-variant = Variant { $variant } is no longer in the project. Its sourcing for this line is kept.
# BOM Studio join: the Preferred radio, the line's own overage, the one selection bar.
bom-studio-src-make-preferred = Make this the preferred MPN
# $new is the MPN made preferred, $line the line's value.
bom-studio-prefer-done = BOM Studio: { $new } is now the preferred MPN of { $line }.
# $old is the MPN that was preferred, $new the one that is now.
bom-studio-prefer-done-listed = BOM Studio: { $old } joined the approved list where { $new } was.
# $new is the MPN picked as preferred.
bom-studio-prefer-no-row = BOM Studio: { $new } was not made the preferred MPN: the library that holds it is not open. Nothing changed.
# $new is the MPN picked as preferred, $old the MPN that is preferred now.
bom-studio-prefer-old-unlisted = BOM Studio: { $new } was not made the preferred MPN: { $old } is no row of an open library other than the line's own, so it could not join the approved list. Nothing changed.
# Review fixes: refusals that keep an edit from splitting the sheet from the library or the variants.
bom-studio-prefer-needs-base = BOM Studio: the preferred MPN was not changed. Switch to Base to change the preferred MPN; it applies to every variant. Nothing changed.
bom-studio-edit-mpn-from-library = BOM Studio: the MPN was not changed. It comes from the library part: change the part in its library, or replace it. Nothing changed.
# Lint fixes: the marks of the sourcing pane's buttons, as catalog text.
bom-studio-src-remove-mark = ×
bom-studio-src-pane-open-mark = ▾
bom-studio-src-pane-closed-mark = ▸
