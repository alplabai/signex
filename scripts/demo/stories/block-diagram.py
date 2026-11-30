"""Story: Block Diagram. A new project gets an empty block diagram, and the
story draws the system on it: blocks for the input, the regulator and the
MCU, their ports, the power and signal links between them, and a group,
each a catalog command on the named diagram (#2796).

The diagram starts empty on purpose. The tab's view fits the diagram's
extent until the first edit, and then holds the box it fitted, so an edit
never moves the view (core/block_diagram_editor.rs, `Camera::hold`). An
empty diagram is fitted as the box (0, 0)-(120, 80) mm; every block below
lies inside it, so the whole drawing stays in view. A diagram generated
from a hierarchy fits its own blocks instead, and blocks added beside them
fall off the view: the agent channel has no Fit for the diagram tab
(`zoom_to_fit` acts on a schematic or a board)."""

TITLE = "Block Diagram"
DIAGRAM = "system"
# The view an empty diagram holds, mm: (x, y, width, height).
EMPTY_VIEW = (0.0, 0.0, 120.0, 80.0)
SIZE = [30, 20]
# The blocks drawn: name, function, top-left corner and rails. Each, with
# its group frame, lies inside EMPTY_VIEW.
BLOCKS = [
    ("USB-C Input", "5 V in, ESD", [5, 30], "VBUS"),
    ("LDO 3.3 V", "Linear regulator", [45, 30], "VBUS,+3V3"),
    ("MCU", "Microcontroller", [85, 30], "+3V3"),
]
# The group frame's margin around its blocks (signex-types, GROUP_MARGIN_MM).
GROUP_MARGIN = 5.0


def prepare(ctx):
    project = ctx.new_project(ctx.work / "system", "system")
    diagram = project.parent / f"{DIAGRAM}.snxblk"

    def new_diagram(c):
        # new_block_diagram opens it unsaved; the save writes the file the
        # window opens at start.
        c.ask("new_block_diagram", name=DIAGRAM)
        c.ask("save_document", document=str(diagram))

    ctx.headless(project, [project], new_diagram)
    ctx.show(project, diagram)


def counted(result):
    diagram = result["data"]["diagram"]
    blocks = len(diagram.get("blocks", []))
    links = len(diagram.get("connections", []))
    return f"{blocks} blocks and {links} connections"


def run(ctx):
    doc = str(ctx.project.parent / f"{DIAGRAM}.snxblk")
    ctx.step("A new project's block diagram, ready to draw on", hold=2.0)
    ids = {}
    for name, function, at, rails in BLOCKS:
        added = ctx.step(
            f"Add a block: {name}",
            lambda name=name, function=function, at=at, rails=rails: ctx.ask(
                "block_add",
                document=doc,
                name=name,
                function=function,
                at=at,
                size=SIZE,
                rails=rails,
            ),
        )
        block = added["data"]["block"]
        ids[name] = block["id"] if isinstance(block, dict) else block
    for block, side, port, direction in [
        ("USB-C Input", "right", "VBUS", "output"),
        ("LDO 3.3 V", "left", "VIN", "input"),
        ("LDO 3.3 V", "right", "VOUT", "output"),
        ("MCU", "left", "VDD", "input"),
    ]:
        ctx.step(
            f"Give {block} a {port} port",
            lambda block=block, side=side, port=port, direction=direction: ctx.ask(
                "block_port_add",
                document=doc,
                block=ids[block],
                name=port,
                side=side,
                direction=direction,
            ),
            hold=1.5,
        )
    for source, target, interface, label in [
        ("USB-C Input", "LDO 3.3 V", "power", "VBUS"),
        ("LDO 3.3 V", "MCU", "power", "+3V3"),
        ("USB-C Input", "MCU", "usb", "USB D+/D-"),
    ]:
        ctx.step(
            f"Link {source} to {target}: {label}",
            lambda source=source, target=target, interface=interface, label=label: ctx.ask(
                "block_link",
                document=doc,
                to=ids[target],
                interface=interface,
                label=label,
                **{"from": ids[source]},
            ),
            highlight=label == "+3V3",
        )
    ctx.step(
        "Group the power path",
        lambda: ctx.ask(
            "block_group",
            document=doc,
            name="Power",
            ids=f"{ids['USB-C Input']},{ids['LDO 3.3 V']}",
            color="#d0453a",
        ),
    )
    ctx.step(
        lambda r: f"The diagram now: {counted(r)}",
        lambda: ctx.ask("query_block_diagram", document=doc),
        hold=3.0,
        visual=False,
    )
