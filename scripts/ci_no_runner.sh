#!/usr/bin/env bash
# SPDX-License-Identifier: FSL-1.1-ALv2
#
# Tells a ci.yml job that GitHub never found a runner for from one that failed
# (#4276). GitHub marks such a job `cancelled` after about 15 minutes, and the
# run red, though nothing ran. The rules: docs/branching-and-merge-policy.md,
# "When a run is red".
#
#   ci_no_runner.sh jobs <run id>    the jobs that did not pass, one per line:
#                                    `no-runner<TAB>name<TAB>conclusion` or
#                                    `failed<TAB>name<TAB>conclusion`
#   ci_no_runner.sh max-attempts     how often a trunk run is tried
#   ci_no_runner.sh retry            re-runs the newest trunk run and the newest
#                                    weekly run when a missing runner is all
#                                    that is wrong with them
#
# Needs `gh`, GH_REPO, and a token with `actions: read` and `checks: read`
# (`actions: write` to retry). What cannot be read counts as failed, so an
# error here never hides a real failure.

set -euo pipefail

MAX_ATTEMPTS=6
NOT_ACQUIRED='was not acquired by Runner'
# These only sum up the other jobs, so they say nothing about the cause.
SUMMARY_JOBS='["ci · required", "report a red run"]'

never_started() {
  # A job someone cancelled in the queue looks the same but for this message.
  # A job's id is also its check run's id.
  gh api "repos/$GH_REPO/check-runs/$1/annotations" --jq '.[].message' 2>/dev/null |
    grep -F "$NOT_ACQUIRED" >/dev/null
}

list_jobs() {
  local rows id queued conclusion name kind
  rows=$(gh api --paginate "repos/$GH_REPO/actions/runs/$1/jobs?per_page=100" --jq "
    .jobs[]
    | select(.conclusion != null and .conclusion != \"success\" and .conclusion != \"skipped\")
    | select(.name as \$name | $SUMMARY_JOBS | index(\$name) | not)
    | [.id, (.conclusion == \"cancelled\" and (.runner_name // \"\") == \"\" and (.steps | length) == 0),
       .conclusion, .name] | @tsv")
  [ -n "$rows" ] || return 0
  while IFS=$'\t' read -r id queued conclusion name; do
    kind=failed
    if [ "$queued" = true ] && never_started "$id"; then
      kind=no-runner
    fi
    printf '%s\t%s\t%s\n' "$kind" "$name" "$conclusion"
  done <<<"$rows"
}

# Only the newest run: an older one would take the place of a newer pending run
# in ci.yml's concurrency group, and the newer run tests its commit too.
retry_newest() {
  local event=$1 run id status conclusion attempt jobs
  run=$(gh api "repos/$GH_REPO/actions/workflows/ci.yml/runs?branch=trunk&event=$event&per_page=1" \
    --jq '.workflow_runs[] | [.id, .status, .conclusion // "none", .run_attempt] | @tsv')
  if [ -z "$run" ]; then
    echo "$event: no run"
    return 0
  fi
  IFS=$'\t' read -r id status conclusion attempt <<<"$run"
  if [ "$status" != completed ] || [ "$conclusion" != failure ]; then
    echo "$event: run $id is $status ($conclusion), nothing to retry"
    return 0
  fi
  jobs=$(list_jobs "$id")
  if [ -z "$jobs" ] || grep '^failed' <<<"$jobs" >/dev/null; then
    printf '%s: run %s failed for another reason, not retried\n%s\n' "$event" "$id" "$jobs"
    return 0
  fi
  if [ "$attempt" -ge "$MAX_ATTEMPTS" ]; then
    echo "$event: run $id found no runner in $attempt attempts, not retried again"
    return 0
  fi
  printf '%s: run %s found no runner on attempt %s, retrying\n%s\n' "$event" "$id" "$attempt" "$jobs"
  gh api -X POST "repos/$GH_REPO/actions/runs/$id/rerun-failed-jobs" >/dev/null
}

case "${1:-}" in
  jobs) list_jobs "$2" ;;
  max-attempts) echo "$MAX_ATTEMPTS" ;;
  retry)
    retry_newest push
    retry_newest schedule
    ;;
  *)
    echo "usage: ci_no_runner.sh jobs <run id> | max-attempts | retry" >&2
    exit 2
    ;;
esac
