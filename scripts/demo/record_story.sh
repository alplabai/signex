#!/usr/bin/env bash
# Record one demo story (#2437): a virtual display, the release app with agent
# connections on, an ffmpeg capture, the story's steps through signex-cli, then
# render.py and the edit pass (edit_story.sh).
# Usage: record_story.sh <stories/name.py> <out dir>
# Environment: SIGNEX_BIN, SIGNEX_CLI (release binaries), DEMO_SIZE (1280x720),
# DEMO_UI_SCALE (1.5), DEMO_THEME (graphite_light | graphite_dark, default
# graphite_light), DEMO_DOCKS (auto | open | collapsed), DEMO_EDIT=0 skips the
# edit pass, DEMO_PHONE=1 and DEMO_GIF=1 add its phone cut and GIF preview
# (edit_story.sh), DEMO_RAW_DIR (<out>/.raw) keeps the raw capture, DEMO_KEEP_WORK=1
# keeps the work folder, DEMO_SKIP_FIT_CHECK=1 skips the window fit check (a
# stopgap for a host without x11-utils). See docs/DEMO_VIDEOS.md.
set -euo pipefail

story=$(realpath "$1")
out=$(realpath -m "$2")
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
name=$(basename "$story" .py)
size=${DEMO_SIZE:-1280x720}
scale=${DEMO_UI_SCALE:-1.5}
theme=${DEMO_THEME:-graphite_light}
bin=${SIGNEX_BIN:-$repo/target/release/signex}
cli=${SIGNEX_CLI:-$repo/target/release/signex-cli}

# The theme ids the app reads (ThemeId::from_stored); it reads any other id
# as its default without a word, so a typo is stopped here.
case "$theme" in
graphite_light | graphite_dark) ;;
*) echo "DEMO_THEME must be graphite_light or graphite_dark, not '$theme'" >&2; exit 2 ;;
esac
# The window's size in logical pixels: the screen divided by the interface
# scale (demo_window.py, "Geometry rule"). Exits 2 when it cannot fit.
geometry=$(python3 "$here/demo_window.py" geometry --screen "$size" --scale "$scale")
logical_width=$(python3 -c 'import json,sys; print(json.loads(sys.argv[1])["width"])' "$geometry")
# Written into prefs.json as a JSON number ("1." would not be one).
scale=$(python3 -c 'import sys; print(float(sys.argv[1]))' "$scale")

# Fail before anything starts when a tool is missing, naming its package.
"$here/check_tools.sh" record
for built in "$bin" "$cli"; do
	[ -x "$built" ] || { echo "no $built: cargo build --release -p signex-app -p signex-cli" >&2; exit 2; }
done

# The side docks. Open, the left (240) and right (300) docks and the
# canvas's minimum (360, all logical px) need about 910 px; a 1280x720
# screen at 1.5 is 853 wide, so the app would narrow the docks and leave the
# canvas its bare minimum. Below 1200 logical px both side docks start
# collapsed to their rails and the canvas gets the width. DEMO_DOCKS=open or
# collapsed overrides it.
docks=${DEMO_DOCKS:-auto}
if [ "$docks" = auto ]; then
	if [ "$logical_width" -lt 1200 ]; then docks=collapsed; else docks=open; fi
fi
case "$docks" in
open) side_collapsed=false ;;
collapsed) side_collapsed=true ;;
*) echo "DEMO_DOCKS must be auto, open or collapsed, not '$docks'" >&2; exit 2 ;;
esac

work=$(mktemp -d "${TMPDIR:-/tmp}/signex-demo-$name.XXXXXX")
# The runtime folder holds the agent socket, whose path must fit a Unix
# socket address (about 100 bytes): a short folder of its own in /tmp, not
# under a long TMPDIR.
runtime=$(mktemp -d /tmp/sxd.XXXXXX)
xvfb_pid="" app_pid="" ffmpeg_pid=""
cleanup() {
	# Each `|| true`: a process already gone fails its `kill`, and under
	# `set -e` that would turn a finished recording into exit 1.
	[ -n "$ffmpeg_pid" ] && kill -INT "$ffmpeg_pid" 2>/dev/null && wait "$ffmpeg_pid" 2>/dev/null || true
	# Only the processes this script started; the user's own Signex is never touched.
	[ -n "$app_pid" ] && kill "$app_pid" 2>/dev/null && sleep 2 && kill -9 "$app_pid" 2>/dev/null || true
	[ -n "$xvfb_pid" ] && kill "$xvfb_pid" 2>/dev/null || true
	if [ "${DEMO_KEEP_WORK:-0}" != 1 ]; then rm -rf "$work"; fi
	rm -rf "$runtime"
	return 0
}
trap cleanup EXIT

# A private config root and runtime folder: the window and signex-cli meet in
# the same agent registry, and the user's own preferences are never read.
mkdir -p "$work/config/signex"
chmod 700 "$runtime"
cat >"$work/config/signex/prefs.json" <<EOF
{
  "agent_connections_enabled": true,
  "first_run_tour_dismissed": true,
  "theme": "$theme",
  "ui_scale": $scale,
  "remember_window_geometry": true,
  "autosave_enabled": false,
  "dock": {
    "left": {"panels": ["projects"], "collapsed": $side_collapsed, "width": 240},
    "right": {"panels": ["properties"], "collapsed": $side_collapsed, "width": 240},
    "bottom": {"panels": ["messages"], "collapsed": true}
  }
}
EOF
echo "$geometry" >"$work/config/signex/window_geometry.json"
export XDG_CONFIG_HOME="$work/config" XDG_RUNTIME_DIR="$runtime"
# Warnings and errors only: at info the window, D-Bus and settings dumps of
# the libraries under the app run to megabytes. DEMO_LOG overrides it.
export SIGNEX_LOG=${DEMO_LOG:-warn}

echo "== $name: set-up" >&2
mapfile -t open_paths < <(python3 "$here/drive_story.py" prepare "$story" --work "$work" --cli "$cli")

# A free display number.
display=90
while [ -e "/tmp/.X11-unix/X$display" ] || [ -e "/tmp/.X$display-lock" ]; do display=$((display + 1)); done
Xvfb ":$display" -screen 0 "${size}x24" -nolisten tcp -dpi 96 >"$work/xvfb.log" 2>&1 &
xvfb_pid=$!
for _ in $(seq 50); do [ -e "/tmp/.X11-unix/X$display" ] && break; sleep 0.1; done
export DISPLAY=":$display"

# Software Vulkan (lavapipe) for wgpu; nothing here needs a GPU.
export VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json LIBGL_ALWAYS_SOFTWARE=1
echo "== $name: starting Signex" >&2
"$bin" "${open_paths[@]}" >"$work/signex.out" 2>"$work/signex.log" &
app_pid=$!

# Ready when the project's registry entry names the agent socket.
ready=0
for _ in $(seq 180); do
	if grep -qs '"socket": *"/' "$runtime"/signex-agent/registry/*.json; then ready=1; break; fi
	kill -0 "$app_pid" 2>/dev/null || break
	sleep 0.5
done
if [ "$ready" != 1 ]; then
	echo "Signex did not open the agent socket; log: $work/signex.log" >&2
	DEMO_KEEP_WORK=1
	exit 1
fi
sleep 4 # the first frames under software rendering

# The window must fit the screen, or the docks, the window controls and the
# status bar are cut off the capture: stop before recording anything.
# DEMO_SKIP_FIT_CHECK=1 skips it on a host without xwininfo (x11-utils): a
# stopgap, so it says so loudly in the log.
if [ "${DEMO_SKIP_FIT_CHECK:-0}" = 1 ]; then
	echo "!!!! WARNING: DEMO_SKIP_FIT_CHECK=1: the window fit check was SKIPPED;" \
		"the window may be larger than the $size screen and cut off !!!!" >&2
elif ! python3 "$here/demo_window.py" check --screen "$size"; then
	DEMO_KEEP_WORK=1
	exit 1
fi

capture_start=$(date +%s.%N)
ffmpeg -v error -f x11grab -draw_mouse 0 -framerate 15 -video_size "$size" -i ":$display" \
	-c:v libx264 -preset ultrafast -crf 14 -pix_fmt yuv420p "$work/raw.mkv" &
ffmpeg_pid=$!
sleep 3

echo "== $name: steps" >&2
python3 "$here/drive_story.py" run "$story" --work "$work" --cli "$cli" --attach \
	--log "$work/steps.json" --capture-start "$capture_start"
sleep 1
kill -INT "$ffmpeg_pid"
wait "$ffmpeg_pid" || true
ffmpeg_pid=""

echo "== $name: render" >&2
title=$(python3 "$here/drive_story.py" title "$story")
nice -n 10 python3 "$here/render.py" story --raw "$work/raw.mkv" --steps "$work/steps.json" \
	--title "$title" --out "$out" --name "$name"
# The captionless cut, for the hero loop.
cp "$work/$name.clean.mp4" "$out/.$name.clean.mp4"

# Keep the raw capture and its step log: the edit pass reads them, and can be
# run again on them without recording (edit_story.sh).
raw_dir=$(realpath -m "${DEMO_RAW_DIR:-$out/.raw}")
mkdir -p "$raw_dir"
cp "$work/raw.mkv" "$raw_dir/$name.mkv"
cp "$work/steps.json" "$raw_dir/$name.steps.json"
if [ "${DEMO_EDIT:-1}" != 0 ]; then
	DEMO_THEME=$theme "$here/edit_story.sh" "$raw_dir/$name.mkv" "$raw_dir/$name.steps.json" \
		"$out" "$name" "$title"
fi
