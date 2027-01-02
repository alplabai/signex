# Library Browser tab and the Library panel (#2225).

## Header

# Placeholder of the browser's search field.
library-browser-search = Search Internal PN, MPN, value, parameter

# Primary button of the header: add a component row to the active table.
library-browser-add-component = Add Component

# Caption under the library name: how many component rows the library holds
# across all its tables, and how many tables. Both are whole numbers.
library-browser-summary =
    { $components ->
        [one] { $components } component
       *[other] { $components } components
    } · { $tables ->
        [one] { $tables } table
       *[other] { $tables } tables
    }

# Caption under the summary of a converted library: the content's licence,
# an SPDX identifier such as CC-BY-SA-4.0, verbatim from the library file.
library-browser-license = License: { $license }
# Next to it: where the content came from, a URL or a description, verbatim.
library-browser-source = Source: { $source }

# Messages line after mounting a library whose manifest requires another
# library that is not open. $library is the library's name, $required the
# required library's id (a UUID).
library-requires-missing = Library { $library } needs library { $required }, which is not open; its parts that use it do not resolve

# Caption in front of the lifecycle filter pills.
library-browser-show = Show

# Count line right of the filter pills: rows the search and filters leave
# in the active table, of all its rows. Both are whole numbers.
library-browser-shown = { $shown } of { $total } shown
# The same, with the column the grid is sorted by.
library-browser-shown-sorted = { $shown } of { $total } shown · sorted by { $column }

# Status bar on a Library Browser tab (#2262): the active table, then the
# rows the search and filters leave of all its rows. Both are whole numbers.
library-status-summary = { $table } · { $shown } of { $total } shown
# The summary above with the selected rows counted; $selected is a whole number.
library-status-selected = { $summary } · { $selected } selected
# The summary above while a search or a filter is on.
library-status-filtered = { $summary } · filtered
# Status bar on a component editor tab: the Internal PN and its lifecycle.
library-status-component = { $pn } · { $lifecycle }
# The component summary above with the editor's check counts: errors (missing
# required parameters, values that did not parse) and warnings (pins with no
# pad). Each is a whole number; only the checks that ran are named.
library-status-checks = { $summary } · { $errors ->
        [one] 1 error
       *[other] { $errors } errors
    }, { $warnings ->
        [one] 1 warning
       *[other] { $warnings } warnings
    }
library-status-errors = { $summary } · { $errors ->
        [one] 1 error
       *[other] { $errors } errors
    }
library-status-warnings = { $summary } · { $warnings ->
        [one] 1 warning
       *[other] { $warnings } warnings
    }

# Lifecycle filter pill: Released, In Review and Draft rows.
library-browser-filter-active = Active + Preferred

# Lifecycle filter pill: Released rows only.
library-browser-filter-preferred = Preferred Only

# Lifecycle filter pill: the default set plus Deprecated rows.
library-browser-filter-deprecated = Incl. Deprecated

# Lifecycle filter pill: every row, Obsolete ones included.
library-browser-filter-all = All (incl. Obsolete)

## Grid

# Header of the column of lifecycle pills (Released, Draft, …).
library-browser-lifecycle = Lifecycle

## Left column: the libraries tree and the table list

# Section heading over the mounted libraries, shown in capitals.
library-browser-libraries = LIBRARIES

# Pill beside a library that cannot be edited (the stock library).
library-browser-read-only = read-only

# Row count beside a library or a table. $count is a whole number.
library-browser-row-count = { $count }

# Section heading over the library's tables, shown in capitals.
library-browser-tables = TABLES

# Check-mark button that applies a table rename.
library-browser-rename-confirm = ✓

# Right-click menu of a sidebar table row: rename the table.
library-browser-table-menu-rename = Rename

# Right-click menu of a sidebar table row: remove the (empty) table.
library-browser-table-menu-remove = Remove

# Button that creates the table named in the add-table form.
library-browser-create-table = Create

# Button that closes the add-table form without creating a table.
library-browser-cancel = Cancel

# Sidebar footer when saved library files are not in git yet. $count is the
# number of files (a whole number); $reason is the cause reported by git.
library-browser-uncommitted =
    { $count ->
        [one] Uncommitted changes: { $count } saved file not in version control. { $reason }
       *[other] Uncommitted changes: { $count } saved files not in version control. { $reason }
    }

# Button in that footer: retry the git commit.
library-browser-commit-now = Commit now

# The same button while the commit runs.
library-browser-committing = Committing…

## Preview pane of the selected row. The field captions are shown in capitals,
## so they are written in capitals here.

# Shown in place of an empty field value.
library-browser-no-value = —

# Revision field of a released row. $version is the row's version text.
library-browser-revision-released = { $version } · released

# Caption of the component class field.
library-preview-class = CLASS

# Caption of the manufacturer field.
library-preview-manufacturer = MANUFACTURER

# Caption of the manufacturer part number field.
library-preview-mpn = MPN

# Caption of the revision field.
library-preview-revision = REVISION

# Caption of the bound schematic symbol field.
library-preview-symbol = SYMBOL

# Caption of the bound footprint field.
library-preview-footprint = FOOTPRINT

# Caption of the last-updated date field.
library-preview-updated = UPDATED

## Library panel

# Button on a library row of the Library panel: open its browser tab.
library-panel-open = Open

## Copy to Library dialog

# Note when the library the last copy went to cannot take this one. $path is
# that library's folder.
library-stock-copy-previous-gone = The library used before ({ $path }) is no longer open or writable.

## Graphite views (#2225)
library-browser-table-name-placeholder = table_name
library-browser-new-table-name-placeholder = new_table_name
library-browser-add-class = + Class
library-browser-no-matching-rows = No matching rows.
library-browser-no-symbol-bound = No symbol bound
library-browser-no-footprint-bound = No footprint bound
# Tooltip of the lock icon on a row of a library server library that another
# user holds (mockup row 222). $holder is that user's display name.
library-browser-row-locked = Being edited by { $holder }
library-range-filter-add = Add range filter…
library-range-filter-and = and
library-range-filter-number-placeholder = number
library-range-filter-enter-number = Enter a number to apply the filter.
library-range-filter-excluded = { $count } excluded: not a measurement in { $unit }.
library-preview-header-manufacturer = Manufacturer
library-preview-not-set = Not set
library-preview-no-description = No description
library-preview-pad-placeholder = pad number…
library-preview-override-pin = Override pin { $pin } →
# Footer of the component editor. $sheets and $projects are whole numbers.
library-preview-where-used = Used by { $sheets ->
        [one] { $sheets } sheet
       *[other] { $sheets } sheets
    } in { $projects ->
        [one] { $projects } project
       *[other] { $projects } projects
    }.
library-stock-copy-no-writable = No writable library is open. Create a new one to copy into.

## Library panel (left dock)
library-panel-search = Search libraries…
library-panel-none-open = No libraries open. Use File ▸ Library ▸ Open Library… to open a *.snxlib/.
library-panel-open-library = + Open Library…
library-panel-no-tables = No tables in this library.
# Row-count pill of a library. $count is a whole number.
library-panel-rows = { $count } rows
# Kind chips at the top of the Library panel (mockup row 119), with their tooltips.
library-panel-kind-symbols = Symbols
library-panel-kind-footprints = Footprints
library-panel-kind-parts = Parts
library-panel-show-symbols = Show symbols
library-panel-show-footprints = Show footprints
library-panel-show-parts = Show parts
# Tooltip of a kind chip while nothing is open to browse.
library-panel-open-first = Open a library first
# Breadcrumb under the chips: "<library> › <file> · <count>". $library is a
# library name; the file name sits between this and the count.
library-panel-crumb-library = { $library } ›
# $count is a whole number.
library-panel-crumb-symbols = · { $count ->
        [one] { $count } symbol
       *[other] { $count } symbols
    }
library-panel-crumb-footprints = · { $count ->
        [one] { $count } footprint
       *[other] { $count } footprints
    }
library-panel-crumb-parts = · { $count ->
        [one] { $count } part
       *[other] { $count } parts
    }
library-panel-no-library = No library open
library-panel-no-symbol-file = No symbol file open
library-panel-no-footprint-file = No footprint file open
library-panel-filter-symbols = Filter symbols
library-panel-filter-footprints = Filter footprints
library-panel-filter-parts = Filter parts
# Toolbar of the Library panel.
library-panel-place = Place
library-panel-add = Add
library-panel-edit = Edit
library-panel-delete = Delete
# Tooltip on the disabled Delete of the Parts kind: the delete confirmation
# runs in the library's Library Browser tab.
library-panel-delete-needs-browser = Open the library in the Library Browser to delete a row
# Tooltips on the disabled Place of the Library panel: why it cannot act.
library-panel-place-no-row = Select a footprint in the list to place it
library-panel-place-no-board = Open a board to place this footprint
library-panel-place-several-boards = Several boards are open; keep one open to place this footprint
library-panel-place-read-only-board = The open board is read-only in this version of { -brand-name }
library-panel-place-board-in-sketch = Leave sketch mode on the board to place this footprint
library-panel-place-unsaved = Save this footprint to place it
library-panel-place-not-in-library = Only a footprint saved in an open library can be placed
library-panel-place-not-first = Only the first footprint of a file can be placed
library-panel-place-undocked = Dock this footprint's tab to place it
library-panel-place-symbols = Placing a symbol from here is not available yet; use the Parts list
# Section under the symbol list. $symbol is the active symbol's name.
library-panel-parts-of = Parts of { $symbol }
# Pad count of a footprint row. $count is a whole number.
library-panel-pads = { $count ->
        [one] { $count } pad
       *[other] { $count } pads
    }
# A bare count beside a table name. $count is a whole number.
library-panel-count = { $count }
library-panel-no-matches = Nothing matches the filter.
# Empty state of the Library panel.
library-panel-empty-title = No libraries open
library-panel-empty-body = Open a *.snxlib to browse its parts, symbols and footprints here.
# Empty-state button and the title-bar folder button's tooltip.
library-panel-open-library-action = Open Library…

## Library Browser row in the Properties panel: what the row binds
library-row-no-symbol = No symbol bound
# $pins is a whole number.
library-row-symbol-pins = Symbol bound — { $pins ->
        [one] { $pins } pin
       *[other] { $pins } pins
    }
library-row-symbol-absent = Symbol unresolved (UUID not in mounted libraries)
# $error is the reason the library gave.
library-row-symbol-failed = Symbol could not be read from its library — { $error }
library-row-symbol-reading = Reading symbol…
# $summary is one of the symbol lines above; $count is a whole number.
library-row-alternate-symbols = { $summary } (+{ $count ->
        [one] { $count } alternate symbol
       *[other] { $count } alternate symbols
    })
library-row-no-footprint = No footprint bound
library-row-footprint-bound = Footprint bound
library-row-footprint-absent = Footprint unresolved (UUID not in mounted libraries)
# $error is the reason the library gave.
library-row-footprint-failed = Footprint could not be read from its library — { $error }
library-row-footprint-reading = Reading footprint…

## SCH Library panel: Delete of a symbol that is still in use. $name is the symbol name.
library-symbol-delete-checking = Checking whether symbol "{ $name }" is in use
library-symbol-delete-may-be-in-use = Symbol "{ $name }" may still be in use
library-symbol-delete-in-use = Symbol "{ $name }" is still in use
library-symbol-delete-not-in-use = Symbol "{ $name }" is no longer in use

## Library dialog buttons (#2225)
library-create-options-create = Create Library
# Edit Component: the row changed on disk while it was being edited.
library-edit-row-reload = Reload
library-edit-row-keep-editing = Keep editing
library-edit-row-reload-saved = Reload saved version
# Change Component: go on to the pin preview.
library-picker-next = Next
library-primitive-picker-browse = Browse filesystem…
library-primitive-picker-library-not-open = Library not open
library-recovery-remove-from-project = Remove from project
library-recovery-locate = Locate…
library-recovery-restore-remote = Restore from remote
library-recovery-reinit = Re-init (lose history)
library-recovery-remove-row = Remove row
library-recovery-rebind = Re-bind…
library-distributor-connect-oauth = Connect via OAuth
library-distributor-test = Test
library-stock-copy-new-library = New Library…
library-updates-skip-all = Skip All
# $count is how many components are ticked (a whole number).
library-updates-apply = Update Selected Components ({ $count })
# Change Component: confirm; "anyway" when the change loses connections or data.
library-change-part-confirm = Change
library-change-part-confirm-anyway = Change anyway

## Preferences ▸ Library ▸ Distributor APIs
# Line under the page heading.
library-distributors-intro = Accounts used to fetch prices, stock and part data. Keys and tokens are stored in the OS keyring.
# Status pill of the DigiKey card while the browser sign-in runs.
library-digikey-connecting = Connecting…
# $account is the signed-in DigiKey account.
library-digikey-connected-as = Connected as { $account }
library-digikey-not-connected = Not connected
# Name of the DigiKey card while nothing is connected: the account, then the state.
library-digikey-not-connected-title = DigiKey, not connected
library-digikey-help = OAuth2: opens your browser, then stores the refresh token in the OS keyring.
# Button of a connected DigiKey card: forgets the account and its stored token.
library-digikey-disconnect = Disconnect
# $error is the system's reason, in English.
library-digikey-disconnect-failed = Could not disconnect: { $error }. The token is still stored.
# The Messages line for the same failure; $why is the system's reason, in English.
library-digikey-disconnect-failed-log = DigiKey: disconnecting the account failed, so its token is still stored: { $why }
# Status or Messages reason when a distributor settings worker (sign-in, keyring, key test) stopped on a panic; $error is the runtime's own text, in English.
library-worker-panicked = worker thread panicked: { $error }
# Status pill when no DigiKey client id was set when Signex started.
library-digikey-not-configured = Not configured
# Keep the two environment variable names exactly as written.
library-digikey-not-configured-help = The DigiKey client id is not configured, so Connect cannot start. Set SIGNEX_DIGIKEY_CLIENT_ID and SIGNEX_DIGIKEY_CLIENT_SECRET, then start { -brand-name } again.
library-mouser-api-key = API Key
library-mouser-key-placeholder = Paste API key…
# Status pills of the Mouser card.
library-mouser-not-tested = Not tested
library-mouser-testing = Testing…
library-mouser-verified = Key verified
library-mouser-test-failed = Test failed
library-no-key-required = No key required
library-no-key-help = Public catalogue lookups. Nothing to set up.
library-order-of-preference = Order of Preference
# The place of a distributor in the preference list (1, 2, …).
library-order-rank = { $rank }
# A distributor that is none of the named ones.
library-distributor-other = Other
library-order-help = The first matching adapter is tried first when you paste a distributor URL into the Supply tab.
# $error is the system's reason, in English.
library-order-save-failed = Could not save the order: { $error }

## Copy to Library (mockup row 134)

# Intro title. $label is the name of the stock symbol or footprint.
library-stock-copy-intro-title = Copy { $label } to a library
# Intro text under the title.
library-stock-copy-intro-text = The stock library is read-only. The copy opens for editing; the stock original is not changed.
# The chosen library can no longer take the copy. $path is its file.
library-stock-copy-not-writable = { $path } is not open and writable; pick another library.

## Close Library (mockup row 136)

# Intro title of the prompt shown when a library with unsaved drafts closes.
library-close-intro-title = Save the drafts before closing?
# $library is the library's name, $count how many drafts are unsaved.
library-close-intro-text = '{ $library }' has { $count ->
        [one] { $count } unsaved draft
       *[other] { $count } unsaved drafts
    }.
# Kind of a draft that is a table row. $table is the table's name.
library-close-kind-row = { $table } · row
# Kind of a draft that is a file (a symbol or footprint).
library-close-kind-file = file

## Library recovery (mockup row 138)

# Footer button: close the dialog and decide later (Git Repository Missing:
# the library opens read-only).
library-recovery-skip-for-now = Skip for now
# Keys of the facts box.
library-recovery-key-library = Library
library-recovery-key-expected = Expected
library-recovery-key-remote = Remote
library-recovery-key-row = Row
library-recovery-key-missing-uuid = Missing UUID
# Library Missing: dialog title, intro and the caption under the facts.
library-recovery-missing-title = Library Missing
library-recovery-missing-intro-title = The library file is missing
library-recovery-missing-intro-text = The project refers to a library that is not on disk.
# $library is the missing library's name.
library-recovery-missing-caption = Skip for now opens the project anyway: parts from { $library } keep their embedded copies, and a "Library Missing" chip stays in the status bar until the library is located.
# Status bar chip while a skipped library of an open project is still gone; a
# click reopens its dialog. $count is how many are missing.
library-recovery-missing-chip = { $count ->
        [one] Library Missing
       *[other] Library Missing ({ $count })
    }
# Git Repository Missing: dialog title, intro, banners and caption.
library-recovery-git-title = Git Repository Missing
library-recovery-git-intro-title = The library's history is missing
library-recovery-git-intro-text = Version control is on for this library, but its .git folder is gone.
# $error is the system's reason, in English.
library-recovery-git-reinit-failed = Re-init failed: { $error }
library-recovery-git-reinit-warning = Re-init starts a new history: all earlier commits are lost.
library-recovery-git-caption = Skip for now opens the library read-only until its history is restored.
# Broken binding: $kind is symbol, footprint, sim or other; $table is the
# table that holds the row.
library-recovery-binding-title = Broken { $kind ->
        [symbol] Symbol
        [footprint] Footprint
        [sim] Sim Model
       *[other] Primitive
    } Binding
library-recovery-binding-intro-title = The { $kind ->
        [symbol] Symbol
        [footprint] Footprint
        [sim] Sim Model
       *[other] Primitive
    } is missing
library-recovery-binding-intro-text = A row in '{ $table }' references a { $kind ->
        [symbol] Symbol
        [footprint] Footprint
        [sim] Sim Model
       *[other] Primitive
    } that no longer exists on disk.
library-recovery-binding-caption = Skip for now keeps the row as it is; it shows Broken binding in the Browser until it is re-bound.

## Edit Component (mockup row 130)
# Dialog title.
library-edit-row-title = Edit Component
# Header note: $pn is the row's part number, $library the library, $table the table.
library-edit-row-note = { $pn } · { $library } / { $table }
# Section heading, written in capitals.
library-edit-row-identity = IDENTITY
# Section heading, written in capitals.
library-edit-row-bindings = BINDINGS
# Section heading, written in capitals.
library-edit-row-parameters = PARAMETERS
# Field label, also the field's placeholder.
library-edit-row-internal-pn = Internal PN
# Field label: the component class.
library-edit-row-class = Class
# Placeholder of the Class dropdown.
library-edit-row-class-placeholder = Select class…
# Field label: the lifecycle state.
library-edit-row-state = State
# Placeholder of the State dropdown.
library-edit-row-state-placeholder = Select lifecycle…
# The lifecycle states of a component row, as its State dropdown and the
# Place Component State column show them.
library-lifecycle-draft = Draft
library-lifecycle-in-review = In review
library-lifecycle-released = Released
library-lifecycle-deprecated = Deprecated
library-lifecycle-obsolete = Obsolete
# A state written by a newer version of Signex.
library-lifecycle-unknown = Unknown
# Field label, also the field's placeholder.
library-edit-row-manufacturer = Manufacturer
# Field label: manufacturer part number; also the field's placeholder.
library-edit-row-mpn = MPN
# Field label.
library-edit-row-description = Description
# Placeholder of the Description field: a sample description.
library-edit-row-description-placeholder = e.g. 100 nF 50 V X7R 0603
# Field label.
library-edit-row-datasheet = Datasheet
# Placeholder of the Datasheet field: a sample address.
library-edit-row-datasheet-placeholder = https://example.com/datasheet.pdf
# A datasheet stored in the library, shown read-only; $file is its file name.
library-edit-row-datasheet-pinned = Pinned PDF: { $file }
# Field label.
library-edit-row-tags = Tags (comma-separated)
# Placeholder of the Tags field: sample tags.
library-edit-row-tags-placeholder = e.g. low-noise, RoHS, qualified
# Error under the Internal PN field; $pn is the typed part number, $table the table of the row that has it.
library-edit-row-pn-conflict = Internal PN “{ $pn }” is already used in { $table }.
# Footer summary of what holds Save; $count is a whole number, $fields the field names.
library-edit-row-problems = { $count ->
        [one] { $count } problem
       *[other] { $count } problems
    }: { $fields }
# Binding card title.
library-edit-row-symbol-ref = Symbol ref
# Binding card title.
library-edit-row-footprint-ref = Footprint ref
# Binding card text when the row binds no symbol.
library-edit-row-symbol-unbound = Unbound — pick a symbol
# Binding card text when the row binds no footprint.
library-edit-row-footprint-unbound = Unbound (optional)
# What a binding resolves to: $file is the file, $name the symbol or footprint.
library-edit-row-binding = { $file } · { $name }
# A binding no open library lists; $id is the short id it names.
library-edit-row-binding-missing = Not in the open libraries ({ $id })
# Inline confirm before the draft is discarded.
library-edit-row-reload-confirm = Discard your edits and reload?
# Button that adds an empty parameter row.
library-edit-row-add-parameter = + Add Parameter
# Parameters table column heading.
library-edit-row-key = Key
# Parameters table column heading.
library-edit-row-value = Value
# Parameters table column heading.
library-edit-row-unit = Unit
# Placeholder of a parameter's number field.
library-edit-row-value-placeholder = value
# The parameters table when it is empty.
library-edit-row-no-parameters = No parameters yet.
# Pill after a parameter that comes from the class template.
library-edit-row-template-pill = template
# Caption under the parameters table; $class is the class name.
library-edit-row-template-caption = Template parameters come from the { $class } class and cannot be removed.
# Heading over the template parameters the row has no value for yet.
library-edit-row-template-offer = Template parameters
# Button that adds a template parameter; $name is the parameter.
library-edit-row-add-slot = + { $name }
# Button that adds a template parameter; $name is the parameter, $unit its unit symbol.
library-edit-row-add-slot-unit = + { $name } ({ $unit })
# Why a stored value breaks its template rule; $reason is the rule, in English.
library-edit-row-slot-problem = ✗ { $reason }
# Tooltip of a unit this version does not know, which is kept unchanged.
library-edit-row-unit-kept = Kept as written
# Heading over the SI prefixes in a measurement's menu (mockup row 139).
library-edit-row-prefix = Prefix

## Unit menu captions (mockup row 139)
# Muted caption of the "—" entry: the value carries no unit.
library-unit-name-none = no unit
# Muted caption of the Ω entry.
library-unit-name-ohm = ohm
# Muted caption of the F entry.
library-unit-name-farad = farad
# Muted caption of the H entry.
library-unit-name-henry = henry
# Muted caption of the V entry.
library-unit-name-volt = volt
# Muted caption of the A entry.
library-unit-name-ampere = ampere
# Muted caption of the W entry.
library-unit-name-watt = watt
# Muted caption of the Hz entry.
library-unit-name-hertz = hertz

## Delete Component (mockup row 137)
# Dialog title.
library-delete-row-title = Delete Component?
# Intro title; $pn is the row's part number.
library-delete-row-intro-title = Delete { $pn }?
# Intro text; $pn is the row's part number, $table its table.
library-delete-row-intro = Delete row { $pn } from { $table }? This cannot be undone from the UI.
# Caption under the intro text.
library-delete-row-caption = Placed parts keep their embedded copy.

## Component row opened without its stored row (#4573)
# Messages line; $part is the row's part number, $why the error of the read.
library-row-unread-draft-shown = The stored row of { $part } could not be read: { $why }. Its unsaved edits are shown.

## Place Component picker (mockup row 129)
# Dialog title of the picker when it places a part.
library-picker-title-place = Place Component
# Dialog title of the picker when it swaps a placed part for another.
library-picker-title-change = Change Component
# Dialog title of the picker when it chooses a datasheet to open.
library-picker-title-datasheet = Open Datasheet
# Header note: how many open libraries the listed parts come from, and how many parts.
library-picker-scope = { $libraries ->
        [one] { $libraries } library
       *[other] { $libraries } libraries
    } · { $parts ->
        [one] { $parts } part
       *[other] { $parts } parts
    }
# Placeholder of the search field.
library-picker-search = Search internal PN / MPN / description…
# Column head: the library's own part number.
library-picker-column-internal-pn = Internal PN
# Column head: the part's lifecycle state (Draft, Released, …).
library-picker-column-state = State
# Column head: the manufacturer part number.
library-picker-column-mpn = MPN
# Column head: the part's description.
library-picker-column-description = Description
# Shown in place of the list when no part matches.
library-picker-empty = No components match. Open a library or refine the filter.
# Footer hint: the up and down arrows move the selection; Enter in the
# search field places the selected part.
library-picker-hint-place = ↑↓ to move · Enter to place
# Footer hint, Change Component: the arrows move the selection; Enter goes
# on to the change preview.
library-picker-hint-next = ↑↓ to move · Enter for Next

## Primitive picker (mockup row 131)
# Dialog titles, by the kind of primitive picked.
library-primitive-picker-title-symbol = Pick Symbol
library-primitive-picker-title-footprint = Pick Footprint
library-primitive-picker-title-sim = Pick Sim Model
library-primitive-picker-title-primitive = Pick Primitive
# Header note: the component row the pick is for. $pn is its internal part number.
library-primitive-picker-for = for { $pn }
# Placeholder of the filter field.
library-primitive-picker-filter = Filter…
# One listed primitive: $file is the file that holds it, $name the primitive's name.
library-primitive-picker-row = { $file } · { $name }
# Group head: the footprints the component's own library part offers.
library-primitive-picker-group-suggested = This component's footprints
# Group head: symbols of a library that is not open. $library is its name.
library-primitive-picker-group-not-open = In library { $library } (not open)
# Group head: symbols of files that belong to no library.
library-primitive-picker-group-no-library = Not in a library
# Shown in place of the list when no library is open.
library-primitive-picker-no-libraries = No libraries open. Use Browse filesystem… to pick a primitive directly.
# Shown in place of the list when nothing matches the filter.
library-primitive-picker-no-match = No primitives match. Only primitives saved inside an open `.snxlib` are listed: save the symbol into `<lib>.snxlib/symbols/`, or use Browse filesystem…
# The library the row belongs to, when its name is not known.
library-primitive-picker-this-library = this library
# The rows a Re-bind is for are in several libraries, so a symbol from outside every library has no one library to be copied into (#2572).
library-primitive-picker-several-libraries = These rows are in several libraries, so a symbol from outside every library cannot be copied into them. Pick a symbol from a library.
# Title of the confirm shown before a symbol is copied or linked.
library-primitive-picker-copy-title = Copy into library?
# The symbol is in no library. $name is the symbol, $library the row's library.
library-primitive-picker-copy-loose = Copy { $name } into library { $library }?
# What the copy does. $library is the row's library.
library-primitive-picker-copy-loose-detail = The original file stays as it is. The row then points at the copy inside { $library }.
# The symbol belongs to a library that is not open. $name is the symbol, $library that library.
library-primitive-picker-copy-held = { $name } is in library { $library }, which is not open.
# Caption under the question. $library is the library that holds the symbol.
library-primitive-picker-link-caption = A link breaks if { $library } is not open.
# Button: open the other library and bind the row to its symbol, copying nothing.
library-primitive-picker-link = Link without copying
# Button: copy the symbol into the row's library. $library is that library.
library-primitive-picker-copy-into = Copy into { $library }
# The copy button while the copy runs.
library-primitive-picker-copying = Copying…
# Shown while the library that holds the symbol is being opened.
library-primitive-picker-opening = Opening library…
# Link without copying found the library open but without the symbol; nothing
# is bound. $library is the library, $name the symbol.
library-primitive-picker-not-listed = { $library } does not list { $name }; nothing was linked.
# Footer button: binds the row highlighted in the list.
library-primitive-picker-pick = Pick
# The preview column before a row is highlighted.
library-primitive-picker-preview-empty = Click a row to preview it.
# Under a symbol's preview.
library-primitive-picker-preview-facts = { $pins ->
        [one] { $pins } pin
       *[other] { $pins } pins
    } · { $parts ->
        [one] { $parts } part
       *[other] { $parts } parts
    }

## Document Options dialog of a library (mockup row 132)
# Header note: $name is the library's display name.
library-document-options-note = Library: { $name }
# Form label: the colour of the symbol and footprint editor sheets.
library-document-options-sheet-color = Sheet Color
# Form label of the grid visibility switch.
library-document-options-grid = Grid
# Beside the grid switch: the grid is drawn.
library-document-options-grid-visible = Visible
# Form label: the distance between grid points.
library-document-options-grid-spacing = Grid Spacing
# One grid spacing in the dropdown: $pitch is the number in millimetres,
# already formatted (three decimals).
library-document-options-grid-pitch = { $pitch } mm
# Caption beside the dropdown: $pitches lists the preset spacings,
# already formatted and separated.
library-document-options-grid-presets = { $pitches }
# Form label: the unit coordinates are shown in.
library-document-options-unit = Unit
# Unit segment: millimetres.
library-document-options-unit-mm = mm
# Unit segment: thousandths of an inch.
library-document-options-unit-mil = mil
# Unit segment: inches.
library-document-options-unit-inch = inch
# Unit segment: micrometres.
library-document-options-unit-um = µm

## New Library dialog (mockup row 133)
# Option card title: put the new library under version control.
library-create-options-git = Enable version control (Git)
# Option card help under the version-control title.
library-create-options-git-help = Initialise a Git repository at the library's parent directory and commit on every save. Off by default; can be enabled later.
# Option card title, indented under the version-control card.
library-create-options-lfs = Use Git LFS for binary 3D models
# Option card help under the Git LFS title; the file patterns and the
# git lfs command are not translated.
library-create-options-lfs-help = Tracks *.step, *.stp, *.wrl, *.iges via Git LFS. Requires git lfs installed locally.
# Refusal banner action: reopen the save-as picker to pick another place.
library-create-options-relocate = Choose another location…
# Tooltip of the disabled Create Library button while a refusal shows.
library-create-options-refused-tip = Choose another location, or turn off version control.
# Refusal banner when the chosen path already holds a library. $file is its
# file name.
library-create-options-exists = A library already exists in this folder: { $file }.
# Tooltip of the disabled Create Library button while that refusal shows.
library-create-options-exists-tip = A library already exists in this folder. Choose another location first.
# Refusal banner when the chosen file name cannot be used on every system.
# $file is the file name.
library-create-options-bad-name = { $file } cannot be a library file name. It must end in .snxlib, must not use \ / : * ? " < > | or end in a dot or space, and must not be a name Windows reserves, such as CON.
# Refusal banner when the project already holds this library, not yet created.
# $file is its file name.
library-create-options-pending = { $file } is already waiting to be created. Save the project to create it, or choose another location.
# Tooltip of the disabled Create Library button while either refusal shows.
library-create-options-path-tip = Choose another location first.
# Refusal banner action: open the library already at the chosen path.
library-create-options-open-existing = Open existing library

## Library Updates (mockup row 135)
# Message over the drift table. $count is how many placed components differ
# from their library rows (a whole number).
library-updates-summary =
    { $count ->
        [one] { $count } placed component drifted from the library since this schematic was last saved.
       *[other] { $count } placed components drifted from the library since this schematic was last saved.
    }
# Summary pill: $count components (a whole number) have a major version change.
library-updates-count-major = { $count } major
# Summary pill: $count components (a whole number) have a minor version change.
library-updates-count-minor = { $count } minor
# Summary pill: $count components (a whole number) have a patch version change.
library-updates-count-patch = { $count } patch
# Column heading of the drift table: the placed part (designator and Internal PN).
library-updates-column-part = Part
# Column heading: the library the part comes from.
library-updates-column-library = Library
# Column heading: the part's version and its library row's version now.
library-updates-column-version = Version
# Column heading: how large the version change is.
library-updates-column-change = Change
# Change pill: a major version change, which may break the placed part.
library-updates-change-major = ⚠ Major
# Change pill: a minor version change.
library-updates-change-minor = Minor
# Change pill: a patch version change.
library-updates-change-patch = Patch
# Version cell: $current is the placed part's version, $latest its library
# row's version now.
library-updates-version = { $current } → { $latest }
# Conflict line: caption before the value the placed part holds.
library-updates-conflict-yours = yours
# Conflict line: caption before the value the library row holds now.
library-updates-conflict-library-now = library now
# Conflict answer: keep the placed part's own value.
library-updates-keep-mine = Keep mine
# Conflict answer: take the library row's value.
library-updates-use-library = Use library value
# Conflict line: the field that differs, the part's footprint.
library-updates-field-footprint = Footprint
# Conflict line: the field that differs, the part's manufacturer.
library-updates-field-manufacturer = Manufacturer
# Conflict line: the field that differs, the manufacturer part number.
library-updates-field-mpn = MPN

## Library Browser tab, Graphite (mockup row 118)

# Shown in place of the tab when its library is not mounted. $path is the
# library folder.
library-browser-not-mounted = Library not mounted: { $path }
# Hint under that line.
library-browser-reopen-hint = Re-open the library through File ▸ Library ▸ Open Library… or via the project tree.
# Header of the narrow column that marks a row without a bound symbol.
library-browser-column-sym = Sym
# Tooltip of that column header.
library-browser-column-sym-tip = Symbol bound
# Header of the narrow column that marks a row without a bound footprint.
library-browser-column-fpt = Fpt
# Tooltip of that column header.
library-browser-column-fpt-tip = Footprint bound
# Tooltip of the red mark of a row whose bound symbol cannot be found.
library-browser-symbol-missing = Broken binding: the bound symbol is missing
# Tooltip of the red mark of a row whose bound footprint cannot be found.
library-browser-footprint-missing = Broken binding: the bound footprint is missing
# Preview pane button: edit the selected row's fields.
library-browser-edit-details = Edit Details
# Preview pane button: bind a symbol to the selected row.
library-browser-pick-symbol = Pick Symbol…
# Preview pane button: bind a footprint to the selected row.
library-browser-pick-footprint = Pick Footprint…
# Tooltip of the preview pane's ⋯ button.
library-browser-more-actions = More actions
# Item of the ⋯ menu: delete the selected row (asks first).
library-browser-delete-selected = Delete Selected
# Note in the preview pane of a library that cannot be edited.
library-browser-read-only-note = This library ships with { -brand-name } and is not editable.
# A preview tile while its drawing is read.
library-browser-preview-loading = Loading…
# A preview tile whose drawing could not be read.
library-browser-preview-unreadable = Could not be read

# library-copy-recovery
# Copy to Library footer primary: copy the stock primitive into the selected library ($library is its name).
library-stock-copy-copy-to = Copy to { $library }
# library-browser-columns-and-row-style
# Tooltip of the column button at the right of the count line, and the
# heading of the chooser it opens.
library-browser-columns = Columns
# Tooltip of the Library panel button that shows one-line rows.
library-panel-rows-compact = Compact rows
# Tooltip of the Library panel button that shows rows with a preview thumbnail.
library-panel-rows-thumbnail = Rows with preview thumbnail
# range-filter-chip
# Chip of an applied range filter: column, operator (≥ ≤ =), number with its prefix, unit. "Value ≥ 1k Ω".
library-range-filter-chip = { $column } { $op } { $value } { $unit }
# Chip of an applied between filter: column, low, high, unit. "Resistance 1k – 100k Ω".
library-range-filter-chip-between = { $column } { $low } – { $high } { $unit }
# Tooltip of a range filter chip.
library-range-filter-chip-tip = Edit this filter
# Tooltip of the × on a range filter chip.
library-range-filter-remove-tip = Remove this filter
# Button that folds a finished range filter editor into its chip.
library-range-filter-done = Done

# symbol-delete-modal
# Title of the confirm a Delete of a symbol still in use opens (mockup row 137).
library-symbol-delete-title = Delete Symbol?
# What Delete anyway does to the rows that bind the symbol (#2572). $count is a whole number.
library-symbol-delete-consequence = { $count ->
        [one] { $count } component row will show a broken symbol binding.
       *[other] { $count } component rows will show a broken symbol binding.
    }
# Keys of the in-use box: the rows, open sheets and closed sheets that use the symbol, and what could not be read.
library-symbol-delete-key-rows = Component rows
library-symbol-delete-key-open-sheets = Open sheets
library-symbol-delete-key-closed-sheets = Closed sheets
library-symbol-delete-key-not-checked = Not checked
# Closed sheets value while they are still being read from disk.
library-symbol-delete-checking-closed = Checking closed sheets of the open projects…
# Opens the symbol picker for one affected row, then returns to the confirm.
library-symbol-delete-rebind-row = Re-bind…
# Opens the symbol picker once and binds the picked symbol to every affected row.
library-symbol-delete-rebind-all = Re-bind all to…
# Lists every affected row. $count is how many rows are listed then.
library-symbol-delete-show-all = Show all { $count }
# A Delete refused because a project changed or changes. $project is the file name of the project, or of an open sheet of none; $reason is a whole sentence.
library-symbol-delete-not-known = Symbol "{ $name }" was not deleted, because its use in { $project } is not known. { $reason } Then press Delete again.
# picker-and-change-component
# Change Component header note: $reference is the part's designator, $sheet the sheet's file name.
library-change-component-note = { $reference } · { $sheet }
# Placeholder of Change Component's search field.
library-change-component-search = Search parts
# Filter chip: only parts drawn with the placed part's symbol.
library-change-component-same-symbol = Same symbol
# Filter chip: only parts with the placed part's value (its class's value parameter).
library-change-component-same-value = Same value
# Filter chip: only parts a distributor last reported in stock.
library-change-component-in-stock = In stock
# Tag of a listed part with as many pins as the placed part.
library-change-component-pins-same = same pins
# Tag of a listed part with another pin count; $row and $placed are whole numbers.
library-change-component-pins-differ = { $row ->
        [one] { $row } pin
       *[other] { $row } pins
    }, not { $placed }
# Tooltip of that tag; $reference is the placed part's designator.
library-change-component-pins-differ-tip = Pins do not match: { $row ->
        [one] { $row } pin
       *[other] { $row } pins
    }, { $reference } has { $placed }
# Card heading: the part placed now.
library-change-component-placed-now = Placed now
# Card heading: the picked part that replaces it.
library-change-component-replace-with = Replace with
# Shown beside the list until a part is picked; $reference is the placed part's designator.
library-change-component-pick-prompt = Pick a part in the list to compare it with { $reference }.
# Section heading of the Now / After table.
library-change-component-parameters = Parameters
# Column headings of the Now / After table.
library-change-component-column-parameter = Parameter
library-change-component-column-now = Now
library-change-component-column-after = After
library-change-component-column-keep = Keep now
# Keep now cell of a row the new part gives the same value.
library-change-component-same = same
# Keep now cell of a row the new part replaces: the off box, this caption
# beside it and the reason below as its tooltip.
library-change-component-replaced = replaced
library-change-component-replaced-reason = The new part sets this value, so it cannot be kept.
# After cell of a user parameter the new part does not have.
library-change-component-not-in-part = not in part
# Caption after a user parameter's name.
library-change-component-user = user
# Names of the part-data rows of the table.
library-change-component-value = Value
library-change-component-footprint = Footprint
library-change-component-datasheet = Datasheet
# Section heading: what the change keeps.
library-change-component-kept = Kept
# What the change keeps; $matched and $total are whole numbers of pins.
library-change-component-kept-summary = Designator { $reference } · position and rotation · pins matched by number, { $matched } of { $total }
# The same with the pins that keep a net (mockup row 155); $pins is a comma-separated list of kept-pin lines.
library-change-component-kept-summary-pins = Designator { $reference } · position and rotation · { $pins } (pins matched by number, { $matched } of { $total })
# The same when the pins were mapped by hand.
library-change-component-kept-summary-mapped = Designator { $reference } · position and rotation · { $pins } (pins as mapped, { $matched } of { $total })
# One pin of the new part and the net it keeps; $pin is a pin number, $net a net name.
library-change-component-kept-pin = pin { $pin } on { $net }
# One pin of the new part on a net no label names.
library-change-component-kept-pin-unnamed = pin { $pin } on an unnamed net
# The pin list of a hand mapping that keeps no pin on a net.
library-change-component-kept-no-nets = no pin on a net
# Section heading of the scope choice.
library-change-component-apply-to = Apply to
# Scope choice: only the part the change started on.
library-change-component-scope-this = Only { $reference } on this sheet
# Primary button; $count is the whole number of parts changed.
library-change-component-apply = { $count ->
        [one] Change { $count } part
       *[other] Change { $count } parts
    }
# Primary button when the change loses connections or data.
library-change-component-apply-anyway = { $count ->
        [one] Change { $count } part anyway
       *[other] Change { $count } parts anyway
    }
# Footer caption of Change Component.
library-change-component-footer = One undo step. The PCB footprint changes on Update PCB.
# Change Component warnings; $unit is a whole number, $pins a comma-separated list of pin numbers and $count how many there are. Each names the pins as pins, so a pin number never reads as a count.
library-change-component-warn-unit = The new part has no drawing for unit { $unit }.
library-change-component-warn-dangling = { $count ->
        [one] Pin { $pins } is connected and has no match on the new part; its wire will dangle.
       *[other] Pins { $pins } are connected and have no match on the new part; their wires will dangle.
    }
library-change-component-warn-moved = { $count ->
        [one] Pin { $pins } sits elsewhere on the new part; its wire will no longer reach it.
       *[other] Pins { $pins } sit elsewhere on the new part; their wires will no longer reach them.
    }
library-change-component-warn-gained = { $count ->
        [one] New pin { $pins } lands on a wire it was not mapped to.
       *[other] New pins { $pins } land on wires they were not mapped to.
    }
# A hand pin mapping carries these connected pins' wires to their new pins.
library-change-component-warn-carried = { $count ->
        [one] The wire of pin { $pins } moves with it to its new pin.
       *[other] The wires of pins { $pins } move with them to their new pins.
    }
# A hand pin mapping the sheet cannot follow; $reason says why. Change is refused.
library-change-component-warn-refused = The pin mapping cannot be followed: { $reason }
# range-filter-chip glyph
# The × that removes an applied range filter chip.
library-range-filter-remove = ✕

## Library dialog commands (#3013): why a command did nothing.

library-command-needs = `{ $command }` needs the operand `{ $operand }`
library-command-library-unknown = No open library is { $library }; name an open library by its id or its .snxlib path
library-command-options-open = The Document Options dialog is open on { $name }; close it first
library-command-options-not-applied = Document Options' Apply did not run on { $name }, so nothing was applied
library-command-sheet-color = `sheet_color` is one of black, white, dark_gray, light_gray, cream
library-command-unit = `unit` is one of mm, mil, inch, um
library-command-updates-none = No library updates wait for { $sheet }
library-command-updates-designator = No library update waits for { $designator } on { $sheet }
library-command-updates-field = `use_library` takes designator:field, the field one of footprint, manufacturer, mpn; { $item } is not one
library-command-updates-no-conflict = { $designator } has no { $field } conflict with its library row
library-command-stock-not-open = The stock library is not open
library-command-stock-kind = `kind` is symbol or footprint
library-command-stock-unknown = The stock library has no { $kind } named { $name }
library-command-stock-many = { $count } stock primitives of that kind are named { $name }; nothing was copied
library-command-stock-busy = The Copy to Library dialog is open for { $name }; finish it first
library-command-stock-running = A copy of { $name } is already running
library-command-recovery-action = `action` is one of locate, remove, skip, reinit, read_only
library-command-recovery-located = `locate` needs the operand `located`, the .snxlib at its new place
library-command-recovery-not-missing = { $path } is not a missing library of an open project
library-command-recovery-other = The recovery of { $path } is open; answer it first
library-command-recovery-no-git = No Git Repository Missing recovery is open for { $path }; open the library to raise it
library-command-recovery-busy = { $path } is still being written; run the re-init again once that has finished
library-command-recovery-mounting = { $path } is still being opened; run read_only again once that has finished
library-command-recovery-read-only-failed = { $path } did not open read only: { $error }
library-command-recovery-locate-failed = { $located } did not open as a library: { $error }
library-command-recovery-locate-no-reason = { $located } did not open as a library, and its open gave no reason
library-command-new-open = The New Library dialog is open for { $path }; finish it first
library-command-new-lfs = `lfs=true` needs `git=true`: Git LFS works only in a Git repository
library-command-new-not-registered = { $path } cannot be a library path; nothing was registered
# #4062: a command client's `open_document` of a .snxlib, refused before anything opens.
library-command-open-not-a-document = a library is not a document: it opens with its project. Read it with `query_library`; `document_info` lists a project's libraries.
# #2944: the library row commands. $field, $state, $revision, $operand and $part are what was given.
library-command-row-read-only = Library { $library } is read-only, so nothing was written
library-command-row-field = A row has no field `{ $field }`; use internal_pn, class, description, manufacturer, mpn or parameters.<name>
library-command-row-value = `{ $field }` cannot be set to that value: { $reason }
library-command-row-state = `state` must be draft, in_review, released, deprecated or obsolete, not `{ $state }`
library-command-row-revision = `revision` must be a whole number, not `{ $revision }`
library-command-row-part-needs = `library_set_part` needs `manufacturer`, `mpn` or both
library-command-row-table = Library { $library } has no table `{ $table }`; its tables are { $tables }
library-command-row-pn-taken = Part number `{ $part }` is already used by a row of table { $table }; nothing was written
library-command-row-empty = `{ $operand }` cannot be empty
library-command-row-stale = Row { $part } of { $library } changed after it was read, so nothing was written; query it again and retry
library-command-row-failed = `{ $command }` wrote nothing: { $reason }

# Library import (#3113, #3114). $env is an environment variable.
library-import-not-installed = No library converter was found. Install one as a program named signex-<format>-import on PATH, or list converter programs in { $env }.
# $env is an environment variable, $path a file path.
library-import-override-not-a-file = { $env } is set to { $path }, which is not a file. Point it at the converter, or unset it to search PATH.
# $env is an environment variable, $path a file path.
library-import-override-not-absolute = { $env } is set to { $path }, which is not an absolute path. Point it at the converter by its full path, or unset it to search PATH.
# $converter is a program name, $error the reason.
library-import-describe-failed = Could not ask { $converter } what it imports: { $error }
# $contract is a version such as 2.0.
library-import-unsupported-contract = { $converter } speaks converter contract { $contract }, which this { -brand-name } does not support. Update { -brand-name }, or install an older converter.
library-import-path-not-absolute = { $path } is not an absolute path.
library-import-start-failed = Could not start { $path }: { $error }
library-import-cancelled = The import was cancelled.
# $seconds is a whole number.
library-import-silent = The converter reported nothing for { $seconds } s and was stopped.
# $error is the converter's own message.
library-import-converter-failed = The converter failed: { $error }
# $status is the process exit status, $stderr the end of its error output.
library-import-no-summary = The converter ended without a result ({ $status }). { $stderr }
# $code is the exit code, $exit the result the converter printed.
library-import-exit-mismatch = The converter exited with { $code } but reported { $exit }; the import is treated as failed.
# $output is the folder the library was written to.
library-import-path-outside = The converter reported { $path }, which is not inside { $output }.
library-import-path-unreadable = The converter reported { $path }, which cannot be read: { $error }
library-import-wait-failed = Could not wait for the converter: { $error }
# $count is a whole number, $paths a comma-separated list of files.
library-import-uncommitted = { $count ->
        [one] The library has an uncommitted change ({ $paths }). An update would overwrite it: commit or discard it first.
       *[other] The library has { $count } uncommitted changes ({ $paths }). An update would overwrite them: commit or discard them first.
    } While an update runs, files added to the library folder from outside { -brand-name } are removed if it fails, and replaced by the imported snapshot if it succeeds.
library-import-git-failed = The library was written, but its version history could not be recorded: { $error }
library-import-no-library-file = { $path } holds no .snxlib library file.
library-import-failed-title = Library Import Failed
library-import-done-title = Library Imported
# $name is the library name, $parts and $skipped whole numbers.
library-import-done = Imported { $name } to { $path }: { $parts } parts, { $skipped } skipped. See import-report.md there for what was approximated or left out.
# $count is a whole number.
library-import-local-commits = { $count ->
        [one] The library has { $count } commit that is not an import. Updating replaces its content with the source; the commit stays in the history.
       *[other] The library has { $count } commits that are not imports. Updating replaces their content with the source; the commits stay in the history.
    } Files added to the library folder from outside { -brand-name } during the update are removed if it fails, and replaced by the imported snapshot if it succeeds.
# $path is the library being imported.
library-import-running = An import of { $path } is still running; wait for it to finish or cancel it.
library-import-no-project = No project is open to add the library to; it was added for all projects instead.
# $path is the folder the converter reported, $output the one it was given.
library-import-library-not-output = The converter reported the library at { $path }, not in { $output } where it was asked to write it.
library-import-not-a-repository = { $path } has no version history, so it is not an imported library that can be updated. Import into a new folder instead.
library-import-no-import-history = { $path } holds a library with version history, but { -brand-name } did not import it, so it is not updated over. Import into a new folder instead.
# $what names an unsaved document or editor.
library-import-unsaved = The library has unsaved changes in { -brand-name } ({ $what }). Save or close them before updating it.
# $error is why the update failed.
library-import-update-restored = The update failed, and the library was restored to its last import: { $error } Files added to the library folder from outside { -brand-name } while the update ran were removed too.
# $error is why the update failed, $reason why the restore did not happen.
library-import-update-not-restored = The update failed: { $error } The library could not be restored to its last import ({ $reason }); check its folder before using it.
# $path is the imported library, $other the mounted library with the same id.
library-import-id-clash = The imported library { $path } has the same library id as { $other }, which is already open, so it was not added. Close the other library first.
# $path is the staging folder a preview would create.
library-import-staging-exists = Something is already at { $path }, where the preview would be written. Remove it or choose another folder.
# $path is the library folder.
library-import-target-changed = { $path } was created or changed after the preview, so the library was not moved there. The preview is kept: empty or remove that folder and press Import again, or go back and choose another folder.
# $path is the library folder, $error the system's reason.
library-import-move-failed = The previewed library could not be moved to { $path }: { $error }
# $target is the library folder, $staging the folder the rest was kept in, $error the system's reason.
library-import-library-split = Moving the library into { $target } failed ({ $error }) and what had moved could not all be moved back, so the library is split between { $target } and { $staging }. Neither folder is complete; both are kept and nothing will be removed. Move the files of { $staging } into { $target } by hand, or remove both and import again.
# Import Library dialog (mockup row 211, #3117–#3120).
# $step is 1, 2 or 3, $name the step's name.
library-import-dialog-step-note = Step { $step } of 3 · { $name }
library-import-dialog-step-source = Source and options
library-import-dialog-step-preview = Preview
library-import-dialog-step-import = Import
library-import-dialog-pick-title = Choose the library files to import
library-import-dialog-database-pick-title = Choose the database
library-import-dialog-location-pick-title = Choose where to save the library
library-import-dialog-source = Source
library-import-dialog-kind-files = Library files
library-import-dialog-kind-database = Database link
library-import-dialog-browse = Browse…
library-import-dialog-no-source = No files chosen
# $first is a file name, $count how many more files were chosen.
library-import-dialog-sources-many = { $count ->
        [one] { $first } and 1 other file
       *[other] { $first } and { $count } other files
    }
library-import-dialog-detected = Detected
# $converter and $version come from the converter's own description.
library-import-dialog-read-by = Read by { $converter } { $version }
library-import-dialog-choose-converter = Several converters read these files; choose one.
# $file is the file name.
library-import-dialog-unreadable = No installed converter reads { $file }.
library-import-dialog-no-common = No one converter reads all of these files; import them separately.
library-import-dialog-looking = Looking for library converters…
library-import-dialog-not-installed-title = Library converter not installed.
library-import-dialog-not-installed-next = Next is available once a converter is installed.
library-import-dialog-rescan = Look again
library-import-dialog-database = Database
library-import-dialog-database-placeholder = The database the link file names
library-import-dialog-database-change = Change…
library-import-dialog-database-help = Leave it empty to use the database the link file names. It is read once, during the import; the new library keeps no link to it.
library-import-dialog-name = Name
library-import-dialog-name-placeholder = Library name
library-import-dialog-name-invalid = This name cannot be used as a folder name.
library-import-dialog-location = Location
library-import-dialog-location-caption = Default ~/Signex/Libraries/<name> · follows the name until the location is changed by hand
library-import-dialog-location-empty = Choose where to save the library.
library-import-dialog-location-not-absolute = The location must be a full path.
library-import-dialog-mount-all = Mount for all projects
library-import-dialog-mount-all-help = The library shows in the Library panel of every project. Off: it is added to this project's libraries only.
library-import-dialog-mount-no-project = No project is open, so it is mounted for all projects.
library-import-dialog-models = Include 3D models (embedded)
library-import-dialog-models-help = Each footprint carries its 3D model inside the new library, so it works on any computer.
library-import-dialog-snapshot = Imported once, as a snapshot. A re-import overwrites it.
library-import-dialog-next = Next
library-import-dialog-checking = Checking the folder…
# $path is the chosen folder.
library-import-dialog-target-not-empty = { $path } already holds files. Choose an empty or a new folder.
library-import-dialog-target-not-folder = { $path } is a file, not a folder.
library-import-dialog-target-unreadable = { $path } cannot be read: { $error }
library-import-dialog-preview-running = Reading the source; nothing is written yet…
# $error is why the dry run failed.
library-import-dialog-preview-failed = The preview failed: { $error }
library-import-dialog-count-parts = Parts
library-import-dialog-count-symbols = Symbols
library-import-dialog-count-footprints = Footprints
library-import-dialog-count-models = 3D models
library-import-dialog-count-skipped = Skipped
library-import-dialog-severity-error = Skipped
library-import-dialog-severity-dropped = Dropped
library-import-dialog-severity-approximated = Approximated
library-import-dialog-severity-info = Info
library-import-dialog-severity-other = Other
library-import-dialog-filter-placeholder = Filter by name, message or code
library-import-dialog-list-empty = Nothing is approximated, dropped or skipped.
library-import-dialog-list-none-match = No item matches the filter.
# $shown and $count are whole numbers.
library-import-dialog-list-more = First { $shown } of { $count } items · narrow the filter to see the rest
library-import-dialog-detail-kind = Kind
library-import-dialog-detail-source = Source
library-import-dialog-detail-code = Code
library-import-dialog-detail-written = Written as
library-import-dialog-detail-not-written = Not written
library-import-dialog-detail-hint = Select an item to see what happens to it.
library-import-dialog-no-drawing = An update's preview writes only the report, so the symbols and footprints can be looked at once the library is updated.
# Drawn preview of a new import (#3171).
library-import-dialog-tab-parts = Parts
library-import-dialog-tab-items = Report items
library-import-dialog-stage-running = Converting the library for the preview; nothing goes into the library folder until Import…
library-import-dialog-staged-note = The preview waits in a hidden folder beside the library folder. Import moves it there without converting again.
library-import-dialog-parts-reading = Reading the previewed library…
# $error is why the previewed library could not be read.
library-import-dialog-parts-failed = The previewed library could not be read: { $error }
library-import-dialog-parts-filter = Filter by part number, symbol, footprint or manufacturer part number
library-import-dialog-parts-empty = The converter wrote no parts.
library-import-dialog-parts-none-match = No part matches the filter.
# $shown and $count are whole numbers.
library-import-dialog-parts-caption = { $shown } of { $count } parts · alternates are the extra footprints a part may use
library-import-dialog-col-part = Part number
library-import-dialog-col-symbol = Symbol
library-import-dialog-col-footprint = Footprint
# $n is 1 or 2.
library-import-dialog-col-alternate = Alternate { $n }
library-import-dialog-none-mark = —
library-import-dialog-part-hint = Select a part to see its symbol, footprint and parameters.
library-import-dialog-part-reading = Reading the part…
# $error is why the part could not be read.
library-import-dialog-part-failed = The part could not be read: { $error }
library-import-dialog-part-no-symbol = No symbol
library-import-dialog-part-no-footprint = No footprint
library-import-dialog-part-manufacturer = Manufacturer
library-import-dialog-part-suppliers = Suppliers
library-import-dialog-part-parameters = Parameters
# $first and $second are a name and its part number.
library-import-dialog-part-pair = { $first } · { $second }
library-import-dialog-part-none-listed = None listed
library-import-dialog-moving = Moving the previewed library into place…
# $count is a whole number.
library-import-dialog-skipped-banner = { $count ->
        [one] 1 item will be skipped. It is listed in the loss report after the import.
       *[other] { $count } items will be skipped. They are listed in the loss report after the import.
    }
# $why says what was wrong with the report.
library-import-dialog-report-missing = The converter left no readable report ({ $why }); only the counts are shown.
library-import-dialog-nothing-written = Nothing is written until Import.
# Step 2's Back, with the arrow of the mockup (row 211).
library-import-dialog-back = ← Back
# $count is a whole number.
library-import-dialog-import-parts = { $count ->
        [one] Import 1 part
       *[other] Import { $count } parts
    }
library-import-dialog-phase-read = Reading the source
library-import-dialog-phase-convert = Converting
library-import-dialog-phase-write = Writing the library
library-import-dialog-phase-models = Embedding 3D models
library-import-dialog-phase-starting = Starting the converter…
# $done and $total are whole numbers.
library-import-dialog-done-of = { $done } of { $total }
# $percent is a whole number.
library-import-dialog-percent = { $percent } %
library-import-dialog-now = Now:
# $time is the elapsed time as m:ss, or h:mm:ss from an hour on.
library-import-dialog-elapsed = Elapsed { $time }
# $seconds is a whole number, $path the library folder.
library-import-dialog-silence = No progress for { $seconds } s stops the import. A stopped or cancelled import leaves nothing behind in { $path }.
library-import-dialog-cancel-rule = Cancel stops after the current item and removes what was written.
library-import-dialog-cancelling = Cancelling…
library-import-dialog-cancelled = The import was cancelled.
# $error is why the import failed.
library-import-dialog-failed = The import failed: { $error }
# $path is the library folder.
library-import-dialog-removed = Nothing was kept in { $path }.
library-import-dialog-kept = Files it wrote may remain in { $path }; check the folder.
library-import-dialog-route-arrow = →
# $label is a severity name, $count a whole number.
library-import-dialog-severity-chip = { $label } { $count }
# $key and $value come from the converter's report.
library-import-dialog-detail-line = { $key }: { $value }
library-import-dialog-stop-now = Stop now
library-import-dialog-run-stopping = The previous run is stopping…
# $path is the library folder.
library-import-dialog-unchanged = The import was refused before it started, so nothing was changed in { $path }.
library-import-dialog-other-run = Another library import is running.
# $path is the chosen folder.
library-import-dialog-target-link = { $path } is a link to another place. Choose the folder itself, or a new folder.
# Import Library dialog, the result and loss report (#3121).
library-import-dialog-step-done = Done
# $name is the library's name.
library-import-dialog-stored-note = Loss report · { $name }
library-import-dialog-tab-result = Result
library-import-dialog-tab-report = Loss report
# $name is the library's name.
library-import-dialog-result-imported = { $name } imported
library-import-dialog-result-updated = { $name } updated
library-import-dialog-count-imported = Imported
# $approximated, $dropped and $skipped are whole numbers.
library-import-dialog-report-summary = { $approximated } approximated · { $dropped } dropped · { $skipped } skipped
library-import-dialog-view-report = View loss report
library-import-dialog-meaning-error = not imported
library-import-dialog-meaning-dropped = imported without this item
library-import-dialog-meaning-approximated = imported, drawn as close as { -brand-name } can
library-import-dialog-meaning-info = imported, nothing lost
library-import-dialog-meaning-other = a kind of loss this { -brand-name } does not know
# $path is the library folder, $why what was wrong with its report.
library-import-dialog-report-unreadable = { $path } has no readable import report ({ $why }). Only a library made by Import Library has one.
# $converter and $version come from the report.
library-import-dialog-report-header = { $name } · converted by { $converter } { $version }
# $code is the converter's item code, $count a whole number.
library-import-dialog-code-count = { $code } · { $count }
# $path is the file the report was saved to.
library-import-dialog-report-saved = Saved the report to { $path }.
library-import-dialog-report-save-failed = Could not save the report to { $path }: { $error }
library-import-dialog-report-open-failed = Could not open { $path }: { $error }
library-import-dialog-save-report = Save report…
library-import-dialog-open-report = Open report
library-import-dialog-open-in-browser = Open in Library Browser
library-import-dialog-save-report-title = Save the loss report
library-import-dialog-menu-view-report = View import report
# Import Library dialog, mounting and updating an import (#3123).
# $path is the library folder.
library-import-dialog-restored = { $path } was put back to its last import.
# $reason is why it could not be put back.
library-import-dialog-not-restored = { $path } could not be put back to its last import ({ $reason }); check the folder before using it.
# $path is the chosen folder.
library-import-dialog-update-offer = { $path } holds an imported library. Update it from the source: the update is one new commit, it deletes and overwrites only what the converter wrote, and parts you added stay.
library-import-dialog-update-accept = Update this library
library-import-dialog-update-taken = Next previews the update.
# $count is a whole number.
library-import-dialog-update-parts = { $count ->
        [one] Update with 1 part
       *[other] Update with { $count } parts
    }
# $seconds is a whole number, $path the library folder.
library-import-dialog-silence-update = No progress for { $seconds } s stops the update. A stopped or cancelled update puts { $path } back to its last import.
library-import-dialog-cancel-rule-update = Cancel stops after the current item and puts the library back to its last import.
library-import-dialog-mounted = Mounted
library-import-dialog-mounted-all = For all projects
# $project is the project's name.
library-import-dialog-mounted-project = For { $project }
library-import-dialog-mounted-unrecorded = For this session only: the project it was meant for closed before the import ended.
# $other is the open library with the same id.
library-import-dialog-mounted-clash = Not mounted: { $other } has the same library id. Close it, then open this library.
library-import-dialog-mounting = Mounting…
library-import-dialog-history = History
# $commit is the start of a commit id.
library-import-dialog-history-commit = Commit { $commit }
library-import-dialog-history-unchanged = Unchanged since the last import; no commit was added.
library-import-dialog-requires = Requires
# $name is an open library.
library-import-dialog-requires-open = { $name } (open)
# $id is a library id.
library-import-dialog-requires-missing = Library { $id } (not open; open it so the parts that use it resolve)
# Import Library dialog, what went wrong (#3124).
# $status is the process exit status.
library-import-dialog-crashed = The converter ended without finishing ({ $status }): it crashed or was stopped from outside { -brand-name }.
# $error is the converter's own message.
library-import-dialog-fatal = The converter could not convert the library (exit 1): { $error }
library-import-dialog-stderr = The converter's last error output:
# $count is a whole number.
library-import-dialog-partial = { $count ->
        [one] Imported with losses: 1 item was dropped or not imported. The loss report lists it.
       *[other] Imported with losses: { $count } items were dropped or not imported. The loss report lists each one.
    }
library-import-dialog-unreadable-hint = Install a library converter that reads this kind of file, then press Look again.
# A manufacturer part's lifecycle as its maker states it (#3046). The
# Components panel words a row's Released, Deprecated and Obsolete states
# with the same three (#1297).
library-mfr-lifecycle-active = Active
library-mfr-lifecycle-nrnd = NRND
library-mfr-lifecycle-eol = EOL
library-mfr-lifecycle-unknown = Unknown
# Where an alternate's stock or lifecycle comes from. $distributor is the
# distributor that reported it, $when the time it was fetched.
library-supply-manual = Entered by hand in the library
library-supply-fetched = From { $distributor }, { $when }
# A hand-entered value hides a fetched one: $value is what the distributor reported.
library-supply-manual-over-fetched = Entered by hand in the library; { $distributor } reported { $value } on { $when }
library-supply-none = No value yet: Refresh All Pricing asks the distributors the row lists
# The Supply tab's lifecycle picker: no hand-entered value, the fetched one is used.
library-supply-lifecycle-fetched = From distributor
# Messages lines of the Components panel's Distributor and Datasheet buttons
# (#3199); $part is the part number, $why what the launcher reported.
library-distributor-link-fix = Fix the distributor link of { $part }: it must start with https:// or http://.
library-distributor-not-opened = The distributor page of { $part } was not opened: { $why }.
library-distributor-browser-failed = Set a default browser to open the distributor page of { $part }: it did not launch ({ $why }).
library-datasheet-link-fix = Fix the datasheet link of { $part }: it must start with https:// or http://.
# The footprint Properties panel's 3D model section (#3132).
library-step-title = 3D model
library-step-attach = Attach STEP…
library-step-remove = Remove
# The row keys: the model's original file name, the start of its SHA-256.
library-step-file = File
library-step-hash = SHA-256
library-step-help = Attach a .step or .stp file. It is stored in the footprint file.
# A picked file that is not attached. $file is its name.
library-step-not-step = { $file } was not attached: it is not a STEP file (.step or .stp).
# $size and $limit are byte counts.
library-step-too-large = { $file } was not attached: it is { $size } bytes, over the { $limit }-byte limit for a model.
# $why is the system's reason.
library-step-unreadable = { $file } was not attached: { $why }
library-step-footprint-gone = { $file } was not attached: its footprint is no longer open.
# A table rename refused while a row of its library is being saved (#3260).
# $table is the table's current name.
library-table-rename-while-saving = A row of this library is still being saved, so table { $table } was not renamed. Rename it once the save has finished.
# A row save refused while its table is being renamed (#3260). $table is the
# table's current name. The edit is kept.
library-row-save-while-table-renaming = Table { $table } is being renamed, so this row was not saved. Your edit is kept; save again once the rename has finished.
# A symbol or footprint bind refused because the row's table is being renamed
# (#3351). $table is the table's current name. Nothing is bound.
library-bind-while-table-renaming = Table { $table } is being renamed, so nothing was bound. Pick it again once the rename has finished.
# A row save refused because a document newly pins a PDF the library does not
# hold (#3262). $file is the pinned file's name. The fix comes first: the
# Messages panel cuts a long line.
library-datasheet-pin-missing = Attach the datasheet PDF { $file } again or clear its pin, then save: the library does not hold it.
# A row saved with a pin it already had, whose PDF the library does not hold.
library-datasheet-pin-missing-kept = Attach the datasheet PDF { $file } again or clear its pin: the row was saved, but the library does not hold that PDF.
# library-browser-narrow
# Tooltips of the toggle on the rail a narrow Library Browser folds its
# preview pane into (#2701).
library-browser-preview-show = Show preview
library-browser-preview-hide = Hide preview
# Tooltip of a read-only library's icon on the rail a narrow Library Browser
# folds its sidebar into (#2701). $name is the library's name.
library-browser-rail-read-only = { $name } · read-only

## Project-wide Update from library and the project's body table (#2212)

# $name is the library symbol, $sheets how many sheets of the project changed.
library-update-project-done = Update from library: { $name } changed on { $sheets ->
    [one] 1 sheet
   *[other] { $sheets } sheets
} of the project, as one undo step; save the sheets to keep them.
# $path is the sheet that stopped the update; nothing was changed.
library-update-project-busy = Update from library changed nothing: { $path } is being saved or moved.
library-update-project-read-only = Update from library changed nothing: { $path } is read-only.
library-update-project-not-loaded = Update from library changed nothing: { $path } could not be loaded.
library-update-project-not-changed = Update from library changed nothing: { $path } refused the change.
# $path is a sheet of the project the update could not read, $why the reason.
library-update-project-unreadable = Update from library left { $path } as it was: it could not be read ({ $why }).
# $path is a sheet of the project, open or closed, that is read-only; the update still changed the others.
library-update-project-left-read-only = Update from library left { $path } as it was: it is read-only.
# $ref is a library symbol body version id.
library-update-project-collision = Update from library changed nothing: the project already holds a different body under { $ref }.
# $path is a closed sheet of the project whose file changed after the update read it; nothing was changed.
library-update-project-disk-changed = Update from library changed nothing: { $path } changed on disk after it was read. Run the update again.
# $why is why the closed sheets of the project could not be checked again; nothing was changed.
library-update-project-check-failed = Update from library changed nothing: the project's closed sheets could not be checked again ({ $why }).
# $sheet is a sheet, $ref a body version id. The sheet keeps its bodies in its own file.
project-bodies-collision = { $sheet } holds a library symbol body under { $ref } that differs from the project's; the sheet keeps its bodies in its own file.
# $path is a sheet whose library symbol bodies are kept in its project file, which does not hold all of them.
project-bodies-not-held = { $path } opens read-only: its project does not hold every library symbol body the sheet draws with.

## Change Component pin mapping (#3143, mockup row 214).
# Section heading over the pin mapping table.
library-change-component-pin-mapping = Pin mapping
# Column headings of the pin mapping table.
library-change-component-column-old-pin = Old pin
library-change-component-column-net = Net
library-change-component-column-new-pin = New pin
# The New pin choice that maps an old pin to no pin of the new part.
library-change-component-pin-unconnected = — leave unconnected
# The Net cell of an old pin nothing is connected to.
library-change-component-pin-no-net = not connected
# The Net cell of an old pin on a net no label names.
library-change-component-pin-unnamed-net = unnamed net
# Tag on a row whose net would lose its only connection to the part.
library-change-component-net-dropped = net dropped
# Tooltip on a net-dropped row's warning icon; $net is a net name, $reference the designator.
library-change-component-net-dropped-tip = { $net } is dropped from { $reference }
# The same for a net no label names.
library-change-component-net-dropped-tip-unnamed = An unnamed net is dropped from { $reference }
# Table footer; $mapped and $unconnected are whole numbers of old pins.
library-change-component-pin-counts = { $mapped ->
        [one] { $mapped } pin mapped
       *[other] { $mapped } pins mapped
    }, { $unconnected } left unconnected
# Text action under the table: drop the hand mapping.
library-change-component-pin-reset = Reset to match by number
# Caption under the pin mapping table.
library-change-component-pin-help = Pins start matched by number. Pick another pin of the new part, or leave a pin unconnected; a net that would lose its only connection to this part is marked.
# Kept line: an old pin left unconnected whose net loses the part; $pin is a pin number, $net a net name, $reference the designator.
library-change-component-kept-dropped = pin { $pin } left unconnected: { $net } loses { $reference }
# The same for a net no label names.
library-change-component-kept-dropped-unnamed = pin { $pin } left unconnected: an unnamed net loses { $reference }
# Refusals for a library on a library server (#3425); $library is the library's name. Each names the feature the library does not have: it keeps no git repository and no files beside its library file.
library-server-no-commit = Commit now is not available for a library-server library: { $library } keeps its changes on the server, not in a git repository.
library-server-no-history = History is not available for a library-server library: { $library } keeps no git history.
library-server-no-restore = Restoring from history is not available for a library-server library: { $library } keeps no git history.
library-server-no-version-control = Enable Version Control is not available for a library-server library: { $library } is not a folder of files.
library-server-no-primitive-files = Saving a symbol or footprint file is not available for a library-server library: { $library } keeps no files beside its library file.
library-server-no-git-repair = Repairing a git repository is not available for a library-server library: { $library } has none.
# Messages warnings when a library's `.gitattributes` is not a regular file,
# so its rules were not added (#3830); $library is the library's name. The
# file name `.gitattributes` and Git LFS are not translated.
library-vcs-lfs-rules-skipped = { $library }: the Git LFS rules were not added, because its .gitattributes is not a regular file (a link, or a read-only or hard-linked file). Before adding 3D models, replace .gitattributes with a regular file that has the Git LFS lines for the 3D model extensions.
library-import-attributes-skipped = { $library }: the line-ending and footprint diff rules were not added, because its .gitattributes is not a regular file (a link, or a read-only, hard-linked or non-UTF-8 file). Replace it with a regular file, then update the import.
