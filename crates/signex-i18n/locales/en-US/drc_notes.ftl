# What a DRC run says beside its findings (#3675): Run DRC's Messages
# lines, check_drc's warnings and signex-batch say the same words.

# A severity entry no rule has; $entry is `severity <id> = <severity>`.
drc-note-unrecognised-entry = DRC rules: ignoring unrecognised entry ({ $entry })
drc-note-text-not-applied = DRC rules: the rule text was not applied (syntax error)
# $count is digits, not a locale number.
drc-note-rules-not-applied = DRC rules: { $count } written rule(s) not applied

# The board sets no clearance; $value is in mm.
drc-note-default-clearance = DRC: No clearance rule set on this board; checked with { $value } mm. Set it in Board Setup.
drc-note-default-clearance-written = DRC: No clearance rule set on this board; { $value } mm applies where no written rule does. Set it in Board Setup.

# An object the run could not check, and why; $item is its kind and id
# (`track <id>`).
drc-note-keepout-not-checked = DRC: keepout { $keepout } could not be checked: { $error }
# A keepout the file saves with no kind forbidden (#4355): it keeps nothing
# out, so nothing was checked against it.
drc-note-keepout-keeps-nothing = DRC: keepout { $keepout } keeps nothing out and was not checked
drc-note-item-not-checked = DRC: { $item } could not be checked: { $error }
# A board outline point that did not convert, so the edge check was skipped.
drc-note-edge-not-checked = DRC: board-edge clearance was not checked, a board outline point could not be read: { $error }
# The same, as the tail of Run DRC's summary line in Messages.
drc-note-summary-edge-not-checked = ; board-edge clearance not checked
# A pour whose fill could not be computed (#4013), so its copper was not
# checked; $reason is outline, clearance or hatch.
drc-note-pour-not-filled = DRC: pour { $pour } was not checked, its fill could not be computed: { $reason ->
    [outline] { pcb-pour-unfilled-outline }
    [clearance] { pcb-pour-unfilled-clearance }
   *[hatch] { pcb-pour-unfilled-hatch }
}
# Board texts in a TrueType font (#4383: strings, designators and comments)
# whose glyphs are not worked out, so what they print as was not checked.
# $count is digits.
drc-note-strings-not-checked = DRC: board texts in a TrueType font were not checked ({ $count }): their outlines are not drawn yet.
# A board string on a solder mask layer (#4408), as a converted board may
# have: the mask checks do not read strings. $id is the string's id, $layer
# the layer as the board names it.
drc-note-mask-string-not-checked = DRC: board string { $id } on { $layer } was not checked: the solder mask checks do not read strings.
# A length-group member (#4381 review) with a via whose barrel the layer
# stack cannot place, so its length was not checked; $group is the group's
# name, $net the member's. No cause is named: several stack faults lead here.
drc-note-length-not-measured = DRC: { $net } in length group { $group } was not checked: the layer stack cannot place its vias
# The same, as the tail of Run DRC's summary line in Messages; $count is
# digits, the members not measured.
drc-note-summary-lengths-not-measured = ; { $count ->
    [one] { $count } length-group member
   *[other] { $count } length-group members
} not measured
# A footprint that still has a stock land drawn mirrored before 0.0.2
# (#4244): a caution, the run stays clean. $land is the land's name.
drc-note-stale-stock-land = DRC: footprint { $designator } { drc-note-stale-stock-land-detail }
# What the DRC caution, the DRC panel's notice and the fabrication note say
# after the footprint's designator: one wording for the three (#4244).
drc-note-stale-stock-land-detail = has the mirrored stock land { $land }, footprint version 0.0.1: the part's pins land on the wrong pads. For a part from the Stock library, tick its row in Update PCB and execute. A part without a library reference: replace its footprint by hand. A copy in your own library is still mirrored: redraw it there, then replace the footprint. A routed board needs rerouting after the replacement, then a new DRC run.
# A pour that still holds the fill its source file stored (#4540): checked
# as stored, a caution, the run stays clean. $pour is the pour's id.
drc-note-source-fill = DRC: pour { $pour } holds the fill its source file stored, not poured here. Repour replaces it.
# A pad whose shape cannot be built (#4288), so its copper was not checked;
# $pad is one drc-note-pad-unbuildable-item or free-pad item.
drc-note-pad-unbuildable = DRC: { $pad } was not checked, its shape cannot be built
# A mask or paste opening that cannot be built (#4335), which the
# fabrication outputs refuse; $opening is one fab-outputs-opening-unbuildable-item
# or free-pad item.
drc-note-opening-unbuildable = DRC: { $opening } cannot be built, and the fabrication outputs refuse it. Reduce the shrink of its expansion.
# One pad of that kind, also listed in the fabrication refusal: its number,
# its footprint's designator and what is wrong ($fault, a sketch warning
# fault). The -then forms are followed by the next pads, $rest.
drc-note-pad-unbuildable-item = pad { $number } of { $designator } ({ $fault })
drc-note-pad-unbuildable-item-then = pad { $number } of { $designator } ({ $fault }); { $rest }
# A free pad (#2373) has no footprint: it is named by its id.
drc-note-free-pad-unbuildable-item = free pad { $pad } ({ $fault })
drc-note-free-pad-unbuildable-item-then = free pad { $pad } ({ $fault }); { $rest }
# A footprint's copper drawing (#2912) left out of the check; $index is its
# place among the footprint's drawings (digits), $id its
# `<footprint>/graphic/<n>` id, $why the geometry error when $fault is other.
drc-note-drawing-not-checked = DRC: copper drawing { $index } of footprint { $designator } ({ $id }) was left out of the check: { $fault ->
    [unknown-kind] its kind is not one this build draws
    [missing-points] it lacks the points its shape needs
   *[other] { $why }
}
# A declared library a run does not read the parts' 3D models from; $library
# is its path, $why the reason.
drc-note-library-skipped = DRC: library { $library } skipped, so its parts' 3D models are not read: { $why }

# A written rule whose scope covers no net.
drc-note-no-class = DRC rule '{ $rule }': there is no net class '{ $class }'; the rule checks nothing
drc-note-class-without-nets = DRC rule '{ $rule }': net class '{ $class }' has no net on this board; the rule checks nothing
drc-note-no-such-net = DRC rule '{ $rule }': no net of this board is '{ $net }'; the rule checks nothing
drc-note-no-matching-net = DRC rule '{ $rule }': no net of this board matches '{ $glob }'; the rule checks nothing
drc-note-class-pair-without-nets = DRC rule '{ $rule }': net class '{ $first }' or '{ $second }' has no net on this board; the rule checks nothing

# A written clearance below what a class's nets would need; $from and $to
# are in mm.
drc-note-lowers-class = DRC rule '{ $rule }' lowers net class '{ $class }' clearance { $from } → { $to } mm
drc-note-lowers-setup = DRC rule '{ $rule }' lowers the board setup clearance for net class '{ $class }' { $from } → { $to } mm

# A written rule looser than the fab floor; $limit is the limit's answer
# name (`min_clearance`), $value and $floor_value are in mm.
drc-note-below-fab-floor = DRC rule '{ $rule }' asks { $limit } { $value } mm, past the fab floor '{ $floor }' of { $floor_value } mm
# The items on one layer name this build does not know (#4341), which no
# check ran for on that layer: $items is the drc-note-unknown-layer-kind
# list, $count all of them, $pads the pads among them (a surface pad with no
# known copper name, or a netted unplated one, may have been checked on its
# footprint's side), $layer the name as the board file has it.
drc-note-unknown-layer = DRC: { $items } on layer "{ $layer }" { $count ->
    [one] was
   *[other] were
} not checked on that layer, a name this build does not know{ $pads ->
    [0] {""}
    [one] ; the pad may have been checked on its footprint's side
   *[other] ; the pads may have been checked on their footprint's side
}
# One kind of those items with its count; the -then form is followed by
# the next kinds, $rest.
drc-note-unknown-layer-kind = { $count ->
    [one] { $kind ->
        [track] one track
        [arc] one arc
        [via] one via
        [pad] one pad
        [zone] one copper zone
        [keepout] one keepout
        [drawing] one drawing
        [string] one string
       *[footprint-drawing] one footprint drawing
    }
   *[other] { $count } { $kind ->
        [track] tracks
        [arc] arcs
        [via] vias
        [pad] pads
        [zone] copper zones
        [keepout] keepouts
        [drawing] drawings
        [string] strings
       *[footprint-drawing] footprint drawings
    }
}
# A message reference, not a term: it reads this message's $count and $kind.
drc-note-unknown-layer-kind-then ={ drc-note-unknown-layer-kind }, { $rest }
# A footprint whose own layer is a name this build does not know (#4431):
# $id is the footprint's id, $layer the name as the board file has it. Its
# pads are checked, on the top side the name falls back to.
drc-note-unknown-layer-footprint = DRC: footprint { $id } is on layer "{ $layer }", a name this build does not know, so it was checked as placed on the top side, which may not be its side
