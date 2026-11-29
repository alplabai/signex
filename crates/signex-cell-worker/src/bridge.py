# The Python half of the notebook cell worker. `prepare` runs before the
# sandbox closes and loads what a cell may use: NumPy, Matplotlib (SVG)
# and pint, and the `signex` module that hands the cell its schematic
# values. `execute` runs the cell under the sandbox and returns its
# result as the JSON of `signex_notebook::cell::RunOutput`.
#
# Nothing here is a wall: the audit hook and the OS limits are. A cell can
# reach this module and change what it reports about itself, nothing more.

import contextlib
import io
import json
import os
import sys
import time
import traceback
import types

import _signex_worker

CELL_FILE = "<cell>"

# The stack of each thread a cell starts (see `prepare`): deep enough for
# Python's default recursion limit, small enough that 64 of them fit.
CELL_THREAD_STACK = 1 << 20

# The unit names of `signex_notebook::cell::Unit`, as pint names them.
UNITS = {
    "ohm": "ohm",
    "farad": "farad",
    "henry": "henry",
    "hertz": "hertz",
    "volt": "volt",
    "ampere": "ampere",
    "watt": "watt",
    "second": "second",
    "one": "dimensionless",
}


class OutputLimitError(Exception):
    """The cell printed past its limit."""


class _Capped(io.TextIOBase):
    """What the cell prints, up to `cap` bytes of UTF-8."""

    def __init__(self, cap):
        super().__init__()
        self.cap = cap
        self.size = 0
        self.parts = []

    def writable(self):
        return True

    def write(self, text):
        text = str(text)
        size = len(text.encode("utf-8", "replace"))
        if self.size + size > self.cap:
            room = self.cap - self.size
            kept = text.encode("utf-8", "replace")[:room].decode("utf-8", "ignore")
            self.parts.append(kept)
            self.size = self.cap
            raise OutputLimitError(
                "the cell printed more than %d bytes; the rest was cut" % self.cap
            )
        self.parts.append(text)
        self.size += size
        return len(text)

    def text(self):
        return "".join(self.parts)


def _signex_module(inputs, registry, reads):
    module = types.ModuleType("signex")
    module.units = registry

    def value_of(entry):
        quantity = entry.get("quantity")
        if quantity is not None:
            unit = UNITS.get(quantity.get("unit"), "dimensionless")
            return registry.Quantity(quantity["magnitude"], unit)
        return entry.get("written")

    def read(designator, field):
        for entry in inputs:
            if entry["designator"] == designator and entry["field"] == field:
                if entry not in reads:
                    reads.append(entry)
                if entry.get("written") is None:
                    what = "a value" if field["field"] == "value" else field["name"]
                    raise LookupError("%s has no %s in the schematic" % (designator, what))
                return value_of(entry)
        raise LookupError(
            "%s is read with a name the notebook cannot see before the run; "
            'write it as component("%s")' % (designator, designator)
        )

    class Component:
        def __init__(self, designator):
            self.designator = designator

        @property
        def value(self):
            return read(self.designator, {"field": "value"})

        def param(self, name):
            return read(self.designator, {"field": "param", "name": str(name)})

    def component(designator):
        return Component(str(designator))

    module.component = component
    module.Component = Component
    return module


# The extension modules a cell may import, loaded before the sandbox
# closes: once it does, no code is mapped executable (W^X, seccomp), so an
# extension module not loaded here cannot load in a cell. The sandbox's own
# refused modules (ctypes, sqlite3, ...) are not here.
PRELOADED = (
    "array", "binascii", "bisect", "cmath", "collections", "csv", "datetime",
    "decimal", "fractions", "hashlib", "heapq", "itertools", "json", "math",
    "operator", "pickle", "random", "re", "statistics", "string", "struct",
    "textwrap", "unicodedata", "zlib", "bz2", "lzma", "contextvars", "queue",
    "xml.etree.ElementTree", "numpy.fft", "numpy.linalg", "numpy.random",
    "numpy.polynomial", "matplotlib.backends.backend_svg",
)


def _preload():
    import importlib

    for name in PRELOADED:
        try:
            importlib.import_module(name)
        except ImportError:
            pass


def _join_start_up_threads():
    """Wait for the threads the start-up left (Matplotlib's font-cache
    timer, cancelled once the cache is built): Landlock holds the thread
    that closes the sandbox and the threads started after it, so the
    worker closes it with only this thread left, and refuses otherwise."""
    import threading

    for thread in threading.enumerate():
        if thread is not threading.main_thread():
            thread.join(timeout=5)


def prepare(request_json):
    """Load the libraries and the `signex` module; nothing of the cell
    runs here."""
    request = json.loads(request_json)
    _pin_matplotlibrc()
    import numpy  # noqa: F401
    import matplotlib

    matplotlib.use("svg")
    import matplotlib.pyplot  # noqa: F401
    import pint

    _preload()
    _join_start_up_threads()

    registry = pint.UnitRegistry()
    reads = []
    sys.modules["signex"] = _signex_module(request["inputs"], registry, reads)
    state = {"request": request, "code": None, "reads": reads, "error": None}
    try:
        state["code"] = compile(request["source"], CELL_FILE, "exec")
    except SyntaxError as wrong:
        state["error"] = {
            "error": "raised",
            "line": wrong.lineno,
            "kind": "SyntaxError",
            "message": str(wrong.msg),
        }
    # A cell's threads get 1 MiB of stack each, not glibc's 8 MiB, and share
    # one malloc arena (MALLOC_ARENA_MAX=1, set by the app): the 1 GiB
    # address space then holds the libraries (~140 MiB) and the 64 threads
    # a cell may start (~70 MiB), so the cap, not the memory, stops the 65th.
    import threading

    threading.stack_size(CELL_THREAD_STACK)
    # The start-up ran in an empty folder of the app's; the cell runs in
    # its project, where its relative paths are taken from.
    _source_imports_only()
    os.chdir(request["roots"]["project"])
    return state


def _source_imports_only():
    """From the cell on, Python imports source only: no bytecode a project
    ships (`__pycache__/*.pyc`, a sourceless `.pyc`) and no zip archive
    takes the place of the source the person can read, wherever it is on
    `sys.path` (review of the 2026-11-28 rulings, M2). With no cache tag
    importlib neither looks up nor writes bytecode at all (stronger than a
    `pycache_prefix`, which would still read from it); the path hooks keep
    the source and extension loaders only (extensions load only through
    the hook's own rules). The runtime's own modules were loaded before."""
    import importlib.machinery as machinery

    sys.dont_write_bytecode = True
    sys.implementation.cache_tag = None
    sys.pycache_prefix = os.getcwd()
    sys.path_hooks[:] = [
        machinery.FileFinder.path_hook(
            (machinery.ExtensionFileLoader, machinery.EXTENSION_SUFFIXES),
            (machinery.SourceFileLoader, machinery.SOURCE_SUFFIXES),
        )
    ]
    sys.path_importer_cache.clear()


def _pin_matplotlibrc():
    """Matplotlib reads the first `matplotlibrc` of the working folder,
    `$MATPLOTLIBRC` and `$MPLCONFIGDIR`, and evaluates some of its values:
    point it at the runtime's own, which comes with the verified runtime
    (review 3, blocker 1)."""
    import importlib.util

    spec = importlib.util.find_spec("matplotlib")
    folder = spec.submodule_search_locations[0]
    os.environ["MATPLOTLIBRC"] = os.path.join(folder, "mpl-data", "matplotlibrc")


def _cell_line(error):
    line = None
    for frame, number in traceback.walk_tb(error.__traceback__):
        if frame.f_code.co_filename == CELL_FILE:
            line = number
    return line


def _error_of(error):
    refusal = _signex_worker.take_refusal()
    line = _cell_line(error)
    if refusal is not None:
        return {"error": "refused", "line": line or 0, "refusal": json.loads(refusal)}
    return {
        "error": "raised",
        "line": line,
        "kind": type(error).__name__,
        "message": str(error),
    }


def _figures(limits):
    import matplotlib.pyplot as plt

    figures = []
    for number in plt.get_fignums()[: limits["figures"] + 1]:
        figure = plt.figure(number)
        buffer = io.BytesIO()
        figure.savefig(buffer, format="svg")
        title = figure._suptitle.get_text() if figure._suptitle is not None else ""
        figures.append({"svg": buffer.getvalue().decode("utf-8"), "caption": title})
    plt.close("all")
    return figures


def execute(state):
    """Run the cell, under the sandbox, and give its result."""
    request = state["request"]
    limits = request["limits"]
    printed = _Capped(limits["text_bytes"])
    namespace = {"__name__": "__cell__", "__builtins__": __builtins__}
    error = state["error"]
    started = time.monotonic()
    if state["code"] is not None:
        try:
            with contextlib.redirect_stdout(printed), contextlib.redirect_stderr(printed):
                exec(state["code"], namespace)
        except BaseException as raised:  # the cell's own SystemExit too
            error = _error_of(raised)
    figures = []
    try:
        figures = _figures(limits)
    except BaseException as raised:
        error = error or _error_of(raised)
    output = {
        "stdout": printed.text(),
        "figures": figures,
        "duration_ms": int((time.monotonic() - started) * 1000),
        "reads": state["reads"],
    }
    if error is not None:
        output["error"] = error
    return json.dumps(output)
