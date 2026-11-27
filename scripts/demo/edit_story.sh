#!/usr/bin/env bash
# The edit pass over one raw story capture (#2437): per-step zoom on the focus
# rects, dead time cut and long actions sped up, title and end cards,
# captions; writes <name>-landscape.mp4 (1280x720) and, for reel.sh, the
# captionless cut in <out>/.edit/. The raw capture is read, never changed.
# Usage: edit_story.sh <raw.mkv> <steps.json> <out dir> <name> <title>
# Environment: DEMO_THEME (graphite_light | graphite_dark, the cards' and the
# captions' colours; default graphite_light), DEMO_PHONE=1 also writes
# <name>-phone.mp4 (1080x1350), DEMO_GIF=1 also writes <name>-preview.gif.
# record_story.sh runs it after render.py and keeps the raw capture in
# <out>/.raw/, so a story can be edited again without recording it:
#   scripts/demo/edit_story.sh docs/media/.raw/<name>.mkv \
#       docs/media/.raw/<name>.steps.json docs/media <name> "<title>"
# See docs/DEMO_VIDEOS.md, "Edit pass".
set -euo pipefail

if [ $# -ne 5 ]; then
	echo "usage: $0 <raw.mkv> <steps.json> <out dir> <name> <title>" >&2
	exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
raw=$(realpath "$1")
steps=$(realpath "$2")
out=$(realpath -m "$3")
theme=${DEMO_THEME:-graphite_light}
case "$theme" in
graphite_light | graphite_dark) ;;
*) echo "DEMO_THEME must be graphite_light or graphite_dark, not '$theme'" >&2; exit 2 ;;
esac
profiles=landscape
[ "${DEMO_PHONE:-0}" = 1 ] && profiles=landscape,phone
gif=()
[ "${DEMO_GIF:-0}" = 1 ] && gif=(--gif)

"$here/check_tools.sh" edit
work=$(mktemp -d "${TMPDIR:-/tmp}/signex-edit-$4.XXXXXX")
trap 'if [ "${DEMO_KEEP_WORK:-0}" != 1 ]; then rm -rf "$work"; fi' EXIT

echo "== $4: edit ($theme, $profiles)" >&2
nice -n 10 python3 "$here/edit_story.py" --raw "$raw" --steps "$steps" --out "$out" \
	--name "$4" --title "$5" --theme "$theme" --work "$work" --profiles "$profiles" "${gif[@]}"
