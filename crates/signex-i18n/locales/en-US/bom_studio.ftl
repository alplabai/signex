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
bom-studio-overage-not-kept = The Overage was not kept for the project: { $why }
bom-studio-preset-title = Save column preset
bom-studio-preset-not-saved = The column preset was not saved: { $why }

# Pick rules, Compare suppliers and the Sourcing pane (#2793, sourcing unit).
bom-studio-issue-alternate = Alternate
bom-studio-issue-preferred-lifecycle = Preferred part is NRND/EOL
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
bom-studio-src-selected = { $count ->
        [one] 1 line selected
       *[other] { $count } lines selected
    }
bom-studio-src-pick-cheapest = Pick cheapest in stock
# $variant is the name of a variant the project no longer has.
bom-studio-src-stale-variant = Variant { $variant } is no longer in the project. Its sourcing for this line is kept.
