# Timing lanes and nets (#3522): Properties ▸ Lanes and nets of a timing
# diagram on a sheet, and the line the canvas shows while the pointer rests
# on a lane (mockup #m231). { $lane } is a lane's name, { $net } a net's.

timing-lanes-section = Lanes and nets
timing-lanes-count = { $count ->
        [one] 1 lane
       *[other] { $count } lanes
    }
# The field of a lane the rule matched by name.
timing-lanes-auto = auto ({ $net })
timing-lanes-none = no net
# The field of a lane two or more nets match ignoring case.
timing-lanes-matches = { $count } matches
timing-lanes-pill-bound = bound
timing-lanes-pill-choose = choose
timing-lanes-pill-stale = stale
timing-lanes-tip-auto = Matched by name
timing-lanes-tip-case = Matched by name, ignoring case: the only net that does
timing-lanes-tip-bound = Bound explicitly
timing-lanes-tip-bound-unnamed = Bound explicitly: no net is named { $lane }
timing-lanes-tip-ambiguous = { $count ->
        [2] Two nets match ignoring case: pick one
       *[other] { $count } nets match ignoring case: pick one
    }
timing-lanes-tip-stale = Bound as { $bound }; the lane has been renamed since
timing-lanes-tip-none = No net is named { $lane }
# Under an ambiguous lane. { $nets } names each net and its sheet.
timing-lanes-ambiguous-note = { $count ->
        [2] { $nets } differ only in case, so neither is bound by itself. Pick one.
       *[other] { $nets } differ only in case, so none is bound by itself. Pick one.
    }
timing-lanes-net-on-sheet = { $net } ({ $sheet })
timing-lanes-pair = { $first } and { $second }
# Under a stale lane. { $number } counts lanes from 1, spacers included.
timing-lanes-stale-note = Bound when lane { $number } was named { $bound }; it is { $name } now. The binding is kept. Keep for { $name } rebinds { $net } under the new name; picking a net again also rebinds.
timing-lanes-keep = Keep for { $name }
timing-lanes-caption = auto = the net with the lane's name: exact, then ignoring case when only one net matches; this sheet's nets first, then the project's. Pick a net or a bus member to bind a lane by hand.
timing-lanes-caption-kept = A binding is kept by lane number and the lane's name when it was bound, so a renamed lane never moves to another net by itself.
# Heads of a lane's net list.
timing-lanes-head-case = Match ignoring case
timing-lanes-head-sheet = Nets on this sheet
timing-lanes-head-bus = Bus { $bus }
timing-lanes-head-project = Nets of the project
# The canvas line while the pointer rests on a lane.
timing-lanes-probe = { $lane } lane ↔ net { $net }
timing-lanes-probe-pins = { $lane } lane ↔ net { $net } · { $count ->
        [one] 1 pin
       *[other] { $count } pins
    } ({ $pins })
timing-lanes-probe-none = Lane { $lane } matches no net
# `bind_timing_lane` refusing a net no sheet of the design names (#3575).
timing-lanes-net-unknown = { $net } is not a net of this design; nothing was bound
# A bound lane whose net no open sheet names while sheets of the project
# are closed: the binding stands, its net not checked (#3575).
timing-lanes-not-checked = Not checked: { $count ->
        [one] 1 project sheet is closed
       *[other] { $count } project sheets are closed
    }
