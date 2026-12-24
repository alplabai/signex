#!/usr/bin/env bash
# SPDX-License-Identifier: FSL-1.1-ALv2
#
# Prints which platform tests ci.yml runs besides Linux (#4236), as
# GITHUB_OUTPUT lines: `windows_tests`, `macos_tests` (true or false) and
# `not_tested` (the platforms left out, for the PR to show). The reasons go to
# stderr. The rules: docs/branching-and-merge-policy.md, "Platform tests".
#
#   CI_EVENT   the GitHub event name. Unset or empty means pull_request.
#   CI_LABELS  the PR's labels, one per line; `unknown` when the lookup failed.
#   CI_BASE    the PR's base commit. A changed file is also read there, so a
#              deleted file and a removed `cfg` count.
#   stdin      the PR's changed file paths, one per line. None means they could
#              not be determined, which runs the Windows tests.
#
#   git diff --no-renames --name-only origin/trunk...HEAD |
#     CI_BASE=origin/trunk bash scripts/ci_platform_tests.sh

set -euo pipefail

# Windows: the IO crates, the dependencies, the toolchain and the CI itself.
WINDOWS_PATHS='^(crates/signex-io[^/]*/|Cargo\.lock$|rust-toolchain\.toml$|\.github/workflows/ci\.yml$)'
# Windows and macOS: saving, recovery and manufacturing output. The first line
# is the code that writes the files, the second its callers in the app.
DATA_PATHS='^crates/(signex-(output|gerber|batch|io-native|io-platform-fs|io-fs)/|signex-types/src/atomic_io|signex-library/src/(writer/|adapter)'
DATA_PATHS+='|signex-app/src/(persist/|autosave/|library/writes/|app/(fab_outputs/|output_job/|handlers/menu/export/|restore_job))'
DATA_PATHS+='|[^/]+/src/.*(save|recover))'
# A platform's own file: its `cfg` can stand on the `mod` line of another file.
PLATFORM_FILE='/([^/]*_)?(windows|unix|macos)(_[^/]*)?\.rs$'
PLATFORM_CODE='cfg.*[^a-z_](windows|unix)[^a-z_]|target_os|std::os::(windows|unix)|windows_sys'

windows=false
macos=false
say() { echo "$1" >&2; }

has_platform_code() {
  # `grep -c` reads to the end, so `git show` never meets a closed pipe.
  { git show "HEAD:$1" 2>/dev/null || true
    [ -z "${CI_BASE:-}" ] || git show "$CI_BASE:$1" 2>/dev/null || true
  } | grep -cE "$PLATFORM_CODE" >/dev/null
}

decide_for_pr() {
  local path seen=0
  if [ "${CI_LABELS:-}" = unknown ]; then
    windows=true
    say "Windows tests: the labels could not be read"
  fi
  if printf '%s\n' "${CI_LABELS:-}" | grep -xF 'ci:windows' >/dev/null; then
    windows=true
    say "Windows tests: label ci:windows"
  fi
  if printf '%s\n' "${CI_LABELS:-}" | grep -xF 'ci:macos' >/dev/null; then
    macos=true
    say "macOS tests: label ci:macos"
  fi
  while IFS= read -r path; do
    [ -n "$path" ] || continue
    seen=1
    if [[ "$path" =~ $DATA_PATHS ]]; then
      windows=true
      macos=true
      say "Windows and macOS tests: $path (saving, recovery or output)"
    elif [[ "$path" =~ $WINDOWS_PATHS ]] || [[ "$path" =~ $PLATFORM_FILE ]]; then
      windows=true
      say "Windows tests: $path"
    elif [ "$windows" = false ] && [[ "$path" =~ (\.rs|/Cargo\.toml)$ ]] && has_platform_code "$path"; then
      windows=true
      say "Windows tests: $path has platform-dependent code"
    fi
  done
  if [ "$seen" -eq 0 ]; then
    windows=true
    say "Windows tests: the changed files could not be determined"
  fi
}

case "${CI_EVENT:-pull_request}" in
  pull_request) decide_for_pr ;;
  # macOS has 5 runners org-wide, so a push does not take one for its tests.
  push) windows=true ;;
  merge_group) ;;
  # The weekly full test and manual runs.
  *) windows=true; macos=true ;;
esac

not_tested=""
[ "$windows" = true ] || not_tested="Windows"
[ "$macos" = true ] || not_tested="${not_tested:+$not_tested, }macOS"
echo "windows_tests=$windows"
echo "macos_tests=$macos"
echo "not_tested=$not_tested"
