"""Window geometry rule and size check (#2437). No display needed:
python3 -m unittest discover -s scripts/demo/tests"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import demo_window  # noqa: E402

XWININFO = """
xwininfo: Window id: 0x5a3 (the root window) (has no name)

  Root window id: 0x5a3 (the root window) (has no name)
  Parent window id: 0x0 (none)
     2 children:
     0x200003 (has no name): ()  10x10+-100+-100  +-100+-100
     0x200001 "Signex 0.9": ("signex" "signex")  1919x1080+0+0  +0+0
"""


class GeometryRule(unittest.TestCase):
    def test_the_window_is_the_screen_divided_by_the_scale(self):
        self.assertEqual(demo_window.logical_size((1920, 1080), 1.25), (1536, 864))
        self.assertEqual(demo_window.logical_size((1280, 720), 1.5), (853, 480))
        self.assertEqual(demo_window.logical_size((1920, 1080), 1.0), (1920, 1080))

    def test_the_drawn_window_never_exceeds_the_screen(self):
        for scale in (0.8, 0.9, 1.1, 1.25, 1.3, 1.5, 1.75, 2.0):
            for screen in ((1920, 1080), (1280, 720), (1366, 768)):
                try:
                    w, h = demo_window.logical_size(screen, scale)
                except ValueError:
                    continue
                self.assertLessEqual(w * scale, screen[0] + 1e-6)
                self.assertLessEqual(h * scale, screen[1] + 1e-6)
                # and is no more than one logical pixel short of it
                self.assertGreater((w + 1) * scale, screen[0])

    def test_a_scale_the_app_would_clamp_is_refused(self):
        with self.assertRaises(ValueError):
            demo_window.logical_size((1920, 1080), 2.5)
        with self.assertRaises(ValueError):
            demo_window.logical_size((1920, 1080), 0.5)

    def test_a_window_below_the_app_minimum_is_refused(self):
        with self.assertRaises(ValueError):
            demo_window.logical_size((1024, 600), 2.0)

    def test_the_record_matches_the_app_format(self):
        record = demo_window.geometry_record((1280, 720), 1.5)
        self.assertEqual(record["version"], 1)
        self.assertEqual((record["width"], record["height"]), (853, 480))
        self.assertFalse(record["maximized"])


class SizeCheck(unittest.TestCase):
    def test_the_main_window_is_found_by_name(self):
        window = demo_window.main_window(demo_window.parse_children(XWININFO))
        self.assertEqual(window["id"], "0x200001")
        self.assertEqual(window["size"], (1919, 1080))

    def test_a_window_that_fits_passes(self):
        window = demo_window.main_window(demo_window.parse_children(XWININFO))
        self.assertIsNone(demo_window.fit_problem(window, (1920, 1080)))

    def test_a_window_larger_than_the_screen_fails(self):
        window = {"size": (2400, 1350), "pos": (0, 0)}
        self.assertIn("larger", demo_window.fit_problem(window, (1920, 1080)))

    def test_a_window_reaching_past_the_edge_fails(self):
        window = {"size": (1280, 720), "pos": (10, 0)}
        self.assertIn("reaches past", demo_window.fit_problem(window, (1280, 720)))


if __name__ == "__main__":
    unittest.main()
