# Bottom-up hierarchy (#1276): Create Sheet Symbol From Sheet and the
# Synchronize Sheet Entries and Ports dialog. Port and entry names are not
# localised.

# Title of the file dialog that picks the sheet to make a sheet symbol for.
sheet-sync-pick-title = Create Sheet Symbol From Sheet

# Dialog title.
sheet-sync-title = Synchronize Sheet Entries and Ports

# Under the title. $symbol is the sheet symbol's name, $file its sheet file.
sheet-sync-subtitle = { $symbol } · { $file }

# Under the change table.
sheet-sync-intro = Apply is one undo step. A sheet that is not open is changed in memory and stays unsaved until you save it.

# Heading over the two direction cards.
sheet-sync-which-side = Which side wins

# The two directions of the sync, each with what it moves where. $symbol is
# the sheet symbol's name, $file its sheet file.
sheet-sync-to-symbol = Sheet to sheet symbol
sheet-sync-to-sheet = Sheet symbol to sheet
sheet-sync-to-symbol-line = Ports on { $file } become entries on { $symbol }.
sheet-sync-to-sheet-line = Entries on { $symbol } become ports on { $file }.

# The drawing. $name is the sheet symbol or the sheet file it shows.
sheet-sync-preview = Preview
sheet-sync-preview-after-caption = { $name } after Apply
sheet-sync-preview-before-caption = { $name } as it is now
sheet-sync-preview-after = After
sheet-sync-preview-before = Before
sheet-sync-preview-expand = Expand preview
sheet-sync-preview-collapse = Shrink preview
# Over a renamed entry: its current name.
sheet-sync-preview-was = was { $name }
# The legend's note on the entry shapes.
sheet-sync-legend-shapes = Input points in, Output points out, Bidirectional and Tri-state point both ways, Passive is square

# The change table. $name is the sheet symbol or the sheet file it changes.
sheet-sync-changes-to = Changes to { $name }
sheet-sync-change-count = { $count ->
    [one] 1 change
   *[other] { $count } changes
}
sheet-sync-column-change = Change
sheet-sync-column-entry = Entry
sheet-sync-column-io = I/O type
# Over the ticks of the ports Apply would remove.
sheet-sync-column-remove = Remove
# The Change pill of a removal whose tick is off.
sheet-sync-left-out = Kept

# Over the change table when Apply removes ports. $file is the sheet file,
# $ports the port names.
sheet-sync-removal-warning = { $count ->
    [one] Apply removes this port from { $file }: { $ports }. Untick it to keep it.
   *[other] Apply removes these { $count } ports from { $file }: { $ports }. Untick a port to keep it.
}

# The I/O type of an entry or port.
sheet-sync-io-input = Input
sheet-sync-io-output = Output
sheet-sync-io-bidirectional = Bidirectional
sheet-sync-io-tri-state = Tri-state
sheet-sync-io-passive = Passive

# Apply with how many changes it makes.
sheet-sync-apply-count = Apply { $count }

# The Change pill of a row, and the legend's names.
sheet-sync-added = Added
sheet-sync-removed = Removed
sheet-sync-renamed = Renamed

# One renamed entry or port: its old name, then its new one.
sheet-sync-rename-row = { $from } → { $to }

sheet-sync-none = The sheet symbol and its sheet already agree.

# While the sheet is read.
sheet-sync-reading = Reading the sheet…

# The read failed; $why is the reason.
sheet-sync-err-read = The sheet could not be read: { $why }

sheet-sync-err-stale = The sheet, the sheet symbol or the open sheets changed. Close this dialog and open it again.

sheet-sync-err-changed = The sheets changed since the preview, which now shows the current changes. Check them, then Apply again.

# $path is the sheet file.
sheet-sync-err-busy = { $path } is being saved or moved. Try again when that is done.
sheet-sync-err-read-only = { $path } was written by a newer { -brand-name } and opens read-only.
sheet-sync-err-not-loaded = { $path } could not be loaded.
sheet-sync-err-not-changed = { $path } refused the change. The Messages panel says why.
sheet-sync-err-disk-changed = { $path } changed on disk after it was read. Close this dialog and open it again.

sheet-sync-cancel = Cancel
sheet-sync-apply = Apply

# Messages lines (#3491). $why is one of the sheet-sync-why-* reasons; $path
# is the sheet file's full path.
sheet-sync-log-refused = Synchronize Sheet Entries and Ports: nothing was changed: { $why }
sheet-sync-log-parent-closed = Synchronize Sheet Entries and Ports: { $path } is no longer open; nothing was changed.
# $why is the read's own reason.
sheet-sync-why-read-failed = the sheet could not be read ({ $why })
sheet-sync-why-stale = the sheet, the sheet symbol or the open sheets changed
sheet-sync-why-changed = the sheets changed since the preview
sheet-sync-why-busy = { $path } is being saved or moved
sheet-sync-why-read-only = { $path } opens read-only
sheet-sync-why-not-loaded = { $path } could not be loaded
sheet-sync-why-not-changed = { $path } refused the change
sheet-sync-why-disk-changed = { $path } changed on disk after it was read
sheet-sync-why-device = a device sheet's ports come from its library sheet; use Update from Library

# Device Sheet Symbol (#3511, mockup row 230): the picker of the device
# sheets of the open libraries, and the tool's Messages lines. Library,
# sheet and file names are not localised.

# Picker title.
sheet-sync-device-title = Device Sheet Symbol
# The search field's placeholder.
sheet-sync-device-search = Search device sheets
# A library's group heading. $library is the library's name, $count how many
# of its device sheets show.
sheet-sync-device-group = Library · { $library } · { $count }
# Under a card's name. $path is the sheet's path inside its library.
sheet-sync-device-card = { $ports ->
    [one] 1 port
   *[other] { $ports } ports
} · { $path }
sheet-sync-device-reading = Reading the device sheets of the open libraries…
sheet-sync-device-none = No device sheets. Put .snxsch files in the devices/ folder of an open library.
sheet-sync-device-no-match = No device sheet matches the search.
# The footer note: where the cards come from.
sheet-sync-device-footer = devices/ of the open libraries
sheet-sync-device-cancel = Cancel
sheet-sync-device-place = Place

# Messages lines. $why is a reason, $path a sheet file's full path.
sheet-sync-device-log-no-sheet = Device Sheet Symbol works on a schematic sheet.
sheet-sync-device-log-listing-failed = Device Sheet Symbol: the device sheets could not be listed ({ $why })
sheet-sync-device-log-unreadable = Device Sheet Symbol: a device sheet was left out: { $why }
sheet-sync-device-log-target-gone = Device Sheet Symbol: { $path } is no longer open; nothing was placed.
sheet-sync-device-log-other-sheet = Device Sheet Symbol: the symbol on the cursor belongs to { $path }; click on that sheet to place it.
# $name is the placed symbol's name, $library the library its sheet is in.
sheet-sync-device-log-placed = Device Sheet Symbol: placed { $name } from { $library } with { $entries ->
    [one] 1 sheet entry
   *[other] { $entries } sheet entries
}.
sheet-sync-device-log-refused = Device Sheet Symbol: the edit was refused; nothing was placed.

# A placed device sheet symbol (#3511, mockup row 230 states 3 and 4).
# The link drawn above its body: $library is the library's name, $name the
# library sheet's name.
sheet-sync-device-link = { $library } ▸ { $name }
# The warning pill under a symbol whose library sheet changed. $added,
# $removed and $changed count ports: new, gone, and with another direction.
sheet-sync-device-stale-pill = Library sheet changed: { $added ->
    [one] 1 port added
   *[other] { $added } ports added
}, { $removed } removed
sheet-sync-device-stale-pill-changed = Library sheet changed: { $added ->
    [one] 1 port added
   *[other] { $added } ports added
}, { $removed } removed, { $changed } changed
# Messages lines of the check made when a sheet opens, each said once. $sheet
# is the sheet's file name, $name the symbol's name, $library the library's
# name, $path the sheet's path inside the library, $why the read's reason.
sheet-sync-device-log-differs = { $sheet }: "{ $name }" differs from its library sheet ({ $library }). Update from Library applies it.
sheet-sync-device-log-closed = { $sheet }: the library sheet of "{ $name }" cannot be read: the library { $library } is not open. The symbol keeps its entries.
sheet-sync-device-log-cannot-read = { $sheet }: the library sheet of "{ $name }" ({ $path } in { $library }) cannot be read: { $why }. The symbol keeps its entries.
sheet-sync-device-log-replaced = { $sheet }: the library sheet of "{ $name }" ({ $path } in { $library }) was replaced by another sheet. Check it, then Update from Library.
# Context menu and Properties rows.
sheet-sync-device-update = Update from Library
sheet-sync-device-open = Open Device Sheet
# Why Update from Library is greyed, in its tooltip.
sheet-sync-device-why-closed = Its library is not open.
sheet-sync-device-why-current = Nothing differs from the library sheet.
sheet-sync-device-why-unreadable = The library sheet cannot be read.
sheet-sync-device-why-reading = The library sheet is still being read.
# Why the child sheet rows are greyed for a device sheet symbol.
sheet-sync-device-why-ports = A device sheet's ports come from its library sheet
# $name is the symbol's name, $library the library's name.
sheet-sync-device-log-updated = Update from Library: "{ $name }" takes the ports of its library sheet ({ $library }).
sheet-sync-device-log-update-refused = Update from Library: nothing was changed: { $why }
sheet-sync-device-log-open-closed = Open Device Sheet: the library { $library } is not open.
sheet-sync-device-log-open-failed = Open Device Sheet: { $path } in { $library } cannot be read: { $why }
sheet-sync-device-log-sync-refused = Synchronize Sheet Entries and Ports: "{ $name }" is a device sheet symbol. A device sheet's ports come from its library sheet; use Update from Library.
# The Properties section of a device sheet symbol.
sheet-sync-device-properties-title = Library sheet
