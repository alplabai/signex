#!/usr/bin/env bash
#
# Architecture guard (ADR-0001 D5: "a boundary that is not machine-checked
# erodes"). Eight rules, all read from `cargo metadata`:
#
#   1. Workspace edges are an allow-list. Every normal (non-dev, non-build)
#      dependency from one workspace crate on another must appear in
#      scripts/arch-edges.txt. Adding an edge is allowed — but it is a
#      deliberate, reviewed line in that file, not a side effect of a
#      Cargo.toml edit. Removing an edge from the code without removing its
#      line also fails, so the table stays the true graph.
#   2. Every workspace crate has a role from a closed vocabulary (ROLES
#      below), declared in its Cargo.toml as `[package.metadata.signex] role`
#      and read through scripts/crate_roles.sh (#3531, #3541).
#   3. Domain crates (role "domain") stay UI-free: no direct dependency on the
#      UI / GPU stack (UI_STACK below).
#   4. A domain crate depends only on domain crates (normal deps).
#   5. The roles equal the table scripts/arch-roles.txt (`<crate> <role>`
#      per line), crate for crate, so every role change is a visible line. A
#      Cargo.toml role edit without its table line fails, and so does a table
#      line no Cargo.toml matches or a crate listed twice.
#   6. The crate-level entries of dylint.toml `[signex_arch.roles]` (crate
#      names; module paths such as `signex_app::app::view` are skipped) agree
#      with the roles: for `app`, `adapter`, `io-block` and any role listing a
#      crate there,
#      dylint names exactly the crates with that role.
#   7. With --no-growth <ref>, roles only tighten against <ref>'s
#      scripts/arch-roles.txt: no crate moves to mixed, no new crate starts as
#      mixed, and no domain crate takes another role. mixed -> anything and
#      app -> domain are fine. When <ref> has no table (the change that adds
#      it), its roles come from its DOMAIN array (domain), the head's app
#      crates (app) and mixed for the rest; that run cannot tell a new crate
#      from an old one, so it only checks the moves.
#      Blind spot: only head crates are followed. A base domain crate that is
#      gone at head (renamed to a new crate with a looser role, or merged into
#      an app crate) is not a failure, only a NOTE naming it for review
#      (follow-up: #3582).
#   8. The IO crates (ADR-0006, "Where the adapters live"; decided
#      2026-12-16, Hakan): only an `adapter` crate depends on an `io-block`
#      crate (an IO-class building block that adapters share) and no
#      `adapter` crate depends on another `adapter` crate, both by any kind
#      of dependency, dev included; on normal and build dependencies, an
#      `io-block` crate depends on no workspace crate.
#   9. No source include across a rule 8 boundary (decided by Hakan; the
#      shared scenarios of docs/architecture/confine-freeze.md): a
#      `#[path = "..."]` attribute (also inside `#[cfg_attr(.., path = ..)]`)
#      or a static `include!` / `include_str!` / `include_bytes!` (bare or
#      path-qualified, `std::include!`) in a crate
#      is refused when the file it names lies in the source tree of a crate
#      it may not depend on under rule 8: a non-adapter including from an
#      io-block crate, an adapter from another adapter, an io-block from any
#      other crate. Rust source outside every crate (a `#[path]` or
#      `include!`, or any `.rs` file) may be included only from the neutral
#      `tests/shared/` folder, and only by test code: a file under a crate's
#      `tests/`, or a `src/` file named `tests.rs`, `*_tests.rs` or
#      `tests_*.rs` whose `mod` line is test-gated (`#[cfg(test)]` or
#      `#[cfg(all(.., test, ..))]`), or that a test-gated `#[path]` module,
#      or one in test code, names (followed up to 8 levels). Such a
#      test-named file named by a `#[path]` module of production code that
#      is not test-gated is refused too (test code compiled in a second
#      time); a file only named like a test is not test code. A data file
#      outside every crate (an asset, a fixture, a table) read with
#      `include_str!` / `include_bytes!` is not code and passes. A `#[path]`
#      or `include!` whose argument is not a plain string (`concat!`,
#      `env!`) cannot be checked and is refused; data read that way passes.
#      The files in `tests/shared/` are read too and include nothing: a
#      `#[path]` or `include!` there is refused. Inside any token tree (a
#      macro call's arguments, a `macro_rules!` body), which is only tokens
#      to the include rule, any `include!` and any `path =` attribute is
#      refused, whatever it names; `include_str!` / `include_bytes!` there
#      stay allowed as data. A `macro_rules!` body may not build one from
#      fragments either: a macro invoked through a fragment (`$m!(..)`) or a
#      fragment attribute right on a `mod` (`#[$a] mod`) is refused. No
#      exception list.
#      An absolute path is refused. Any other include within the same crate
#      passes. Read with ast-grep, as syntax; an include macro is matched
#      whatever its delimiter. Blind spots: a `#[path]` inside an inline
#      `mod { }` block is resolved from its file's folder; test code in an
#      inline `#[cfg(test)]` module of a production file is not told apart,
#      so its include of Rust source from `tests/shared/` is refused.
#      Shapes rule 9 deliberately does not catch (rule 8, the dependency
#      graph, is the boundary; rule 9 narrows the side doors): a raw
#      identifier `r#include!(..)`; `include /* comment */ !(..)` inside a
#      macro's arguments; a file declared twice, once by an ungated plain
#      `mod` and once by a gated `#[path]`; text inside the value string of
#      a `cfg(all(..))`.
#   Vocabulary and plan: docs/architecture/crate-roles.md.
#
# jq.exe on Windows ends lines with CRLF; it is stripped so a local run
# agrees with Linux CI.
#
# Dev-dependencies are exempt: a test may pull in anything.
#
# Usage:
#   scripts/check_arch_guard.sh            # check (CI); exit 1 on a violation
#   scripts/check_arch_guard.sh --generate # rewrite arch-edges.txt from the tree
#   scripts/check_arch_guard.sh --no-growth <ref>  # check, and rule 7 (CI)
#
# ARCH_GUARD_METADATA=<file> reads metadata JSON from a file instead of running
# cargo; ARCH_GUARD_ROLES=<file> and ARCH_GUARD_DYLINT=<file> replace the role
# table and dylint.toml; ARCH_GUARD_GIT=<dir> is the repository <ref> is read
# from (all used by scripts/test_check_arch_guard.sh).
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
GIT_ROOT="${ARCH_GUARD_GIT:-$ROOT}"
growth_ref=""
if [[ "${1:-}" == "--no-growth" ]]; then
  [[ -n "${2:-}" ]] || { echo "Arch guard: FAIL — --no-growth needs a git ref."; exit 2; }
  growth_ref="$2"
fi
EDGES="${ARCH_GUARD_EDGES:-$ROOT/scripts/arch-edges.txt}"
ROLE_FILE="${ARCH_GUARD_ROLES:-$ROOT/scripts/arch-roles.txt}"
DYLINT="${ARCH_GUARD_DYLINT:-$ROOT/dylint.toml}"

# The closed role vocabulary. `view`, `port` and `core` join when the first
# crate or module of that kind exists (#3531). `io-block` is ADR-0006's
# IO-class building block (decided 2026-12-16, Hakan; rule 8).
ROLES=(domain adapter io-block app mixed)
# signex-cell-runtime is mixed, not domain: it is the host side of Python cells
# (worker processes, confinement, the runtime install), so it does IO by design.
# scripts/arch-edges.txt still keeps UI crates out of it (DECISIONS, 2026-11-28).
# Matched as exact names or, with a trailing *, as a prefix.
UI_STACK=(iced 'iced_*' wgpu 'wgpu-*' naga winit cryoglyph glyphon rfd signex-widgets signex-i18n signex-app)

metadata() {
  if [[ -n "${ARCH_GUARD_METADATA:-}" ]]; then
    cat "$ARCH_GUARD_METADATA"
  else
    (cd "$ROOT" && cargo metadata --format-version 1 --no-deps)
  fi
}

META="$(metadata)"

# "from -> to" for every normal intra-workspace dependency, sorted.
current_edges() {
  jq -r '
    [.packages[].name] as $ws
    | .packages[]
    | .name as $from
    | .dependencies[]
    | select(.kind == null)
    | select(.name as $n | $ws | index($n))
    | "\($from) -> \(.name)"
  ' <<<"$META" | tr -d '\r' | sort -u
}

# A table file's entries, one per line, without comments or blanks. `grep -v`
# exits 1 when every line is a comment, which `set -e` / pipefail would turn
# into a silent abort, so an all-comment table must read as empty.
strip_table() {
  { grep -v '^[[:space:]]*#' || true; } | tr -d '\r' \
    | sed 's/[[:space:]]*#.*$//; s/[[:space:]]*$//; /^[[:space:]]*$/d' | sort -u
}
table_lines() {
  [[ -f "$1" ]] || return 0
  strip_table < "$1"
}
table_edges() { table_lines "$EDGES"; }

if [[ "${1:-}" == "--generate" ]]; then
  # Keep the trailing `# ...` note of every edge that is still present, so a
  # regenerate does not drop recorded debt (e.g. `# known debt (#664)`).
  # Bash 3.2 (stock macOS) has no associative arrays, so the notes go
  # through a tab-separated temp file and awk does the lookup.
  notes_file="$(mktemp)"
  trap 'rm -f "$notes_file"' EXIT
  if [[ -f "$EDGES" ]]; then
    awk '!/^[[:space:]]*#/ && /#/ {
      i = index($0, "#"); edge = substr($0, 1, i - 1); sub(/[[:space:]]+$/, "", edge)
      print edge "\t  #" substr($0, i + 1)
    }' "$EDGES" > "$notes_file"
  fi
  generated="$(current_edges)"
  {
    echo "# Allowed workspace dependency edges (normal deps only)."
    echo "# Checked by scripts/check_arch_guard.sh. Add a line to add an edge."
    awk -F'\t' 'FILENAME == ARGV[1] { note[$1] = $2; next } $0 != "" { print $0 note[$0] }' \
      "$notes_file" - <<<"$generated"
  } > "$EDGES.tmp"
  mv "$EDGES.tmp" "$EDGES"
  echo "Wrote $(table_edges | grep -c .) edges to ${EDGES#"$ROOT"/}"
  exit 0
fi

fail=0

allowed="$(table_edges)"
actual="$(current_edges)"

while IFS= read -r edge; do
  [[ -z "$edge" ]] && continue
  echo "Arch guard: new workspace edge '$edge' is not in scripts/arch-edges.txt."
  echo "  If it is intended, add that line in the same PR so the review sees it."
  fail=1
done < <(comm -13 <(echo "$allowed") <(echo "$actual"))

while IFS= read -r edge; do
  [[ -z "$edge" ]] && continue
  echo "Arch guard: scripts/arch-edges.txt lists '$edge', which no Cargo.toml has any more."
  echo "  Delete the line so the table stays the real graph."
  fail=1
done < <(comm -23 <(echo "$allowed") <(echo "$actual"))

# `<crate>\t<role>` per workspace crate, from the one reader of the roles.
role_table="$(ARCH_GUARD_METADATA=<(printf '%s\n' "$META") bash "$ROOT/scripts/crate_roles.sh")"
# The role of a crate: "-" when it is not a workspace crate.
role_of() {
  awk -F'\t' -v c="$1" '$1 == c { print $2; found = 1 } END { if (!found) print "-" }' <<<"$role_table"
}

while IFS=$'\t' read -r crate role; do
  [[ -z "$crate" ]] && continue
  if [[ -z "$role" ]]; then
    echo "Arch guard: workspace crate '$crate' has no role."
    echo "  Add [package.metadata.signex] role = \"...\" to its Cargo.toml, one of: ${ROLES[*]}."
    echo "  See docs/architecture/crate-roles.md."
    fail=1
  elif [[ " ${ROLES[*]} " != *" $role "* ]]; then
    echo "Arch guard: workspace crate '$crate' has the unknown role '$role'; the roles are: ${ROLES[*]}."
    fail=1
  fi
done <<<"$role_table"

for crate in $(awk -F'\t' '$2 == "domain" { print $1 }' <<<"$role_table"); do
  deps="$(jq -r --arg c "$crate" '
    .packages[] | select(.name == $c) | .dependencies[]
    | select(.kind == null) | .name
  ' <<<"$META" | tr -d '\r')"
  while IFS= read -r dep; do
    [[ -z "$dep" ]] && continue
    for banned in "${UI_STACK[@]}"; do
      # shellcheck disable=SC2053 # glob match on purpose
      if [[ "$dep" == $banned ]]; then
        echo "Arch guard: domain crate '$crate' depends on '$dep' (UI/GPU stack)."
        echo "  Domain crates stay UI-free (ADR-0001); move the code to an app-side crate."
        fail=1
      fi
    done
    dep_role="$(role_of "$dep")"
    if [[ "$dep_role" != - && "$dep_role" != domain ]]; then
      echo "Arch guard: domain crate '$crate' depends on '$dep', whose role is '${dep_role:-none}'."
      echo "  A domain crate depends only on domain crates (#3531); move the code it needs into one."
      fail=1
    fi
  done <<<"$deps"
done

# Rule 8: `<from>\t<to>\t<normal|build|dev>` for every dependency between
# workspace crates; a build script runs IO too, so it counts here. A
# dev-dependency counts too for an edge into an io-block crate and for an
# adapter-to-adapter edge (no exemption was decided); an io-block crate's own
# dev-dependencies are exempt.
io_edges="$(jq -r '
  [.packages[].name] as $ws
  | .packages[]
  | .name as $from
  | .dependencies[]
  | select(.name as $n | $ws | index($n))
  | "\($from)\t\(.name)\t\(.kind // "normal")"
' <<<"$META" | tr -d '\r' | sort -u)"
while IFS=$'\t' read -r from to kind; do
  [[ -z "$from" ]] && continue
  from_role="$(role_of "$from")"
  to_role="$(role_of "$to")"
  if [[ "$to_role" == io-block && "$from_role" != adapter ]]; then
    echo "Arch guard: '$from' (role '${from_role:-none}') depends on the io-block crate '$to' ($kind dependency)."
    echo "  Only an adapter crate depends on an io-block crate (ADR-0006); reach the IO through its port."
    fail=1
  elif [[ "$from_role" == adapter && "$to_role" == adapter ]]; then
    echo "Arch guard: adapter crate '$from' depends on the adapter crate '$to' ($kind dependency)."
    echo "  An adapter depends on the contracts, never on another adapter (ADR-0006); move the shared mechanism into an io-block crate."
    fail=1
  elif [[ "$kind" == dev ]]; then
    continue
  elif [[ "$from_role" == io-block ]]; then
    echo "Arch guard: io-block crate '$from' depends on the workspace crate '$to'."
    echo "  An io-block crate holds low-level platform and runtime mechanisms adapters share and depends on no workspace crate (ADR-0006)."
    fail=1
  fi
done <<<"$io_edges"

# Rule 9: `<crate>\t<folder>` per package with a manifest (a hand-written
# metadata fixture without one has no sources, so rule 9 has nothing to read).
crate_dirs="$(jq -r '.packages[] | select(.manifest_path != null)
  | "\(.name)\t\(.manifest_path | sub("[/\\\\]Cargo\\.toml$"; ""))"' <<<"$META" \
  | tr -d '\r' | tr '\\' '/')"

# owner_of <absolute path>: the crate whose folder holds it (the deepest
# one), or nothing.
owner_of() {
  awk -F'\t' -v p="$1" '
    index(p, $2 "/") == 1 && length($2) > best { best = length($2); name = $1 }
    END { if (name != "") print name }' <<<"$crate_dirs"
}

# normal_path <path>: `.` and `..` folded away, without touching the disk.
normal_path() {
  local part out=() IFS=/
  for part in $1; do
    case "$part" in
      '' | .) ;;
      ..) [[ ${#out[@]} -gt 0 ]] && unset 'out[${#out[@]}-1]' ;;
      *) out+=("$part") ;;
    esac
  done
  printf '/%s' "${out[@]}"
}

# The include sites: `#[path]`, the `path = ..` of a `#[cfg_attr(..)]`, and
# every call of the three include macros, bare or path-qualified
# (`std::include!`), whatever its delimiter (`()`, `[]`, `{}`).
include_rule() {
  printf '%s\n' 'id: arch-guard-include' 'language: rust' 'severity: info' 'message: include' \
    'rule:' '  any:' \
    '    - pattern: "#[path = $P]"' \
    '    - all:' \
    '        - kind: macro_invocation' \
    '        - has:' \
    '            field: macro' \
    '            regex: "^(::)?([A-Za-z_][A-Za-z0-9_]*::)*include(_str|_bytes)?$"' \
    '    - all:' \
    '        - kind: attribute_item' \
    '        - regex: "^#\\[cfg_attr"' \
    '        - has:' \
    '            stopBy: end' \
    '            kind: string_literal' \
    '            pattern: $P' \
    '            follows:' \
    '              stopBy: neighbor' \
    '              pattern: "="' \
    '              follows:' \
    '                stopBy: neighbor' \
    '                kind: identifier' \
    '                regex: "^path$"'
}

# A cfg that holds only in test builds, as an ast-grep regex (YAML-escaped):
# `#[cfg(test)]`, or `#[cfg(all(.., test, ..))]` with no nested group.
TEST_CFG='^#\\[cfg\\((test|all\\(([^()]*,\\s*)?test(\\s*,[^()]*)?\\))\\)\\]$'

# The `#[path = ..]` attributes of a module that is test-gated (TEST_CFG on
# the same module): only these may name a test-named file of their crate
# from production code.
guarded_path_rule() {
  printf '%s\n' 'id: arch-guard-test-path' 'language: rust' 'severity: info' 'message: test path' \
    'rule:' '  all:' \
    '    - pattern: "#[path = $P]"' \
    '    - any:' \
    '        - follows:' \
    '            stopBy:' \
    '              not:' \
    '                kind: attribute_item' \
    '            kind: attribute_item' \
    "            regex: \"$TEST_CFG\"" \
    '        - precedes:' \
    '            stopBy:' \
    '              not:' \
    '                kind: attribute_item' \
    '            kind: attribute_item' \
    "            regex: \"$TEST_CFG\""
}

# Every `macro_rules!` definition, read as text below for includes built
# from fragments.
macro_rule() {
  printf '%s\n' 'id: arch-guard-macro' 'language: rust' 'severity: info' 'message: macro' \
    'rule:' '  kind: macro_definition'
}

# Every outermost token tree (a macro call's arguments, a `macro_rules!`
# body): the include rule cannot read inside, so it is judged as text below.
token_tree_rule() {
  printf '%s\n' 'id: arch-guard-tokens' 'language: rust' 'severity: info' 'message: tokens' \
    'rule:' '  kind: token_tree' '  not:' '    inside:' '      kind: token_tree' '      stopBy: end'
}

# The neutral folder test code may include from (ARCH_GUARD_SHARED for the
# controls' fixture tree).
SHARED="${ARCH_GUARD_SHARED:-$ROOT/tests/shared}"

# The `#[cfg(test)] mod <name>;` declarations, as `<file>\t<name>` per line:
# what makes a `src/` file named like a test file test code.
test_mod_rule() {
  printf '%s\n' 'id: arch-guard-test-mod' 'language: rust' 'severity: info' 'message: test mod' \
    'rule:' \
    '  kind: mod_item' \
    '  not:' \
    '    has:' \
    '      kind: declaration_list' \
    '  follows:' \
    '    stopBy:' \
    '      not:' \
    '        kind: attribute_item' \
    '    kind: attribute_item' \
    "    regex: \"$TEST_CFG\""
}

# is_test_file <file> <its crate's folder> [depth]: test code. A file under
# the crate's `tests/` is; a `src/` file named `tests.rs`, `*_tests.rs` or
# `tests_*.rs` is when the module that declares it does so test-gated (in
# `mod.rs`, `lib.rs` or `main.rs` beside it, or in the file named after its
# folder); and a file named by a `#[path]` module is when that module is
# test-gated or its own file is test code (followed up to 8 levels, then
# refused).
is_test_file() {
  local file="$1" crate_dir="$2" depth="${3:-0}" name stem dir target site_file site_line
  [[ "$file" == "$crate_dir/tests/"* ]] && return 0
  name="$(basename "$file")"
  if [[ "$name" == tests.rs || "$name" == *_tests.rs || "$name" == tests_*.rs ]]; then
    stem="${name%.rs}"
    dir="$(dirname "$file")"
    awk -F'\t' -v s="$stem" -v a="$dir/mod.rs" -v b="$dir/lib.rs" -v c="$dir/main.rs" -v d="$dir.rs" '
      $2 == s && ($1 == a || $1 == b || $1 == c || $1 == d) { found = 1 }
      END { exit found ? 0 : 1 }' <<<"$test_mods" && return 0
  fi
  (( depth < 8 )) || return 1
  while IFS=$'\t' read -r target site_file site_line; do
    [[ "$target" == "$file" ]] || continue
    grep -qxF "$site_file:$site_line" <<<"$guarded_paths" && return 0
    is_test_file "$site_file" "$crate_dir" $((depth + 1)) && return 0
  done <<<"$path_sites"
  return 1
}

# is_test_named <file>: named `tests.rs`, `*_tests.rs` or `tests_*.rs`.
is_test_named() {
  local name
  name="$(basename "$1")"
  [[ "$name" == tests.rs || "$name" == *_tests.rs || "$name" == tests_*.rs ]]
}

# include_refusal <file> <attr|code|data> <argument> <line>: why the include
# is refused, or nothing. `attr` is a `#[path]` (also in `cfg_attr`), `code`
# an `include!` (both Rust source compiled into the crate); `data` an
# `include_str!` / `include_bytes!`.
include_refusal() {
  local file="$1" kind="$2" literal="$3" line="$4" from to target from_role to_role from_dir
  # A shared file holds test contracts only and stands alone.
  if [[ "$file" == "$SHARED/"* && "$kind" != data ]]; then
    echo "source from a file in tests/shared/, which must stand alone"
    return 0
  fi
  # Only a plain or raw string literal names a file statically. Code named
  # any other way (`concat!`, `env!`) cannot be checked, so it is refused;
  # data read that way stays allowed.
  if ! [[ "$literal" =~ ^r?#*\"(.*)\"#*$ ]]; then
    [[ "$kind" != data ]] && echo "source named by '$literal', not a plain string"
    return 0
  fi
  local named="${BASH_REMATCH[1]}"
  if [[ "$named" == /* || "$named" == \\* || "$named" =~ ^[A-Za-z]: ]]; then
    echo "an absolute path, '$named'"
    return 0
  fi
  target="$(normal_path "$(dirname "$file")/$named")"
  from="$(owner_of "$file")"
  to="$(owner_of "$target")"
  if [[ "$from" == "$to" ]]; then
    # A test-named file compiled in a second time, under a `#[path]` module
    # of production code that is not test-gated, would bring test code into
    # production. A `#[path]` inside test code (see `is_test_file`: gated, not
    # just named like a test) is test code already.
    from_dir="$(awk -F'\t' -v c="$from" '$1 == c { print $2 }' <<<"$crate_dirs")"
    if [[ "$kind" == attr ]] && is_test_named "$target" \
      && ! grep -qxF "$file:$line" <<<"$guarded_paths" \
      && ! is_test_file "$file" "$from_dir"; then
      echo "the test-named file '${target#"$ROOT"/}' under a #[path] module without #[cfg(test)]"
    fi
    return 0
  fi
  from_role="$(role_of "$from")"
  if [[ -z "$to" ]]; then
    # A data file outside every crate (an asset, a fixture, a table) is
    # data, not a mechanism; Rust source from there is code.
    [[ "$kind" == data && "$target" != *.rs ]] && return 0
    from_dir="$(awk -F'\t' -v c="$from" '$1 == c { print $2 }' <<<"$crate_dirs")"
    if [[ "$(dirname "$target")" != "$SHARED" ]]; then
      echo "'${target#"$ROOT"/}', outside every crate and not in tests/shared/"
    elif ! is_test_file "$file" "$from_dir"; then
      echo "'${target#"$ROOT"/}' from tests/shared/ into production code"
    fi
    return 0
  fi
  to_role="$(role_of "$to")"
  if [[ "$from_role" == io-block \
    || ("$to_role" == io-block && "$from_role" != adapter) \
    || ("$from_role" == adapter && "$to_role" == adapter) ]]; then
    echo "'${target#"$ROOT"/}' from the $to_role crate '$to'"
  fi
}

if [[ -n "$crate_dirs" ]]; then
  command -v ast-grep >/dev/null || { echo "Arch guard: FAIL — rule 9 needs ast-grep."; exit 2; }
  dirs=()
  while IFS= read -r dir; do dirs+=("$dir"); done < <(cut -f2 <<<"$crate_dirs")
  # The shared folder is read too: a shared file may include nothing.
  [[ -d "$SHARED" ]] && dirs+=("$SHARED")
  includes="$(ast-grep scan --inline-rules "$(include_rule)" --json=stream "${dirs[@]}" \
    | jq -r '[.file,
        (if (.text | test("^(::)?([A-Za-z_][A-Za-z0-9_]*::)*include_(str|bytes)\\s*!")) then "data"
         elif (.text | startswith("#")) then "attr" else "code" end),
        # The argument: `$P` of an attribute; for a macro call, the text
        # between its delimiters, whichever they are.
        (.metaVariables.single.P.text
          // (.text | sub("^[^!]*!\\s*"; "") | .[1:-1] | gsub("^\\s+|\\s+$"; ""))),
        .range.start.line] | @tsv' | tr -d '\r' | tr '\\' '/')"
  test_mods="$(ast-grep scan --inline-rules "$(test_mod_rule)" --json=stream "${dirs[@]}" \
    | jq -r '[.file, (.text | capture("mod\\s+(?<n>[A-Za-z0-9_]+)").n)] | @tsv' \
    | tr -d '\r' | tr '\\' '/')"
  guarded_paths="$(ast-grep scan --inline-rules "$(guarded_path_rule)" --json=stream "${dirs[@]}" \
    | jq -r '"\(.file):\(.range.start.line)"' | tr -d '\r' | tr '\\' '/')"
  # `<target>\t<file>\t<line>` per `#[path]` naming a plain string: what
  # `is_test_file` follows.
  path_sites="$(while IFS=$'\t' read -r file kind literal line; do
    [[ "$kind" == attr && "$literal" =~ ^r?#*\"(.*)\"#*$ ]] || continue
    printf '%s\t%s\t%s\n' "$(normal_path "$(dirname "$file")/${BASH_REMATCH[1]}")" "$file" "$line"
  done <<<"$includes")"
  while IFS=$'\t' read -r file kind literal line; do
    [[ -z "$file" ]] && continue
    why="$(include_refusal "$file" "$kind" "$literal" "$line")"
    [[ -z "$why" ]] && continue
    from="$(owner_of "$file")"
    echo "Arch guard: '${from:-tests/shared}' (role '$(role_of "$from")') includes $why (${file#"$ROOT"/})."
    echo "  An include is a dependency in all but name (rule 8); share test contracts from tests/shared/ in test code, or reach the code through its port."
    fail=1
  done <<<"$includes"
  # Inside a token tree (any macro call's arguments, any `macro_rules!`
  # body) the include rule sees only tokens, so any code include there
  # (`include!`, qualified or not, whatever its argument) and any `path =`
  # attribute is refused; data (`include_str!`, `include_bytes!`) stays
  # allowed. A macro body may also not build one from fragments: a macro
  # invoked through a fragment (`$m!(..)`), or a fragment attribute right on
  # a `mod` (`#[$a] mod`). No exception list.
  token_sites="$(ast-grep scan --inline-rules "$(token_tree_rule)" --json=stream "${dirs[@]}" \
    | jq -r 'select((.text | test("(^|[^A-Za-z0-9_])include\\s*!"))
        or (.text | test("#\\s*!?\\s*\\[[^\\]]*\\bpath\\s*=")))
        | "\(.file):\(.range.start.line + 1)\tan include! or a #[path] in a macro'"'"'s tokens"' \
    | tr -d '\r' | tr '\\' '/')"
  fragment_sites="$(ast-grep scan --inline-rules "$(macro_rule)" --json=stream "${dirs[@]}" \
    | jq -r '(select(.text | test("\\$[A-Za-z_][A-Za-z0-9_]*\\s*!\\s*[(\\[{]"))
          | "\(.file):\(.range.start.line + 1)\ta macro invoked through a fragment in a macro_rules! body"),
        (select(.text | test("#\\s*\\[\\s*\\$[A-Za-z_][A-Za-z0-9_]*\\s*\\]\\s*(pub(\\([^)]*\\))?\\s*)?mod\\b"))
          | "\(.file):\(.range.start.line + 1)\ta fragment attribute on a mod in a macro_rules! body")' \
    | tr -d '\r' | tr '\\' '/')"
  while IFS=$'\t' read -r site what; do
    [[ -z "$site" ]] && continue
    from="$(owner_of "${site%:*}")"
    echo "Arch guard: '${from:-tests/shared}' has $what (${site#"$ROOT"/}); the guard cannot check it there."
    echo "  Write the include outside any macro, with a plain string path, or reach the code through its port."
    fail=1
  done <<<"$(printf '%s\n%s\n' "$token_sites" "$fragment_sites")"
fi

# Rule 5: the declared roles equal the table, crate for crate.
table_roles="$(table_lines "$ROLE_FILE" | awk '{ print $1 "\t" $2 }' | sort -u)"
meta_roles="$(awk -F'\t' '$2 != ""' <<<"$role_table" | sort -u)"
while IFS= read -r crate; do
  [[ -z "$crate" ]] && continue
  echo "Arch guard: scripts/arch-roles.txt lists '$crate' more than once; keep one line per crate."
  fail=1
done < <(cut -f1 <<<"$table_roles" | sort | uniq -d)
while IFS=$'\t' read -r crate role; do
  [[ -z "$crate" ]] && continue
  listed="$(awk -F'\t' -v c="$crate" '$1 == c { print $2 }' <<<"$table_roles" | tr '\n' ' ')"
  echo "Arch guard: crate '$crate' has role '$role' in its Cargo.toml, but scripts/arch-roles.txt says '${listed% }'."
  echo "  A role change is a reviewed line in scripts/arch-roles.txt; change both in the same PR."
  fail=1
done < <(comm -13 <(echo "$table_roles") <(echo "$meta_roles"))
while IFS=$'\t' read -r crate role; do
  [[ -z "$crate" ]] && continue
  # A crate whose Cargo.toml declares another role is reported above.
  if [[ -z "$(awk -F'\t' -v c="$crate" '$1 == c && $2 != ""' <<<"$role_table")" ]]; then
    echo "Arch guard: scripts/arch-roles.txt lists '$crate $role', which no workspace Cargo.toml declares."
    echo "  Delete the line, or declare the role in the crate's Cargo.toml."
    fail=1
  fi
done < <(comm -23 <(echo "$table_roles") <(echo "$meta_roles"))

# Rule 6: `<crate>\t<role>` for each crate-level entry of dylint.toml
# [signex_arch.roles]; a module path (one with `::`) is skipped.
dylint_roles() {
  [[ -f "$DYLINT" ]] || return 0
  tr -d '\r' < "$DYLINT" | awk '
    /^[[:space:]]*\[/ { s = $0; sub(/#.*/, "", s); gsub(/[[:space:]]/, "", s); sec = (s == "[signex_arch.roles]"); role = ""; next }
    !sec { next }
    { line = $0; sub(/#.*/, "", line) }
    line ~ /^[[:space:]]*[A-Za-z_][A-Za-z_-]*[[:space:]]*=/ {
      role = line; sub(/^[[:space:]]*/, "", role); sub(/[[:space:]]*=.*/, "", role); sub(/^[^=]*=/, "", line)
    }
    role != "" {
      while (match(line, /"[^"]*"/)) {
        v = substr(line, RSTART + 1, RLENGTH - 2)
        if (index(v, "::") == 0) print v "\t" role
        line = substr(line, RSTART + RLENGTH)
      }
      if (line ~ /\]/) role = ""
    }'
}
dylint_crates="$(dylint_roles | sort -u)"
# The roles compared: app, adapter and io-block always (the IO census reads
# the last two), and any role dylint lists a crate under.
compared="$( { printf 'app\nadapter\nio-block\n'; cut -f2 <<<"$dylint_crates"; } | grep -v '^$' | sort -u)"
want_dylint="$(awk -F'\t' 'FNR == NR { r[$1] = 1; next } ($2 in r) { n = $1; gsub(/-/, "_", n); print n "\t" $2 }' \
  <(echo "$compared") <(echo "$role_table") | sort -u)"
while IFS=$'\t' read -r crate role; do
  [[ -z "$crate" ]] && continue
  echo "Arch guard: dylint.toml [signex_arch.roles] does not list '$crate' under '$role', its Cargo.toml role."
  fail=1
done < <(comm -13 <(echo "$dylint_crates") <(echo "$want_dylint"))
while IFS=$'\t' read -r crate role; do
  [[ -z "$crate" ]] && continue
  echo "Arch guard: dylint.toml [signex_arch.roles] lists '$crate' under '$role', but no workspace crate of that name has that role."
  fail=1
done < <(comm -23 <(echo "$dylint_crates") <(echo "$want_dylint"))

# Rule 7: `<crate>\t<role>` at <ref>, from its table or, before the table
# existed, derived as the header says.
base_roles() {
  local table guard
  if table="$(git -C "$GIT_ROOT" show "$growth_ref:scripts/arch-roles.txt" 2>/dev/null)"; then
    strip_table <<<"$table" | awk '{ print $1 "\t" $2 }'
    return 0
  fi
  guard="$(git -C "$GIT_ROOT" show "$growth_ref:scripts/check_arch_guard.sh" 2>/dev/null)" || return 1
  grep -q '^DOMAIN=(' <<<"$guard" || return 1
  awk -F'\t' 'FNR == NR { if ($1 != "") d[$1] = 1; next }
    $2 != "" { seen[$1] = 1; print $1 "\t" (($1 in d) ? "domain" : ($2 == "app" ? "app" : "mixed")) }
    END { for (c in d) if (!(c in seen)) print c "\tdomain" }' \
    <(awk '/^DOMAIN=\(/ { on = 1; next } on && /^\)/ { exit } on' <<<"$guard" | tr -s '[:space:]' '\n') \
    <(printf '%s\n' "$role_table")
}
growth_note=""
if [[ -n "$growth_ref" ]]; then
  first_run=0 base=""
  git -C "$GIT_ROOT" cat-file -e "$growth_ref:scripts/arch-roles.txt" 2>/dev/null || first_run=1
  if ! git -C "$GIT_ROOT" rev-parse -q --verify "$growth_ref^{commit}" >/dev/null; then
    echo "Arch guard: --no-growth: $growth_ref is no commit here."
    fail=1
  elif ! base="$(base_roles)"; then
    echo "Arch guard: --no-growth: $growth_ref has neither scripts/arch-roles.txt nor a DOMAIN list."
    fail=1
  else
    if [[ $first_run -eq 1 ]]; then
      echo "Arch guard: $growth_ref has no scripts/arch-roles.txt; its roles are its DOMAIN list (domain), the app crates (app) and mixed for the rest, and new crates are not told apart."
    fi
    growth_note="; roles only tighten against $growth_ref"
    while IFS=$'\t' read -r crate role; do
      [[ -z "$crate" ]] && continue
      was="$(awk -F'\t' -v c="$crate" '$1 == c { print $2; exit }' <<<"$base")"
      if [[ -z "$was" ]]; then
        if [[ "$role" == mixed ]]; then
          echo "Arch guard: new crate '$crate' starts as mixed; the mixed crates only shrink (#3531)."
          echo "  Give it its role: domain, adapter, io-block or app."
          fail=1
        fi
      elif [[ "$was" != mixed && "$role" == mixed ]]; then
        echo "Arch guard: crate '$crate' moves from '$was' to mixed against $growth_ref; the mixed crates only shrink (#3531)."
        fail=1
      elif [[ "$was" == domain && "$role" != domain ]]; then
        echo "Arch guard: crate '$crate' leaves domain for '$role' against $growth_ref; that drops its UI-free and domain-edge rules (#3531)."
        fail=1
      fi
    done <<<"$meta_roles"
    # Blind spot: a domain crate that is gone at head (renamed, or merged into
    # another crate) cannot be followed, so it is a loud note for review.
    while IFS= read -r crate; do
      [[ -z "$crate" ]] && continue
      echo "Arch guard: NOTE — domain crate '$crate' is gone since $growth_ref; a rename or merge must keep its role — review it."
    done < <(comm -23 <(awk -F'\t' '$2 == "domain" { print $1 }' <<<"$base" | sort -u) \
      <(cut -f1 <<<"$meta_roles" | sort -u))
  fi
fi

if [[ $fail -eq 0 ]]; then
  echo "Arch guard: OK — $(echo "$actual" | grep -c .) workspace edges match the table; every crate has a role, as in scripts/arch-roles.txt and dylint.toml; domain crates are UI-free and depend only on domain crates; no adapter depends on an adapter, and only adapters depend on an io-block crate, which depends on no workspace crate; no source is included across those lines$growth_note."
fi
exit $fail
