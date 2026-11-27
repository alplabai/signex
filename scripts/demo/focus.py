"""Where each demo step happens on screen (#2437): the focus rects the edit
pass zooms to.

A story step records the drawing coordinates (mm) of what it placed or
edited, read from the command's operands and its answer (`world_points`).
The agent socket has no query for the view's camera, so the mm-to-pixel
mapping is measured from the capture instead: within one view (between two
`zoom_to_fit`s) the camera is `screen = scale * mm + offset`, one scale for
both axes (canvas/camera.rs), and every step that changed the picture gives
a pair (its mm box, the box of pixels that changed). `fit_view` solves the
scale and offset from those pairs, and `focus_rect` maps each step's mm box
through it. Pure: no ffmpeg, no display. See docs/DEMO_VIDEOS.md.
"""

from __future__ import annotations

import statistics

# Operand and answer keys that hold a point (or a list of them) in mm.
POINT_KEYS = {"at", "start", "end", "from", "to", "center", "position"}
# Keys that hold several points: [[x, y], ...] or segments [x1, y1, x2, y2].
LIST_KEYS = {"points", "corners", "vertices", "path", "segments"}
# Keys whose value is walked for nested points (a wire answer's `ends`).
NESTED_KEYS = {"ends", "results", "edits", "args", "tracks", "vias"}

PAD_MM = 2.54  # drawing margin around the edited items (a part's body)
PAD_PX = 16  # screen margin around the mapped box
MAX_RESIDUAL_PX = 40.0  # a view fit worse than this is not trusted
INLIER_PX = 24.0  # how far outside its changed box a pair's centre may land
# Below this many raw pixels per mm (the whole sheet in view) a part is a few
# pixels across, and even the largest zoom shows a smudge: such a step stays
# an overview. The story frames its work first instead (zoom_to_fit).
MIN_PX_PER_MM = 6.0
# The changed box stands in for a step only when it is this long: a smaller
# change (a marker on a tiny part) is not worth a zoom.
MIN_CHANGED_PX = 80.0


def _number(v) -> bool:
    return isinstance(v, (int, float)) and not isinstance(v, bool)


def _point(value) -> list[tuple[float, float]]:
    """The points one operand value names: [x, y], "x,y", [[x, y], ...] or
    [x1, y1, x2, y2]. A pin reference ("R1.2") names none here; its resolved
    position comes back in the answer."""
    if isinstance(value, str) and value.count(",") == 1:
        try:
            x, y = (float(p) for p in value.split(","))
            return [(x, y)]
        except ValueError:
            return []
    if isinstance(value, list):
        if len(value) in (2, 4) and all(_number(v) for v in value):
            return [(float(value[i]), float(value[i + 1])) for i in range(0, len(value), 2)]
        return [p for item in value for p in _point(item)]
    return []


def world_points(node) -> list[tuple[float, float]]:
    """Every point under a point key of `node` (operands or an answer)."""
    found: list[tuple[float, float]] = []
    if isinstance(node, dict):
        for key, value in node.items():
            if key in POINT_KEYS or key in LIST_KEYS:
                found += _point(value)
            elif key in NESTED_KEYS:
                # Only these: a wire answer's `net` lists every pin of the
                # net, which would widen the box to the whole net.
                found += world_points(value)
    elif isinstance(node, list):
        for item in node:
            found += world_points(item)
    return found


def bbox(points) -> list[float] | None:
    if not points:
        return None
    xs = [p[0] for p in points]
    ys = [p[1] for p in points]
    return [min(xs), min(ys), max(xs), max(ys)]


def pad(box: list[float], margin: float) -> list[float]:
    return [box[0] - margin, box[1] - margin, box[2] + margin, box[3] + margin]


def center(box) -> tuple[float, float]:
    return (box[0] + box[2]) / 2, (box[1] + box[3]) / 2


def _solve(pairs: list[tuple[list[float], list[float]]]) -> dict | None:
    """Least squares on the box centres, one scale for both axes; from the
    box sizes when every centre is the same point."""
    pts = [(center(w), center(p)) for w, p in pairs]
    if not pts:
        return None
    mx = statistics.fmean(w[0] for w, _ in pts)
    my = statistics.fmean(w[1] for w, _ in pts)
    px = statistics.fmean(p[0] for _, p in pts)
    py = statistics.fmean(p[1] for _, p in pts)
    spread = sum((w[0] - mx) ** 2 + (w[1] - my) ** 2 for w, _ in pts)
    if spread > 1.0:
        cov = sum((w[0] - mx) * (p[0] - px) + (w[1] - my) * (p[1] - py) for w, p in pts)
        scale = cov / spread
    else:
        ratios = []
        for w, p in pairs:
            for i in (0, 1):
                extent = w[i + 2] - w[i]
                if extent > 1.0:
                    ratios.append((p[i + 2] - p[i]) / extent)
        if not ratios:
            return None
        scale = statistics.median(ratios)
    if not scale > 0:
        return None
    return {"scale": scale, "dx": px - scale * mx, "dy": py - scale * my}


def _residual(view: dict, pairs) -> float:
    return statistics.median(
        abs(view["scale"] * cw[0] + view["dx"] - cp[0]) + abs(view["scale"] * cw[1] + view["dy"] - cp[1])
        for cw, cp in ((center(w), center(p)) for w, p in pairs)
    )


def _inliers(view: dict, pairs) -> list:
    """The pairs whose mm centre lands inside their changed box (with a
    margin). A step that placed two parts far apart, whose changed box
    caught only one of them, is not one."""
    keep = []
    for w, p in pairs:
        cx, cy = center(to_screen(w, view))
        if p[0] - INLIER_PX <= cx <= p[2] + INLIER_PX and p[1] - INLIER_PX <= cy <= p[3] + INLIER_PX:
            keep.append((w, p))
    return keep


def fit_view(pairs: list[tuple[list[float], list[float]]]) -> dict | None:
    """The camera `px = scale * mm + offset` that best maps the mm boxes onto
    their pixel boxes. With three pairs or more, every model solved from two
    of them (and from all) is scored by how many pairs it explains, and the
    best is solved again on those, so one pair whose changed box caught the
    wrong thing does not pull the view off. None when it cannot be solved or
    fits worse than MAX_RESIDUAL_PX."""
    if not pairs:
        return None
    used = pairs
    if len(pairs) >= 3:
        candidates = [_solve(pairs)] + [
            _solve([a, b]) for k, a in enumerate(pairs) for b in pairs[k + 1 :]
        ]
        best: list = []
        for view in candidates:
            if view is None:
                continue
            inliers = _inliers(view, pairs)
            if len(inliers) > len(best):
                best = inliers
        if len(best) >= 2:
            used = best
    view = _solve(used)
    if view is None:
        return None
    view["residual"] = _residual(view, used)
    view["pairs"] = len(used)
    return view if view["residual"] <= MAX_RESIDUAL_PX else None


def to_screen(box: list[float], view: dict) -> list[float]:
    s = view["scale"]
    return [s * box[0] + view["dx"], s * box[1] + view["dy"], s * box[2] + view["dx"],
            s * box[3] + view["dy"]]


def clamp_box(box: list[float], size: tuple[int, int]) -> list[float]:
    w, h = size
    return [max(0.0, box[0]), max(0.0, box[1]), min(float(w), box[2]), min(float(h), box[3])]


def focus_rects(steps: list[dict], changed: dict[int, list[float]], size: tuple[int, int]):
    """The screen box (pixels) each step happens in, or None for an overview
    (the whole window). `changed[i]` is the box of pixels step i changed.

    A step with a mm box maps it through its view's fit, so everything it
    placed is in the box (a net label's own position too, not only the wire
    it sits on); when that view could not be fitted, a large enough changed
    box stands in. A step with no mm box (a check, a layer toggle, a fit),
    or in a view zoomed out too far to show a part, is an overview."""
    by_view: dict[int, list] = {}
    for i, step in enumerate(steps):
        if step.get("world") and i in changed and not step.get("overview"):
            by_view.setdefault(step.get("view", 0), []).append((step["world"], changed[i]))
    views = {v: fit_view(pairs) for v, pairs in by_view.items()}
    rects: list[list[float] | None] = []
    for i, step in enumerate(steps):
        box = None
        if not step.get("overview") and step.get("visual", True):
            view = views.get(step.get("view", 0))
            if view and view["scale"] < MIN_PX_PER_MM:
                box = None
            elif step.get("world") and view:
                box = to_screen(pad(step["world"], PAD_MM), view)
            elif i in changed and max(changed[i][2] - changed[i][0],
                                      changed[i][3] - changed[i][1]) >= MIN_CHANGED_PX:
                box = changed[i]
        if box is not None:
            box = clamp_box(pad(box, PAD_PX), size)
            if box[2] - box[0] < 2 or box[3] - box[1] < 2:
                box = None
        rects.append(box)
    return rects, views


def frame_rect(box, size, aspect: float, min_height: float, anchor_x: float | None = None):
    """The crop (cx, cy, h) of `aspect` (width / height) that shows `box` in a
    `size` frame: at least `min_height` tall (the zoom limit), as small as
    holds the box, never past the frame. `box` None is the overview: the
    tallest crop that fits, centred on `anchor_x` (the last focus) if given."""
    width, height = size
    max_h = min(float(height), width / aspect)
    if box is None:
        h = max_h
        cx = anchor_x if anchor_x is not None else width / 2
        cy = height / 2
    else:
        bw, bh = box[2] - box[0], box[3] - box[1]
        h = min(max(bh, bw / aspect, min_height), max_h)
        cx, cy = center(box)
    half_w, half_h = h * aspect / 2, h / 2
    cx = min(max(cx, half_w), width - half_w)
    cy = min(max(cy, half_h), height - half_h)
    return (cx, cy, h)
