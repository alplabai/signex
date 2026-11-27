"""Story: assembly variants. The LED indicator gets a variant that leaves
the LED off the board and changes the resistor's value; made active, the
sheet crosses the LED out; the variant is compared with the base design and
its BOM read, each a catalog command (docs/PROJECT_TAB.md, the Variants
section)."""

from led_circuit import STEPS

TITLE = "Assembly variants"
VARIANT = "No LED"


def prepare(ctx):
    project = ctx.new_project(ctx.work / "led-indicator", "led-indicator")
    sheet = project.with_suffix(".snxsch")

    def draw(c):
        for _caption, edits in STEPS:
            c.edit(sheet, *edits)
        c.ask("save_document", document=str(sheet))

    ctx.headless(project, [project, sheet], draw)
    ctx.show(project, sheet)


def plural(count, word):
    return f"{count} {word}{'' if count == 1 else 's'}"


def compared(result):
    parts = result["data"].get("parts", [])
    return f"Against the base design: {plural(len(parts), 'part')} differ"


def bom(result):
    data = result["data"]
    lines = data.get("lines", [])
    return f"The variant's BOM: {plural(len(lines), 'line')}, {data.get('parts', 0)} parts fitted"


def run(ctx):
    # The project_* edits and the variant queries take any document of the
    # project; the sheet is named, since the gate refuses the project file
    # for some of them.
    doc = str(ctx.project.with_suffix(".snxsch"))
    ctx.step("The LED indicator, framed", lambda: ctx.window("zoom_to_fit"), hold=1.5)
    ctx.step(
        f"Add an assembly variant: {VARIANT}",
        lambda: ctx.ask("project_add_variant", document=doc, name=VARIANT),
        visual=False,
    )
    ctx.step(
        "In it the LED is not fitted",
        lambda: ctx.ask("project_set_variant_fit", document=doc, variant=VARIANT,
                        designator="D1", fitted=False),
        visual=False,
    )
    ctx.step(
        "and R1 takes 1 k",
        lambda: ctx.ask("project_set_variant_override", document=doc, variant=VARIANT,
                        designator="R1", field="Value", value="1k"),
        visual=False,
    )
    ctx.step(
        "Make it the active variant: the sheet crosses the LED out",
        lambda: ctx.ask("project_set_active_variant", document=doc, name=VARIANT),
        highlight=True,
    )
    ctx.step(compared, lambda: ctx.ask("compare_variants", document=doc), visual=False)
    ctx.step(bom, lambda: ctx.ask("variant_bom", document=doc), hold=3.0, visual=False)
    ctx.step(
        "Back to the base design",
        lambda: ctx.ask("project_set_active_variant", document=doc, name="Base"),
    )
