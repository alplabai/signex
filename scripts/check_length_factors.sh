#!/usr/bin/env bash
#
# Length-factor ratchet (epic #4001, step A5). Lengths convert through
# signex_types::measure (and format::mm_as_stored_nm for the file's nm); a
# hand-written factor is a second copy of that authority. The rules are
# ast-grep rules under scripts/length-factor/ (own sgconfig.yml, so the
# root `ast-grep scan --error` does not zero-gate them):
#
#   no-length-factor-arith  ratchet  25.4, 0.0254, 304.8, 39.37.., 0.03937..
#                                    as an operand of `*` `/` `*=` `/=`
#   no-pt-factor-arith      ratchet  72 and 25.4 in one expression, or a
#                                    dpi/pt/px-named value `*` `/` 72
#   no-hand-rolled-nm-key   report   `(mm * 1e6).round() as i64` and kin;
#                                    printed, never fails
#
# A site is `<rule>\t<file>\t<matched text, whitespace folded>`, so a shift
# of line numbers changes nothing. Every ratchet site must be a line of
# scripts/length-factor-baseline.txt, with a
# `# what: ..; evidence: ..; principle: ..` comment line right above it. The
# baseline equals the sites as a multiset: a new site fails, and a site that
# is gone fails until its line is removed, so a stale line can never absorb a
# later site with the same text. An `ast-grep-ignore` that could hide a
# ratchet site fails too, since ast-grep drops a suppressed match.
#
# Rules, current counts, false positives and blind spots (format! arguments,
# test files gated from their parent): docs/architecture/length-factors.md.
#
# Usage: scripts/check_length_factors.sh
# LENGTH_FACTORS_ROOT=<dir> measures another tree (scripts/test_check_length_factors.sh).
set -euo pipefail

SCRIPTS="$(cd "$(dirname "$0")" && pwd)"
ROOT="${LENGTH_FACTORS_ROOT:-$(cd "$SCRIPTS/.." && pwd)}"
CONFIG="$SCRIPTS/length-factor/sgconfig.yml"
BASELINE="$ROOT/scripts/length-factor-baseline.txt"
RATCHET_RE='^(no-length-factor-arith|no-pt-factor-arith)	'
REPORT_RE='^no-hand-rolled-nm-key	'

cd "$ROOT"
for tool in ast-grep jq; do
  command -v "$tool" >/dev/null || { echo "Length-factor ratchet: FAIL — $tool is not installed."; exit 2; }
done
[[ -f "$BASELINE" ]] || { echo "Length-factor ratchet: FAIL — ${BASELINE#"$ROOT"/} is missing."; exit 2; }

# The rules are warnings, so a clean run exits 0; anything else is a broken run.
if ! scan="$(ast-grep scan -c "$CONFIG" --json=stream crates)"; then
  echo "Length-factor ratchet: FAIL — ast-grep could not run $CONFIG."
  exit 2
fi

# Every site, sorted (a multiset: two equal sites in one file are two lines).
sites="$(jq -r 'select(.ruleId | startswith("no-")) |
  [.ruleId, .file, (.text | gsub("\\s+"; " "))] | @tsv' <<<"$scan" | tr -d '\r' | LC_ALL=C sort)"
ratchet="$(grep -E "$RATCHET_RE" <<<"$sites" || true)"
report="$(grep -E "$REPORT_RE" <<<"$sites" || true)"
base="$(grep -Ev '^[[:space:]]*(#|$)' "$BASELINE" | tr -d '\r' | LC_ALL=C sort || true)"

fail=0
unexplained="$(awk '!/^[[:space:]]*(#|$)/ && prev !~ /^# what: [^;]+; evidence: [^;]+; principle: .+/ { print "  " $0 } { prev = $0 }' "$BASELINE")"
if [[ -n "$unexplained" ]]; then
  echo "Length-factor ratchet: FAIL — baseline line(s) without a '# what: ..; evidence: ..; principle: ..' comment right above:"
  echo "$unexplained"
  fail=1
fi

# ast-grep leaves a suppressed match out of its JSON, so a suppression would
# hide a site. It honours many spellings (`//ast-grep-ignore`,
# `ast-grep-ignore : a,b`, block and doc comments, a trailing comment), so
# only `ast-grep-ignore: <id>[, <id>]` (a `(reason)` may follow) naming
# neither ratchet rule passes; a bare `ast-grep-ignore` silences every rule.
# Same check as scripts/check_io_census.sh.
suppressed="$({ grep -rnF --include='*.rs' 'ast-grep-ignore' crates || true; } | awk '
  {
    rest = $0; bad = 0
    while (match(tolower(rest), /ast-grep-ignore/)) {
      rest = substr(rest, RSTART + RLENGTH)
      if (substr(rest, 1, 1) != ":") { bad = 1; break }
      ids = substr(rest, 2); sub(/\(.*/, "", ids); sub(/\*\/.*/, "", ids)
      n = split(ids, part, ",")
      if (n == 0) bad = 1
      for (i = 1; i <= n; i++) {
        id = part[i]; gsub(/^[[:space:]]+|[[:space:]]+$/, "", id)
        if (id !~ /^[A-Za-z0-9_-]+$/ || id ~ /^no-(length-factor-arith|pt-factor-arith)$/) bad = 1
      }
    }
    if (bad) print "  " $0
  }')"
if [[ -n "$suppressed" ]]; then
  echo "Length-factor ratchet: FAIL — ast-grep-ignore comment(s) that would hide a length-factor site"
  echo "  (only \`ast-grep-ignore: <id>, ..\` naming neither ratchet rule is allowed):"
  echo "$suppressed"
  fail=1
fi

new="$(LC_ALL=C comm -23 <(printf '%s\n' "$ratchet" | grep . || true) <(printf '%s\n' "$base" | grep . || true))"
gone="$(LC_ALL=C comm -13 <(printf '%s\n' "$ratchet" | grep . || true) <(printf '%s\n' "$base" | grep . || true))"
if [[ -n "$new" ]]; then
  echo "Length-factor ratchet: FAIL — new hand-written length factor(s):"
  sed 's/^/  /' <<<"$new"
  echo "  Convert through signex_types::measure instead. If the file is compiled only"
  echo "  under test through its parent (\`#[cfg(test)] mod x;\`), add it to the"
  echo "  \`ignores\` of all three rules in scripts/length-factor/rules/. Only if the"
  echo "  factor is not a length conversion, narrow the rule or add the line above to"
  echo "  ${BASELINE#"$ROOT"/} under a '# what: ..; evidence: ..; principle: ..' line."
  fail=1
fi
if [[ -n "$gone" ]]; then
  echo "Length-factor ratchet: FAIL — site(s) gone; remove these baseline lines (and their comment) from ${BASELINE#"$ROOT"/}:"
  sed 's/^/  /' <<<"$gone"
  fail=1
fi

echo "Length-factor report (no-hand-rolled-nm-key, never fails): $(grep -c . <<<"$report" || true) site(s)."
[[ -z "$report" ]] || cut -f2- <<<"$report" | sed 's/^/  /'

(( fail == 0 )) || exit 1
echo "Length-factor ratchet: OK — $(grep -c . <<<"$ratchet" || true) site(s), equal to the baseline."
