"""Story: Block Diagram. A three-sheet hierarchy from the test corpus gets a
block diagram file generated for it; the story then draws the system on it:
blocks for the input, the regulator and the MCU, their ports, the power and
signal links between them, and a group, each a catalog command on the named
diagram. The block diagram commands are in the catalog and on the agent
channel (#2796, #2968), so the story records with the others."""

from demo_lib import REPO

TITLE = "Block Diagram"

CORPUS = REPO / "crates/signex-types/tests/corpus"
SOURCE = CORPUS / "project/hierarchical-three-sheets.snxprj"
SHEETS = [
    "hierarchy-root-two-children.snxsch",
    "hierarchy-nested-middle.snxsch",
    "hierarchy-child-leaf.snxsch",
]
# The blocks drawn: name, function, top-left corner and rails.
BLOCKS = [
    ("USB-C Input", "5 V in, ESD", [10, 40], "VBUS"),
    ("LDO 3.3 V", "Linear regulator", [70, 40], "VBUS,+3V3"),
    ("MCU", "Microcontroller", [130, 40], "+3V3"),
]


def prepare(ctx):
    project = ctx.copy_project(SOURCE, ctx.work / "hierarchy")
    sheets = [project.parent / sheet for sheet in SHEETS]
    for sheet in SHEETS:
        ctx.copy_file(CORPUS / "schematic" / sheet, project.parent / sheet)

    def generate(c):
        # The corpus sheets predate document ids (their id is the nil uuid),
        # and generate refuses a sheet without one (#3149). A sheet opened
        # gets an id in memory; saving it writes the id into the copy, so
        # every block links to its sheet. The repository's files are not
        # touched.
        for sheet in sheets:
            c.ask("save_document", document=str(sheet))
        c.ask("generate_block_diagram", document=str(project))

    ctx.headless(project, [project, *sheets], generate)
    ctx.show(project, project.with_suffix(".snxblk"))


def counted(result):
    diagram = result["data"]["diagram"]
    blocks = len(diagram.get("blocks", []))
    links = len(diagram.get("connections", []))
    return f"{blocks} blocks and {links} connections"


def run(ctx):
    doc = str(ctx.project.with_suffix(".snxblk"))
    ctx.step("The project's block diagram, ready to draw on", hold=2.0)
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
                size=[40, 25],
                rails=rails,
            ),
        )
        block = added["data"]["block"]
        ids[name] = block["id"] if isinstance(block, dict) else block
    # No Fit step: `zoom_to_fit` acts on a schematic or a board and is
    # refused on the block diagram tab, and the catalog has no fit of its
    # own for a diagram. The tab's camera at zoom 1 already fits the whole
    # diagram (block_diagram/canvas.rs, `Fit`), so the blocks stay framed.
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
