"""The edit pass's timeline and camera (#2437), as data and ffmpeg
expressions. Pure: no ffmpeg runs here, so it is unit-tested without a
display (scripts/demo/tests). edit_story.py runs what this builds.

Timeline: the app's start is dropped; each step keeps a short lead, its
action (a long wait sped up 2 to 4 times) and a hold just long enough to
read its caption; idle time past that is cut. Camera: each step's crop
eases in from the previous one as the step begins.
See docs/DEMO_VIDEOS.md, "Edit pass".
"""

from __future__ import annotations

FPS = 30
LEAD = 0.4  # s kept before a step's command
SETTLE = 0.7  # s after a visual step's answer for the window to draw it
SLOW = 1.5  # s an action may last at normal speed
SPEED_MIN, SPEED_MAX = 2.0, 4.0  # how much a longer action is sped up
READ_CPS = 15.0  # caption characters read per second
HOLD_MIN, HOLD_MAX = 1.2, 3.0  # s a step's result stays on screen
PAN = 0.7  # s the camera takes to reach a step's crop
CARD = 2.2  # s of the title card and of the end card
FADE = 0.4  # s of every fade


def hold_for(step: dict) -> float:
    """Long enough to read the caption, within HOLD_MIN..HOLD_MAX; the
    story's own hold (paced for the uncut video) is not used."""
    reading = len(step.get("caption", "")) / READ_CPS
    return min(max(reading, HOLD_MIN), HOLD_MAX)


def speed_for(length: float) -> float:
    if length <= SLOW:
        return 1.0
    return min(max(length / SLOW, SPEED_MIN), SPEED_MAX)


def timeline(steps: list[dict], start: float, duration: float) -> list[dict]:
    """The raw parts to keep, in order: `{from, to, speed, step, kind, out,
    out_end}` with raw times in seconds since the capture started and `out`
    times in the edited video."""
    rel = [(s["t0"] - start, s["t1"] - start) for s in steps]
    parts: list[dict] = []
    floor = 0.0
    for i, step in enumerate(steps):
        a, b = rel[i]
        begin = max(a - LEAD, floor, 0.0)
        limit = min(rel[i + 1][0] - LEAD, duration) if i + 1 < len(steps) else duration
        limit = max(limit, begin)
        action_end = min(b + (SETTLE if step.get("visual") else 0.2), limit)
        action_end = max(action_end, begin)
        hold_end = min(action_end + hold_for(step), limit)
        if action_end > begin:
            parts.append({"from": begin, "to": action_end, "speed": speed_for(action_end - begin),
                          "step": i, "kind": "action"})
        if hold_end > action_end:
            parts.append({"from": action_end, "to": hold_end, "speed": 1.0, "step": i,
                          "kind": "hold"})
        floor = max(hold_end, action_end)
    out = 0.0
    for part in parts:
        part["out"] = out
        out += (part["to"] - part["from"]) / part["speed"]
        part["out_end"] = out
    return parts


def step_spans(parts: list[dict]) -> dict[int, tuple[float, float]]:
    """Each step's (start, end) in the edited video."""
    spans: dict[int, tuple[float, float]] = {}
    for part in parts:
        i = part["step"]
        begin = spans[i][0] if i in spans else part["out"]
        spans[i] = (begin, part["out_end"])
    return spans


def length(parts: list[dict]) -> float:
    return parts[-1]["out_end"] if parts else 0.0


def cut_filter(parts: list[dict], source: str = "0:v", label: str = "cut") -> str:
    chains = [
        f"[{source}]trim=start={p['from']:.3f}:end={p['to']:.3f},"
        f"setpts=(PTS-STARTPTS)/{p['speed']:.4f}[p{i}]"
        for i, p in enumerate(parts)
    ]
    joined = "".join(f"[p{i}]" for i in range(len(parts)))
    return ";".join(chains) + f";{joined}concat=n={len(parts)}:v=1:a=0,fps={FPS}[{label}]"


def camera_keys(spans: dict[int, tuple[float, float]], crops: list[tuple]) -> list[tuple]:
    """(start, arrive, crop) moves: one per step whose crop differs from the
    one before, starting as the step starts."""
    keys = []
    current = None
    for i in sorted(spans):
        crop = crops[i]
        if crop == current:
            continue
        begin, end = spans[i]
        keys.append((begin, begin + min(PAN, max(end - begin, 1.0 / FPS)), crop))
        current = crop
    return keys


def eased(a: float, b: float, t0: float, t1: float, time: str) -> str:
    p = f"(({time}-{t0:.3f})/{t1 - t0:.3f})"
    return f"({a:.3f}+({b - a:.3f})*{p}*{p}*(3-2*{p}))"


def piecewise(keys: list[tuple], index: int, time: str) -> str:
    """An ffmpeg expression of `time` for component `index` of the crops:
    held between moves, smoothstep-eased during one."""
    if not keys:
        return "0"
    pieces: list[tuple[float, str]] = []  # (until, expression)
    value = keys[0][2][index]
    for begin, arrive, crop in keys:
        target = crop[index]
        pieces.append((begin, f"{value:.3f}"))
        pieces.append((arrive, eased(value, target, begin, arrive, time)))
        value = target
    expr = f"{value:.3f}"
    for until, piece in reversed(pieces):
        expr = f"if(lt({time},{until:.3f}),{piece},{expr})"
    return expr


def zoompan_filter(keys: list[tuple], frame: tuple[float, float], pad: tuple[float, float],
                   out: tuple[int, int]) -> str:
    """zoompan over a frame letterboxed to the output's aspect: `frame` is
    the padded frame's size and `pad` the raw frame's offset in it, crops
    are (cx, cy, h) in raw pixels. The crop keeps the padded frame's aspect,
    which is the output's, so h alone sets the zoom."""
    time = "(on/%d)" % FPS
    cx, cy, h = (piecewise(keys, i, time) for i in range(3))
    width, height = frame
    zoom = f"{height:.3f}/{h}"
    x = f"({cx}+{pad[0]:.3f})/{width:.3f}*iw-iw/zoom/2"
    y = f"({cy}+{pad[1]:.3f})/{height:.3f}*ih-ih/zoom/2"
    return f"zoompan=z='{zoom}':x='{x}':y='{y}':d=1:fps={FPS}:s={out[0]}x{out[1]}"


def letterbox(raw: tuple[int, int], aspect: float) -> tuple[tuple[int, int], tuple[int, int]]:
    """The padded frame of `aspect` that holds the raw frame, and the raw
    frame's offset in it (even numbers, as the encoders want)."""
    width, height = raw
    if width / height > aspect:
        padded = (width, int(2 * round(width / aspect / 2)))
    else:
        padded = (int(2 * round(height * aspect / 2)), height)
    return padded, ((padded[0] - width) // 2, (padded[1] - height) // 2)


# -- captions ---------------------------------------------------------------


def ass_time(t: float) -> str:
    cs = int(round(max(t, 0.0) * 100))
    return f"{cs // 360000}:{cs // 6000 % 60:02d}:{cs // 100 % 60:02d}.{cs % 100:02d}"


def ass_text(text: str) -> str:
    return text.replace("\\", "\\\\").replace("{", "(").replace("}", ")").replace("\n", " ")


def caption_style(out: tuple[int, int]) -> dict:
    """Caption size and place: about 6% of the height in landscape, 4.6% of
    the height on the taller phone frame; always bottom centre, on a
    translucent dark box that reads on the light and the dark theme."""
    width, height = out
    portrait = height > width
    size = round(height * (0.046 if portrait else 0.058))
    return {
        "size": size,
        "margin_v": round(height * (0.08 if portrait else 0.05)),
        "margin_h": round(width * 0.06),
        "box": round(size * 0.35),
    }


def ass_document(out: tuple[int, int], events: list[str], *, title_colour: str = "&H00FFFFFF",
                 sub_colour: str = "&H00FFFFFF") -> str:
    width, height = out
    style = caption_style(out)
    title = round(min(width, height) * 0.075)
    sub = round(min(width, height) * 0.04)
    fmt = ("Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, "
           "BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, "
           "BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding")
    return "\n".join([
        "[Script Info]", "ScriptType: v4.00+", f"PlayResX: {width}", f"PlayResY: {height}",
        "WrapStyle: 0", "ScaledBorderAndShadow: yes", "", "[V4+ Styles]", fmt,
        # BorderStyle 3: the outline colour is an opaque box behind the text;
        # alpha 0x50 leaves the picture faintly visible through it.
        f"Style: Caption,Inter SemiBold,{style['size']},&H00FFFFFF,&H00FFFFFF,&H50101214,"
        f"&H00000000,0,0,0,0,100,100,0,0,3,{style['box']},0,2,{style['margin_h']},"
        f"{style['margin_h']},{style['margin_v']},1",
        f"Style: Title,Inter SemiBold,{title},{title_colour},{title_colour},&H00000000,"
        f"&H00000000,0,0,0,0,100,100,0,0,1,0,0,8,40,40,0,1",
        f"Style: Sub,Inter Medium,{sub},{sub_colour},{sub_colour},&H00000000,"
        f"&H00000000,0,0,0,0,100,100,0,0,1,0,0,8,40,40,0,1",
        "", "[Events]",
        "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text",
        *events, "",
    ])


def caption_events(steps: list[dict], spans: dict[int, tuple[float, float]]) -> list[str]:
    events = []
    for i in sorted(spans):
        begin, end = spans[i]
        events.append(f"Dialogue: 2,{ass_time(begin)},{ass_time(end)},Caption,,0,0,0,,"
                      f"{ass_text(steps[i]['caption'])}")
    return events


def card_events(out: tuple[int, int], lines: list[tuple[str, str]], top: float) -> list[str]:
    """Centred lines from `top` (a fraction of the height) down: (style, text)."""
    width, height = out
    y = round(height * top)
    events = []
    for style, text in lines:
        events.append(f"Dialogue: 1,{ass_time(0)},{ass_time(CARD)},{style},,0,0,0,,"
                      f"{{\\an8\\pos({width // 2},{y})}}{ass_text(text)}")
        y += round(min(width, height) * (0.11 if style == "Title" else 0.07))
    return events
