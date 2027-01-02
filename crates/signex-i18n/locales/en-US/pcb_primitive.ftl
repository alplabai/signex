# Properties panel while tracks, vias or pads are selected on a board (#2355).

## Header: the kind, how many are selected, and a field that filters the rows.
pcb-prim-track-title = Track
pcb-prim-via-title = Via
pcb-prim-pad-title = Pad
pcb-prim-track-count = { $count ->
    [one] 1 Track
   *[other] { $count } Tracks
}
pcb-prim-via-count = { $count ->
    [one] 1 Via
   *[other] { $count } Vias
}
pcb-prim-pad-count = { $count ->
    [one] 1 Pad
   *[other] { $count } Pads
}
pcb-prim-search = Search

## Section headings.
pcb-prim-net-information = Net Information
pcb-prim-location = Location
pcb-prim-properties = Properties
pcb-prim-definition = Definition
pcb-prim-via-stack = Via Stack
pcb-prim-pad-stack = Pad Stack
pcb-prim-paste-mask = Paste Mask Expansion
pcb-prim-solder-mask = Solder Mask Expansion
pcb-prim-via-types = Via Types & Features
pcb-prim-testpoint = Testpoint

## Net Information.
pcb-prim-net = Net
pcb-prim-class = Class
pcb-prim-delay = Delay
pcb-prim-length = Length
# The two columns of the Delay and Length rows.
pcb-prim-selected = Selected
pcb-prim-total = Total
pcb-prim-show-more = Show More
pcb-prim-show-less = Show Less
pcb-prim-no-net = No Net
pcb-prim-no-class = No Class
pcb-prim-not-applicable = N/A
# A length in millimetres; $value is already formatted.
pcb-prim-mm = { $value } mm
# A rotation in degrees; $value is already formatted.
pcb-prim-degrees = { $value }°
pcb-prim-net-link-tip = Select every track, via and pad of this net
pcb-prim-class-link-tip = Select every net of this class on the board
pcb-prim-delay-unknown = The delay needs the dielectric of the board's stackup, which the board does not record yet.

## Shared rows.
pcb-prim-x = X
pcb-prim-y = Y
pcb-prim-lock = Lock
pcb-prim-lock-tip = A locked item stays where it is: move, delete and edits are refused until it is unlocked.
pcb-prim-item-locked = This item is locked, so it cannot be changed. Clear Lock to edit it.
pcb-prim-lock-nothing = Select a track, via, arc, string, dimension, drawing or copper area to lock or unlock; a footprint is locked in its Component properties.
pcb-prim-pad-lock-tip = A pad is locked with its footprint.
pcb-prim-layer = Layer
pcb-prim-width = Width
pcb-prim-start = Start (X/Y)
pcb-prim-end = End (X/Y)
pcb-prim-pick-net = Pick a net from the board
pcb-prim-picking-net = Click copper on the board to take its net. Esc cancels.
pcb-prim-rule = Rule
pcb-prim-manual = Manual
pcb-prim-expansion = Expansion
pcb-prim-mask-unsupported = The board does not store whether a pad takes paste or is tented yet.
pcb-prim-top = Top
pcb-prim-bottom = Bottom
pcb-prim-fabrication = Fabrication
pcb-prim-assembly = Assembly
pcb-prim-testpoint-unsupported = The board does not store testpoint flags yet.
pcb-prim-show-preview = Show preview
pcb-prim-preview-unsupported = A stack preview is not available yet.
pcb-prim-stack-simple = Simple
pcb-prim-stack-top-middle-bottom = Top-Middle-Bottom
pcb-prim-stack-full = Full Stack
pcb-prim-stack-tip = Simple is one size on every layer; Top-Middle-Bottom and Full Stack size each copper layer.
pcb-prim-middle = Middle
pcb-prim-template = Template
pcb-prim-library = Library
pcb-prim-library-local = <Local>
pcb-prim-template-unsupported = Templates are not supported yet.
pcb-prim-propagation-delay = Propagation Delay
pcb-prim-read-only = This board opened read-only (a newer format), so it cannot be edited.
pcb-prim-enter-hint = Press Enter to apply a typed value.
pcb-prim-frame-text-hint = Press Ctrl+Enter to apply the typed text.

## Via.
pcb-prim-via-name = Name
# A via's span over the copper layers, counted from the top: "Thru 1:4".
pcb-prim-via-span-through = Thru { $from }:{ $to }
pcb-prim-via-span-blind = Blind { $from }:{ $to }
pcb-prim-via-span-micro = Micro { $from }:{ $to }
pcb-prim-span-from = From
pcb-prim-span-to = To
pcb-prim-diameter = Diameter
pcb-prim-thermal-relief = Thermal Relief
pcb-prim-direct = Direct
pcb-prim-relief-unsupported = The board does not store a thermal relief per item yet.
pcb-prim-hole-size = Hole Size
pcb-prim-tolerance = Tolerance
pcb-prim-tolerance-unsupported = The board does not store hole tolerances yet.
pcb-prim-tented = Tented
pcb-prim-from-hole-edge = From Hole Edge
pcb-prim-ipc-via-type = IPC 4761 Via Type
pcb-prim-none = None
pcb-prim-via-type-unsupported = The board does not store an IPC 4761 via type yet.

## Pad.
pcb-prim-designator = Designator
pcb-prim-electrical-type = Electrical Type
pcb-prim-electrical-load = Load
pcb-prim-electrical-source = Source
pcb-prim-electrical-terminator = Terminator
pcb-prim-electrical-unsupported = The board does not store a pad's electrical type yet.
pcb-prim-pin-package-length = Pin Package Length
pcb-prim-pin-length-unsupported = The board does not store a pin package length yet.
pcb-prim-jumper = Jumper
pcb-prim-jumper-unsupported = The board does not store jumper ids yet.
pcb-prim-rotation = Rotation
pcb-prim-pad-layer-unsupported = Moving a pad to another layer is not supported here yet.
pcb-prim-copper = Copper
pcb-prim-paste = Paste
pcb-prim-solder = Solder
pcb-prim-x-size = X-Size
pcb-prim-y-size = Y-Size
pcb-prim-shape = Shape
pcb-prim-relief = Relief
pcb-prim-percent = %
pcb-prim-enabled = Enabled
pcb-prim-shape-round = Round
pcb-prim-shape-rect = Rectangle
pcb-prim-shape-roundrect = Rounded Rectangle
pcb-prim-shape-oval = Oval
pcb-prim-shape-trapezoid = Trapezoid
pcb-prim-shape-custom = Custom
pcb-prim-no-hole = No hole
pcb-prim-pad-locked = The footprint of this pad is locked, so the pad cannot be changed.
pcb-prim-tented-tip = Mask covers the via on this side: no opening.
pcb-prim-from-hole-edge-tip = Measure the expansion from the hole edge instead of the via copper.

## Messages panel notices.
# $what is the field's name; $why the reason.
pcb-prim-refused = { $what } was not changed: { $why }
pcb-prim-not-a-number = "{ $text }" is not a length or angle.
pcb-prim-board-gone = The board is no longer open, so { $what } was not changed.
pcb-prim-no-net-there = There is no netted copper there; the net was not changed.
# Length tuning (#2389): the track field that takes a target length for the
# track's net, and why it refuses a selection of more than one track.
pcb-prim-tune-length = Tune Net To
pcb-prim-tune-one-track = select one track to tune
pcb-prim-not-positive = the value must be above zero
pcb-prim-out-of-range = the value is larger than the board file can store

## While a placement tool is armed (#2393): the object about to be placed.
pcb-prim-placing = Next to place
pcb-prim-placing-hint = Press Tab to pause placing and change these values for the next placements.
pcb-prim-placing-paused = Placing is paused. Enter or Tab goes on placing with these values; Esc puts the previous values back.

## Areas (#2393): fills, solid regions, polygon pours and keepouts.
pcb-prim-fill-title = Fill
pcb-prim-region-title = Solid Region
pcb-prim-pour-title = Polygon Pour
pcb-prim-keepout-title = Keepout
# A pour cutout (#2871): its corners, its area in mm², and the illustration's
# caption.
pcb-prim-cutout-title = Pour Cutout
pcb-prim-cutout-vertices = Vertices
pcb-prim-cutout-area = Area
pcb-prim-cutout-drawing = Pours leave this area empty
pcb-prim-area-title = Areas
pcb-prim-area-count = { $count ->
    [one] 1 Area
   *[other] { $count } Areas
}
pcb-prim-pour-settings = Pour
# Clearance 0 follows the board's clearance.
pcb-prim-clearance = Clearance
# A pour's own board-edge clearance (#4380); empty follows the board's edge
# rule.
pcb-prim-edge-clearance = Edge Clearance
pcb-prim-min-thickness = Minimum Width
pcb-prim-keepout-kinds = Keeps Out
# The two pad kinds a keepout may forbid alone (#4355), beside the six of
# the footprint editor's keepout form (editors-role-keepout-no-*).
pcb-prim-keepout-no-smd-pads = No SMD pads
pcb-prim-keepout-no-th-pads = No through-hole pads
# A pour's fill rules (#2216): a higher priority fills first and the others
# keep clear of it; islands below the area (mm²) are dropped, and with Remove
# Dead Copper those touching no copper of the pour's net.
pcb-prim-priority = Priority
pcb-prim-min-island-area = Remove Islands Below (mm²)
pcb-prim-remove-dead-islands = Remove Dead Copper
# What the pour's fill came to: its copper area and pieces.
pcb-prim-pour-copper = Copper
pcb-prim-pour-copper-value = { $area } mm² in { $pieces ->
    [one] 1 piece
   *[other] { $pieces } pieces
}
pcb-prim-pour-copper-tip = Computed from the board; Repour fills it again.
# A pour with no fill; $why says why (pcb-pour-unfilled-*).
pcb-prim-pour-unfilled = not filled: { $why }

## Free arcs, strings and dimensions (#2373). A free pad uses the pad rows.
pcb-prim-arc-title = Arc
pcb-prim-arc-count = { $count ->
    [one] 1 Arc
   *[other] { $count } Arcs
}
pcb-prim-text-title = String
pcb-prim-text-count = { $count ->
    [one] 1 String
   *[other] { $count } Strings
}
pcb-prim-dimension-title = Dimension
pcb-prim-dimension-count = { $count ->
    [one] 1 Dimension
   *[other] { $count } Dimensions
}
pcb-prim-radius = Radius
# Angles are read from the board origin with Y up; the arc runs
# counter-clockwise from the start angle to the end angle.
pcb-prim-start-angle = Start Angle
pcb-prim-end-angle = End Angle
pcb-prim-arc-mode = Placement
pcb-prim-arc-mode-tip = Cycle Arc Mode (the command palette) switches how the next arc is drawn.
pcb-prim-text = Text
pcb-prim-text-height = Text Height
pcb-prim-line-width = Line Width
pcb-prim-offset = Offset
pcb-prim-precision = Precision
pcb-prim-value = Value
pcb-prim-not-a-precision = the precision is a whole number of decimals from 0 to 6

## #2523: the panel shell, Net Information, the Track, Arc and Drawing
## panels and their illustrations.
# A field whose selected items differ.
pcb-prim-mixed = Mixed
# A value that cannot be shown yet.
pcb-prim-no-value = —
pcb-prim-unit-mm = mm
pcb-prim-unit-degrees = °
# The header lock of a selection where only some items are locked.
pcb-prim-locked-count = { $locked } of { $total } locked
pcb-prim-unlock = Unlock
pcb-prim-shelved-pill = Shelved
# The header pill of one pad: its component's designator and the pad's.
pcb-prim-pad-pill = { $component }-{ $pad }
# The closed group of rows the board cannot store yet.
pcb-prim-unstored = { $count ->
    [one] Not stored yet · 1 row
   *[other] Not stored yet · { $count } rows
}
# A closed Net Information header: the net and its class.
pcb-prim-net-summary = { $net } · { $class }
# After Show More: what else is on the net.
pcb-prim-net-counts = · { $tracks ->
    [one] 1 track
   *[other] { $tracks } tracks
}, { $vias ->
    [one] 1 via
   *[other] { $vias } vias
}, { $pads ->
    [one] 1 pad
   *[other] { $pads } pads
} on net
pcb-prim-ends = Ends
pcb-prim-ends-round = Round
pcb-prim-ends-square = Square
pcb-prim-ends-flat = Flat
# A rectangle's, circle's or polygon's Filled box, off copper (#4324).
pcb-prim-graphic-filled = Filled
# Point rows; their two fields are marked X and Y.
pcb-prim-point-start = Start
pcb-prim-point-end = End
pcb-prim-centre = Centre
# An arc's start and end angle on one row.
pcb-prim-angles = Angles
## Labels in the illustrations.
# $value is already formatted.
pcb-prim-drawing-width-value = Width { $value }
pcb-prim-drawing-height = Height
# The pair's copper gap callout: with the value, or alone while the pair's
# gap is not shared.
pcb-prim-drawing-gap = Gap
pcb-prim-drawing-gap-value = Gap { $value }
# $layer is the layer's name; $ends is round, square, flat or mixed (a
# selection whose ends differ).
pcb-prim-drawing-layer-ends = { $layer } · { $ends ->
    [square] square ends
    [flat] flat ends
    [mixed] mixed ends
   *[round] round ends
}
# An inner copper layer named by its place in the stack: L1 is the top.
pcb-prim-drawing-inner-layer = L{ $number }
# The net of the track about to be placed.
pcb-prim-drawing-next = { $net } · next
pcb-prim-drawing-cursor = cursor

## Via (mockup row 96): the via type a via picks, protection after IPC-4761.
## The types the Layer Stack stores come first, then those read from the
## board's other vias (#2576).
pcb-prim-via-type = Via Type
pcb-prim-via-type-tip = The via types the Layer Stack stores, then those read from the board's other vias. Picking one sets the span, sizes and protection in one step.
# A Via Type entry: its name ("Thru 1:4") and its spec.
pcb-prim-via-type-entry = { $name } · { $spec }
# "Through 1:4 · 0.6/0.3 · Type I-b"; $class is "Type I-b", "open" or "Custom".
pcb-prim-via-type-spec = { $kind } { $from }:{ $to } · { $diameter }/{ $drill } · { $class }
pcb-prim-via-kind-through = Through
pcb-prim-via-kind-blind = Blind
pcb-prim-via-kind-micro = Micro
# A drill pair over the copper layers, counted from the top: "Through 1–4".
pcb-prim-via-drill-pair = { $kind } { $from }–{ $to }
pcb-prim-edit-in-layer-stack = Edit in Layer Stack…
pcb-prim-define-via-types = Define blind/buried via types in Layer Stack…
pcb-prim-open-via-types-tip = Opens the Layer Stack Manager on its Via Types sub-tab, where via types are stored and their protection set.
# A small tag after a value that comes from somewhere else.
pcb-prim-from-type = from type
pcb-prim-from-drill = from drill
pcb-prim-span = Span
# The layers a via joins: "Top Layer → Bottom Layer".
pcb-prim-span-ends = { $from } → { $to }
pcb-prim-drill-pair = Drill Pair
pcb-prim-position = Position
pcb-prim-via-locked = This via is locked. Click the lock to edit it.
pcb-prim-unlock-via = Unlock
pcb-prim-override-note = Span and drill pair stay with the type; only Diameter and Drill change for this via.
pcb-prim-drill = Drill
pcb-prim-reset-to-type = Reset to the via type's value
pcb-prim-finished-hole = Finished Hole
pcb-prim-finished-hole-tip = The drill less twice the hole plating.
pcb-prim-microvia = Microvia
pcb-prim-microvia-stacked = Stacked
pcb-prim-microvia-staggered = Staggered
pcb-prim-microvia-unstored = Not stored yet: the board does not store whether a microvia is stacked or staggered.
pcb-prim-min-drill-warn = Drill { $drill } is below the board's minimum via drill { $min }.
pcb-prim-protection = Protection
pcb-prim-protection-type = Type
pcb-prim-protection-type-tip = Picks an IPC-4761 type and sets Fill, Plug From, Cap and Tented in one step.
# An IPC-4761 type in a via type's spec: $code is "I-b", "VII".
pcb-prim-ipc-code = Type { $code }
pcb-prim-ipc-short-open = open
pcb-prim-ipc-open = None · open
pcb-prim-ipc-ia = Type I-a · tented one side
pcb-prim-ipc-ib = Type I-b · tented both sides
pcb-prim-ipc-ii = Type II · tented & covered (second coat not stored)
pcb-prim-ipc-iiia = Type III-a · plugged one side
pcb-prim-ipc-iiib = Type III-b · plugged both sides
pcb-prim-ipc-iva = Type IV-a · plugged & covered one side
pcb-prim-ipc-ivb = Type IV-b · plugged & covered both sides
pcb-prim-ipc-v = Type V · filled
pcb-prim-ipc-via = Type VI-a · filled & covered one side
pcb-prim-ipc-vib = Type VI-b · filled & covered both sides
pcb-prim-ipc-vii = Type VII · filled & capped
pcb-prim-ipc-custom = Custom
pcb-prim-fill = Fill
pcb-prim-fill-plug = Plug
pcb-prim-fill-resin = Resin
pcb-prim-fill-conductive = Cond.
pcb-prim-fill-tip = What fills the via's hole. Resin and conductive fill go through the hole; a plug fills it from one side or both.
pcb-prim-plug-from-tip = The side the plug goes in from.
pcb-prim-cap-tip = Copper plated over a filled hole (Type VII). A cap without resin or conductive fill makes no IPC-4761 type.
pcb-prim-plug-from = Plug From
pcb-prim-both = Both
pcb-prim-cap = Cap
pcb-prim-capped = Capped
pcb-prim-no-mask-top = Top: this via does not reach Top Layer, so the side has no mask.
pcb-prim-no-mask-bottom = Bottom: this via does not reach Bottom Layer, so the side has no mask.
pcb-prim-protection-from-type = Protection comes from the via type. A via whose protection is changed here reads as a type of its own.
pcb-prim-edit-via-types = Edit it in Layer Stack ▸ Via Types.
pcb-prim-testpoint-summary = Fabrication · Assembly

## Mask rows of tracks and vias (mockup rows 95 and 96).
pcb-prim-source = Source
pcb-prim-tenting-moved = Tented Top/Bottom moved to Protection above; a tented side has no opening.

## Via and pad illustrations (mockup rows 96 and 97).
pcb-prim-top-view = Top view
pcb-prim-side-view = Side view
# A copper layer counted from the top: L1 is Top, the last is Bottom.
pcb-prim-layer-position = L{ $n }
# The via drawing's header: the drill pair and the protection type.
pcb-prim-via-section-header = { $pair } · { $class }
pcb-prim-fill-summary = Fill: { $fill }
pcb-prim-fill-capped-summary = Fill: { $fill } · capped

## The side view of a placed via or through-hole pad (#3618, mockup row 96b).
# On a copper row whose ring Tools ▸ Remove Unused Pad Shapes took off.
pcb-prim-ring-removed = ring removed
# Under the side view; $layers names the rows, "L2, L3".
pcb-prim-rings-removed = { $count ->
    [one] { $count } ring removed ({ $layers }). Restore it with Tools ▸ Restore Pad Shapes.
   *[other] { $count } rings removed ({ $layers }). Restore them with Tools ▸ Restore Pad Shapes.
}
# Under a blind or buried via's side view; $layers lists the rows it does not drill.
pcb-prim-outside-span = { $count ->
    [one] { $layers } is outside the span.
   *[other] { $layers } are outside the span.
}
# Under the side view: what it shows and how many of its rows keep a ring.
pcb-prim-side-caption = Side view · { $name } · { $rings } of { $rows } rings
pcb-prim-side-diameter = Diameter { $value }
pcb-prim-side-drill = Drill { $value }
pcb-prim-side-pad = Pad { $value }
pcb-prim-side-hole = Hole { $value }
# The drilled depth beside the side view.
pcb-prim-side-depth = { $value } mm

## Pad (mockup row 97): the copper table, the hole and the mask switches.
pcb-prim-all-layers = All layers
pcb-prim-shape-all-layers-tip = The board stores one shape per pad: a shape picked in any row sets every layer.
pcb-prim-hole = Hole
pcb-prim-plated = Plated
pcb-prim-plated-tip = A plated hole connects the copper on every layer. Plating follows the pad type, which the footprint sets.
pcb-prim-solder-tented = Solder mask: Tented

## #2523: the pour, string and dimension panels and their illustrations.
# The unit after an area field.
pcb-prim-unit-mm2 = mm²
# pcb-props-bar
# A read-only fact on the String panel: the string's layer is on the bottom side, so it reads mirrored.
pcb-prim-string-mirrored = Mirrored (bottom side)
# The unit after a length field when the board shows mils.
pcb-prim-unit-mil = mil
# A dimension's measured value in mils; $value is the number to its precision.
pcb-prim-dim-value-mil = { $value } mil
## #2523, continued.
pcb-prim-pour-fill-mode = Fill Mode
pcb-prim-pour-fill-solid = Solid
pcb-prim-pour-fill-hatched = Hatched
pcb-prim-pour-hatched-tip = Hatched: a square grid of copper lines inside a copper border, Hatch Width wide with Hatch Gap between them. None keeps only the outline: the pour is shelved, and Solid or Hatched unshelves it.
# #2579: a hatched pour's line width and the gap between its lines.
pcb-prim-pour-hatch-width = Hatch Width
pcb-prim-pour-hatch-gap = Hatch Gap
pcb-prim-pour-thermal = Thermal Relief
pcb-prim-pour-thermal-tip = On, the pour joins each pad of its net through spokes across an air gap; off, it joins them solidly. A pad may set its own gap, width and spokes.
pcb-prim-pour-spoke-gap = Spoke / Gap
pcb-prim-pour-corners = Corners
pcb-prim-pour-corner-sharp = Sharp
pcb-prim-pour-corner-rounded = Rounded
pcb-prim-pour-corner-chamfer = Chamfer
pcb-prim-pour-corner-size = Corner Size
pcb-prim-pour-corners-tip = Shapes the convex corners of the pour's outline: a Rounded corner's radius or a Chamfer's cut. Cut-outs around other copper keep the shape the clearance gives them.
# The label of the island rule; the field says "below" and the unit is mm².
pcb-prim-pour-remove-islands = Remove Islands
pcb-prim-pour-below = below
# Neck removal (#4371): copper of the fill narrower than the width is cut
# away before islands are removed.
pcb-prim-pour-remove-necks = Remove Necks
pcb-prim-neck-width = Remove Necks Below (mm)
pcb-prim-pour-shelved-value = shelved · no copper
pcb-prim-pour-repour = Repour
pcb-prim-pour-repour-shelved-tip = Unshelve the pour before repouring it
pcb-prim-pour-shelve = Shelve
pcb-prim-pour-shelve-tip = Keep the outline, show no copper
pcb-prim-pour-unshelve = Unshelve
pcb-prim-pour-unfill = Unfill
pcb-prim-pour-unfill-tip = Keep the outline, clear the copper until the next Repour
# The button that opens the menu of board-wide pour commands.
pcb-prim-pour-menu = ⋯
pcb-prim-pour-menu-tip = All pours on the board
pcb-prim-pour-repour-all = Repour all
pcb-prim-pour-shelve-all = Shelve all
pcb-prim-pour-unshelve-all = Unshelve all
pcb-prim-pour-shelve-note = Shelve is one undo step and is saved with the board. Fields stay editable while shelved.
## Labels in the pour illustration.
pcb-prim-pour-drawing-spoke = Spoke Width
pcb-prim-pour-drawing-gap = Air Gap
pcb-prim-pour-drawing-direct = direct connect
pcb-prim-pour-drawing-other-net = other net
pcb-prim-pour-drawing-shelved = Shelved · outline kept, no copper
pcb-prim-pour-drawing-keepout = Keepout · all copper
# $net is the pour's net name, $layer its layer's name; $mode is solid or
# hatched.
pcb-prim-pour-drawing-note = { $net } · { $layer } · { $mode ->
    [hatched] hatched
   *[solid] solid
}
# A string's location; its two fields are marked X and Y.
pcb-prim-string-position = Position
pcb-prim-string-quick-rotation = Quick rotation
# A quick rotation step; $degrees is a whole number.
pcb-prim-string-rotation-step = { $degrees }°
pcb-prim-string-drawing-origin = Position X/Y
# A string's face (#4383).
pcb-prim-string-font = Font
pcb-prim-string-font-tip = A font family in the project's fonts. Leave it empty for the stroke font.
pcb-prim-string-bold = Bold
pcb-prim-string-bold-tip = Draw the string in the family's bold face
pcb-prim-string-italic = Italic
pcb-prim-string-italic-tip = Draw the string in the family's italic face
pcb-prim-string-inverted = Inverted
pcb-prim-string-inverted-tip = Draw a filled box with the text cut out of it
pcb-prim-string-inverted-margin = Margin
# An inverted string's saved box size (#4585), read-only: its width along the
# text, then its height across it.
pcb-prim-string-inverted-box = Box size
pcb-prim-string-inverted-box-size = { $width } × { $height } mm
# A string's own mirror (#4503): By side follows its layer's side (mirrored on
# the bottom), the other two set it whatever the side.
pcb-prim-string-mirror = Mirror
pcb-prim-string-mirror-tip = By side mirrors a string on a bottom layer only. Mirrored or Not mirrored sets it whatever the layer's side.
pcb-prim-string-mirror-by-side = By side
pcb-prim-string-mirror-on = Mirrored
pcb-prim-string-mirror-off = Not mirrored
pcb-prim-dim-style = Style
# A decimals step of the Precision control.
pcb-prim-dim-precision-step = { $decimals }
# $layer is the layer's name, $height the text height in the board's Units.
pcb-prim-dim-drawing-note = { $layer } · text { $height }
# The caption under a dimension's Layer row.
pcb-prim-dim-layer-note = Any board layer, copper included. On copper a dimension is a drawing only: no copper, DRC or Gerber.

# polygon-manager
# Mockup row 178: the Polygon Manager tab of a board, and the PCB panel's
# Polygons mode (mockup row 106). The page name titles the tab
# ("dcdc-buck — Polygons") and names the panel mode.
polygon-manager-page = Polygons
# The mono kind code on the tab.
polygon-manager-tab-kind = PGN
polygon-manager-open = Open Polygon Manager
polygon-manager-sub-pours = Pours
polygon-manager-sub-shelved = Shelved
polygon-manager-sub-bulk = Bulk edit
polygon-manager-repour-all-tip = Fill every pour of the board again; shelved pours stay empty
polygon-manager-repour-selected = Repour selected
polygon-manager-repour-selected-tip = Fill the board again and report the ticked pours
polygon-manager-shelve-selected = Shelve selected
polygon-manager-select-tip = Tick one or more pours first
# The toolbar's live status.
polygon-manager-status = { $pours ->
    [one] 1 pour
   *[other] { $pours } pours
} · { $shelved } shelved
polygon-manager-status-not-filled = { $pours ->
    [one] 1 pour
   *[other] { $pours } pours
} · { $shelved } shelved · { $unfilled } not filled
polygon-manager-state-poured = Poured
polygon-manager-state-not-filled = Not filled
polygon-manager-all-layers = All layers
polygon-manager-all-nets = All nets
polygon-manager-all-states = All
polygon-manager-filter-placeholder = Filter by name or net
polygon-manager-col-order = Order
polygon-manager-col-order-tip = Pour order on its layer: order 1 fills first and keeps its copper where pours overlap. A shelved pour has no place. Change it with Priority in Properties.
polygon-manager-col-name = Name
polygon-manager-col-state = State
polygon-manager-clearance-tip = Empty follows the board's clearance.
# The placeholder of a clearance that follows the board's.
polygon-manager-clearance-board = board
polygon-manager-col-min-width = Min width
polygon-manager-col-islands = Islands below
polygon-manager-col-dead = Dead copper
polygon-manager-col-area = Area mm²
polygon-manager-col-pieces = Pieces
polygon-manager-col-facts-tip = From the fill of the board as it is now.
polygon-manager-col-actions = Actions
polygon-manager-no-board-title = No board
polygon-manager-no-board = Open a board to manage its polygon pours.
polygon-manager-none-title = No polygon pours
polygon-manager-none = The board has no polygon pours. Place one with Place ▸ Polygon Pour.
polygon-manager-no-match = No pour matches the filters.
polygon-manager-footer = Edits here are the same steps as in Properties: one undo step each.
polygon-manager-footer-note = Pours and their settings save with the board.
polygon-manager-detail-none = Click a pour's name to see its fill.
polygon-manager-islands-removed = Islands removed
polygon-manager-issues = Issues from the last repour
polygon-manager-no-issues = No issues.
polygon-manager-bulk-pick = Tick two or more pours on the Pours page to edit them together.
# $count ticked pours.
polygon-manager-bulk-hint = { $count } pours ticked. A field they do not share reads mixed; Enter applies it to every ticked pour as one undo step.
polygon-manager-mixed = mixed
polygon-manager-all-chip = All
polygon-manager-needs-attention = Needs attention
# Under a pour's name in the panel: its net and layer.
polygon-manager-panel-where = { $net } · { $layer }
# A cell with no value: a shelved pour's order, a pour with no fill.
polygon-manager-none-value = —
# A pour's copper cell while the pours are filled in the background (#3971).
polygon-manager-updating = updating…
# The toolbar's status meanwhile.
polygon-manager-status-updating = { $pours ->
    [one] 1 pour
   *[other] { $pours } pours
} · updating…
## A dimension's look (#2868): its Arrows, Text, Extension Lines, and Units and Format sections.
pcb-prim-dim-arrows = Arrows
pcb-prim-dim-arrow-style = Arrow Style
pcb-prim-dim-arrow-filled = Filled
pcb-prim-dim-arrow-open = Open
pcb-prim-dim-arrow-none = None
pcb-prim-dim-arrow-length = Arrow Length
pcb-prim-dim-arrow-width = Arrow Width
pcb-prim-dim-text = Text
pcb-prim-dim-font = Font
# The monospace board face and the proportional interface face.
pcb-prim-dim-font-mono = Mono
pcb-prim-dim-font-sans = Sans
pcb-prim-dim-bold = Bold
pcb-prim-dim-italic = Italic
# The width of one character of the value.
pcb-prim-dim-text-width = Text Width
pcb-prim-dim-text-position = Text Position
pcb-prim-dim-text-above = Above
pcb-prim-dim-text-inline = Inline
pcb-prim-dim-text-manual = Manual
# Between the value and the dimension line.
pcb-prim-dim-text-gap = Text Gap
# Where a Manual value sits, from the middle of the dimension line.
pcb-prim-dim-text-at = Text Point
pcb-prim-dim-along = Along
pcb-prim-dim-across = Across
pcb-prim-dim-extensions = Extension Lines
# Between the measured point and the start of its extension line.
pcb-prim-dim-ext-offset = Extension Offset
# How far an extension line runs past the dimension line.
pcb-prim-dim-ext-overshoot = Overshoot
pcb-prim-dim-ext-width = Extension Width
pcb-prim-dim-units = Units and Format
pcb-prim-dim-unit = Unit
pcb-prim-dim-unit-mm = mm
pcb-prim-dim-unit-mil = mil
pcb-prim-dim-unit-in = in
pcb-prim-dim-show-unit = Show unit
pcb-prim-dim-prefix = Prefix
pcb-prim-dim-suffix = Suffix
pcb-prim-dim-trailing-zeros = Trailing zeros
## A dimension's kind and the fields of the kinds of #2906.
# The read-only row naming what the dimension measures.
pcb-prim-dim-type = Type
pcb-prim-dim-type-aligned = Aligned
pcb-prim-dim-type-horizontal = Linear Horizontal
pcb-prim-dim-type-vertical = Linear Vertical
pcb-prim-dim-type-radial = Radial
pcb-prim-dim-type-diameter = Diameter
pcb-prim-dim-type-angular = Angular
pcb-prim-dim-type-baseline = Baseline
pcb-prim-dim-type-datum = Datum
pcb-prim-dim-type-leader = Leader
pcb-prim-dim-type-center-mark = Center Mark
# A leader's text.
pcb-prim-dim-note = Note
# The axis a datum dimension measures its offsets along: X or Y.
pcb-prim-dim-axis = Axis
# mockup row 96
# The closed Via Type field's sizes; $diameter and $drill are in mm.
pcb-prim-via-type-sizes = { $diameter }/{ $drill }

# diff-pair-track
# #2585, mockup row 95: the Track panel of a differential pair's tracks. Width
# applies to both tracks of the pair.
pcb-prim-pair = Pair
pcb-prim-paired-net = Paired Net
# The copper gap between the two tracks of the pair, edge to edge.
pcb-prim-pair-gap = Pair Gap
# Paired Net when the selection holds tracks of both nets.
pcb-prim-pair-both-nets = { $positive } / { $negative }

# length-matching
# #2797, mockup row 107: the Length Matching tab of a board and its compact
# dock panel. The tab's title is "<project> — Length Matching".
# The mono kind code on the tab.
length-matching-tab-kind = LEN
length-matching-show-as-panel = Show as panel
length-matching-filter = Show
length-matching-filter-all = All
length-matching-filter-out = Out of band
# The toolbar's live status.
length-matching-summary = { $groups ->
    [one] 1 group
   *[other] { $groups } groups
} · { $members ->
    [one] 1 member
   *[other] { $members } members
}
length-matching-out-count = { $count } out of band
length-matching-all-in-band = all in band
# #4365: a group with a skew; $spread is how far apart its longest and
# shortest routed members are, $skew how far they may be, both in mm. The
# second while fewer than two members are routed.
length-matching-skew = skew { $spread } / { $skew } mm
length-matching-skew-unmeasured = skew max { $skew } mm
# #4381 review: groups whose spread is over their skew, every member in its
# band or not; never "all in band" beside them.
length-matching-over-skew-count = { $count ->
    [one] 1 group over skew
   *[other] { $count } groups over skew
}
length-matching-over-skew = over skew
# The rule box's skew field label (empty field = no skew), and a group's
# current spread readout (a dash while fewer than two members are routed).
length-matching-skew-field = Skew
length-matching-spread = spread { $spread } mm
length-matching-spread-none = spread -
# #4454: beside the skew pill of a group with no skew of its own that a
# written rule holds; $rule is the rule's name, edited in the Rules tab.
length-matching-skew-from-rule = from rule { $rule }
length-matching-members = { $count ->
    [one] 1 member
   *[other] { $count } members
}
# A group's band; $target and $tolerance are in mm.
length-matching-band = { $target } ± { $tolerance } mm
# The High Speed rule the group stands for in the Rules manager.
length-matching-rule = Rule: { $rule }
length-matching-name = Name
length-matching-target = Target
length-matching-tolerance = Tolerance
length-matching-topology = Topology
length-matching-topology-star = Star
length-matching-topology-chain = Chain
length-matching-topology-fly-by = Fly-by
length-matching-topology-t = T
length-matching-new-group = New group
length-matching-add-group = Add Group
length-matching-add-net = Add net
# $net is the member picked in the list.
length-matching-remove-net = Remove { $net }
length-matching-delete-group = Delete group
length-matching-pick-group = Click a group to edit it.
length-matching-status-over = over
length-matching-status-short = short
length-matching-status-unrouted = unrouted
length-matching-status-missing = no such net
# #4381 review: a routed member with a via the layer stack cannot place, so
# its length is not compared; the toolbar counts them.
length-matching-status-not-measured = not measured
length-matching-not-measured-count = { $count } not measured
# A member that is one net of a differential pair.
length-matching-pair = pair { $pair }
length-matching-measured = A member's length is its net's routed length through its vias: every track and copper arc of the net, plus the barrel of each via it changes layer through, from the layer stack.
length-matching-footer = Lengths update as you route. Click a member to highlight it on the board; drag a member to another group.
length-matching-footer-note = Changes apply when you save the board.
length-matching-no-board-title = No board
length-matching-no-board = Open a board to match the lengths of its nets.
length-matching-no-match = No group has a member out of band.
# The editor of the group picked in the list.
length-matching-edit = Edit { $group }
# #3462: the dock panel's group filter and its footer.
length-matching-panel-filter-all = All groups
length-matching-panel-filter-out = Out of band only
length-matching-panel-footer = Same groups and rules as the tab. Click a row to highlight it.
# The pill on the member whose net is being routed.
length-matching-routing = routing
# A group header: the tag on its rule values and the link to the rule.
length-matching-rule-tag = rule
length-matching-open-in-rules = Open in Rules
# Between the target and the tolerance fields, and after the tolerance.
length-matching-mm-plus-minus = mm ±
length-matching-mm = mm
# The column heads over a group's members.
length-matching-column-member = Member
length-matching-column-length = Length (mm)
length-matching-column-delta = Δ target
# The pill of a member in the band.
length-matching-status-ok = ok
# The callout under an out-of-band member; every length is in mm.
length-matching-over-help = { $net } is { $excess } mm over the band ({ $low }–{ $high } mm; { $delta } mm from target { $target }). Shorten its route by at least { $excess } mm; tuning only adds length, so it cannot fix a long member.
length-matching-short-help = { $net } is { $excess } mm short of the band ({ $low }–{ $high } mm; { $delta } mm from target { $target }). Lengthen its route by at least { $excess } mm, for example with tuning.
length-matching-show-on-board = Show on board
# While a member is dragged by its grip.
length-matching-drag-hint = Moving { $net }: let go over another group.
# The Delete group confirm.
length-matching-delete-title = Delete group { $group }?
length-matching-delete-body = Its nets stay on the board; only the group goes, with its target, tolerance and topology.
length-matching-delete-rule = Also delete rule { $rule }
length-matching-delete-no-rule = The project has no rule { $rule } to delete.
length-matching-cancel = Cancel
# #3380: Fill Mode None keeps only the pour's outline: the pour is shelved.
pcb-prim-pour-fill-none = None
# #2581: a track's Tented Top / Bottom boxes in its Solder Mask section.
pcb-prim-track-tented-tip = Mask covers the track on this side: no opening.
# #3228: the unit after a pad's mask Expansion given as a length.
pcb-prim-mm-unit = mm
# #3228: tooltip on a free pad's mask and paste Source.
pcb-prim-pad-mask-free = A free pad follows the board's mask and paste rule.
# #4380: `set_pour_properties` got an `edge_clearance` that is not a number.
# $why is that reason in words. Keep `rule`: it is what the user must type.
pcb-prim-pour-edge-clearance-unread = { $why }, or `rule` to follow the board's edge rule
