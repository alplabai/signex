"""Overview reel plan, highlight pick and story order (#2437). No display."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import drive_story  # noqa: E402
import edit_story  # noqa: E402
import reel  # noqa: E402


def edit(name, length, span):
    return {"name": name, "title": name.title(), "length": length, "highlight_span": span}


class Plan(unittest.TestCase):
    def test_a_clip_starts_just_before_the_highlight(self):
        plan = reel.plan_clips([edit("a", 25.0, [10.0, 12.0])], clip=6.0)[0]
        self.assertAlmostEqual(plan["start"], 10.0 - reel.BEFORE)
        self.assertEqual(plan["duration"], 6.0)

    def test_a_late_highlight_is_moved_back_to_fit_the_cut(self):
        plan = reel.plan_clips([edit("a", 25.0, [23.0, 25.0])], clip=6.0)[0]
        self.assertAlmostEqual(plan["start"], 19.0)

    def test_a_cut_shorter_than_the_clip_is_used_whole(self):
        plan = reel.plan_clips([edit("a", 4.0, [1.0, 2.0])], clip=6.0)[0]
        self.assertEqual((plan["start"], plan["duration"]), (0.0, 4.0))

    def test_eight_stories_make_a_reel_of_about_a_minute(self):
        plans = reel.plan_clips([edit(str(k), 25.0, [8.0, 10.0]) for k in range(8)])
        total = 2 * reel.REEL_CARD + sum(p["duration"] for p in plans)
        self.assertGreaterEqual(total, 50)
        self.assertLessEqual(total, 90)


class Highlight(unittest.TestCase):
    def test_the_marked_step_wins(self):
        steps = [{}, {"highlight": True}, {}]
        self.assertEqual(edit_story.highlight_step(steps, [None, None, [0, 0, 1, 1]]), 1)

    def test_else_the_last_step_with_a_focus_rect(self):
        steps = [{}, {}, {}]
        self.assertEqual(edit_story.highlight_step(steps, [[0, 0, 1, 1], [0, 0, 1, 1], None]), 1)


class Order(unittest.TestCase):
    def test_every_story_file_is_recorded_once(self):
        order = drive_story.story_order()
        files = sorted(p.stem for p in (Path(drive_story.__file__).parent / "stories").glob("*.py"))
        self.assertEqual(sorted(order), files)
        self.assertEqual(order[:2], ["schematic-capture", "board-layout"])

    def test_every_story_marks_one_highlight(self):
        stories = Path(drive_story.__file__).parent / "stories"
        for path in stories.glob("*.py"):
            self.assertIn("highlight=", path.read_text(), path.name)


if __name__ == "__main__":
    unittest.main()
