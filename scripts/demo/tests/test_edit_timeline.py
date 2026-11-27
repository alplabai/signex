"""Edit pass timeline and camera (#2437). No display, no ffmpeg."""

import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import edit_story  # noqa: E402
import edit_timeline as tl  # noqa: E402

START = 1000.0


def step(t0, t1, caption="Add a part", hold=2.5, visual=True):
    return {"caption": caption, "t0": START + t0, "t1": START + t1, "hold": hold, "visual": visual}


class Timeline(unittest.TestCase):
    def test_the_start_and_idle_gaps_are_cut(self):
        steps = [step(10, 10.2), step(20, 20.3)]
        parts = tl.timeline(steps, START, 40)
        self.assertAlmostEqual(parts[0]["from"], 10 - tl.LEAD)
        holds = [p for p in parts if p["kind"] == "hold"]
        for p in holds:
            self.assertLessEqual(p["to"] - p["from"], tl.READ_MAX + 1e-9)
        # 10 s between the steps become a couple of seconds
        self.assertLess(tl.length(parts), 2 * (tl.LEAD + 0.3 + tl.SETTLE + tl.READ_MAX))

    def test_a_long_action_is_sped_up_one_and_a_half_to_two_times(self):
        parts = tl.timeline([step(5, 6.0)], START, 40)
        self.assertEqual(parts[0]["speed"], tl.SPEED_MIN)
        parts = tl.timeline([step(5, 8.0)], START, 40)
        self.assertEqual(parts[0]["speed"], tl.SPEED_MAX)
        parts = tl.timeline([step(5, 5.3)], START, 40)
        self.assertEqual(parts[0]["speed"], 1.0)

    def test_a_very_long_action_loses_its_middle(self):
        parts = tl.timeline([step(5, 5.4), step(10, 22, "Route the net")], START, 40)
        action = [p for p in parts if p["step"] == 1 and p["kind"] == "action"]
        self.assertEqual(len(action), 2)
        shown = sum((p["to"] - p["from"]) / p["speed"] for p in action)
        self.assertAlmostEqual(shown, tl.ACTION_CAP)
        self.assertLess(action[0]["to"], action[1]["from"])

    def test_a_querys_wait_is_dead_time(self):
        parts = tl.timeline([step(5, 15, "Electrical rules check", visual=False)], START, 40)
        action = [p for p in parts if p["kind"] == "action"][0]
        self.assertAlmostEqual(action["from"], 15 - tl.QUERY_KEEP)

    def test_every_caption_stays_two_seconds_even_with_little_still_time(self):
        # 0.3 s of still picture between the steps: the hold is stretched
        steps = [step(5, 5.1, "Save"), step(5.1 + tl.SETTLE + 0.3 + tl.LEAD, 7, "Next")]
        parts = tl.timeline(steps, START, 40)
        spans = tl.step_spans(parts)
        self.assertGreaterEqual(spans[0][1] - spans[0][0], tl.CAPTION_MIN - 1e-9)
        hold = [p for p in parts if p["step"] == 0 and p["kind"] == "hold"][0]
        self.assertLess(hold["speed"], 1.0)

    def test_a_story_of_twelve_short_steps_lasts_twenty_to_thirty_seconds(self):
        steps = [step(5 + 4 * k, 5.3 + 4 * k, "Wire the connector to the resistor")
                 for k in range(12)]
        length = tl.length(tl.timeline(steps, START, 80))
        self.assertGreaterEqual(length, 20)
        self.assertLessEqual(length, 30)

    def test_parts_never_overlap_and_out_times_add_up(self):
        steps = [step(5, 5.2), step(5.5, 9.0), step(9.2, 9.3, visual=False), step(15, 15.1)]
        parts = tl.timeline(steps, START, 30)
        for a, b in zip(parts, parts[1:]):
            self.assertLessEqual(a["to"], b["from"] + 1e-9)
            self.assertAlmostEqual(a["out_end"], b["out"])
        spans = tl.step_spans(parts)
        self.assertEqual(sorted(spans), [0, 1, 2, 3])

    def test_the_caption_is_up_long_enough_to_read(self):
        mid = "Wire the connector to the resistor, pin to pin"
        self.assertAlmostEqual(tl.hold_for({"caption": mid}, 1.0), len(mid) / tl.READ_CPS - 1.0)
        long = "Add a 470 R resistor between them; parts are numbered as they are placed"
        self.assertEqual(tl.hold_for({"caption": long}, 1.0), tl.READ_MAX - 1.0)
        self.assertEqual(tl.hold_for({"caption": "Save"}, 0.4), tl.CAPTION_MIN - 0.4)
        self.assertEqual(tl.hold_for({"caption": "Save"}, 3.0), tl.HOLD_MIN)


class Camera(unittest.TestCase):
    def evaluate(self, expr, t):
        """Evaluate a generated ffmpeg expression in Python."""
        py = expr.replace("(on/30)", f"({t * 30}/30)")
        py = re.sub(r"\bif\(", "_if(", py)
        py = re.sub(r"\blt\(", "_lt(", py)
        return eval(py, {"_if": lambda c, a, b: a if c else b, "_lt": lambda a, b: a < b})

    def test_the_camera_eases_between_crops_and_holds_them(self):
        keys = [(0.0, 0.7, (640, 360, 720)), (3.0, 3.7, (400, 300, 300))]
        expr = tl.piecewise(keys, 2, "(on/30)")
        self.assertAlmostEqual(self.evaluate(expr, 0.0), 720)
        self.assertAlmostEqual(self.evaluate(expr, 2.0), 720)
        self.assertAlmostEqual(self.evaluate(expr, 3.35), 510, delta=0.01)  # halfway
        self.assertAlmostEqual(self.evaluate(expr, 3.7), 300)
        self.assertAlmostEqual(self.evaluate(expr, 10), 300)

    def test_a_crop_that_does_not_change_adds_no_move(self):
        spans = {0: (0, 2), 1: (2, 4), 2: (4, 6)}
        crops = [(1, 1, 1), (1, 1, 1), (2, 2, 2)]
        self.assertEqual([k[0] for k in tl.camera_keys(spans, crops)], [0, 4])

    def test_the_phone_frame_is_letterboxed_to_its_aspect(self):
        padded, offset = tl.letterbox((1280, 720), 1080 / 1350)
        self.assertEqual(padded, (1280, 1600))
        self.assertEqual(offset, (0, 440))
        self.assertEqual(tl.letterbox((1280, 720), 16 / 9), ((1280, 720), (0, 0)))

    def test_zoompan_is_one_filter_with_quoted_expressions(self):
        f = tl.zoompan_filter([(0, 0.7, (640, 360, 720))], (1280, 720), (0, 0), (1280, 720))
        self.assertTrue(f.startswith("zoompan=z='"))
        # no unquoted ':' or ',' inside an expression
        for value in re.findall(r"'([^']*)'", f):
            self.assertNotIn(":", value)


class Captions(unittest.TestCase):
    def test_captions_scale_with_the_output(self):
        land = tl.caption_style((1280, 720))
        phone = tl.caption_style((1080, 1350))
        self.assertGreater(phone["size"], land["size"])
        self.assertGreaterEqual(land["size"], 40)

    def test_a_long_phone_caption_wraps_inside_one_box(self):
        font = tl.ttf_metrics.load(str(tl.CAPTION_FONT))
        self.assertIsNotNone(font)
        out = (1080, 1350)
        text = "Place a two-pin connector and a green LED from the stock library"
        box = tl.caption_box(text, out, font)
        self.assertGreater(len(box["lines"]), 1)
        size = tl.caption_style(out)["size"]
        widest = max(font.width(line, size) for line in box["lines"])
        self.assertGreaterEqual(box["w"], widest)
        self.assertEqual(box["h"], len(box["lines"]) * size + 2 * tl.caption_style(out)["pad_v"])
        self.assertAlmostEqual(box["x"] + box["w"] / 2, out[0] / 2, delta=1)
        self.assertLessEqual(box["x"] + box["w"], out[0])

    def test_each_caption_is_one_box_event_and_one_text_event(self):
        steps = [{"caption": "Place a two-pin connector and a green LED from the stock library"}]
        for theme in ("graphite_light", "graphite_dark"):
            events = tl.caption_events(steps, {0: (1.0, 3.0)}, (1080, 1350), theme)
            self.assertEqual(len(events), 2)
            self.assertIn("\\p1", events[0])
            self.assertIn("\\N", events[1])
        dark = tl.caption_events(steps, {0: (1.0, 3.0)}, (1280, 720), "graphite_dark")[0]
        self.assertIn("\\bord1.5", dark)  # the light edge that reads on the dark canvas

    def test_the_font_widths_are_the_fonts_own(self):
        font = tl.ttf_metrics.load(str(tl.CAPTION_FONT))
        self.assertGreater(font.width("WWWW", 40), font.width("iiii", 40) * 2)
        self.assertEqual(tl.ttf_metrics.wrap(font, "a b", 40, 10_000), ["a b"])

    def test_caption_text_cannot_inject_override_tags(self):
        self.assertEqual(tl.ass_text("a {\\b1} b"), "a (\\\\b1) b")


class ChangedBox(unittest.TestCase):
    def test_the_largest_cluster_wins_over_a_stray_mark(self):
        cells = {(10, 10): 50, (10, 11): 60, (11, 11): 40, (0, 0): 30}
        self.assertEqual(edit_story.largest_cluster(cells), {(10, 10), (10, 11), (11, 11)})

    def test_cells_one_block_apart_join(self):
        cells = {(5, 5): 10, (5, 7): 10}
        self.assertEqual(len(edit_story.largest_cluster(cells)), 2)


if __name__ == "__main__":
    unittest.main()
