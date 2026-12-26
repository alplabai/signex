#!/usr/bin/env bash
# SPDX-License-Identifier: FSL-1.1-ALv2
#
# Controls for scripts/ci_no_runner.sh. A real failure taken for a missing
# runner would be retried and not reported, so each rule is pinned here.

set -euo pipefail

SCRIPT="$(cd "$(dirname "$0")" && pwd)/ci_no_runner.sh"
failures=0

# A `gh` that answers from files and logs what it was asked to re-run.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/bin"
cat > "$work/bin/gh" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
url="" filter="."
while [ $# -gt 0 ]; do
  case "$1" in
    --jq) filter=$2; shift ;;
    -X) shift ;;
    repos/*) url=$1 ;;
  esac
  shift
done
case "$url" in
  */rerun-failed-jobs) echo "$url" >> "$STUB_DIR/reruns"; exit 0 ;;
  */annotations) file="$STUB_DIR/annotations-$(basename "$(dirname "$url")")" ;;
  *event=push*) file="$STUB_DIR/push" ;;
  *event=schedule*) file="$STUB_DIR/schedule" ;;
  */jobs*) file="$STUB_DIR/jobs" ;;
esac
[ -f "$file" ] || { echo "gh: HTTP 404" >&2; exit 1; }
jq -r "$filter" "$file"
STUB
chmod +x "$work/bin/gh"
export PATH="$work/bin:$PATH" STUB_DIR="$work" GH_REPO=o/r

check() { # <what> <want> <got>
  if [ "$2" != "$3" ]; then
    printf 'FAIL: %s: want\n%s\ngot\n%s\n' "$1" "$2" "$3"
    failures=$((failures + 1))
  fi
}

# job <id> <name> <conclusion> <runner name> <steps>
job() {
  jq -nc --argjson id "$1" --arg name "$2" --arg conclusion "$3" --arg runner "$4" --argjson steps "$5" \
    '{id: $id, name: $name, conclusion: (if $conclusion == "" then null else $conclusion end), runner_name: $runner, steps: $steps}'
}
jobs() { printf '%s\n' "$@" | jq -s '{jobs: .}' > "$work/jobs"; }
run() { # <event> <status> <conclusion> <attempt>
  jq -n --arg s "$2" --arg c "$3" --argjson a "$4" \
    '{workflow_runs: [{id: 7, status: $s, conclusion: (if $c == "" then null else $c end), run_attempt: $a}]}' > "$work/$1"
}
none() { echo '{"workflow_runs": []}' > "$work/$1"; }
reruns() { # <what> <want count>
  rm -f "$work/reruns"
  bash "$SCRIPT" retry >/dev/null || true
  check "$1" "$2" "$(cat "$work/reruns" 2>/dev/null | wc -l | tr -d ' ')"
}

echo '[{"message": "The job was not acquired by Runner of type hosted even after multiple attempts"}, {"message": "Due to capacity constraints, jobs targeting macOS arm64 runners may experience longer queue times."}]' > "$work/annotations-1"
echo '[{"message": "The run was canceled by @someone."}]' > "$work/annotations-2"
echo '[{"message": "Process completed with exit code 101."}]' > "$work/annotations-3"

ok=$(job 9 'check · ubuntu-latest' success r1 '[{}]')
skipped=$(job 10 'test build · macos' skipped '' '[]')
unfinished=$(job 11 'report a red run' '' '' '[]')
required=$(job 12 'ci · required' failure r2 '[{}]')
no_runner=$(job 1 'check · macos-latest' cancelled '' '[]')
by_hand=$(job 2 'check · macos-latest' cancelled '' '[]')
broken=$(job 3 'check · macos-latest' failure mac1 '[{}]')
timed_out=$(job 1 'check · macos-latest' cancelled mac1 '[{}]')
unreadable=$(job 4 'check · macos-latest' cancelled '' '[]')

# kind <what> <want> <job>...
kind() {
  local what=$1 want=$2
  shift 2
  jobs "$@"
  check "$what" "$want" "$(bash "$SCRIPT" jobs 7)"
}
T=$'\t'
kind "no runner" "no-runner${T}check · macos-latest${T}cancelled" "$ok" "$skipped" "$unfinished" "$required" "$no_runner"
kind "a real macOS failure" "failed${T}check · macos-latest${T}failure" "$ok" "$required" "$broken"
kind "cancelled by hand in the queue" "failed${T}check · macos-latest${T}cancelled" "$by_hand"
kind "cancelled while it ran" "failed${T}check · macos-latest${T}cancelled" "$timed_out"
kind "annotations unreadable" "failed${T}check · macos-latest${T}cancelled" "$unreadable"
kind "all green" "" "$ok" "$skipped"
rm "$work/jobs"
if bash "$SCRIPT" jobs 7 >/dev/null 2>&1; then
  check "an unreadable job list" "an error" "success"
fi

none schedule
jobs "$ok" "$required" "$no_runner"
run push completed failure 1; reruns "retry: no runner" 1
run push completed failure 5; reruns "retry: the last attempt" 1
run push completed failure 6; reruns "retry: out of attempts" 0
run push in_progress "" 1; reruns "retry: a newer run is going" 0
run push completed success 2; reruns "retry: green" 0
run push completed cancelled 1; reruns "retry: replaced by a newer run" 0
none push; reruns "retry: no run" 0
run schedule completed failure 1; reruns "retry: the weekly run" 1
none schedule
run push completed failure 1
jobs "$required" "$broken"; reruns "retry: a real failure" 0
jobs "$no_runner" "$(job 3 'test · workspace · 2/6' failure r3 '[{}]')"; reruns "retry: a real failure beside it" 0
jobs "$required"; reruns "retry: nothing but the summary" 0
rm "$work/jobs"; reruns "retry: job list unreadable" 0

if [ "$failures" -ne 0 ]; then
  exit 1
fi
echo "ci_no_runner.sh: all controls pass"
