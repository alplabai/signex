#!/usr/bin/env bash
#
# Discarded-Task ratchet gate (GH #99 part 1) — `let _ = self.handle_x(...)`
# silently throws away an `iced::Task<Message>`. `Task` is `#[must_use]`
# (iced_runtime-0.14.0/src/task.rs), but binding the result to `_` counts as
# "used" under rustc's `unused_must_use` lint (it only fires on a bare
# expression-statement), so the compiler never catches THIS shape.
#
# It does catch the neighbouring one. `self.handle_x(...)?;` — a bare
# expression-statement — has always made rustc emit `unused Task that must
# be used`, and since GH #548 that is DENIED for signex-app
# (crates/signex-app/Cargo.toml, `[lints.rust]`), so it fails the build
# rather than adding one more line to a ~324-warning wall. Do not widen this
# grep to cover `expr?;`: that shape belongs to the type checker, and a bash
# approximation of it would be strictly worse.
#
# COUNTER-GUIDANCE, and the reason this paragraph exists: rustc's own help
# text for that error reads `use `let _ = ...` to ignore the resulting
# value`. Following it converts a defect the COMPILER sees into one only
# this grep can see — and this grep documents its blind spots below. Never
# silence `unused_must_use` with `let _ =`; handle the Task or return it.
#
# A dropped `Task` is a silent no-op today only because every
# offending callee happens to return `Task::none()` on every path; the
# moment one of them starts doing real async work (e.g. `.snxlib` mounting
# going async), the dropped work vanishes with no warning anywhere.
#
# LIMITS — read before trusting a clean run. This is a grep, not a type
# checker, so it can only catch the textual shape it's told to look for:
#
#   - It matches `let _ = <receiver>.handle_<name>(...)` (or `::`), on one
#     line OR rustfmt's line-wrapped `let _ =` / `    <receiver>.handle_
#     <name>(...)` two-line form (see `find_discards` below) — the exact
#     shapes of every one of the 15 sites fixed in #99 part 1. The receiver
#     used to be anchored to `self`, which let `let _ = app.handle_x()`,
#     `Self::handle_x()` and `state.handle_x()` through; #571 widened it to
#     any single identifier receiver. It does NOT catch:
#       * a discard through a differently-named method, e.g.
#         `let _ = self.some_other_call();` (not prefixed `handle_`).
#         This one is LIVE in production today:
#         crates/signex-app/src/app/handlers/canvas/clicked.rs — `let _ =
#         self.place_selected_component(wx, wy);`. Benign only because that
#         method returns `bool` (crates/signex-app/src/app/actions.rs);
#         change it to `Task<Message>` and the #99 bug class returns
#         invisibly. That is `clippy::let_underscore_must_use`'s job, and
#         it is already at deny in signex-app (crates/signex-app/Cargo.toml),
#         so a typed discard there fails the build. It stays a blind spot of
#         THIS grep only because the shape is indistinguishable from a
#         legitimate discard without the type.
#       * a receiver that is itself an expression, e.g.
#         `let _ = self.foo().handle_x();` or `let _ = v[0].handle_x();`
#       * any must-use-defeating idiom other than `drop(...)` (see the
#         drop() paragraph below), e.g. `std::mem::forget(...)`
#       * a genuinely unused `let task = self.handle_x(...);` binding
#         (rustc's own `unused_variables` lint already flags that one,
#         just not the `let _ =` form this gate exists for)
#       * a wrap deeper than one continuation line (e.g. `let _ =` /
#         `self` / `    .handle_x(...)` split across three lines)
#   - A `handle_*` method that legitimately returns something other than
#     a `Task` (e.g. `bool`) and is discarded on purpose is not a false
#     positive this gate should ever have to special-case away — prefer
#     renaming the discard target off `handle_*`, or fixing the discard,
#     over growing the allowlist. The allowlist exists as an escape hatch
#     for a case that turns out to need it, not a place to grandfather new
#     `let _ = self.handle_` sites; the list should stay empty.
#
# `drop(<task>)` (GH #627) — `drop(expr)` is not `let _ = expr`, so neither
# rustc's `unused_must_use` nor the grep above sees it. `drop` has
# legitimate uses (lock guards, adapters), so the gate does not ban it; it
# flags only a `drop(...)` whose argument is provably Task-shaped:
#   * `drop(<recv>.handle_x(...))` / `drop(Self::handle_x(...))`, or
#   * `drop(name)` where `name` was bound earlier IN THE SAME FN by a
#     single-line `let [mut] name: <type containing Task> = ...` or
#     `let [mut] name = <recv>.handle_x(...)`.
# `drop` may be spelled `mem::drop` / `std::mem::drop` / `core::mem::drop`, and
# a rustfmt-wrapped `drop(` at end of line takes its argument from the next
# non-blank line (the flagged line is the `drop(` one). An annotation counts
# only when the type names `Task<...>` or is exactly `[path::]Task`, so
# `TaskId` is not a Task.
# Bindings are tracked per `fn`: a `fn` line resets them (GH #732), so a
# same-named binding in another function never trips the gate.
# Blind spots: a binding the awk cannot see (multi-line `let`, a `Task`
# returned from a non-`handle_` method with no annotation, a function
# parameter), and name shadowing inside one fn (a later non-Task `name`
# re-binds and clears the flag, but a shadow in an inner block can still
# confuse it).
# Unlike the `let _ =` check this one also scans inline test modules,
# because the site that prompted it was in one; dedicated test files stay
# excluded by `list_files`. To consume a Task in a test, assert on it
# (`task.units()`), don't drop it. Same `path:line` allowlist applies.
#
# `translator::run` (#2988) — the GUI translator answers `(outcome, task)`;
# taking the outcome alone drops the task its handler left (a sheet read, a
# deferred answer). The gate flags, in production lines, a tuple binding
# that discards the second half (`let (x, _) = translator::run(...)`, `_x`
# too), also in rustfmt's wrapped form (`let (x, _) =` with
# `translator::run(` on the next line, #3045), and a `.0` taken from a call
# on one line (`translator::run(...).0`). Blind spots: a `.0` on a later
# line of a wrapped call, and a `task` bound and then dropped (`let _ =
# task;` is the first check's business only when the call is a `handle_*`).
#
# Test exemption (for the `let _ =` check only): production line count is what matters here, same
# convention as scripts/check_file_size.sh — everything up to a trailing
# INLINE `#[cfg(test)] mod tests { … }` block (running to EOF) is skipped,
# via the identical `prod_cutoff` truncation `check_file_size.sh` uses (its
# `prod_lines`, adapted to return a line number instead of a count — see
# that script for the full rationale on why only a *trailing* inline
# module counts). Dedicated test files (`tests/` dirs, `tests.rs`,
# `*_tests.rs`) are excluded from `list_files` entirely, matching
# check_file_size.sh's scope.
#
# That exclusion is by FILENAME, not by `#[cfg(test)]` (#571). A `tests.rs`
# or `*_tests.rs` sitting inside `src/` is skipped wherever it lives — ten
# discards currently sit in
# crates/signex-app/src/app/handlers/menu/export/tests.rs and
# crates/signex-app/src/app/view/dialogs/annotate_preview/tests.rs. They are
# test code, so this is not a defect; it is a naming convention doing a
# `cfg` attribute's job, and a production file that happens to be named
# `tests.rs` would be invisible to this gate.
#
# Usage:
#   scripts/check_discarded_tasks.sh   # check (CI); exit 1 on a violation
#
set -euo pipefail

ROOT="${DISCARDED_TASKS_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
ALLOWLIST="$ROOT/scripts/discarded-tasks-allowlist.txt"

cd "$ROOT"

list_files() {
  find crates -type f -name '*.rs' -path '*/src/*' \
    -not -path '*/target/*' \
    -not -path '*/tests/*' \
    -not -name 'tests.rs' \
    -not -name '*_tests.rs' \
    | sort
}

# Last production line number in `$1` — everything from a trailing inline
# `#[cfg(test)] mod name { ... }` to EOF is test code and doesn't count.
# Lifted from check_file_size.sh's `prod_lines`; see that script for the
# full rationale (external `mod tests;` declarations and mid-file
# `#[cfg(test)] fn helper()` do NOT truncate — only the LAST attribute
# immediately followed by a `mod <name> {` opener does).
prod_cutoff() {
  local f="$1" n
  n=$(awk '
    /^#\[cfg\(test\)\][[:space:]]*$/ { pending = NR; next }
    pending {
      if ($0 ~ /^[[:space:]]*(pub(\([^)]*\))?[[:space:]]+)?mod[[:space:]]+[A-Za-z_][A-Za-z0-9_]*[[:space:]]*\{[[:space:]]*$/) {
        last = pending
      }
      pending = 0
    }
    END { if (last) print last }
  ' "$f")
  if [[ -n "$n" ]]; then
    echo $((n - 1))
  else
    wc -l < "$f" | tr -d ' '
  fi
}

# Emits one line number per discard found in the production-only prefix of
# `$1` (lines 1..cutoff) — both `let _ = <recv>.handle_...(...)` on a single
# line, and rustfmt's wrapped `let _ =` / `<recv>.handle_...(...)` two-line
# form, reporting the line the `self.handle_` call itself sits on.
find_discards() {
  local f="$1" cutoff="$2"
  awk -v cutoff="$cutoff" '
    NR > cutoff { exit }
    {
      trimmed = $0
      gsub(/^[ \t]+/, "", trimmed)
      gsub(/[ \t]+$/, "", trimmed)
      if (trimmed ~ /^let _ = ([A-Za-z_][A-Za-z0-9_]*)(\.|::)handle_/) {
        print NR
      } else if (prev_bare && trimmed ~ /^([A-Za-z_][A-Za-z0-9_]*)(\.|::)handle_/) {
        print NR
      }
      prev_bare = (trimmed == "let _ =")
    }
  ' "$f"
}

# Emits one line number per `translator::run` whose task is discarded, in
# the production-only prefix of `$1` — see the translator paragraph above.
# The wrapped form reports the line the `translator::run` call sits on.
find_translator_discards() {
  local f="$1" cutoff="$2"
  awk -v cutoff="$cutoff" '
    NR > cutoff { exit }
    {
      trimmed = $0
      gsub(/^[ \t]+/, "", trimmed)
      gsub(/[ \t]+$/, "", trimmed)
      if ($0 ~ /\([ \t]*[A-Za-z_][A-Za-z0-9_]*[ \t]*,[ \t]*_[A-Za-z0-9_]*[ \t]*\)[ \t]*=[ \t]*translator::run/) {
        print NR
      } else if (prev_tuple && trimmed ~ /^translator::run/) {
        print NR
      } else if ($0 ~ /translator::run\(.*\)\.0([^0-9]|$)/) {
        print NR
      }
      prev_tuple = (trimmed ~ /^let[ \t]+\([ \t]*[A-Za-z_][A-Za-z0-9_]*[ \t]*,[ \t]*_[A-Za-z0-9_]*[ \t]*\)[ \t]*=$/)
    }
  ' "$f"
}

# Emits one line number per `drop(<task>)` in ALL of `$1` (tests included;
# see the header) — see the drop() paragraph for what counts as Task-shaped.
find_task_drops() {
  local f="$1"
  awk '
    function is_task_arg(arg) {
      gsub(/[ \t]/, "", arg)
      sub(/,$/, "", arg)
      return (arg ~ /^([A-Za-z_][A-Za-z0-9_]*)(\.|::)handle_/ || (arg in tasks))
    }
    {
      line = $0
      if (pending_line) {
        # rustfmt-wrapped `drop(` / `    <arg>,` / `);` — the argument is
        # the next non-blank line.
        if (line ~ /^[ \t]*$/) next
        if (is_task_arg(line)) print pending_line
        pending_line = 0
      }
      # A new `fn` is a new scope: bindings from the previous fn do not carry
      # over (GH #732). A nested fn also clears the outer bindings — a
      # missed catch, never a false positive.
      if (line ~ /^[ \t]*(pub(\([^)]*\))?[ \t]+)?(const[ \t]+)?(async[ \t]+)?(unsafe[ \t]+)?fn[ \t]+[A-Za-z_]/) delete tasks
      if (match(line, /^[ \t]*let (mut )?[A-Za-z_][A-Za-z0-9_]*/)) {
        decl = substr(line, RSTART, RLENGTH)
        sub(/^[ \t]*let (mut )?/, "", decl)
        if (line ~ /:[^=]*(^|[^A-Za-z0-9_])Task</ || line ~ /:[ \t]*([A-Za-z_]+::)*Task[ \t]*=/ || line ~ /= *([A-Za-z_][A-Za-z0-9_]*)(\.|::)handle_/) {
          tasks[decl] = 1
        } else {
          delete tasks[decl]
        }
      }
      # `drop(`, `mem::drop(`, `std::mem::drop(`, `core::mem::drop(`.
      if (match(line, /(^|[^A-Za-z0-9_.:])((std::|core::)?mem::)?drop\([^)]*/)) {
        arg = substr(line, RSTART, RLENGTH)
        sub(/^.*drop\(/, "", arg)
        gsub(/[ \t]/, "", arg)
        if (arg == "") pending_line = NR
        else if (is_task_arg(arg)) print NR
      }
    }
  ' "$f"
}

# `path:line` exact-match allowlist, one entry per line, blank lines and
# `#`-comments ignored. Looked up line-by-line (not an associative array)
# so this runs on the bash 3.2 that ships with macOS as well as bash 5 on
# CI, matching check_file_size.sh's convention.
is_allowlisted() {
  local entry="$1"
  [[ -f "$ALLOWLIST" ]] || return 1
  while IFS= read -r row; do
    [[ -z "$row" || "$row" == \#* ]] && continue
    [[ "$row" == "$entry" ]] && return 0
  done < "$ALLOWLIST"
  return 1
}

fail=0
while IFS= read -r f; do
  cutoff=$(prod_cutoff "$f")
  while IFS= read -r lineno; do
    [[ -z "${lineno:-}" ]] && continue
    entry="$f:$lineno"
    if is_allowlisted "$entry"; then
      continue
    fi
    echo "FAIL  $entry — discards a Task via \`let _ = <recv>.handle_...\`."
    echo "      Return the Task to the caller instead (see GH #99 part 1)."
    echo "      If the callee genuinely doesn't return a Task, add"
    echo "      \"$entry\" to ${ALLOWLIST#"$ROOT"/} with a comment saying why."
    fail=1
  done < <(find_discards "$f" "$cutoff")
  while IFS= read -r lineno; do
    [[ -z "${lineno:-}" ]] && continue
    entry="$f:$lineno"
    if is_allowlisted "$entry"; then
      continue
    fi
    echo "FAIL  $entry — drops a Task via \`drop(<task>)\`."
    echo "      Return the Task, or in a test assert on it (\`task.units()\`) (see GH #627)."
    echo "      If the argument genuinely isn't a Task, add"
    echo "      \"$entry\" to ${ALLOWLIST#"$ROOT"/} with a comment saying why."
    fail=1
  done < <(find_task_drops "$f")
  while IFS= read -r lineno; do
    [[ -z "${lineno:-}" ]] && continue
    entry="$f:$lineno"
    if is_allowlisted "$entry"; then
      continue
    fi
    echo "FAIL  $entry — drops the Task \`translator::run\` answers with."
    echo "      Return it with the outcome (see GH #2988)."
    fail=1
  done < <(find_translator_discards "$f" "$cutoff")
done < <(list_files)

if (( fail )); then
  echo ""
  echo "Discarded-Task gate failed. See scripts/check_discarded_tasks.sh header."
  exit 1
fi
echo "Discarded-Task gate: OK — no \`let _ = <recv>.handle_...\` or \`drop(<task>)\` discards found."
