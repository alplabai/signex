# The Fabrication Outputs dialog (#2388): File ▸ Fabrication Outputs and the
# palette row.

fab-outputs-title = Fabrication Outputs
# Subtitle: the board the files are made from.
fab-outputs-subtitle = { $board }
fab-outputs-intro = Writes the files a board house and an assembler need. Nothing is written until you press Generate.
# The four groups of kinds (mockup row 115), each with how many of its kinds are ticked.
fab-outputs-group-fabrication = Fabrication
fab-outputs-group-single-file = Single-file job
fab-outputs-group-assembly = Assembly
fab-outputs-group-model = 3D
fab-outputs-group-count = { $ticked } of { $total }
# Each kind: a short title, and under some a muted description.
fab-outputs-gerber = Gerber RS-274X
fab-outputs-gerber-detail = X2 attributes: copper, legend, mask, paste, profile
fab-outputs-drill = Excellon drill
fab-outputs-drill-detail = Plated and non-plated holes, slots, drill table
fab-outputs-centroid = Pick and place (CSV)
fab-outputs-test-netlist = IPC-D-356 test netlist
fab-outputs-ipc2581 = IPC-2581 revision C
fab-outputs-ipc2581-detail = The whole job in one file
fab-outputs-odb = ODB++ job
# Under the ODB++ row; greyed until ODB++ is ticked.
fab-outputs-odb-folder = As a folder instead of one archive
fab-outputs-assembly-pdf = Assembly drawing (PDF)
fab-outputs-assembly-pdf-detail = A page for each side
fab-outputs-assembly-svg = Assembly drawings (SVG)
fab-outputs-assembly-svg-detail = A file for each side
fab-outputs-step = STEP model of the board and its parts
# Under the STEP row; greyed until STEP is ticked.
fab-outputs-step-include-vias = Include vias
fab-outputs-destination = Destination
fab-outputs-name = File name
fab-outputs-folder = Output folder
fab-outputs-browse = Browse…
# Under the folder: how the files are named, from the file name.
fab-outputs-name-example = Files are named { $name }-…, for example { $name }-assembly.pdf.
# Footer, before Generate: how many kinds are ticked.
fab-outputs-selected = { $count ->
    [one] 1 kind of file selected
   *[other] { $count } kinds of file selected
}
# Footer, after Generate: the time the outcome arrived (HH:MM).
fab-outputs-generated = Generated { $time }
fab-outputs-generate-again = Generate again
# The success banner's button.
fab-outputs-open-folder = Open folder
fab-outputs-folder-not-opened = The folder { $folder } could not be opened: { $why }
fab-outputs-notes = Notes
fab-outputs-notes-count = { $count }
# Title of the folder picker.
fab-outputs-pick-folder = Choose the output folder
fab-outputs-generate = Generate
fab-outputs-cancel = Cancel
fab-outputs-close = Close
fab-outputs-writing = Writing the files…
# The footer while the STEP model is made (#2498); its percent.
fab-outputs-writing-step = Making the STEP model… { $percent }%
# The footer button that stops a run; the run writes nothing.
fab-outputs-stop = Stop
fab-outputs-stopping = Stopping…
fab-outputs-stopped = Generate was stopped. Nothing was written; the files already in the folder are unchanged.
fab-outputs-written = { $count ->
    [one] One file written to { $folder }.
   *[other] { $count } files written to { $folder }.
}
# The banner's bold lead; the folder follows it in the mono face.
fab-outputs-written-to = { $count ->
    [one] One file written to
   *[other] { $count } files written to
}
# Messages line when the command runs with no board in view.
fab-outputs-no-pcb = Fabrication Outputs: open a PCB first.
fab-outputs-board-gone = The board was closed. Nothing was written.
fab-outputs-nothing-selected = Choose at least one kind of file.
fab-outputs-bad-name = The file name is empty or holds a character a file name cannot hold.
fab-outputs-no-outline = The board has no outline. Draw one with Board Sketch first.
# An Export Job's Gerber settings that would write a wrong set (#3247).
fab-outputs-gerber-unknown-layers = The Gerber layer list names layers this board does not have: { $why }
fab-outputs-gerber-format-narrow = The board does not fit the Gerber number format: its coordinates need { $why } integer digits. Choose more integer digits, or leading zeros.
# Pours whose fill could not be computed (#4012); $pours is the list of
# fab-outputs-pour-not-filled items.
fab-outputs-pour-fills-failed = Nothing was written: the copper of { $count } pour(s) could not be computed, and the files would leave it out: { $pours }. Fix each pour, or shelve or unfill it to export without its copper.
# One pour of that list: its id and why ($reason is outline, clearance or
# hatch); the -then form is followed by the next pours, $rest.
fab-outputs-pour-not-filled = pour { $pour }: { $reason ->
    [outline] { pcb-pour-unfilled-outline }
    [clearance] { pcb-pour-unfilled-clearance }
   *[hatch] { pcb-pour-unfilled-hatch }
}
fab-outputs-pour-not-filled-then = pour { $pour }: { $reason ->
    [outline] { pcb-pour-unfilled-outline }
    [clearance] { pcb-pour-unfilled-clearance }
   *[hatch] { pcb-pour-unfilled-hatch }
}; { $rest }
# Solid copper zones the geometry cannot hold (#4211); $zones is the list of
# fab-outputs-zone-not-held items. The canvas does not index such a zone, so
# it cannot be picked there; delete_selection takes its id.
fab-outputs-zones-failed = Nothing was written: the copper of { $count } solid zone(s) could not be computed, and the files would leave it out: { $zones }. The canvas cannot select such a zone: delete it by its id with signex-cli (delete_selection), or correct its corners in the board file.
# One zone of that list: its id and layer; the -then form is followed by the
# next zones, $rest.
fab-outputs-zone-not-held = zone { $zone } on { $layer }: its outline has a corner more than 1 km from the board file's zero point
fab-outputs-zone-not-held-then = zone { $zone } on { $layer }: its outline has a corner more than 1 km from the board file's zero point; { $rest }
# Copper items on a layer name this build does not know (#4216); $items is
# the list of fab-outputs-unknown-layer-item items. The name could be
# copper, so a set that writes copper is refused.
fab-outputs-unknown-layers = Nothing was written: { $count } copper item(s) are on a layer name this build does not know, and the files would leave them out: { $items }. Move each to a layer { -brand-name } knows, or correct the layer name in the board file.
# One item of that list: its kind, its id and the layer name as the board
# file has it; the -then form is followed by the next items, $rest.
fab-outputs-unknown-layer-item = { $kind ->
    [track] track
    [arc] arc
    [via] via
    [pad] pad
    [footprint] footprint
   *[zone] zone
} { $id } on "{ $layer }"
fab-outputs-unknown-layer-item-then = { $kind ->
    [track] track
    [arc] arc
    [via] via
    [pad] pad
    [footprint] footprint
   *[zone] zone
} { $id } on "{ $layer }"; { $rest }
# Pads whose copper shape cannot be built (#4288); $pads is the list of
# drc-note-pad-unbuildable-item items. Only a board made in memory holds
# one: the board reader refuses such a pad. An opening that cannot be built
# has its own message (fab-outputs-openings-unbuildable).
fab-outputs-pads-unbuildable = Nothing was written: the shape of { $count } pad(s) cannot be built, and the files would leave the pad out: { $pads }. Correct each pad's shape, or delete the pad.
# Mask or paste openings that cannot be built (#4328), on pads whose copper
# can: $openings is the list of fab-outputs-opening-unbuildable-item items.
# A board file can hold one: a trapezoid whose expansion shrinks it past
# what its edge delta allows.
fab-outputs-openings-unbuildable = Nothing was written: { $count } mask or paste opening(s) cannot be built: { $openings }. Reduce the shrink of each opening's expansion.
# One such opening: which opening ($kind: paste or solder), its face ($side:
# top or bottom), its pad's number and footprint designator, and what is
# wrong ($fault, a sketch warning fault). The -then forms are followed by
# the next openings, $rest.
fab-outputs-opening-unbuildable-item = the { $kind ->
    [paste] paste
   *[solder] solder mask
} opening of pad { $number } of { $designator } on the { $side ->
    [bottom] bottom
   *[top] top
} ({ $fault })
fab-outputs-opening-unbuildable-item-then = the { $kind ->
    [paste] paste
   *[solder] solder mask
} opening of pad { $number } of { $designator } on the { $side ->
    [bottom] bottom
   *[top] top
} ({ $fault }); { $rest }
# A free pad (#2373) has no footprint: it is named by its id.
fab-outputs-free-pad-opening-unbuildable-item = the { $kind ->
    [paste] paste
   *[solder] solder mask
} opening of free pad { $pad } on the { $side ->
    [bottom] bottom
   *[top] top
} ({ $fault })
fab-outputs-free-pad-opening-unbuildable-item-then = the { $kind ->
    [paste] paste
   *[solder] solder mask
} opening of free pad { $pad } on the { $side ->
    [bottom] bottom
   *[top] top
} ({ $fault }); { $rest }
fab-outputs-write-failed = The files were not written: { $why }
# The whole-panel checkbox (#2410) in the info banner at the top, shown when
# the board has a panel.
fab-outputs-panel = Whole panel: { $columns } × { $rows } copies with rails, marks and breakaway edges
fab-outputs-panel-refused = The panel cannot be laid out: { $why }
fab-outputs-assembly-refused = The assembly drawing cannot be drawn: { $why }
fab-outputs-step-refused = The STEP model cannot be made: { $why }
# The project changed under a branch switch. $why is a whole sentence that says
# nothing was written.
fab-outputs-not-one-state = Generate did not start. { $why }
# What the files leave out, said under the result.
fab-outputs-note-zones = { $count ->
    [one] One copper zone is not filled and is left out of the copper.
   *[other] { $count } copper zones are not filled and are left out of the copper.
}
# Pours written with the fill their source file stored (#4540).
fab-outputs-note-source-fills = { $count ->
    [one] One pour is written with the fill its source file stored, not poured here. Repour replaces it.
   *[other] { $count } pours are written with the fill their source file stored, not poured here. Repour replaces it.
}
fab-outputs-note-skipped = { $count ->
    [one] One item with a size or position out of range was left out.
   *[other] { $count } items with a size or position out of range were left out.
}
# A board drawing or string on copper left out of the copper images whole
# (#2883): the design rule check sees no copper there either. $kind is
# line, arc, circle, rectangle, text-frame, string, designator or comment
# (a footprint's, #4383; $id is then <footprint>/<field>) or other; $fault is
# unknown-kind, missing-points, unrepresentable (with $field, a model
# field's name) or other (with $why).
fab-outputs-note-drawn-copper = { $kind ->
    [line] The copper line
    [arc] The copper arc
    [circle] The copper circle
    [rectangle] The copper rectangle
    [text-frame] The copper text frame
    [string] The copper string
    [designator] The copper designator
    [comment] The copper comment
   *[other] The copper drawing
} { $id } on { $layer } was left out of the copper: { $fault ->
    [unknown-kind] its kind is not one this build draws.
    [missing-points] it lacks the points its shape needs.
    [unrepresentable] { $field } is not a finite length within 1 km of the origin.
   *[other] { $why }.
}
# A footprint's own drawing on copper left out of the copper images whole
# (#2912): the design rule check sees no copper there either. $designator
# is the footprint's designator, $index the drawing's place among its
# drawings from 0, $id the footprint drawing id (<footprint>/graphic/<n>);
# $fault and its arguments are as for fab-outputs-note-drawn-copper.
fab-outputs-note-footprint-copper = Copper drawing { $index } of footprint { $designator } ({ $id }) on { $layer } was left out of the copper: { $fault ->
    [unknown-kind] its kind is not one this build draws.
    [missing-points] it lacks the points its shape needs.
    [unrepresentable] { $field } is not a finite length within 1 km of the origin.
   *[other] { $why }.
}
fab-outputs-note-unnamed-parts = { $count ->
    [one] One part has no designator and has no pick-and-place row.
   *[other] { $count } parts have no designator and have no pick-and-place row.
}
# A board sketch pocket left off the depth-routing images (#2595), by the
# cutout's id. $fault is no-depth, not-finite, not-positive or too-deep.
fab-outputs-note-pocket = The pocket { $id } was left out of the fabrication files and the 3D model: { $fault ->
    [no-depth] it has no depth.
    [not-finite] its depth is not a finite number.
    [not-positive] its depth is not above zero.
   *[too-deep] its depth is not less than the board thickness.
}
# A depth-routing Gerber image with pockets that the Export Job's Gerber
# layer list does not name (#3301). $side is top or bottom; $layer is the
# id to add to the list.
fab-outputs-note-pocket-image = The { $side ->
    [top] top
   *[bottom] bottom
} pockets are left out of the Gerber files: the Gerber layer list does not name { $layer }. Add { $layer } to the list to write the pocket image.
# A footprint that still has a stock land drawn mirrored before 0.0.2
# (#4244): the files are written as the board is, in the words of the DRC
# caution.
fab-outputs-note-stale-stock-land = Footprint { $designator } { drc-note-stale-stock-land-detail }
# A board string in a TrueType family that drew no glyphs (#4383): it is
# written in the stroke font. $id is the string's id, $family the font,
# $cause why (missing, unreadable, complex, loading, lacks), $why the
# reader's reason when the font could not be read, or the characters it
# lacks.
fab-outputs-note-text-stroke-font = Board string { $id } is written in the stroke font: { $cause ->
    [unreadable] its font { $family } could not be read ({ $why }). Add a file of it this build reads to the project's fonts.
    [complex] it is too complex to draw in { $family }. Shorten it.
    [loading] the project's fonts were still being read. Write the outputs again once they are read.
    [lacks] its font { $family } lacks the characters { $why }. Use a font that has them, or change the text. A character the stroke font lacks too is written as a box.
   *[missing] its font { $family } is not in the project's fonts. Add it to the project's fonts.
}
# A footprint's designator, comment or free text (#4582) in a TrueType
# family that drew no glyphs (#4383): it is written in the stroke font.
# $designator is the footprint's designator, $field which text, $number a
# free text's place among the footprint's drawings, $family the font,
# $cause and $why as for a board string.
fab-outputs-note-footprint-text-stroke-font = The { $field ->
    [comment] comment
    [text] text { $number }
   *[designator] designator
} of { $designator } is written in the stroke font: { $cause ->
    [unreadable] its font { $family } could not be read ({ $why }). Add a file of it this build reads to the project's fonts.
    [complex] it is too complex to draw in { $family }. Shorten it.
    [loading] the project's fonts were still being read. Write the outputs again once they are read.
    [lacks] its font { $family } lacks the characters { $why }. Use a font that has them, or change the text. A character the stroke font lacks too is written as a box.
   *[missing] its font { $family } is not in the project's fonts. Add it to the project's fonts.
}
# An item naming a layer this build does not know (#4216) whose copper is
# written anyway, or which has none: nothing is written on that name (a
# drawing or string is then in no file). A footprint on such a layer
# (#4385) is placed on the top side.
fab-outputs-note-unknown-layer = { $kind ->
    [track] Track
    [arc] Arc
    [via] Via
    [pad] Pad
    [zone] Zone
    [string] String
    [footprint-drawing] Footprint drawing
    [footprint] Footprint
   *[drawing] Drawing
} { $id } names the layer "{ $layer }", which this build does not know, { $kind ->
    [footprint] so it is placed on the top side.
   *[other] so nothing is written on it.
}
# What the STEP model leaves out (#2489): holes that meet a hole cut
# before them, and cutouts that cross the board outline (#3320).
fab-outputs-note-holes = { $count ->
    [one] One hole is left out of the STEP board body: it meets a hole cut before it, or it is a cutout that crosses the board outline.
   *[other] { $count } holes are left out of the STEP board body: each meets a hole cut before it, or is a cutout that crosses the board outline.
}
# Board sketch pockets the STEP board body does not cut (#2595): no depth
# inside the board's thickness, a ring crossing the board outline, or one
# meeting a cutout or pocket cut before it.
fab-outputs-note-pockets = { $count ->
    [one] One pocket is not cut in the STEP board body: it has no depth inside the board's thickness, crosses the board outline, or meets a cutout or pocket cut before it.
   *[other] { $count } pockets are not cut in the STEP board body: each has no depth inside the board's thickness, crosses the board outline, or meets a cutout or pocket cut before it.
}
fab-outputs-note-model-unread = The 3D model of { $source } could not be read ({ $why }); the STEP model holds its plain body.
# Characters of the assembly PDF no bundled font covers.
fab-outputs-note-chars = The assembly drawing holds characters no bundled font covers: { $chars }
# Files of the same name stem already in the output folder that this
# Generate did not write; they are left in place.
fab-outputs-stale = { $count ->
    [one] One older file in the folder is not part of this set: { $files }. Remove it before sending the folder.
   *[other] { $count } older files in the folder are not part of this set: { $files }. Remove them before sending the folder.
}
# The board's own design rule check, said with every set (#4259): its last
# check when the board is unchanged since, or an Export Job's own Validate.
# The job file states the same. $rules is Project, MachineProfile or BuiltIn.
# Passed means no errors in the rules this version evaluated, not that every
# rule of the project was checked (#2207); waived findings are not errors.
fab-outputs-drc-clean = The board's own design rule check passed against { $rules ->
        [Project] the project's rules
        [MachineProfile] this machine's rule profile
       *[other] the built-in rules
    }: no errors in the rules this version evaluated, { $warnings } warning(s), { $waived } finding(s) waived. The job file states it.
fab-outputs-drc-failing = The board's own design rule check failed against { $rules ->
        [Project] the project's rules
        [MachineProfile] this machine's rule profile
       *[other] the built-in rules
    }: { $errors } error(s), { $warnings } warning(s), { $unchecked } item(s) not checked, { $waived } finding(s) waived. The job file states it.
fab-outputs-drc-not-checked = The board was not checked as it is now, so the job file says not checked. Run DRC before you send the files.
# `fabrication_outputs` run from its operands (#2470): why it wrote nothing
# before it started. $kind is the token as given, $kinds the tokens it takes.
fab-outputs-command-no-path = Name the output folder with the operand `path`.
fab-outputs-command-bad-kind = `{ $kind }` is not a kind of output (one of { $kinds }).
fab-outputs-command-no-kind = `kinds` names no kind of output.
