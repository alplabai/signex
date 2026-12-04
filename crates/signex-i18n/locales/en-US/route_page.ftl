# The Interactive Routing page of Properties (#3497, mockup row 223): it
# replaces the Track form while the route or the diff-pair route tool is
# armed.

# Header: the page, the net or pair, the layer.
route-page-title = Interactive Routing
route-page-no-net = No net yet
route-page-pair-tool = Diff pair route tool · { $positive } + { $negative }
route-page-pair-pill = pair { $pair }
route-page-half-pair = Part of diff pair { $pair }
route-page-route-as-pair = Route as pair

# Preview: the drawing, the fields and their caption.
route-page-preview = Preview
route-page-hide = Hide
route-page-show = Show
route-page-via-diameter = Via Diameter
route-page-via-hole = Via Hole Size
route-page-width = Width
route-page-gap = Gap
route-page-via-style = Via Style
route-page-via-style-entry = { $name } · { $spec }
route-page-rule-tag = rule
route-page-reset = Put the rule's value back. A changed value lasts for this route only.
route-page-fields-caption = Values come from the rules for { $net }. A changed value turns bold and lasts for this route only; the arrow puts the rule's value back.
route-page-gap-caption = Gap comes from the diff-pair rule for { $pair }. A changed value lasts for this route only.
route-page-via-style-span = A via of this style is placed only where it joins the two layers; elsewhere the route places a through via.
route-page-callout-diameter = Via Diameter { $value }
route-page-callout-hole = Hole { $value }
route-page-callout-width = Width { $value }
route-page-callout-gap = Gap { $value }
route-page-top-caption = { $net } · { $layer }
route-page-side-caption = Side view · { $style } · { $depth } mm stack
route-page-side-caption-pair = Side view · { $positive } and { $negative } vias · { $style } · { $depth } mm stack

# Conflict Resolution.
route-page-conflict = Conflict Resolution
route-page-mode-ignore = Ignore obstacles
route-page-mode-walkaround = Walk around
route-page-mode-push = Push
route-page-mode-stop = Stop at first obstacle
route-page-mode-ignore-help = Ignore obstacles: the route goes through other nets' copper, and DRC flags it.
route-page-mode-walkaround-help = Walk around: the route bends around obstacles and keeps clearance.
route-page-mode-push-help = Push: the route pushes other nets' tracks aside and keeps them legal.
route-page-mode-stop-help = Stop at first obstacle: the route stops short of the first conflict.
route-page-needs-router = Needs the new router
route-page-mode-hug-push = Hug and push
route-page-mode-auto-layer = Auto-route on this layer
route-page-mode-auto-across = Auto-route across layers
# Beside each mode the new router brings, and on hover.
route-page-phase-b-reason = Phase B: needs the new router engine
# Messages lines when the mode changes (the other two are pcb-route-mode-*).
route-page-mode-ignore-line = Interactive Routing: route through other nets' copper; DRC flags what it crosses
route-page-mode-stop-line = Interactive Routing: stop short of the first obstacle

# Corner Style.
route-page-corner = Corner Style
route-page-corner-90 = 90°
route-page-corner-90-arc = 90° arc
route-page-corner-45 = 45°
route-page-corner-45-arc = 45° arc
route-page-corner-any = Any angle
route-page-corner-caption = Space flips the 45° bend. Arc corners need router support (Phase B).

# Behaviour.
route-page-behaviour = Behaviour
route-page-behaviour-on = { $count } on
route-page-terminate = Automatically terminate routing
route-page-terminate-help = The route ends when it reaches a pad on its net.
route-page-clearance = Display clearance boundaries
route-page-reduce = Reduce clearance display area
route-page-reduce-help = Draw the boundary only near the route head.
route-page-reduce-off = Turn on Display clearance boundaries first.
route-page-gauge = Show length gauge
# The length gauge beside the pointer: the net's length with the route, and
# the leg on the pointer.
route-page-gauge-line = { $total } mm · leg { $leg }
route-page-terminated = Interactive Routing: the route ended on a pad of its net.
# Loop removal (#3498): what a landing route takes off.
route-page-loops = Remove loops
route-page-loop-vias = Also with vias
route-page-loop-antennas = Remove net antennas
route-page-loops-off = Turn on Remove loops first.
# Messages, when a landing route took an old run off: the board, then how
# many tracks, arcs and vias went.
route-page-loops-removed = { $board }: Removed { $count } segments of the old path · Undo
# `route_options` does not set loop removal: it is the person's setting.
route-page-loops-not-an-option = Loop removal is a Properties setting; pass remove_loops on each routing command.
# Track's operand form names loop removal: Track never removes a loop.
route-page-loops-track = Track does not remove loops; route with place_board_route or place_board_quick_route.
# A loop removal operand that is neither on nor off.
route-page-loops-on-off = `{ $operand }` is on, off, true or false.
# Gloss while routing (#3498): the route's own tracks and the tracks it
# pushes, each Off, Weak (keeps the corner rule) or Strong (any angle).
route-page-gloss-route = Gloss route
route-page-gloss-pushed = Gloss pushed tracks
route-page-gloss-off = Off
route-page-gloss-weak = Weak
route-page-gloss-strong = Strong
route-page-gloss-strong-warning = Strong ignores the board's corner rule.
route-page-gloss-pairs = Pairs and buses are not glossed yet.
# Messages, when the board changed under a route whose gloss was drawn.
route-page-gloss-dropped = { $board }: the board changed under the route: it landed without gloss
route-page-gloss-track = Track does not gloss; route with place_board_route or place_board_quick_route.
route-page-gloss-effort = `{ $operand }` is off, weak or strong.
route-page-gloss-not-an-option = Gloss is a Properties setting; pass gloss_route or gloss_pushed on each routing command.

# Rules: the compiled rules the router applies to the net.
route-page-rules = Rules for { $net }
route-page-rule-width = Width
route-page-rule-via = Via
route-page-rule-clearance = Clearance
route-page-rule-pair-gap = Pair gap
route-page-mm = { $value } mm
route-page-via-value = { $diameter } / { $hole } mm
route-page-source-class = Physical · net class { $class }
route-page-source-board = Physical · board
route-page-source-rule = Physical · rule { $rule }
route-page-source-clearance = Clearance · { $scope } ↔ All
route-page-source-pair = Physical · diff pair { $pair }
route-page-source-pair-context = Physical · diff pair { $pair } · applies when routed as a pair
route-page-source-override = { $source } · this route { $value }
route-page-open-rule = Open in the Rules tab
