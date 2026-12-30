#!/usr/bin/env bash
#
# Engine id-minting ratchet (#2429, ADR-0006): the engine is deterministic, so
# a new object id comes from the caller (`signex_types::object_id::IdSource`),
# never from a minting call (see `minting_fns`) inside crates/signex-engine/src.
# Sites still minting are listed in scripts/engine-ids-allowlist.txt as
# `<path under src>:<enclosing fn> <uses>`; since #2429 part 2 the only one is
# the engine's v7 stand-in source. The gate fails on a hit that is not listed
# and on a listed entry with no hit left, so the list only shrinks.
#
# A listed fn is a minting helper: every other fn that calls it (or passes it
# as a fn pointer) mints through it. `<uses>` is how many times the engine's
# production code names the helper outside its own `fn` line; the gate fails
# when it grows (a new caller, as the pin-dot paths once were through
# `junction_at`) and when it falls (lower the number), so it only shrinks too.
# A missing `<uses>` is 0.
#
# Test code is skipped: files named `tests.rs`, `*_tests.rs`, `test_support.rs`
# and every inline `#[cfg(test)] mod <name> { ... }` at column 0, wherever it
# sits in the file. That such a file is test code is checked by
# scripts/check_test_mod_cfg.sh (#3853). Comment-only lines are skipped, also
# when naming the enclosing `fn`.
# Blind spots: a renamed import (`use uuid::Uuid as Id`, `use x::helper as y`,
# `use ...::UuidV7Ids as V`), another `IdSource` impl that mints,
# a signex-types constructor not named in `minting_fns`, a random source other
# than `rand` feeding `Uuid::from_*`, a hit whose enclosing `fn` line is a
# multi-line signature split before the name, a `fn` named in a trailing
# comment, and a caller of a caller of a helper (one level is counted).
#
# The app half (#3820): app code mints its caller ids from the one source in
# crates/signex-app/src/app/engine_ids.rs (`app_ids`), so a production use of
# `UuidV7Ids` outside a `use` item in crates/signex-app/src is a hit unless
# scripts/app-ids-allowlist.txt lists it as `<path under src>:<enclosing fn>`.
# That list only shrinks the same way. Test code is skipped as above, and so
# are files under a `tests/` or `*_tests/` folder.
#
# The command handlers of the core (#2326) go one step further: production code
# under crates/signex-app/src/app/state/commands/ takes its ids from the call
# (`call.ids`), so naming `now_v7`, `Label::new`, `next_app_id` or `app_ids`
# there is a hit, with no allowlist. Blind spot: a helper outside that folder
# that mints for it.
#
# Usage: scripts/check_engine_ids.sh   (ENGINE_IDS_ROOT overrides the tree,
# for scripts/test_check_engine_ids.sh)
set -euo pipefail

# A run that stops before its verdict (an awk that rejects the program, a
# failed pipe) is a failure, never a silent pass (#3209).
verdict=""
trap 'rc=$?; if [[ -z "$verdict" ]]; then echo "Engine id gate: FAIL — the gate stopped before its verdict (exit $rc)."; exit $(( rc == 0 ? 2 : rc )); fi' EXIT

ROOT="${ENGINE_IDS_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
SRC="crates/signex-engine/src"
ALLOWLIST="scripts/engine-ids-allowlist.txt"
APP_SRC="crates/signex-app/src"
APP_ALLOWLIST="scripts/app-ids-allowlist.txt"

cd "$ROOT"
if [[ ! -d "$SRC" ]]; then
  echo "Engine id gate: FAIL — no $SRC under $ROOT."
  verdict=fail
  exit 2
fi

list_files() {
  find "$SRC" -type f -name '*.rs' \
    -not -name 'tests.rs' \
    -not -name '*_tests.rs' \
    -not -name 'test_support.rs' \
    | sort
}

# The awk that skips an inline test module: from a column-0 `#[cfg(test)]`
# followed by `mod <name> {` to the module's closing `}` at column 0 (rustfmt
# puts it there; fmt is a required gate). Code after the module is scanned.
TEST_MOD_AWK='
  in_test { if ($0 ~ /^\}/) in_test = 0; next }
  /^#\[cfg\(test\)\][[:space:]]*$/ { pending = 1; next }
  pending {
    pending = 0
    if ($0 ~ /^(pub(\([^)]*\))?[[:space:]]+)?mod[[:space:]]+[A-Za-z_][A-Za-z0-9_]*[[:space:]]*\{[[:space:]]*$/) { in_test = 1; next }
  }
'

# Prints `<fn name>` once per minting call in the production part of `$1`.
# Minting: a time-based or random `Uuid` constructor, the uuid `Builder`, a
# `Uuid::from_*` fed by `rand`, the signex-types constructors that mint
# their own id (`Label::new`, `DocumentId::new`, the sketch ids), any use
# of the production source `UuidV7Ids` outside a `use` item, and a default
# `DerivedIds` (`DerivedIds::default`, `derived_ids: Default::default()`),
# which would take that source unseen (#2681).
minting_fns() {
  awk "$TEST_MOD_AWK"'
    /^[[:space:]]*\/\// { next }
    {
      # A `use` item, one line or wrapped by rustfmt up to its `;`.
      is_use = in_use || ($0 ~ /^[[:space:]]*(pub(\([^)]*\))?[[:space:]]+)?use[[:space:]]/)
      if (is_use) in_use = ($0 !~ /;/)
      if (match($0, /(^|[^A-Za-z0-9_])fn[[:space:]]+[A-Za-z_][A-Za-z0-9_]*/)) {
        name = substr($0, RSTART, RLENGTH)
        sub(/^.*fn[[:space:]]+/, "", name)
        current = name
      }
      if ($0 ~ /Uuid::(now_v[0-9]|new_v[14678])/ \
          || $0 ~ /uuid::Builder|Builder::from_(random_bytes|[a-z_]*timestamp)/ \
          || ($0 ~ /Uuid::from_/ && $0 ~ /rand/) \
          || $0 ~ /(^|[^A-Za-z0-9_])(Label|DocumentId|SketchEntityId|ConstraintId|PlaneId|ArrayId)::new[[:space:]]*\(/ \
          || ($0 ~ /(^|[^A-Za-z0-9_])UuidV7Ids([^A-Za-z0-9_]|$)/ && !is_use) \
          || $0 ~ /(^|[^A-Za-z0-9_])DerivedIds(::default|[[:space:]]+as[[:space:]]+Default)([^A-Za-z0-9_]|$)/ \
          || $0 ~ /(^|[^A-Za-z0-9_])derived_ids[[:space:]]*:[[:space:]]*Default::default/) {
        print (current == "" ? "<top level>" : current)
      }
    }
  ' "$1"
}

allowed() {
  [[ -f "$ALLOWLIST" ]] || return 0
  grep -vE '^[[:space:]]*(#|$)' "$ALLOWLIST" || true
}

# Prints how many times the production part of `$2` names the fn `$1` (a call
# or a fn pointer), its own `fn $1` line and comment lines aside.
# Prints `<fn> <uses>` for each fn named in `$1` (space-separated): how many
# times the production part of the engine names it (a call or a fn pointer),
# its own `fn <name>` line and comment lines aside. One pass over the tree.
name_uses() {
  local names="$1" files
  files="$(mktemp)"
  list_files > "$files"
  # The file list is read inside awk, so no command line grows with the tree.
  # Values reach awk through ENVIRON, not `-v`: BSD awk rejects a newline in a
  # `-v` string (#3209).
  local status=0
  ENGINE_IDS_NAMES="$names" ENGINE_IDS_LIST="$files" awk '
    BEGIN {
      names = ENVIRON["ENGINE_IDS_NAMES"]
      list = ENVIRON["ENGINE_IDS_LIST"]
      count = split(names, ns, " ")
      for (i = 1; i <= count; i++) n[ns[i]] = 0
      while ((getline f < list) > 0) ARGV[ARGC++] = f
      close(list)
    }
    FNR == 1 { in_test = 0; pending = 0 }
  '"$TEST_MOD_AWK"'
    {
      if ($0 ~ /^[[:space:]]*\/\//) next
      for (i = 1; i <= count; i++) {
        name = ns[i]
        if ($0 ~ ("(^|[^A-Za-z0-9_])fn[[:space:]]+" name "([^A-Za-z0-9_]|$)")) continue
        line = $0
        word = "(^|[^A-Za-z0-9_])" name "([^A-Za-z0-9_]|$)"
        while (match(line, word)) { n[name]++; line = substr(line, RSTART + RLENGTH) }
      }
    }
    END { for (i = 1; i <= count; i++) print ns[i], n[ns[i]] }
  ' || status=$?
  rm -f "$files"
  return "$status"
}

# Prints `<entry> <listed uses> <found uses>` for every listed helper whose
# use count differs from the one written beside it.
use_drift() {
  local names
  names="$(allowed | awk '{ sub(/^.*:/, "", $1); print $1 }' | sort -u | tr '\n' ' ')"
  [[ -z "${names// /}" ]] && return 0
  local uses
  uses="$(name_uses "$names")" || return $?
  allowed | ENGINE_IDS_USES="$uses" awk '
    BEGIN {
      lines = split(ENVIRON["ENGINE_IDS_USES"], rows, "\n")
      for (i = 1; i <= lines; i++) { split(rows[i], kv, " "); found[kv[1]] = kv[2] }
    }
    NF >= 1 {
      name = $1; sub(/^.*:/, "", name)
      listed = (NF >= 2 ? $2 : 0)
      if (listed + 0 != found[name] + 0) print $1, listed, found[name] + 0
    }
  '
}

found="$(
  while IFS= read -r f; do
    while IFS= read -r fn_name; do
      [[ -n "$fn_name" ]] && echo "${f#"$SRC"/}:$fn_name"
    done < <(minting_fns "$f")
  done < <(list_files) | sort -u
)"
listed="$(allowed | awk '{ print $1 }' | sort -u)"
drift="$(use_drift)"

# The app half: production files of the app, test files and test folders aside.
app_list_files() {
  [[ -d "$APP_SRC" ]] || return 0
  find "$APP_SRC" -type f -name '*.rs' \
    -not -name 'tests.rs' \
    -not -name '*_tests.rs' \
    -not -name 'test_support.rs' \
    -not -path '*/tests/*' \
    -not -path '*_tests/*' \
    | sort
}

# Prints `<fn name>` once per use of `UuidV7Ids` outside a `use` item in the
# production part of `$1`.
app_source_fns() {
  awk "$TEST_MOD_AWK"'
    /^[[:space:]]*\/\// { next }
    {
      is_use = in_use || ($0 ~ /^[[:space:]]*(pub(\([^)]*\))?[[:space:]]+)?use[[:space:]]/)
      if (is_use) in_use = ($0 !~ /;/)
      if (match($0, /(^|[^A-Za-z0-9_])fn[[:space:]]+[A-Za-z_][A-Za-z0-9_]*/)) {
        name = substr($0, RSTART, RLENGTH)
        sub(/^.*fn[[:space:]]+/, "", name)
        current = name
      }
      if ($0 ~ /(^|[^A-Za-z0-9_])UuidV7Ids([^A-Za-z0-9_]|$)/ && !is_use) {
        print (current == "" ? "<top level>" : current)
      }
    }
  ' "$1"
}

app_found="$(
  while IFS= read -r f; do
    while IFS= read -r fn_name; do
      [[ -n "$fn_name" ]] && echo "${f#"$APP_SRC"/}:$fn_name"
    done < <(app_source_fns "$f")
  done < <(app_list_files) | sort -u
)"
# Prints `<line>: <code>` for each production line of `$1` that mints an id or
# names the app's own source.
handler_mints() {
  awk "$TEST_MOD_AWK"'
    /^[[:space:]]*\/\// { next }
    /(^|[^A-Za-z0-9_])(now_v7|Label::new|next_app_id|app_ids)([^A-Za-z0-9_]|$)/ { print FNR ": " $0 }
  ' "$1"
}

handler_found="$(
  while IFS= read -r f; do
    [[ "$f" == "$APP_SRC"/app/state/commands/* ]] || continue
    while IFS= read -r hit; do
      echo "${f#"$APP_SRC"/}:$hit"
    done < <(handler_mints "$f")
  done < <(app_list_files)
)"
app_listed="$(
  if [[ -f "$APP_ALLOWLIST" ]]; then
    grep -vE '^[[:space:]]*(#|$)' "$APP_ALLOWLIST" | awk '{ print $1 }' | sort -u || true
  fi
)"
app_new="$(comm -23 <(printf '%s\n' "$app_found" | grep -v '^$' || true) <(printf '%s\n' "$app_listed" | grep -v '^$' || true))"
app_stale="$(comm -13 <(printf '%s\n' "$app_found" | grep -v '^$' || true) <(printf '%s\n' "$app_listed" | grep -v '^$' || true))"

new_sites="$(comm -23 <(printf '%s\n' "$found" | grep -v '^$' || true) <(printf '%s\n' "$listed" | grep -v '^$' || true))"
stale="$(comm -13 <(printf '%s\n' "$found" | grep -v '^$' || true) <(printf '%s\n' "$listed" | grep -v '^$' || true))"

status=0
if [[ -n "$new_sites" ]]; then
  echo "Engine id gate: FAIL — the engine mints ids here; take them from the caller's IdSource:"
  printf '%s\n' "$new_sites" | awk '{ print "  " $0 }'
  status=1
fi
if [[ -n "$stale" ]]; then
  echo "Engine id gate: FAIL — these allowlist entries no longer mint; delete them from $ALLOWLIST:"
  printf '%s\n' "$stale" | awk '{ print "  " $0 }'
  status=1
fi
grown="$(printf '%s\n' "$drift" | awk 'NF == 3 && $3 > $2')"
shrunk="$(printf '%s\n' "$drift" | awk 'NF == 3 && $3 < $2')"
if [[ -n "$grown" ]]; then
  echo "Engine id gate: FAIL — a minting helper has new callers; take the ids from the caller's IdSource (entry, listed uses, found):"
  printf '%s\n' "$grown" | awk '{ print "  " $0 }'
  status=1
fi
if [[ -n "$shrunk" ]]; then
  echo "Engine id gate: FAIL — a minting helper has fewer callers; lower its count in $ALLOWLIST (entry, listed uses, found):"
  printf '%s\n' "$shrunk" | awk '{ print "  " $0 }'
  status=1
fi
if [[ -n "$app_new" ]]; then
  echo "Engine id gate: FAIL — app code makes its own UuidV7Ids here; take the ids from crate::app::engine_ids::app_ids:"
  printf '%s\n' "$app_new" | awk '{ print "  " $0 }'
  status=1
fi
if [[ -n "$app_stale" ]]; then
  echo "Engine id gate: FAIL — these app allowlist entries no longer name UuidV7Ids; delete them from $APP_ALLOWLIST:"
  printf '%s\n' "$app_stale" | awk '{ print "  " $0 }'
  status=1
fi
if [[ -n "$handler_found" ]]; then
  echo "Engine id gate: FAIL — a command handler of the core makes its own ids here; take them from the call (call.ids):"
  printf '%s\n' "$handler_found" | awk '{ print "  " $0 }'
  status=1
fi
if [[ $status -eq 0 ]]; then
  echo "Engine id gate: OK — engine minting only at the $(printf '%s\n' "$listed" | grep -vc '^$' || true) allowlisted sites, app UuidV7Ids only at the $(printf '%s\n' "$app_listed" | grep -vc '^$' || true) allowlisted sites."
fi
verdict=done
exit $status
