#!/usr/bin/env bash
# SPDX-License-Identifier: FSL-1.1-ALv2
#
# Controls for scripts/ci_platform_tests.sh. A wrong `false` leaves a platform
# untested on a PR that needed it, so each rule is pinned here.

set -euo pipefail

SCRIPT="$(cd "$(dirname "$0")" && pwd)/ci_platform_tests.sh"
failures=0

# A throwaway repo: `plain.rs` never has platform code, `cfg.rs` has it at
# HEAD, `was_cfg.rs` only had it at the base, `gone.rs` was deleted with it.
repo=$(mktemp -d)
trap 'rm -rf "$repo"' EXIT
cd "$repo"
git init -q
mkdir -p crates/a/src
echo 'fn windows_grid() {}' > crates/a/src/plain.rs
echo 'fn f() {}' > crates/a/src/cfg.rs
echo '#[cfg(all(test, unix))]' > crates/a/src/was_cfg.rs
echo '#[cfg(target_os = "macos")]' > crates/a/src/gone.rs
git add .
git -c user.name=t -c user.email=t@t commit -qm base
echo '#[cfg(windows)]' > crates/a/src/cfg.rs
echo 'fn g() {}' > crates/a/src/was_cfg.rs
echo 'use std::os::windows::io::AsRawHandle;' > crates/a/src/os_api.rs
echo '#[cfg(unix)]' > 'crates/a/src/with space.rs'
git rm -q crates/a/src/gone.rs
git add .
git -c user.name=t -c user.email=t@t commit -qm change

# expect <windows> <macos> <not_tested> <label> <event> <labels> <paths>
expect() {
  local want got
  want=$(printf 'windows_tests=%s\nmacos_tests=%s\nnot_tested=%s' "$1" "$2" "$3")
  got=$(printf '%s' "$7" | CI_EVENT="$5" CI_LABELS="$6" CI_BASE=HEAD~1 bash "$SCRIPT" 2>/dev/null)
  if [ "$got" != "$want" ]; then
    printf 'FAIL: %s: want\n%s\ngot\n%s\n' "$4" "$want" "$got"
    failures=$((failures + 1))
  fi
}
windows() { expect true false macOS "$1" pull_request "" "$2"; }
both() { expect true true "" "$1" pull_request "" "$2"; }
neither() { expect false false "Windows, macOS" "$1" pull_request "" "$2"; }

plain=$'crates/a/src/plain.rs\n'
neither "plain code" "$plain"
windows "cfg(windows) in a changed file" "$plain"$'crates/a/src/cfg.rs\n'
windows "a removed cfg" $'crates/a/src/was_cfg.rs\n'
windows "a deleted file with target_os" $'crates/a/src/gone.rs\n'
windows "a platform's own file" $'crates/a/src/confine/windows.rs\n'
windows "a platform API without a cfg" $'crates/a/src/os_api.rs\n'
windows "a path with a space" $'crates/a/src/with space.rs\n'
windows "an IO crate" $'crates/signex-io-other/src/lib.rs\n'
windows "lockfile" $'Cargo.lock\n'
windows "toolchain" $'rust-toolchain.toml\n'
windows "ci.yml" $'.github/workflows/ci.yml\n'
windows "unknown changed files" ''
both "saving" $'crates/signex-app/src/persist/document_save.rs\n'
both "a save handler elsewhere" $'crates/signex-app/src/app/handlers/dock/save_all.rs\n'
both "recovery" $'crates/signex-app/src/autosave/recovery.rs\n'
both "manufacturing output" $'crates/signex-gerber/src/lib.rs\n'
for path in signex-types/src/atomic_io.rs signex-io-native/src/document_store.rs \
  signex-io-platform-fs/src/lib.rs signex-app/src/library/writes/lock.rs \
  signex-app/src/app/output_job/write.rs signex-app/src/app/restore_job.rs \
  signex-app/src/app/handlers/menu/export/write.rs signex-io-fs/src/ops.rs \
  signex-library/src/writer/update.rs signex-library/src/adapters/local_git/project.rs; do
  both "writes files: $path" "crates/$path"$'\n'
done
both "a data path after a Windows one" $'Cargo.lock\ncrates/signex-output/src/lib.rs\n'

expect true false macOS "ci:windows label" pull_request $'area: app\nci:windows' "$plain"
expect false true Windows "ci:macos label" pull_request ci:macos "$plain"
expect true false macOS "labels unknown" pull_request unknown "$plain"
expect true false macOS "push" push "" ''
expect true true "" "weekly full test" schedule "" ''
expect true true "" "manual run" workflow_dispatch "" ''
expect false false "Windows, macOS" "merge queue" merge_group "" ''

if [ "$failures" -ne 0 ]; then
  exit 1
fi
echo "ci_platform_tests.sh: all controls pass"
