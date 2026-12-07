# Importing a pin-assignment file (#1303): the pins of an MCU or FPGA named
# in a file become net labels on the pins of one part of the project. Pin
# names, net names, references and file names are not localised.

# Title of the open file dialog; it also names the preview window.
pin-import-title = Import Pin Assignments
# The open dialog's filter.
pin-import-filter-files = Pin assignment files

# A Messages line. $file is the file's path, $why one of the pin-import-why
# messages below or the system's words.
pin-import-failed = Could not import { $file }: { $why }

# Why a file is refused. $megabytes is the largest size read.
pin-import-why-too-large = the file is larger than { $megabytes } MB
pin-import-why-not-regular = it is not a regular file
pin-import-why-not-utf8 = the file is not UTF-8 text
pin-import-why-empty = the file holds no pin assignments
# $titles lists the column titles a table file may use, comma separated.
pin-import-why-no-pin-column = the file has no pin column (accepted titles: { $titles })
pin-import-why-no-net-column = the file has no net column (accepted titles: { $titles })
# A pin given two nets. $pin is the pin as the file writes it, $first_net the
# net on line $first_line, $net the net on line $line.
pin-import-why-duplicate = pin { $pin } is given two nets: { $first_net } on line { $first_line } and { $net } on line { $line }
# $expected says what the line should hold, in the reader's words.
pin-import-why-bad-line = line { $line }: { $expected }
# $name is the file's name.
pin-import-why-unsupported = { $name } is not a supported pin file (use .ioc, .xdc, .csv, .tsv or .txt)

# Under the preview window's title. $file is the file's name.
pin-import-subtitle = { $file }

# The part's field. The file names no part, so the reference is asked for.
pin-import-part-label = Part
pin-import-part-placeholder = Reference, for example U1
pin-import-part-hint = The file names pins, not a part: type the reference of the part it is for. Every sheet and unit of the project is searched.
# $part is the reference typed.
pin-import-part-missing = No placed symbol has the reference { $part }.
pin-import-part-blank = Type the reference of the part to see what the file changes.

# Under the part's field. $matched is how many pins the file names on the
# part, then how many of those get a new label, already carry the net, or
# carry another one.
pin-import-summary =
    { $matched ->
        [one] { $matched } pin matched
       *[other] { $matched } pins matched
    }: { $new } new, { $same } already labelled, { $conflicts } in conflict.
# $unmatched is how many assignments name no pin of the part, $skipped how
# many lines of the file named a pin but no net.
pin-import-file-counts = { $unmatched } not on the part, { $skipped } skipped in the file.
# Under the counts.
pin-import-undo = Apply is one undo step across the sheets. Nothing changes until you apply. A conflict is left off: ticking it replaces the label on that pin, or joins the net it is on.
# $part is the reference, $list the assignments no pin takes, comma
# separated.
pin-import-unmatched = Not on { $part }: { $list }
# One entry of that list. $pin is the pin as the file writes it, $line its
# line.
pin-import-unmatched-item = { $pin } (line { $line })
# $count is how many sheets of the project are not open, so are not searched.
pin-import-closed-sheets =
    { $count ->
        [one] { $count } sheet of the project is not open and is left out. Open it and import again.
       *[other] { $count } sheets of the project are not open and are left out. Open them and import again.
    }
# $sheet is the anchor sheet's file name.
pin-import-sheet-gone = { $sheet } is no longer open.

# Column headings of the preview's table.
pin-import-column-sheet = Sheet
pin-import-column-pin = Pin
pin-import-column-net = Net
pin-import-column-state = Now

# The state cell of a row.
pin-import-state-new = New label
pin-import-state-same = Already labelled
# A conflict whose name is a label on the pin's tip: ticking it replaces that
# label. $existing is its text.
pin-import-state-replaces = Replaces label { $existing }
# A conflict whose name comes from a net the tip joins (a label further along
# the wire, a power port): ticking it adds a label and leaves that one.
# $existing is the net's name.
pin-import-state-joins = Joins net { $existing }

# The preview's confirm button. $count is how many labels are ticked.
pin-import-apply =
    { $count ->
        [one] Apply { $count } label
       *[other] Apply { $count } labels
    }
