#!/usr/bin/env python3
"""The recorded window's size (#2437).

  demo_window.py geometry --screen 1920x1080 --scale 1.25
      print the window_geometry.json the recording writes, or exit 2 when
      the window it asks for could not fit the screen
  demo_window.py check --screen 1920x1080 [--timeout 15]
      wait for the app's window on $DISPLAY to settle and exit 1 when its
      size on the screen is larger than the screen (read with xwininfo)

Geometry rule: the app stores its window size in logical pixels, and it
multiplies every logical size by the interface scale (`ui_scale`), so a
window of the screen's size at a scale of 1.25 is 1.25 times too large.
The recording writes the screen size divided by the scale, rounded down.
It does not ask for a maximized window instead: maximizing is a request to
a window manager, and the virtual display runs none, so nothing would act
on it. See docs/DEMO_VIDEOS.md, "Window size".
"""

from __future__ import annotations

import argparse
import json
import math
import os
import re
import subprocess
import sys
import time

# The range the app accepts for ui_scale; outside it the app clamps the value
# and the size written here would be wrong.
SCALE_MIN, SCALE_MAX = 0.8, 2.0
# Below this the app widens the window itself (window_geometry.rs MIN_SIZE).
APP_MIN_SIZE = (640, 400)


def parse_size(text: str) -> tuple[int, int]:
    match = re.fullmatch(r"(\d+)x(\d+)", text.strip())
    if not match:
        raise ValueError(f"not a WIDTHxHEIGHT size: {text!r}")
    return int(match.group(1)), int(match.group(2))


def logical_size(screen: tuple[int, int], scale: float) -> tuple[int, int]:
    """The largest whole logical size whose drawn size fits `screen`."""
    if not (SCALE_MIN <= scale <= SCALE_MAX):
        raise ValueError(f"DEMO_UI_SCALE {scale} is outside {SCALE_MIN}..{SCALE_MAX}")
    size = []
    for extent in screen:
        logical = math.floor(extent / scale)
        # Guard against float rounding putting the product a hair over.
        while logical * scale > extent + 1e-6:
            logical -= 1
        size.append(logical)
    width, height = size
    if width < APP_MIN_SIZE[0] or height < APP_MIN_SIZE[1]:
        raise ValueError(
            f"a {screen[0]}x{screen[1]} screen at scale {scale} leaves a {width}x{height} "
            f"window, smaller than the app's {APP_MIN_SIZE[0]}x{APP_MIN_SIZE[1]} minimum"
        )
    return width, height


def geometry_record(screen: tuple[int, int], scale: float) -> dict:
    width, height = logical_size(screen, scale)
    return {
        "version": 1,
        "monitor_name": None,
        "monitor_index": 0,
        "x": 0,
        "y": 0,
        "width": width,
        "height": height,
        "maximized": False,
    }


# One child line of `xwininfo -root -children`:
#   0x200001 "Signex 0.9": ("signex" "signex")  1536x864+0+0  +0+0
CHILD = re.compile(
    r"^\s*(?P<id>0x[0-9a-fA-F]+)\s+(?P<rest>.*?)\s+"
    r"(?P<w>\d+)x(?P<h>\d+)\+(?P<x>-?\d+)\+(?P<y>-?\d+)\s+\+-?\d+\+-?\d+\s*$"
)


def parse_children(text: str) -> list[dict]:
    windows = []
    for line in text.splitlines():
        match = CHILD.match(line)
        if not match:
            continue
        rest = match.group("rest")
        name = re.match(r'"((?:[^"\\]|\\.)*)"', rest)
        windows.append(
            {
                "id": match.group("id"),
                "name": name.group(1) if name else "",
                "label": rest,
                "size": (int(match.group("w")), int(match.group("h"))),
                "pos": (int(match.group("x")), int(match.group("y"))),
            }
        )
    return windows


def main_window(windows: list[dict]) -> dict | None:
    """The app's main window: the largest window that names Signex, else the
    largest window (the virtual display runs only the app)."""
    named = [w for w in windows if "signex" in w["label"].lower()]
    pool = named or windows
    pool = [w for w in pool if w["size"][0] > 1 and w["size"][1] > 1]
    if not pool:
        return None
    return max(pool, key=lambda w: w["size"][0] * w["size"][1])


def fit_problem(window: dict, screen: tuple[int, int]) -> str | None:
    """Why `window` does not fit `screen`, or None when it does."""
    (w, h), (x, y) = window["size"], window["pos"]
    if w > screen[0] or h > screen[1]:
        return f"the window is {w}x{h}, larger than the {screen[0]}x{screen[1]} screen"
    if x < 0 or y < 0 or x + w > screen[0] or y + h > screen[1]:
        return f"the window at {x},{y} ({w}x{h}) reaches past the {screen[0]}x{screen[1]} screen"
    return None


def read_windows() -> list[dict]:
    out = subprocess.run(
        ["xwininfo", "-root", "-children"], capture_output=True, text=True, check=True
    ).stdout
    return parse_children(out)


def check(screen: tuple[int, int], timeout: float) -> int:
    """Wait until the main window holds one size for two reads, then judge
    it. The app opens at its default size and applies the saved geometry
    once it knows the monitors, so the first reading can be stale."""
    deadline = time.monotonic() + timeout
    last = None
    window = None
    while time.monotonic() < deadline:
        window = main_window(read_windows())
        if window and last and window["size"] == last["size"] and window["pos"] == last["pos"]:
            break
        last = window
        time.sleep(0.5)
    if window is None:
        print(f"no window on {os.environ.get('DISPLAY')}", file=sys.stderr)
        return 1
    problem = fit_problem(window, screen)
    (w, h), (x, y) = window["size"], window["pos"]
    if problem:
        print(f"window size check failed: {problem}", file=sys.stderr)
        return 1
    print(f"window {w}x{h}+{x}+{y} fits the {screen[0]}x{screen[1]} screen", file=sys.stderr)
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=["geometry", "check"])
    parser.add_argument("--screen", required=True)
    parser.add_argument("--scale", type=float, default=1.25)
    parser.add_argument("--timeout", type=float, default=15.0)
    args = parser.parse_args()
    try:
        screen = parse_size(args.screen)
        if args.mode == "geometry":
            print(json.dumps(geometry_record(screen, args.scale)))
            return 0
    except ValueError as error:
        print(f"window geometry: {error}", file=sys.stderr)
        return 2
    return check(screen, args.timeout)


if __name__ == "__main__":
    sys.exit(main())
