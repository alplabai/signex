# shellcheck shell=bash
#
# `git grep` wrappers for the blocking License Guard rules (#4072).
# Source this file; do not run it.
#
# `git grep` exits 0 on a match, 1 on no match and above 1 on an error
# (a pattern the regex engine rejects, a bad pathspec). A rule written as
# `if git grep ...` reads an error as "no match" and passes, so every
# blocking rule goes through one of these instead.

# found ARGS...: `git grep ARGS...`, matches on stdout. Returns 0 on a
# match, 1 on no match. On an error it prints an ::error:: line and exits
# the calling shell with status 1. Use as `if found ...; then`.
found() {
  local rc=0
  git grep "$@" || rc=$?
  if [ "$rc" -gt 1 ]; then
    echo "::error::git grep failed (exit $rc): git grep $*" >&2
    exit 1
  fi
  return "$rc"
}

# matches ARGS...: `git grep ARGS...` for capture, `M=$(matches ...) || exit 1`.
# Prints the matching lines (nothing on no match) and returns 0 either way.
# On an error it prints an ::error:: line and returns 1, so the caller's
# `|| exit 1` fails the step.
matches() {
  local rc=0
  git grep "$@" || rc=$?
  if [ "$rc" -gt 1 ]; then
    echo "::error::git grep failed (exit $rc): git grep $*" >&2
    return 1
  fi
  return 0
}
