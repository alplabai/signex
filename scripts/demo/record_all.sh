#!/usr/bin/env bash
# Record every demo story in stories/ into docs/media/, edit each, cut the
# website hero loop and the overview reel (#2437).
#   scripts/demo/record_all.sh            record (needs Xvfb, ffmpeg, lavapipe)
#   scripts/demo/record_all.sh --check    run every story headless, no display
# Build first: cargo build --release -p signex-app -p signex-cli
# DEMO_THEME, DEMO_SIZE, DEMO_UI_SCALE, DEMO_DOCKS, DEMO_EDIT, DEMO_PHONE and
# DEMO_GIF reach every story's record_story.sh, which documents them;
# DEMO_REEL=0 skips the reel; DEMO_ONLY=a,b runs only those stories.
# A recording first runs each story's headless check and records the ones
# that pass, naming the others at the end (exit 1); DEMO_STRICT=1 stops
# before recording anything when one fails, DEMO_PRECHECK=0 skips the check.
# A story that sets PENDING is skipped with its reason. One recording at a
# time (a lock file); the encodes run under nice. See docs/DEMO_VIDEOS.md.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
out=${DEMO_OUT:-$repo/docs/media}
export SIGNEX_BIN=${SIGNEX_BIN:-${CARGO_TARGET_DIR:-$repo/target}/release/signex}
export SIGNEX_CLI=${SIGNEX_CLI:-${CARGO_TARGET_DIR:-$repo/target}/release/signex-cli}
# Every story in stories/, in the order drive_story.py lists them.
IFS=, read -r -a stories <<<"$(python3 "$here/drive_story.py" order)"
# DEMO_ONLY=a,b records (or checks) only those stories; the reel still takes
# every story already edited in the output folder.
if [ -n "${DEMO_ONLY:-}" ]; then
	IFS=, read -r -a only <<<"$DEMO_ONLY"
	for name in "${only[@]}"; do
		[ -e "$here/stories/$name.py" ] || { echo "DEMO_ONLY: no story '$name'" >&2; exit 2; }
	done
	stories=("${only[@]}")
fi

# The reason a story is pending, or nothing when it is ready.
pending() {
	python3 "$here/drive_story.py" pending "$here/stories/$1.py"
}

# Run one story headless (no display): its set-up and every step, stopping
# at the first command that is refused or fails.
check_story() {
	local work status=0
	work=$(mktemp -d "${TMPDIR:-/tmp}/signex-demo-check.XXXXXX")
	echo "== $1 (headless)" >&2
	if python3 "$here/drive_story.py" prepare "$here/stories/$1.py" --work "$work" >/dev/null &&
		python3 "$here/drive_story.py" run "$here/stories/$1.py" --work "$work"; then
		echo "== $1: ok" >&2
	else
		status=1
	fi
	rm -rf "$work"
	return "$status"
}

case "${DEMO_THEME:-graphite_light}" in
graphite_light | graphite_dark) ;;
*) echo "DEMO_THEME must be graphite_light or graphite_dark, not '$DEMO_THEME'" >&2; exit 2 ;;
esac
size=${DEMO_SIZE:-1280x720}

# The stories that are not pending.
ready=()
for story in "${stories[@]}"; do
	why=$(pending "$story")
	if [ -n "$why" ]; then
		echo "== $story: skipped, pending: $why" >&2
	else
		ready+=("$story")
	fi
done

if [ "${1:-}" = --check ]; then
	"$here/check_tools.sh" check
	# The window size rule without a display: the geometry the recording
	# would write must fit DEMO_SIZE at DEMO_UI_SCALE.
	python3 "$here/demo_window.py" geometry --screen "$size" --scale "${DEMO_UI_SCALE:-1.5}" >/dev/null
	[ -x "$SIGNEX_CLI" ] || { echo "no $SIGNEX_CLI: cargo build --release -p signex-cli" >&2; exit 2; }
	failed=()
	for story in "${ready[@]}"; do
		check_story "$story" || failed+=("$story")
	done
	if [ ${#failed[@]} -gt 0 ]; then
		echo "failed: ${failed[*]}" >&2
		exit 1
	fi
	exit 0
fi

"$here/check_tools.sh" record
[ -x "$SIGNEX_CLI" ] || { echo "no $SIGNEX_CLI: cargo build --release -p signex-app -p signex-cli" >&2; exit 2; }
[ -x "$SIGNEX_BIN" ] || { echo "no $SIGNEX_BIN: cargo build --release -p signex-app" >&2; exit 2; }

exec 9>"${TMPDIR:-/tmp}/signex-demo.lock"
flock -n 9 || { echo "another recording is running" >&2; exit 2; }

failed=()
# The headless check first: a story it fails is not recorded (it would stop
# at the same command on camera), and the rest still are.
record=()
if [ "${DEMO_PRECHECK:-1}" != 0 ]; then
	for story in "${ready[@]}"; do
		if check_story "$story"; then record+=("$story"); else failed+=("$story (check)"); fi
	done
	if [ ${#failed[@]} -gt 0 ] && [ "${DEMO_STRICT:-0}" = 1 ]; then
		echo "DEMO_STRICT=1: not recording; the check failed for: ${failed[*]}" >&2
		exit 1
	fi
else
	record=("${ready[@]}")
fi

mkdir -p "$out"
# One story failing (its fit check, a refused command) does not stop the
# others; the run names it at the end and exits 1.
for story in "${record[@]}"; do
	"$here/record_story.sh" "$here/stories/$story.py" "$out" || failed+=("$story")
done
if [ -e "$out/.schematic-capture.clean.mp4" ] && [ -e "$out/.board-layout.clean.mp4" ]; then
	echo "== hero loop" >&2
	nice -n 10 python3 "$here/render.py" hero --schematic "$out/.schematic-capture.clean.mp4" \
		--board "$out/.board-layout.clean.mp4" --out "$out" --width "${size%x*}"
fi
rm -f "$out"/.*.clean.mp4
if [ "${DEMO_EDIT:-1}" != 0 ] && [ "${DEMO_REEL:-1}" != 0 ]; then
	"$here/reel.sh" "$out" || failed+=(reel)
fi
ls -l "$out"
if [ ${#failed[@]} -gt 0 ]; then
	echo "failed: ${failed[*]}" >&2
	exit 1
fi
