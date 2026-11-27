"""Story: panelization. The routed microcontroller breakout from the test
corpus is arrayed into a manufacturing panel: copies with mouse bites, then
three columns, then V-score lines, the panel read back, each a catalog
command on the named board (docs/PANELISATION.md)."""

from demo_lib import REPO

TITLE = "Panelization"
SOURCE = REPO / "crates/signex-types/tests/corpus/pcb/real/mcu-breakout-tqfp32.snxprj"


def prepare(ctx):
    project = ctx.copy_project(SOURCE, ctx.work / "mcu-breakout")
    ctx.show(project, project.with_suffix(".snxpcb"))


def layout(result) -> dict:
    return (result.get("data") or {}).get("layout") or {}


def plural(count, word, many=None):
    return f"{count} {word if count == 1 else many or word + 's'}"


def panelized(result):
    lay = layout(result)
    return (f"Panelize the board: {plural(lay.get('copies', 0), 'copy', 'copies')}, "
            f"{plural(lay.get('bite_holes', 0), 'mouse-bite hole')}")


def columns(result):
    lay = layout(result)
    return f"Three columns: {lay.get('copies', 0)} copies on the panel"


def scored(result):
    lay = layout(result)
    return f"V-score lines instead of mouse bites: {plural(lay.get('v_scores', 0), 'line')}"


def summary(result):
    lay = layout(result)
    width, height = lay.get("width_mm", 0), lay.get("height_mm", 0)
    return (f"The panel: {width:.0f} x {height:.0f} mm, "
            f"{plural(lay.get('fiducials', 0), 'fiducial')}, "
            f"{plural(lay.get('tooling_holes', 0), 'tooling hole')}")


def run(ctx):
    board = str(ctx.project.with_suffix(".snxpcb"))
    ctx.step("A routed two-layer microcontroller breakout", hold=2.0)
    ctx.step("Frame the board", lambda: ctx.window("zoom_to_fit"), hold=1.5)
    ctx.step(panelized, lambda: ctx.ask("panelize_board", document=board))
    ctx.step("Frame the whole panel", lambda: ctx.window("zoom_to_fit"), hold=1.5)
    ctx.step(
        columns,
        lambda: ctx.ask("set_board_panel", document=board, field="columns", value="3"),
        highlight=True,
    )
    ctx.step(
        scored,
        lambda: ctx.ask("set_board_panel", document=board, field="separation", value="v_score"),
    )
    ctx.step("Frame the panel again", lambda: ctx.window("zoom_to_fit"), hold=1.5)
    ctx.step(summary, lambda: ctx.ask("board_panel", document=board), hold=3.0, visual=False)
    ctx.step("Save", lambda: ctx.ask("save_document", document=board), visual=False)
