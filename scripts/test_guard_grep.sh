#!/usr/bin/env bash
#
# Controls for scripts/guard_grep.sh (#4072): a match, no match and a
# broken pattern each give the status a License Guard rule relies on.
# A broken pattern must fail the step, never read as "no match".
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
HELPER="$ROOT/scripts/guard_grep.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
failures=0

git -C "$TMP" init -q
printf '%s\n' 'pub const F_CU: u8 = 0;' 'static B_MASK: u8 = 1;' > "$TMP/layers.rs"
printf '%s\n' '//! `F_CU = 0` was replaced by the layer enum' > "$TMP/doc.rs"
git -C "$TMP" add layers.rs doc.rs

# run_case <name> <expected exit> <expected stderr text or ''> <shell body>
# The body runs in a fresh `bash -e` shell in the scratch repo, as a
# workflow step does, with the helper sourced.
run_case() {
  local name="$1" expect="$2" text="$3" body="$4" status=0 err
  err="$(cd "$TMP" && bash -e -c ". '$HELPER'; $body" 2>&1 >/dev/null)" || status=$?
  if [[ $status -ne $expect ]]; then
    echo "FAIL  $name — expected exit $expect, got $status"
    failures=$((failures + 1))
  elif [[ -n "$text" && "$err" != *"$text"* ]]; then
    echo "FAIL  $name — stderr lacks '$text': $err"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

# `found`, as `if found ...; then fail; fi` inside a rule.
run_case found_match 0 '' "found -qE 'F_CU' -- layers.rs"
run_case found_no_match 1 '' "found -qE 'NOT_THERE' -- layers.rs"
run_case found_broken_pattern 1 '::error::git grep failed (exit 128)' \
  "if found -nE '(?:x)' -- layers.rs; then exit 3; fi; exit 0"
run_case found_bad_option 1 '::error::git grep failed' \
  "if found --no-such-option x -- layers.rs; then exit 3; fi; exit 0"

# `matches`, as `M=\$(matches ...) || exit 1` inside a rule.
run_case matches_match 0 '' "M=\$(matches -nE 'B_MASK' -- layers.rs) || exit 1; [ -n \"\$M\" ]"
run_case matches_no_match 0 '' "M=\$(matches -nE 'NOT_THERE' -- layers.rs) || exit 1; [ -z \"\$M\" ]"
run_case matches_broken_pattern 1 '::error::git grep failed (exit 128)' \
  "M=\$(matches -nE '(?:x)' -- layers.rs) || exit 1; exit 0"

# The layer-id rule's pattern (a copy of the one in license-guard.yml),
# written with plain groups: it matches a declaration and leaves the
# backticked doc mention alone.
LAYER='\b(pub\s+)?(const|static)\s+(F_CU|B_CU|F_SILKS|B_SILKS|F_MASK|B_MASK)\b'
run_case layer_pattern_declarations 0 '' \
  "[ \"\$(found -nE '$LAYER' -- layers.rs | wc -l)\" -eq 2 ]"
run_case layer_pattern_skips_doc 1 '' \
  "found -qE '$LAYER' -- doc.rs"

if [[ $failures -ne 0 ]]; then
  echo "$failures case(s) failed."
  exit 1
fi
echo "All guard_grep controls pass."
