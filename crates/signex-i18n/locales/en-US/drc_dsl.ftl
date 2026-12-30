# What the DRC rule language says about rule text (#3681): the Rules tab,
# the rules_* commands and, as a layer's line, Run DRC's Messages,
# check_drc and signex-batch.

# A layer's line; $layer is one of the two layer names below, $said the
# located message.
drc-dsl-layer-profile = profile
drc-dsl-layer-project = project
drc-dsl-text-not-applied = DRC DSL ({ $layer }): { $said }; no rule of this text is applied
drc-dsl-rule-skipped = DRC DSL ({ $layer }): { $said }; the rule is skipped
drc-dsl-warning = DRC DSL ({ $layer }): { $said }
# A warning that leaves nothing unchecked: an applied rule's unit question
# (a clearance over 10 mm), or any warning of a rule written disabled.
drc-dsl-caution = DRC DSL ({ $layer }): { $said }
# The warning that says why a rule is not applied; the rule is counted as
# not applied, so the line is not counted again.
drc-dsl-warning-not-applied = DRC DSL ({ $layer }): { $said }
# #4303: a limit in a named rule set that no limit of this version knows
# (a hand-edited file, or one from a newer version). The file keeps it.
drc-dsl-set-limit-not-checked = DRC DSL ({ $layer }): rule set '{ $set }' has the limit '{ $limit }', which this version does not know; it is not checked
# #4305: a known limit in a named rule set whose rule kind is board-wide
# (silkscreen, mask, paste, courtyard or component): a set writes scoped
# rules only. The file keeps it.
drc-dsl-set-limit-board-wide = DRC DSL ({ $layer }): rule set '{ $set }' has the limit '{ $limit }', which only applies board-wide, not in a rule set; it is not checked
# #4310: a scoped limit other than the clearance in a named rule set used
# between two classes: a pair use writes the clearance only. The file keeps it.
drc-dsl-set-limit-not-between = DRC DSL ({ $layer }): rule set '{ $set }' has the limit '{ $limit }', used between the classes '{ $class }' and '{ $other }'; only the clearance applies between two classes, so it is not checked there

# Where a message is; $line and $column are digits, not locale numbers.
drc-dsl-at = line { $line }, column { $column }: { $message }
drc-dsl-at-rule = line { $line }, column { $column }: rule '{ $rule }': { $message }

# A list of rule-language words, `a, b or c`; $rest is the words before the last.
drc-dsl-or-list = { $rest } or { $last }

drc-dsl-name-taken = a rule of this name is already defined
# $known lists the targets.
drc-dsl-unknown-target = unknown target '{ $target }' ({ $known })
drc-dsl-between-clearance-only = 'between' is for a clearance rule only
drc-dsl-object-not-checked = clearance to '{ $object }' is not checked yet; the rule is not applied
drc-dsl-unknown-object = unknown object '{ $object }' (track, pad, via, hole or edge)
drc-dsl-side-only = a { $target } rule takes only a 'layer' condition (TopCopper or BottomCopper)
drc-dsl-skew-no-layer = a matched_length rule takes no 'layer' condition: a group's skew covers every layer
drc-dsl-board-wide = a { $target } rule is board-wide and takes no 'when' condition
drc-dsl-one-other-class = a rule takes one other_class condition
drc-dsl-one-layer = a rule takes one layer condition
drc-dsl-is-not-matches = '{ $subject }' takes '==', not 'matches'
drc-dsl-no-region = a region scope is not supported yet
drc-dsl-unknown-condition = unknown condition '{ $condition }' (net, class, other_class or layer)
drc-dsl-one-net-scope = a rule takes one net, class or net pattern condition
drc-dsl-other-class-clearance-only = 'other_class' is for a clearance rule only
drc-dsl-other-class-needs-class = 'other_class' needs a 'class' condition
drc-dsl-not-copper = '{ $layer }' is not a copper layer (inner, outer, or a name such as TopCopper)
drc-dsl-minimum-only = '{ $field }' takes only '>=' (a minimum)
drc-dsl-maximum-only = '{ $field }' takes only '<=' (a maximum)
# $fields lists the fields the target takes.
drc-dsl-unknown-field = unknown field '{ $field }' for this target ({ $fields })
drc-dsl-limited-twice = '{ $field }' is limited twice the same way
# $min and $max are the limits as written (`width >= 0.3mm`).
drc-dsl-min-above-max = { $min } is above { $max }
drc-dsl-max-track-zero = a maximum of 0 reports every track in this rule's scope
drc-dsl-max-hole-zero = a maximum of 0 reports every hole in this rule's scope
drc-dsl-zero-checks-nothing = a limit of 0 checks nothing for this rule's scope
# $value is in mm.
drc-dsl-clearance-over-max = a clearance of { $value } mm is over 100 mm; check the unit
drc-dsl-clearance-over-warn = a clearance of { $value } mm is over 10 mm; check the unit
drc-dsl-needs-unit = '{ $number }' needs a unit (mm, mil, um or nm)
drc-dsl-unknown-unit = unknown unit '{ $unit }' (mm, mil, um or nm)
# $error says why.
drc-dsl-not-a-length = not a usable length: { $error }
