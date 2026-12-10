# The footprint sketch's warnings (#2571): what the last solve and bake left
# out or fell back on, and the tool clicks that were refused. The Sketch
# warnings section of Properties, the bake preview card and the Messages
# panel show them. A name in CamelCase (KeepoutAttr, PourAttr.clearance_expr,
# count_expr) is a field of the sketch model and stays as it is.

## Solver notes.

sketch-warning-redundancy-skipped = redundancy check skipped (budget)

## Closed profiles. $entity is an entity id, $attr the attribute's model
## name, $error the tracer's reason.

sketch-warning-seed-not-an-edge = entity { $entity }: { $attr } requires a Line or Arc seed (Circle seeds are not supported); skipping
sketch-warning-profile-branches = entity { $entity }: { $attr } profile branches at a vertex; skipping
sketch-warning-trace-failed = entity { $entity }: { $attr } trace failed ({ $error }); skipping
# A profile that does not close. $object is one of the profile names below;
# $gap, $x and $y are millimetres.
sketch-warning-profile-open-gap = { $object } profile is not closed: { $gap } mm gap at ({ $x }, { $y })
sketch-warning-profile-open-at = { $object } profile is not closed at ({ $x }, { $y })
sketch-warning-profile-open = { $object } profile is not closed
sketch-warning-profile-courtyard = Courtyard
sketch-warning-profile-keepout = Keepout
sketch-warning-profile-cutout = Cutout
sketch-warning-profile-pour = Pour
sketch-warning-profile-mask-opening = Mask opening
sketch-warning-profile-mask-exclude = Mask exclude
sketch-warning-profile-paste-aperture = Paste aperture
sketch-warning-profile-pad = Pad
sketch-warning-courtyard-extra = entity { $entity }: CourtyardAttr ignored — only one courtyard polygon per footprint (first closed profile wins)
sketch-warning-courtyard-circle = entity { $entity }: CourtyardAttr profile is a Circle — Circle profiles are not supported
# $detail is the expression evaluator's own message.
sketch-warning-cutout-radius-failed = entity { $entity }: BoardCutoutAttr.edge_radius_expr failed to evaluate ({ $detail }); cutout skipped
# A pocket's depth that does not evaluate or is not above zero (#2595).
sketch-warning-cutout-depth-failed = entity { $entity }: BoardCutoutAttr.depth_expr is not a usable depth ({ $detail }); cutout skipped
sketch-warning-pour-clearance-failed = entity { $entity }: PourAttr.clearance_expr failed to evaluate ({ $detail }); pour skipped
sketch-warning-pour-min-thickness-failed = entity { $entity }: PourAttr.min_thickness_expr failed to evaluate ({ $detail }); pour skipped
sketch-warning-pour-corners-unshapeable = entity { $entity }: PourAttr corners cannot be shaped at this size; pour skipped

## V-scores.

sketch-warning-vscore-not-a-line = entity { $entity }: VScoreHintAttr requires a Line entity (Arcs / Circles ignored — V-scores are straight cuts); skipping
sketch-warning-vscore-start-missing = entity { $entity }: VScoreHintAttr start endpoint missing; skipping
sketch-warning-vscore-end-missing = entity { $entity }: VScoreHintAttr end endpoint missing; skipping
sketch-warning-vscore-depth-failed = entity { $entity }: VScoreHintAttr.depth_fraction_expr failed to evaluate ({ $detail }); using nominal 1/3
sketch-warning-vscore-min-web-failed = entity { $entity }: VScoreHintAttr.min_web_expr failed to evaluate ({ $detail }); using 0

## Silk. $layer is the layer's file token.

sketch-warning-silk-not-a-silk-layer = entity { $entity }: SilkAttr.layer = { $layer } is not a silk layer; skipping bake (use TopSilkscreen or BottomSilkscreen)
sketch-warning-silk-on-a-point = entity { $entity }: SilkAttr on a Point is meaningless (no renderable primitive); skipping
sketch-warning-silk-endpoint-missing = entity { $entity }: silk bake skipped — missing endpoint Point { $point }

## The 3D body. $expr is the authored expression, $value and $kept are
## millimetres.

sketch-warning-body-top-planes = { $count } BodyTop planes found; only the first contributes to body_3d (multi-plane stack-up is not supported yet)
sketch-warning-body-offset-not-finite = BodyTop plane offset_z_expr `{ $expr }` evaluated to non-finite { $value }; keeping prior offset_z_mm = { $kept }
sketch-warning-body-offset-out-of-range = BodyTop plane offset_z_expr `{ $expr }` evaluated to { $value } which exceeds f32 range; keeping prior offset_z_mm = { $kept }
sketch-warning-body-offset-failed = BodyTop plane offset_z_expr `{ $expr }` failed to evaluate ({ $detail }); keeping prior offset_z_mm = { $kept }
sketch-warning-body-profile-open = Body3D extrude: profile on BodyTop plane is not closed (open chain); keeping prior outline
sketch-warning-body-profile-branches = Body3D extrude: profile on BodyTop plane branches at a vertex; keeping prior outline
sketch-warning-body-trace-failed = Body3D extrude: trace failed ({ $error }); keeping prior outline
sketch-warning-body-profile-extra = Body3D extrude: { $count ->
    [one] 1 more closed profile on the BodyTop plane is ignored
   *[other] { $count } more closed profiles on the BodyTop plane are ignored
}; only the first sets the outline
sketch-warning-body-open-chain-ignored = Body3D extrude: an open chain on the BodyTop plane is ignored; only a closed profile sets the outline
sketch-warning-body-branching-chain-ignored = Body3D extrude: a chain on the BodyTop plane branches at a vertex and is ignored; only a closed profile sets the outline
# A chain on the BodyTop plane that does not trace; $error is the trace's reason.
sketch-warning-body-chain-ignored = Body3D extrude: a chain on the BodyTop plane did not trace ({ $error }) and is ignored

## Pads. $pad is the pad's designator.

sketch-warning-fiducial-paste-ignored = pad { $pad }: paste_margin_expr ignored on Fiducial (no paste applied)
sketch-warning-fiducial-drill-ignored = pad { $pad }: drill ignored on Fiducial (vision marker has no hole)
sketch-warning-fiducial-shape-forced = pad { $pad }: Fiducial shape forced to Round
sketch-warning-paste-grid-ignored = pad { $pad }: PasteAperturePattern::Grid ignored (not supported yet) — falling back to Single aperture
sketch-warning-paste-custom-ignored = pad { $pad }: PasteAperturePattern::Custom ignored (not supported yet) — falling back to Single aperture
# $fault is one of the shape faults below.
sketch-warning-pad-shape-fault = pad { $pad }: { $fault }
sketch-warning-fault-delta-not-storable = a trapezoid delta must be a finite length
sketch-warning-fault-delta-missing = a trapezoid needs a delta on one axis; with none it is a rect
sketch-warning-fault-delta-on-both-axes = a trapezoid narrows along one axis: delta x or delta y must be 0
sketch-warning-fault-delta-too-wide = a trapezoid delta must be less than twice the side it narrows
sketch-warning-fault-outline-not-storable = every custom pad corner must be a finite position
sketch-warning-fault-outline-too-few-corners = a custom pad outline needs at least 3 corners
sketch-warning-fault-outline-crosses-itself = a custom pad outline must not cross itself
sketch-warning-fault-outline-has-no-area = a custom pad outline must enclose an area
sketch-warning-custom-profile-empty = pad { $pad }: Custom::SketchProfile.source is empty; falling back to Rect
sketch-warning-custom-profile-trace-failed = pad { $pad }: Custom::SketchProfile trace failed ({ $error }); falling back to Rect
# $pad is the pad's number, and its name when set.
sketch-warning-custom-profile-open = pad { $pad }: its profile is not closed, so the pad bakes nothing

## Patterns. $kind is one of the array kinds below, $source an entity id,
## $pattern and $mirror pattern ids.

sketch-warning-array-linear = linear
sketch-warning-array-grid = grid
sketch-warning-array-polar = polar
sketch-warning-array-linked = linked
sketch-warning-array-over-cap = { $kind } array source { $source }: { $instances } instances exceeds the limit of { $limit } — array skipped
sketch-warning-array-count-overflows = { $kind } array source { $source }: instance count overflows, limit is { $limit } instances — array skipped
# $field is the count's model name (count_expr, nx_expr, ny_expr).
sketch-warning-array-count-not-a-number = { $kind } array source { $source }: { $field } did not resolve to a plain number — array skipped
sketch-warning-linear-count-refused = linear array source { $source }: count_expr resolved to { $count } — array skipped
sketch-warning-grid-size-refused = grid array source { $source }: nx={ $nx }, ny={ $ny } — array skipped
sketch-warning-polar-count-refused = polar array source { $source }: count={ $count } — array skipped
sketch-warning-polar-sweep-not-an-angle = polar array source { $source }: sweep_angle_expr did not resolve to an angle — array skipped
sketch-warning-polar-center-unplaced = polar array center { $center }: position unknown — array skipped
sketch-warning-polar-source-unplaced = polar array source { $source }: position unknown — array skipped
sketch-warning-pattern-source-unplaced = pattern source { $source }: position unknown — pattern skipped
sketch-warning-array-source-missing = { $kind } array source { $source }: entity not found — array skipped
# A pattern of something that is neither a pad nor silk (mockup rows 179e,
# 191; #3244): a silk source repeats as silk. $name is one of the source
# names below.
sketch-warning-array-not-pad-or-silk = { $kind } array of { $name }: the source is neither a pad nor silk — array skipped
sketch-warning-pattern-not-pad-or-silk = pattern of { $name }: the source is neither a pad nor silk — pattern skipped
sketch-warning-source-missing = entity { $id }
# $shape is one of the shapes below; $x and $y are millimetres.
sketch-warning-source-at = the { $shape } at ({ $x }, { $y }) mm
sketch-warning-source-unplaced = a { $shape }
sketch-warning-shape-point = point
sketch-warning-shape-line = line
sketch-warning-shape-arc = arc
sketch-warning-shape-circle = circle
sketch-warning-pattern-loops = pattern { $pattern }: its source chain loops back to itself — pattern skipped
sketch-warning-pattern-missing = pattern { $pattern }: not in the sketch — link skipped
sketch-warning-pattern-chain-broken = pattern { $pattern }: its source chain loops or ends at a missing pattern — pattern skipped
sketch-warning-mirror-line-missing = pattern mirror { $mirror }: its line is missing or has no length — mirror skipped
# A depopulation mask that does not evaluate keeps the slot; $error is the
# evaluator's reason.
sketch-warning-depopulation-cell = { $kind } array source { $source }: depopulation eval failed at ({ $i }, { $j }): { $error } — keeping cell
sketch-warning-depopulation-index = { $kind } array source { $source }: depopulation eval failed at i={ $i }: { $error } — keeping instance
# A numbering expression that gave no number. $fault is one of the two
# faults below: $field is start or step, $expr the authored text.
sketch-warning-linear-numbering-failed = linear array source { $source }: { $fault }; members are numbered 0, 1, 2, … instead of the authored scheme
sketch-warning-grid-numbering-failed = grid array source { $source }: { $fault }; members are numbered 1, 2, 3, … row-major instead of the authored scheme
sketch-warning-numbering-parse = { $field } expression "{ $expr }" did not parse: { $error }
sketch-warning-numbering-eval = { $field } expression "{ $expr }" did not evaluate: { $error }
sketch-warning-numbering-start = start
sketch-warning-numbering-step = step
sketch-warning-bga-on-linear = linear array source { $source }: BgaRowCol numbering not meaningful on a 1D Linear array — falling back to LinearIncrement defaults
sketch-warning-bga-start-row = grid array source { $source }: BGA start_row '{ $row }' is not in the row alphabet; rows start at 'A' instead
sketch-warning-linear-names-ran-out = linear array source { $source }: Explicit numbering ran out of names at i={ $index }; using fallback "{ $index }"
sketch-warning-grid-names-ran-out = grid array source { $source }: Explicit numbering ran out of names at ({ $i }, { $j }); using fallback "{ $index }"

## What an empty bake cleared from the footprint. $kind is one of the kinds
## below.

sketch-warning-cleared = cleared the footprint's { $kind }: the sketch bakes none
sketch-warning-kind-pads = pads
sketch-warning-kind-top-silk = top silk
sketch-warning-kind-bottom-silk = bottom silk
sketch-warning-kind-courtyard = courtyard
sketch-warning-kind-mask-openings = mask openings
sketch-warning-kind-mask-excludes = mask excludes
sketch-warning-kind-paste-apertures = paste apertures
sketch-warning-kind-pours = pours
sketch-warning-kind-keepouts = keepouts
sketch-warning-kind-cutouts = cutouts
sketch-warning-kind-v-scores = V-scores
sketch-warning-kind-board-outline = board outline
sketch-warning-kind-mounting-holes = mounting holes
sketch-warning-kind-mechanical = mechanical layer
sketch-warning-kind-component-anchors = component anchors
sketch-warning-kind-body-outline = 3D body outline

## A failed solve or edit: $error is the solver's own message.

sketch-warning-edit-failed = { $error }
# The Messages panel's line for a sketch warning, and for a failed edit that
# was undone or kept.
sketch-warning-log = Sketch bake: { $warning }
sketch-warning-log-rejected = Sketch edit rejected: { $error }
sketch-warning-log-kept = Sketch solve failed (the edit was kept): { $error }
# A board item's pattern that does not expand: the bake's refusal, then the
# pattern's warning.
sketch-warning-board-refusal = { $refusal }: { $warning }

## Refused tool clicks. $value is what was typed.

# $constraint is the constraint's name.
sketch-warning-constraint-bad-dimension = { $constraint }: "{ $value }" is not a valid dimension — no constraint was added. Enter a finite number using "." as the decimal separator (degrees for Angle).
sketch-warning-constraint-selection-mismatch = { $constraint }: the current selection does not match this constraint — no constraint was added. Check the number and kinds of selected entities.
sketch-warning-make-pad-no-lines = Make Pad from Profile: no Lines in the sketch — draw a closed shape first
sketch-warning-make-pad-no-solve = Make Pad from Profile: no solve has run yet — interact briefly to trigger a solve, then retry
sketch-warning-make-pad-too-few-vertices = Make Pad from Profile: traced loop has fewer than 3 vertices
sketch-warning-make-pad-walk-failed = Make Pad from Profile: loop walk failed ({ $error }) — the loop must be closed and non-branching
sketch-warning-dimension-fillet = Fillet: "{ $value }" is not a valid fillet radius in mm — nothing was created. Enter a positive number using "." as the decimal separator.
sketch-warning-dimension-chamfer = Chamfer: "{ $value }" is not a valid chamfer distance in mm — nothing was created. Enter a positive number using "." as the decimal separator.
sketch-warning-dimension-offset = Offset: "{ $value }" is not a valid offset distance in mm — nothing was created. Enter a positive number using "." as the decimal separator.
sketch-warning-dimension-pattern = Linear Pattern: "{ $value }" is not a valid pattern spacing in mm — nothing was created. Enter a positive number using "." as the decimal separator.
sketch-warning-dimension-slot = Slot: "{ $value }" is not a valid centre distance in mm — nothing was created. Enter a positive number using "." as the decimal separator.
sketch-warning-slot-no-width = Slot: click away from the centre line to set the width.
sketch-warning-slot-same-centres = Slot: the two centres are one point; nothing was created.
sketch-warning-polygon-bad-sides = Polygon: "{ $value }" is not a side count from { $min } to { $max }; nothing was created.
sketch-warning-polygon-no-size = Polygon: click away from the centre to set the size.
sketch-warning-fillet-missed = Fillet: click missed any Line — try clicking closer to a line stroke
sketch-warning-fillet-second-missed = Fillet: second click missed a different Line — pick the adjacent line
sketch-warning-fillet-no-shared-endpoint = Fillet: the two Lines do not share an endpoint — bridge them with a Coincident constraint first
sketch-warning-fillet-colinear = Fillet: lines are colinear — nothing to round
sketch-warning-fillet-radius-too-large = Fillet: radius too large for these lines — pick a smaller r
sketch-warning-trim-missed = Trim: click missed any Line — try clicking closer to a line stroke
sketch-warning-chamfer-missed = Chamfer: click missed any Line — try clicking closer to a line stroke
sketch-warning-chamfer-second-missed = Chamfer: second click missed a different Line — pick the adjacent line
sketch-warning-chamfer-line-gone = Chamfer: a picked Line is gone
sketch-warning-chamfer-no-shared-endpoint = Chamfer: the two Lines do not share an endpoint — bridge them with a Coincident constraint first
sketch-warning-chamfer-endpoint-missing = Chamfer: a Line endpoint is missing
sketch-warning-chamfer-colinear = Chamfer: the Lines are colinear — there is no corner to cut
sketch-warning-chamfer-too-long = Chamfer: the distance reaches past the end of a Line — enter a smaller distance
sketch-warning-extend-missed = Extend: click missed any Line — click near the end to extend
sketch-warning-extend-line-gone = Extend: the Line is gone
sketch-warning-extend-endpoint-missing = Extend: a Line endpoint is missing
sketch-warning-extend-end-not-free = Extend: that end is joined to other geometry or constrained — only a free end extends
sketch-warning-extend-nothing-ahead = Extend: nothing lies ahead of that end — the Line was left as it is
sketch-warning-mirror-degenerate-line = Mirror: degenerate Line (zero length)
# A link refused because $pattern would repeat itself through $through.
sketch-warning-mirror-cycle = Mirror: pattern { $pattern } would repeat itself through pattern { $through } — no mirror was added
sketch-warning-pattern-cycle = Pattern: pattern { $pattern } would repeat itself through pattern { $through } — no pattern was added
sketch-warning-edge-arc-collinear = Edge Arc: the three picks are collinear — no arc passes through them
sketch-warning-tangent-arc-placeholder = Tangent Arc: no incident line found, placeholder centre
sketch-warning-break-missed = Break Track: click missed any Line — try clicking closer to a line stroke
sketch-warning-break-midpoint-dropped = Break Track: a Midpoint constraint on the split Line was dropped
# $error is the split's own reason.
sketch-warning-break-failed = Break Track: { $error }
sketch-warning-offset-no-selection = Offset: select a Line / Arc / Circle first (Select tool, click the curve, then click on the side to offset)
sketch-warning-offset-selection-gone = Offset: selection no longer exists in the sketch
sketch-warning-offset-point-selected = Offset: selection is a Point — pick a Line / Arc / Circle
sketch-warning-offset-degenerate-line = Offset: degenerate Line (zero length)
