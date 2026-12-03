// The annotation blocks of the Signex notebook package, printed as design
// review records (mockup row 198): a kind label and id, a title, a status
// badge, a field grid, the body and a footer line. The kind colour is in
// the left rule and the label only, so a page of blocks reads in print.
// The fields each kind takes are listed in docs/NOTEBOOK_ANNOTATIONS.md,
// "Review records"; signex-notebook reads the same fields.

#let _kind-labels = (
  note: "Note",
  calculation: "Calculation",
  measurement: "Measurement",
  issue: "Issue",
  decision: "Decision",
  bug: "Bug",
  hazard: "Hazard",
  warning: "Warning",
)

// The print colour of each kind: the Graphite Light annotation tones, as a
// page is always black on white. Hazard is safety yellow; its label and
// glyph are in _hazard-ink so it never reads as Issue's red.
#let _kind-colours = (
  note: rgb("#5B5E66"),
  calculation: rgb("#1F45AE"),
  measurement: rgb("#24613A"),
  issue: rgb("#A8301F"),
  decision: rgb("#7A3EA8"),
  bug: rgb("#0F6B70"),
  hazard: rgb("#E5B417"),
  warning: rgb("#8A5A10"),
)
#let _hazard-ink = rgb("#15171A")

#let _status-labels = (
  open: "Open",
  resolved: "Resolved",
  proposed: "Proposed",
  accepted: "Accepted",
  superseded: "Superseded",
  planned: "Planned",
  done: "Done",
  current: "Up to date",
  stale: "Out of date",
  fixed: "Fixed",
  mitigated: "Mitigated",
  pass: "Pass",
  warn: "Warn",
  fail: "Fail",
  draft: "Draft",
  reviewed: "Reviewed",
)

#let _muted = luma(40%)

// The verdict of a value against (min: .., max: ..) limits, the rule of
// signex_notebook::verdict_of: "fail" outside, "warn" inside but closer to
// a limit than 1 % of the reference value (the band's middle, else its one
// limit), else "pass".
#let verdict(value, limits) = {
  let lo = limits.at("min", default: none)
  let hi = limits.at("max", default: none)
  if (lo != none and value < lo) or (hi != none and value > hi) {
    return "fail"
  }
  let ref = if lo != none and hi != none { (lo + hi) / 2 } else if lo != none { lo } else if hi != none { hi } else { return "pass" }
  let margins = ()
  if lo != none { margins.push(value - lo) }
  if hi != none { margins.push(hi - value) }
  let scale = calc.abs(ref)
  if scale > 0 and calc.min(..margins) < scale * 0.01 { "warn" } else { "pass" }
}

// The limits of a (nominal, tolerance) pair: 2% of the nominal, or an
// absolute tolerance.
#let _band(nominal, tolerance) = {
  let half = if type(tolerance) == ratio {
    calc.abs(nominal) * (tolerance / 100%)
  } else {
    tolerance
  }
  (min: nominal - half, max: nominal + half)
}

// The worst of several verdicts.
#let _worst(verdicts) = {
  if "fail" in verdicts { "fail" } else if "warn" in verdicts { "warn" } else if verdicts.len() > 0 { "pass" } else { none }
}

// A field value as content: text as written, an array joined by commas.
#let _show(value) = {
  if value == none { none } else if type(value) == array { value.map(_show).join(", ") } else { [#value] }
}

#let _number(value) = if value == none { [] } else { [#calc.round(value, digits: 3)] }

// The status (or verdict) badge, in ink, outlined.
#let _badge(status) = box(
  stroke: 0.5pt + luma(30%),
  inset: (x: 4pt, y: 2pt),
  radius: 2pt,
  text(size: 0.75em, weight: "bold", upper(_status-labels.at(str(status), default: str(status)))),
)

// The field grid: label and value pairs, two to a row; an empty value is
// left out.
#let _fields(..pairs) = {
  let cells = ()
  for (label, value) in pairs.pos() {
    if value != none and value != () and value != "" and value != [] {
      cells.push(text(size: 0.8em, fill: _muted, label))
      cells.push(_show(value))
    }
  }
  if cells.len() > 0 {
    grid(columns: (auto, 1fr, auto, 1fr), column-gutter: 8pt, row-gutter: 4pt, ..cells)
  }
}

// The dashed footer line under a block, holding `items` joined by a dot.
#let _footer(items) = {
  let items = items.filter(item => item != none and item != [])
  if items.len() > 0 {
    v(2pt)
    line(length: 100%, stroke: (paint: luma(65%), thickness: 0.4pt, dash: "dashed"))
    text(size: 0.8em, fill: _muted, items.join[ · ])
  }
}

// The ids of the issues raised from block `id`, read from every block's
// metadata.
#let _opened-by(id) = {
  let raised = query(<signex-block>).map(found => found.value)
  let issues = raised.filter(value => value.kind == "issue" and value.from == id)
  issues.map(value => value.id)
}

// The glyph before the label of a Bug, Hazard or Warning block (mockup row
// 198), on the kind's colour, so a Hazard reads without colour. Drawn on a
// 16-unit grid as the panel's icons are; drawn shapes need no font.
#let _kind-icon(kind, colour) = {
  let s = 0.95em
  let u = s / 16
  let ink = if kind == "hazard" { _hazard-ink } else { white }
  let p(x, y) = (x * u, y * u)
  let pen(width) = (paint: ink, thickness: width * u, cap: "round", join: "round")
  let segment(a, b, width) = place(line(start: p(..a), end: p(..b), stroke: pen(width)))
  let dot(x, y, r) = place(dx: (x - r) * u, dy: (y - r) * u, circle(radius: r * u, fill: ink))
  let glyph = if kind == "hazard" {
    place(polygon(stroke: pen(1.6), p(8, 2), p(14.5, 13.5), p(1.5, 13.5)))
    segment((8, 6.3), (8, 9.9), 1.8)
    dot(8, 11.8, 1)
  } else if kind == "warning" {
    place(dx: 2.2 * u, dy: 2.2 * u, circle(radius: 5.8 * u, stroke: pen(1.5)))
    segment((8, 4.8), (8, 8.6), 1.6)
    dot(8, 11, 0.95)
  } else {
    place(dx: 4.8 * u, dy: 5.5 * u, ellipse(width: 6.4 * u, height: 8 * u, stroke: pen(1.5)))
    for (a, b) in (
      ((6.2, 5.8), (8, 4)), ((8, 4), (9.8, 5.8)), ((8, 6.5), (8, 13.5)),
      ((3, 8), (4.8, 8)), ((11.2, 8), (13, 8)), ((3.3, 12), (5.1, 11)),
      ((12.7, 12), (10.9, 11)), ((3.8, 4.5), (5.4, 5.9)), ((12.2, 4.5), (10.6, 5.9)),
    ) {
      segment(a, b, 1.3)
    }
  }
  box(
    width: s,
    height: s,
    baseline: 0.15em,
    radius: 1.5pt,
    fill: colour,
    stroke: if kind == "hazard" { 0.5pt + _hazard-ink } else { none },
    glyph,
  )
}

// The common frame. A block never splits across a page break.
#let _block(kind, id: none, title: none, status: none, from: none, grid: none, body: none, footer: none) = {
  let colour = _kind-colours.at(kind, default: luma(35%))
  let label-ink = if kind == "hazard" { _hazard-ink } else { colour }
  [#metadata((kind: kind, id: id, from: from)) <signex-block>]
  block(
    breakable: false,
    width: 100%,
    above: 1.2em,
    below: 1.2em,
    stroke: (left: 2pt + colour),
    inset: (left: 9pt, rest: 6pt),
    {
      if kind in ("bug", "hazard", "warning") { _kind-icon(kind, colour); h(0.4em) }
      text(weight: "bold", size: 0.8em, fill: label-ink, upper(_kind-labels.at(kind, default: kind)))
      if id != none { h(0.6em); raw(str(id)) }
      if title != none { h(0.6em); strong(title) }
      if status != none { h(1fr); _badge(status) }
      if grid != none { v(4pt); grid }
      if body != none { parbreak(); body }
      footer
    },
  )
}

// A Note: title, author and date; free text with references. No status.
#let note(id: none, title: none, author: none, date: none, target: none, ..rest) = _block(
  "note",
  id: id,
  title: title,
  grid: _fields(("Author", author), ("Date", date), ("Linked", target)),
  body: rest.pos().at(0, default: none),
)

// What a Calculation's inputs read from the design in this compile,
// written by Signex (the calculation module of the signex-notebook crate).
#let _design() = json("/derived/design.json")

// One input: a block id alone ("MEAS-3.2"), or (symbol, quantity, source)
// with the source a part's value (part: "R3"), a part parameter
// (part: "U1", param: "Vref") or an id.
#let _input(entry) = {
  if type(entry) == array and entry.len() == 3 {
    (symbol: entry.at(0), quantity: entry.at(1), source: entry.at(2))
  } else {
    (symbol: none, quantity: none, source: entry)
  }
}

#let _is-part(source) = type(source) == dictionary and "part" in source

// Where an input comes from: "R3 value", "U1 Vref", "MEAS-3.2".
#let _source-name(source) = {
  if _is-part(source) {
    let param = source.at("param", default: none)
    if param == none { source.part + " value" } else { source.part + " " + param }
  } else if type(source) == str { source } else { repr(source) }
}

// The design's change of a part input since its result was computed
// (was: "31.6k"), or none.
#let _input-change(source, design) = {
  if not _is-part(source) or type(source.at("was", default: none)) != str { return none }
  let found = design.changed.filter(c => c.part == source.part and c.was == source.was.trim())
  if found.len() > 0 { found.first() } else { none }
}

// The value an input has now. A part's: "missing" when the design was
// read and has none, "—" when it was not read. A measurement's reading,
// else "—".
#let _input-value(source, design) = {
  if _is-part(source) {
    let value = if source.at("param", default: none) == none {
      design.values.at(source.part, default: none)
    }
    let change = _input-change(source, design)
    if value == none {
      if design.read [missing] else [—]
    } else if change != none [#value (was #change.was)] else [#value]
  } else if type(source) == str {
    let reading = design.readings.at(source, default: none)
    if reading == none [—] else [#reading]
  } else [—]
}

// The inputs table: Symbol, Quantity, Value, Source.
#let _inputs-table(entries, design) = table(
  columns: (auto, 1fr, auto, auto),
  stroke: (x, y) => if y == 0 { (bottom: 0.4pt + luma(60%)) } else { none },
  table.header([*Symbol*], [*Quantity*], [*Value*], [*Source*]),
  ..entries.map(e => (
    if e.symbol == none [] else { e.symbol },
    if e.quantity == none [] else { e.quantity },
    _input-value(e.source, design),
    raw(_source-name(e.source)),
  )).flatten(),
)

// A Calculation: the equations in the body, the inputs table, then the
// result line against its target band (target: (3.30, 2%)) or limit
// (limit: (max: 125)). The footer names what it is recomputed from and,
// in the preview, when it was computed; an input whose part changed
// since marks a typed result out of date.
#let calculation(
  id: none,
  title: none,
  status: none,
  date: none,
  target: none,
  limit: none,
  result: none,
  unit: none,
  requirement: none,
  inputs: none,
  compute: none,
  ..rest,
) = {
  // compute: "V_ref * (1 + R_1 / R_2)" (#3219): the result Signex computed
  // from the inputs, by id, in place of a typed one; on an error the block
  // prints the error line and no number.
  let computing = compute != none
  let found = if not computing { none } else if type(compute) != str {
    (error: "takes an expression in quotes")
  } else if id == none {
    (error: "needs an id: to print its result")
  } else {
    _design().results.at(str(id), default: (error: "was not computed"))
  }
  let result = if computing { found.at("value", default: none) } else { result }
  let error-line = if computing and "error" in found {
    block(above: 6pt, text(fill: _kind-colours.issue, [Result not computed: compute: #found.error]))
  }
  let numeric = type(target) == array and target.len() == 2 and type(target.at(0)) in (int, float)
  let limits = if limit != none { limit } else if numeric { _band(target.at(0), target.at(1)) } else { none }
  let outcome = if result != none and limits != none { verdict(result, limits) } else { none }
  let unit = if unit == none { "" } else { unit }
  let result-line = if result != none {
    let parts = ([Result #_number(result) #unit],)
    if numeric {
      parts.push([target #_number(target.at(0)) #unit ±#target.at(1)])
      let margin = (result - target.at(0)) / calc.abs(target.at(0)) * 100
      parts.push([margin #if margin >= 0 [+]#calc.round(margin, digits: 2) %])
    } else if limits != none and limits.at("max", default: none) != none {
      parts.push([limit #_number(limits.max) #unit])
      parts.push([margin #_number(limits.max - result) #unit])
    }
    if outcome != none { parts.push(_badge(outcome)) }
    block(above: 6pt, parts.join(h(1em)))
  }
  let entries = if inputs == none { () } else if type(inputs) == array { inputs.map(_input) } else { (_input(inputs),) }
  let design = if entries.len() > 0 { _design() } else { none }
  // A computed result follows its inputs, so a changed part does not make
  // it out of date.
  let changed = not computing and entries.any(e => _input-change(e.source, design) != none)
  let stale = changed or status == "stale"
  let reads = if computing and "reads" in found { found.reads } else { entries.map(e => _source-name(e.source)) }
  let recomputed = if reads.len() > 0 {
    [Recomputed when #reads.join(", ") changes]
  }
  let computed = if design != none and design.computed != none [computed #design.computed]
  _block(
    "calculation",
    id: id,
    title: title,
    status: if changed { "stale" } else if outcome != none { outcome } else { status },
    grid: _fields(
      ("Linked", if numeric { none } else { target }),
      ("Requirement", requirement),
      ("Date", date),
    ),
    body: [
      #rest.pos().at(0, default: [])
      #if entries.len() > 0 { block(above: 6pt, _inputs-table(entries, design)) }
      #if error-line != none { error-line } else { result-line }
    ],
    footer: _footer((recomputed, computed, if stale [out of date])),
  )
}

// A Measurement: Target, Tolerance, Measured, Error and Result per row,
// then instrument, conditions, operator and date. Rows are
// (what, nominal, tolerance, measured) or (what, (max: ..), measured);
// target:, value: and limit: give one row.
#let measurement(
  id: none,
  title: none,
  status: none,
  date: none,
  target: none,
  value: none,
  unit: none,
  limit: none,
  rows: (),
  conditions: none,
  instrument: none,
  operator: none,
  requirement: none,
  ..rest,
) = {
  let unit = if unit == none { "" } else { unit }
  let lines = ()
  if value != none { lines.push((target, none, none, limit, value)) }
  for row in rows {
    if row.len() == 4 {
      lines.push((row.at(0), row.at(1), row.at(2), _band(row.at(1), row.at(2)), row.at(3)))
    } else if row.len() == 3 {
      lines.push((row.at(0), none, none, row.at(1), row.at(2)))
    }
  }
  let verdicts = lines.filter(l => l.at(3) != none).map(l => verdict(l.at(4), l.at(3)))
  let cells = ()
  for (what, nominal, tolerance, limits, measured) in lines {
    let max = if limits == none { none } else { limits.at("max", default: none) }
    let min = if limits == none { none } else { limits.at("min", default: none) }
    let base = if nominal != none { nominal } else if max != none and min == none { max } else if min != none and max == none { min } else { none }
    let wanted = if nominal != none [#_number(nominal) #unit] else if max != none and min == none [\< #_number(max) #unit] else if min != none and max == none [\> #_number(min) #unit] else []
    let tol = if tolerance != none [±#tolerance] else if max != none and min == none [max] else if min != none and max == none [min] else []
    let error = if base != none and base != 0 {
      let e = (measured - base) / calc.abs(base) * 100
      [#if e >= 0 [+]#calc.round(e, digits: 2) %]
    } else []
    let outcome = if limits != none { _badge(verdict(measured, limits)) } else []
    cells += (_show(what), wanted, tol, [#_number(measured) #unit], error, outcome)
  }
  let table-body = if cells.len() > 0 {
    table(
      columns: (1fr, auto, auto, auto, auto, auto),
      stroke: (x, y) => if y == 0 { (bottom: 0.4pt + luma(60%)) } else { none },
      table.header([*Quantity*], [*Target*], [*Tol.*], [*Measured*], [*Error*], [*Result*]),
      ..cells,
    )
  }
  let worst = _worst(verdicts)
  _block(
    "measurement",
    id: id,
    title: title,
    status: if worst != none { worst } else { status },
    body: [#table-body #rest.pos().at(0, default: [])],
    grid: none,
    footer: [
      #_fields(
        ("Instrument", instrument),
        ("Conditions", conditions),
        ("Operator", operator),
        ("Date", date),
        ("Requirement", requirement),
      )
      #context _footer((
        if target != none and value == none [Target #_show(target)],
        if id != none {
          let opened = _opened-by(id)
          if opened.len() > 0 [opens #opened.map(raw).join(", ")]
        },
      ))
    ],
  )
}

// An Issue: Open / Resolved, owner, raised date and source block, linked
// parts and requirements, severity and due revision.
#let issue(
  id: none,
  title: none,
  status: none,
  date: none,
  owner: none,
  severity: none,
  due: none,
  from: none,
  target: none,
  requirement: none,
  closes: none,
  ..rest,
) = _block(
  "issue",
  id: id,
  title: title,
  status: status,
  from: from,
  grid: _fields(
    ("Owner", owner),
    ("Raised", (date, if from != none [from #raw(from)]).filter(x => x != none)),
    ("Linked", target),
    ("Requirement", requirement),
    ("Severity · due", (if severity != none { upper(severity.first()) + severity.slice(1) }, due).filter(x => x != none)),
  ),
  body: rest.pos().at(0, default: none),
  footer: _footer((if closes != none [Closes when #closes],)),
)

// A Decision: Proposed / Accepted / Superseded, owner, date and review, the
// chosen option and the alternatives with why each was dropped, plus the
// decision it supersedes and the approver.
#let decision(
  id: none,
  title: none,
  status: none,
  date: none,
  owner: none,
  review: none,
  target: none,
  requirement: none,
  chosen: none,
  alternatives: (),
  supersedes: none,
  approver: none,
  ..rest,
) = {
  let others = alternatives.map(a => if type(a) == array { (a.at(0), a.at(1, default: [])) } else { (a, []) })
  _block(
    "decision",
    id: id,
    title: title,
    status: status,
    grid: _fields(
      ("Owner", owner),
      ("Decided", (date, if review != none [review #review]).filter(x => x != none)),
      ("Linked", target),
      ("Requirement", requirement),
    ),
    body: [
      #if chosen != none and chosen != [] [Chosen: #chosen]
      #if others.len() > 0 {
        table(
          columns: (auto, 1fr),
          stroke: (x, y) => if y == 0 { (bottom: 0.4pt + luma(60%)) } else { none },
          table.header([*Alternative*], [*Why it was not chosen*]),
          ..others.flatten(),
        )
      }
      #rest.pos().at(0, default: [])
    ],
    footer: _footer((
      if supersedes != none [Supersedes #raw(supersedes)],
      if approver != none [approved by #approver],
    )),
  )
}

// A Bug: Open / Fixed, a defect in the design data (a wrong footprint, a
// swapped pin); owner, raised date, linked parts and requirements.
#let bug(
  id: none,
  title: none,
  status: none,
  date: none,
  owner: none,
  target: none,
  requirement: none,
  ..rest,
) = _block(
  "bug",
  id: id,
  title: title,
  status: status,
  grid: _fields(("Owner", owner), ("Raised", date), ("Linked", target), ("Requirement", requirement)),
  body: rest.pos().at(0, default: none),
)

// A Hazard: Open / Mitigated, a risk to people or equipment (heat, high
// voltage, no fuse); the risk, its mitigation and the owner in the footer.
#let hazard(
  id: none,
  title: none,
  status: none,
  date: none,
  owner: none,
  risk: none,
  mitigation: none,
  target: none,
  requirement: none,
  ..rest,
) = _block(
  "hazard",
  id: id,
  title: title,
  status: status,
  grid: _fields(("Raised", date), ("Linked", target), ("Requirement", requirement)),
  body: rest.pos().at(0, default: none),
  footer: _footer((
    if risk != none and risk != [] [Risk: #strong(risk)],
    if mitigation != none and mitigation != [] [Mitigation: #strong(mitigation)],
    if owner != none [owner #strong(owner)],
  )),
)

// A Warning: Open / Accepted, a margin or rule concern that is not a fault
// yet (derating); the rule it breaks in the footer.
#let warning(
  id: none,
  title: none,
  status: none,
  date: none,
  owner: none,
  rule: none,
  target: none,
  requirement: none,
  ..rest,
) = _block(
  "warning",
  id: id,
  title: title,
  status: status,
  grid: _fields(("Owner", owner), ("Raised", date), ("Linked", target), ("Requirement", requirement)),
  body: rest.pos().at(0, default: none),
  footer: _footer((if rule != none and rule != [] [Rule: #rule],)),
)

#let _functions = (
  note: note,
  calculation: calculation,
  measurement: measurement,
  issue: issue,
  decision: decision,
  bug: bug,
  hazard: hazard,
  warning: warning,
)

// The earlier one-function form, #annotation(kind: "issue", ...)[...],
// still prints.
#let annotation(kind: "note", ..args) = _functions.at(kind, default: note)(..args)

// The page block under a chapter heading (mockup row 60b): the page file,
// author and date, reviewer and status.
#let page-info(file: none, author: none, date: none, reviewer: none, status: none) = block(
  width: 100%,
  inset: 6pt,
  stroke: 0.4pt + luma(70%),
  radius: 2pt,
  _fields(
    ("Page file", if file != none { raw(file) }),
    ("Author · date", (author, date).filter(x => x != none)),
    ("Reviewer", reviewer),
    ("Status", if status != none { _status-labels.at(status, default: status) }),
  ),
)
