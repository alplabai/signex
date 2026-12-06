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
bom-studio-snapshot-not-saved = The BOM snapshot was not saved: { $why }
# $file is the full path, $why the typed reason.
bom-studio-snapshot-not-opened = The BOM snapshot { $file } was not opened: { $why }
# $count is how many approved MPNs were not found in an open library.
bom-studio-export-unresolved = { $count ->
    [one] One approved MPN is in no open library, so its row key stands in its place.
   *[other] { $count } approved MPNs are in no open library, so their row keys stand in their place.
}
