#!/usr/bin/env bash
#
# Controls for scripts/check_arch_guard.sh: each shape the gate claims to catch
# must fail it, and each shape it must leave alone must pass. Runs the gate on
# hand-written `cargo metadata` JSON, so no cargo or network is needed.
#
# Usage: scripts/test_check_arch_guard.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GATE="$ROOT/scripts/check_arch_guard.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

failures=0

# with_roles <packages JSON array>: the metadata JSON, where a package that
# carries no `metadata` key gets the role its name has in the real tree
# (signex-app: app; signex-widgets, signex-i18n: mixed; any other: domain).
# A package with an explicit `metadata` (even null) keeps it.
with_roles() {
  jq -c '{packages: map(if has("metadata") then . else .metadata = {signex: {role: (
    if .name == "signex-app" then "app"
    elif .name == "signex-widgets" or .name == "signex-i18n" then "mixed"
    else "domain" end)}} end)}' <<<"$1"
}

# run_case <name> <expected: fail|pass> <edges file body> <packages JSON array> [message]
#
# The exit code alone is not enough: a gate that crashes under `set -e` also
# exits 1, so a "must fail" case would pass without testing its rule. A fail
# case must print `message`; a pass case must print the OK line.
# The mixed list is MIXED_LIST when set (newline-separated), else exactly the
# case's mixed crates.
run_case() {
  local name="$1" expect="$2" edges="$3" packages="$4" want="${5:-}" status out
  printf '%s\n' "$edges" > "$TMP/$name.edges"
  with_roles "$packages" > "$TMP/$name.json"
  if [[ -n "${MIXED_LIST+set}" ]]; then
    printf '%s\n' "$MIXED_LIST" > "$TMP/$name.mixed"
  else
    jq -r '.packages[] | select(.metadata.signex.role? == "mixed") | .name' \
      "$TMP/$name.json" > "$TMP/$name.mixed"
  fi
  status=0
  out="$(ARCH_GUARD_EDGES="$TMP/$name.edges" ARCH_GUARD_METADATA="$TMP/$name.json" \
    ARCH_GUARD_MIXED="$TMP/$name.mixed" bash "$GATE" 2>&1)" || status=$?
  [[ "$expect" == pass ]] && want="Arch guard: OK"
  if [[ "$expect" == fail && $status -ne 1 ]] || [[ "$expect" == pass && $status -ne 0 ]]; then
    echo "FAIL  $name — expected $expect, gate exit $status"
    failures=$((failures + 1))
  elif [[ -n "$want" && "$out" != *"$want"* ]]; then
    echo "FAIL  $name — output lacks '$want': $out"
    failures=$((failures + 1))
  else
    echo "ok    $name"
  fi
}

dep() { printf '{"name": "%s", "kind": %s}' "$1" "${2:-null}"; }

TYPES='{"name": "signex-types", "dependencies": []}'
NET_OK="{\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types)]}"

# --- negative controls: the gate must pass these --------------------------

run_case matching_table pass \
  'signex-net -> signex-types' \
  "[$TYPES, $NET_OK]"

run_case trailing_comment_and_blank_lines pass \
  '# header

signex-net -> signex-types  # why this edge exists' \
  "[$TYPES, $NET_OK]"

run_case dev_dependency_is_exempt pass \
  'signex-net -> signex-types' \
  "[$TYPES, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types), $(dep iced '"dev"'), $(dep signex-app '"dev"')]}, {\"name\": \"signex-app\", \"dependencies\": []}]"

run_case external_non_ui_dep_is_fine pass \
  'signex-net -> signex-types' \
  "[$TYPES, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types), $(dep serde)]}]"

run_case app_may_use_iced pass \
  'signex-app -> signex-types' \
  "[$TYPES, {\"name\": \"signex-app\", \"dependencies\": [$(dep signex-types), $(dep iced), $(dep wgpu)]}]"

# --- positive controls: the gate must flag these ---------------------------

run_case new_edge_not_in_table fail \
  'signex-net -> signex-types' \
  "[$TYPES, $NET_OK, {\"name\": \"signex-erc\", \"dependencies\": [$(dep signex-net)]}]" \
  "new workspace edge 'signex-erc -> signex-net'"

run_case table_lists_a_removed_edge fail \
  'signex-net -> signex-types
signex-erc -> signex-net' \
  "[$TYPES, $NET_OK, {\"name\": \"signex-erc\", \"dependencies\": []}]" \
  "no Cargo.toml has any more"

run_case domain_crate_on_iced fail \
  'signex-net -> signex-types' \
  "[$TYPES, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types), $(dep iced)]}]" \
  "domain crate 'signex-net' depends on 'iced'"

run_case domain_crate_on_iced_prefixed fail \
  'signex-net -> signex-types' \
  "[$TYPES, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types), $(dep iced_aw)]}]" \
  "domain crate 'signex-net' depends on 'iced_aw'"

run_case domain_crate_on_wgpu fail \
  '# no workspace edges' \
  "[{\"name\": \"signex-types\", \"dependencies\": [$(dep wgpu)]}]" \
  "domain crate 'signex-types' depends on 'wgpu'"

run_case domain_crate_on_widgets fail \
  'signex-library -> signex-widgets' \
  "[{\"name\": \"signex-widgets\", \"dependencies\": []}, {\"name\": \"signex-library\", \"dependencies\": [$(dep signex-widgets)]}]" \
  "domain crate 'signex-library' depends on 'signex-widgets'"

run_case domain_crate_on_i18n fail \
  'signex-library -> signex-i18n' \
  "[{\"name\": \"signex-i18n\", \"dependencies\": []}, {\"name\": \"signex-library\", \"dependencies\": [$(dep signex-i18n)]}]" \
  "domain crate 'signex-library' depends on 'signex-i18n'"

run_case domain_crate_on_wgpu_subcrate fail \
  'signex-net -> signex-types' \
  "[$TYPES, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types), $(dep wgpu-types)]}]" \
  "domain crate 'signex-net' depends on 'wgpu-types'"

run_case domain_crate_on_naga fail \
  'signex-net -> signex-types' \
  "[$TYPES, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types), $(dep naga)]}]" \
  "domain crate 'signex-net' depends on 'naga'"

run_case domain_crate_on_glyphon fail \
  'signex-net -> signex-types' \
  "[$TYPES, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-types), $(dep glyphon)]}]" \
  "domain crate 'signex-net' depends on 'glyphon'"

# --- crate roles (#3531): the role, not the name, picks the rules ----------

role() { printf '"metadata": {"signex": {"role": "%s"}}' "$1"; }
CLI="{\"name\": \"signex-cli\", $(role app), \"dependencies\": []}"
RENDERER="{\"name\": \"signex-renderer\", $(role mixed), \"dependencies\": []}"

run_case new_domain_crate_on_iced fail \
  '# no workspace edges' \
  "[{\"name\": \"signex-newcrate\", $(role domain), \"dependencies\": [$(dep iced)]}]" \
  "domain crate 'signex-newcrate' depends on 'iced'"

run_case crate_without_role fail \
  '# no workspace edges' \
  "[{\"name\": \"signex-types\", \"metadata\": null, \"dependencies\": []}]" \
  "workspace crate 'signex-types' has no role"

run_case crate_with_signex_table_but_no_role fail \
  '# no workspace edges' \
  "[{\"name\": \"signex-types\", \"metadata\": {\"signex\": {}}, \"dependencies\": []}]" \
  "workspace crate 'signex-types' has no role"

run_case crate_with_unknown_role fail \
  '# no workspace edges' \
  "[{\"name\": \"signex-types\", $(role core), \"dependencies\": []}]" \
  "workspace crate 'signex-types' has the unknown role 'core'"

run_case domain_crate_on_app_crate fail \
  'signex-net -> signex-cli' \
  "[$CLI, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-cli)]}]" \
  "domain crate 'signex-net' depends on 'signex-cli', whose role is 'app'"

run_case domain_crate_on_mixed_crate fail \
  'signex-net -> signex-renderer' \
  "[$RENDERER, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-renderer)]}]" \
  "domain crate 'signex-net' depends on 'signex-renderer', whose role is 'mixed'"

run_case domain_crate_dev_dep_on_mixed_is_exempt pass \
  '# no workspace edges' \
  "[$RENDERER, {\"name\": \"signex-net\", \"dependencies\": [$(dep signex-renderer '"dev"')]}]"

run_case app_crate_on_mixed_and_app_is_fine pass \
  'signex-cli -> signex-renderer
signex-app -> signex-cli' \
  "[{\"name\": \"signex-cli\", $(role app), \"dependencies\": [$(dep signex-renderer)]}, $RENDERER, {\"name\": \"signex-app\", \"dependencies\": [$(dep signex-cli)]}]"

MIXED_LIST='' run_case mixed_crate_count_rises fail \
  '# no workspace edges' \
  "[$TYPES, $RENDERER]" \
  "crate 'signex-renderer' is mixed but not listed"

# Same count, another crate: a stricter crate going back to mixed is caught.
MIXED_LIST='signex-renderer' run_case domain_crate_becomes_mixed fail \
  '# no workspace edges' \
  "[{\"name\": \"signex-types\", $(role mixed), \"dependencies\": []}, {\"name\": \"signex-renderer\", $(role domain), \"dependencies\": []}]" \
  "crate 'signex-types' is mixed but not listed"

MIXED_LIST='signex-renderer
signex-gfx' run_case listed_mixed_crate_left_mixed fail \
  '# no workspace edges' \
  "[$TYPES, $RENDERER]" \
  "lists 'signex-gfx', which is no longer a mixed crate"

MIXED_LIST='# header
signex-renderer  # why it is still mixed' run_case mixed_list_comments pass \
  '# no workspace edges' \
  "[$TYPES, $RENDERER]"

# A table holding only comments is an empty table, not a crash.
run_case comment_only_table_with_no_edges pass \
  '# no workspace edges' \
  "[$TYPES]"

# --- --generate keeps the notes recorded on surviving edges -----------------

printf '%s\n' '# header' 'signex-net -> signex-types  # why this edge exists' 'signex-erc -> signex-net' \
  > "$TMP/generate.edges"
printf '{"packages": [%s, %s]}\n' "$TYPES" "$NET_OK" > "$TMP/generate.json"
# No `|| true`: a --generate that crashes must fail this control, not hide
# behind a file it never rewrote.
generate_status=0
ARCH_GUARD_EDGES="$TMP/generate.edges" ARCH_GUARD_METADATA="$TMP/generate.json" \
  bash "$GATE" --generate >/dev/null 2>&1 || generate_status=$?
if [[ "$generate_status" == 0 ]] \
  && grep -qx 'signex-net -> signex-types  # why this edge exists' "$TMP/generate.edges" \
  && ! grep -q 'signex-erc -> signex-net' "$TMP/generate.edges"; then
  echo "ok    generate_keeps_notes_and_drops_stale_edges"
else
  echo "FAIL  generate_keeps_notes_and_drops_stale_edges — got: $(cat "$TMP/generate.edges")"
  failures=$((failures + 1))
fi

# --- jq that ends lines with CRLF (Windows jq.exe) must not trip the gate ---

mkdir -p "$TMP/shim"
REAL_JQ="$(command -v jq)"
{
  echo '#!/usr/bin/env bash'
  echo "\"$REAL_JQ\" \"\$@\" | sed 's/\$/'\"\$(printf '\r')\"'/'"
} > "$TMP/shim/jq"
chmod +x "$TMP/shim/jq"
# Two edges: the trailing CR of the last line is eaten by $(...), the one
# before it is what the fix has to strip.
printf 'signex-net -> signex-types\nsignex-erc -> signex-types\n' > "$TMP/crlf.edges"
ERC_OK="{\"name\": \"signex-erc\", \"dependencies\": [$(dep signex-types)]}"
# A CR left on a role would read as an unknown role or an unlisted mixed crate.
with_roles "[$TYPES, $NET_OK, $ERC_OK, $RENDERER]" > "$TMP/crlf.json"
printf 'signex-renderer\r\n' > "$TMP/crlf.mixed"
crlf_out="$(PATH="$TMP/shim:$PATH" ARCH_GUARD_EDGES="$TMP/crlf.edges" \
  ARCH_GUARD_METADATA="$TMP/crlf.json" ARCH_GUARD_MIXED="$TMP/crlf.mixed" bash "$GATE" 2>&1)" || true
if [[ "$crlf_out" == *"Arch guard: OK"* ]]; then
  echo "ok    jq_crlf_output_is_tolerated"
else
  echo "FAIL  jq_crlf_output_is_tolerated - got: $crlf_out"
  failures=$((failures + 1))
fi

# --- and the real tree passes ----------------------------------------------

if bash "$GATE" >/dev/null 2>&1; then
  echo "ok    real_tree"
else
  echo "FAIL  real_tree — the gate rejects the current workspace"
  failures=$((failures + 1))
fi

if [[ $failures -ne 0 ]]; then
  echo "$failures control(s) failed"
  exit 1
fi
echo "All arch-guard controls passed."
