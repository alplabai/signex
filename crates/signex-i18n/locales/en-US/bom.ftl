# Bill of Materials export dialog (#2058).

bom-properties = Properties
bom-tab-general = General
bom-tab-columns = Columns
bom-tab-rules = Rules
bom-section-items = BOM Items
bom-section-export = Export Options
bom-section-rules = Validation Rules
bom-section-issues = Issues
bom-grouping-grouped = Grouped
bom-grouping-ungrouped = Ungrouped
bom-grouping-flat = Flat
bom-format = Format
# File format names.
bom-format-csv = CSV
bom-format-xlsx = XLSX
bom-format-html = HTML
# One option for the parts a BOM leaves out: DNP and not-fitted parts of the
# active variant, parts excluded from the BOM and parts not on the board.
bom-include-not-fitted = Include not-fitted (DNP), excluded-from-BOM and off-board parts
# Caption before the variant picker in the toolbar.
bom-variant = Variant
# The view with no variant applied.
bom-variant-base = Base
# Placeholder of the toolbar filter; filtering only hides lines on screen.
bom-filter-placeholder = Filter lines
# Toolbar chip that opens the Rules tab; $count is a whole number, at least 1.
bom-chip-warnings = { $count ->
    [one] { $count } warning
   *[other] { $count } warnings
}
# Toolbar chip that opens the Rules tab; $count is a whole number, at least 1.
bom-chip-errors = { $count ->
    [one] { $count } error
   *[other] { $count } errors
}
bom-columns-hint = Ticked columns are exported. Drag to reorder.
bom-issues-hint = Click an issue to select its line.
# Where an issue sits: $line is the line number in the table, $part the
# line's value (or name).
bom-issue-line = Line { $line } · { $part }
# Export button, named by the chosen format.
bom-export-csv = Export CSV…
bom-export-xlsx = Export XLSX…
bom-export-html = Export HTML…
# Column picker names.
bom-column-name = Name
bom-column-description = Description
bom-column-designator = Designator
bom-column-value = Value
bom-column-footprint = Footprint
bom-column-lib-ref = LibRef
# The legacy column that lists the designators, under its old name.
bom-column-reference = Reference
bom-column-qty = Qty
bom-column-unit-price = Unit Price
bom-column-buy-qty = Buy Qty
bom-column-ext-price = Ext. Price
bom-column-currency = Currency
bom-column-stock = Stock
bom-column-distributor = Distributor
bom-column-price-age = Price Age
# A computed column's cell on a grouped line whose parts give different
# results (#1988).
bom-computed-differs = Members differ
bom-column-alternates = Alternates
# The library state of each line's parts (#1297): Active, NRND, EOL, Draft,
# In review or Unknown.
bom-column-lifecycle = Lifecycle
bom-no-issues-found = No issues found.
# Issue list heading; $count is how many errors (a whole number).
bom-issues-errors = Errors ({ $count })
# Issue list heading; $count is how many warnings (a whole number).
bom-issues-warnings = Warnings ({ $count })
# Issue list heading; $count is how many notes (a whole number).
bom-issues-notes = Notes ({ $count })
# Footer: $visible lines of $total are shown (whole numbers; the English says
# "lines" for every count); $parts is how many parts the BOM lists (the sum
# of the Qty column).
bom-status-visible = { $visible } of { $total } lines · { $parts ->
    [one] { $parts } part
   *[other] { $parts } parts
}
# As above, followed by the price note $prices (one of the bom-price-*
# messages below).
bom-status-visible-prices = { $visible } of { $total } lines · { $parts ->
    [one] { $parts } part
   *[other] { $parts } parts
} · { $prices }
# Price note when no line has a cached price.
bom-price-none = no cached prices
# Price note: $sums is the total per currency, such as "2.00 EUR + 1.50 USD".
bom-price-total = Total { $sums }
# As above, when some lines have no cached price; $count is how many lines
# (a whole number, at least 1).
bom-price-total-unpriced = Total { $sums } · { $count ->
    [one] { $count } line without a cached price
   *[other] { $count } lines without a cached price
}
# Validation rule names on the Rules tab.
bom-rule-missing-footprint = Missing footprint
bom-rule-missing-mpn = Missing MPN
bom-rule-duplicate-designator = Duplicate designator
bom-rule-empty-or-zero-qty = Empty or zero quantity
bom-rule-unit-field-conflict = Conflicting unit fields
# A `query_bom` run that answered nothing; $why is the reason in words.
bom-query-refused = BOM not read: { $why }
# A `bom_*` alternate edit that changed nothing; $why is the reason in words.
bom-alternate-refused = Alternates not changed: { $why }
# Computed columns on the Columns tab (#3164): the button under the list.
bom-computed-add = Add computed column…
# Heading of the inline form, adding a column or editing one.
bom-computed-form-new = New computed column
bom-computed-form-edit = Edit computed column
# The form's field labels.
bom-computed-name = Name
bom-computed-expression = Expression
# Opens the list of fields an expression can read.
bom-computed-insert-field = Insert field
# Beside Insert field: how an expression is written. A field is typed in
# curly braces in every language.
bom-computed-hint = fields in braces · + − × ÷ and round()
# Heading of the field list; each field shows the first line's value.
bom-computed-fields = Fields
# The preview of the first line; $line is its number, $designators its parts
# ("R1, R2").
bom-computed-preview = Preview · line { $line } ({ $designators })
# The preview when the BOM has no line.
bom-computed-no-line = No line to preview
# A line whose cell cannot be worked out; $why is the reason in words.
bom-computed-failed-line = line { $line } ({ $designators }): { $why }
# Why the form's name is refused.
bom-computed-name-blank = Give the column a name
bom-computed-name-taken = A computed column named { $name } exists
# The form's commit button: adding a column, or saving the one edited.
bom-computed-submit-add = Add column
bom-computed-submit-save = Save column
# The tag of a computed column in the list, and its tooltip.
bom-computed-tag = fx
bom-computed-row-menu = Computed column: Edit, Remove
# A computed column's row menu.
bom-computed-edit = Edit
bom-computed-remove = Remove
# The row's menu glyph, and the mark of a cell that exports empty.
bom-computed-more = ⋯
bom-computed-no-value = —
# The footer's Template button and its menu.
bom-template = Template
# The Template button's dropdown caret.
bom-template-caret = ▾
# The menu's heading; $name is the template in use.
bom-template-in-use = Template · { $name }
# The template in use when none was loaded or saved.
bom-template-default = BOM default
bom-template-load = Load…
bom-template-save-as = Save as…
bom-template-reset = Reset to the default columns
# Load… with column changes not saved in a template.
bom-template-unsaved = The columns have changes not saved in a template. Loading replaces them.
bom-template-load-anyway = Load anyway
# The file-type filter and window titles of the template file panels.
bom-template-filter = BOM template
bom-template-load-title = Load BOM Template
bom-template-save-title = Save BOM Template
# Messages lines; $file is the file's path, $why the reason in words.
bom-template-not-loaded = BOM template { $file } not loaded: { $why }
bom-template-not-saved = BOM template not saved: { $why }
# The General tab's Prices section (#3463): how many boards are built.
bom-section-prices = Prices
bom-boards = Boards
# Beside the Boards field: the columns it prices for that many boards.
bom-boards-prices = → Buy Qty, Ext. Price
# Under the Boards field; $count is how many lines have no cached price (a
# whole number, 0 or more).
bom-prices-note = { $count ->
    [0] Prices are the cached distributor prices.
    [one] Prices are the cached distributor prices. { $count } line has no cached price.
   *[other] Prices are the cached distributor prices. { $count } lines have no cached price.
}
# Messages line when the Boards quantity kept for the project could not be
# written; $why is the reason in words.
bom-boards-not-kept = The Boards quantity was not kept for the project: { $why }
