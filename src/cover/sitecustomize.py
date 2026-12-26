# Python imports a module of this name before the program, from a folder that `cargo riir coverage`
# puts in PYTHONPATH. It notes in $RIIR_COVER which lines of the original ran. The program does not
# change: only its time does. So nothing is imported here that the program could have its own of, no
# file stays open, and what a line belongs to is worked out later, by describe.py.
import os
import sys


def _riir_start(folder):
    opened, write, close, realpath = os.open, os.write, os.close, os.path.realpath
    how = os.O_WRONLY | os.O_CREAT | os.O_APPEND
    with open(os.path.join(folder, "roots"), encoding="utf-8") as f:
        roots = f.read().split("\n")
    notes = os.path.join(folder, "py-%d" % os.getpid())
    executable = sys.executable or ""

    def tell(what, number, text):
        """Written at once, so a program that is killed keeps it, and closed at once: a program can
        close what it did not open, and open its own file with that number."""
        try:
            out = opened(notes, how, 0o600)
            try:
                write(out, ("%s\t%d\t%s\n" % (what, number, text)).encode("utf-8", "surrogateescape"))
            finally:
                close(out)
        except OSError:
            pass

    tell("E", 0, executable)
    files = {}

    def inside(path):
        return any(path == r or path.startswith(r + os.sep) for r in roots)

    def find(name):
        if name.startswith("<"):
            return None
        path = realpath(name)
        if not inside(path):
            return None
        return path

    def file_of(code):
        name = code.co_filename
        try:
            return files[name]
        except KeyError:
            files[name] = None
            files[name] = found = find(name)
            return found

    def note(what, code, number):
        path = file_of(code)
        if path is not None:
            tell(what, number, path)

    monitoring = getattr(sys, "monitoring", None)
    if monitoring is not None:
        for tool in (1, 3, 4, 2, 5, 0):
            try:
                monitoring.use_tool_id(tool, "cargo riir coverage")
                break
            except ValueError:
                continue
        else:
            return

        def started(code, offset):
            if not code.co_name.startswith("<"):
                note("F", code, code.co_firstlineno)
            return monitoring.DISABLE

        def line(code, number):
            note("L", code, number)
            return monitoring.DISABLE

        events = monitoring.events
        monitoring.register_callback(tool, events.PY_START, started)
        monitoring.register_callback(tool, events.LINE, line)
        monitoring.set_events(tool, events.PY_START | events.LINE)
        return

    import atexit
    import threading

    seen = set()

    def once(what, code, number):
        key = (what, code.co_filename, number)
        if key not in seen:
            seen.add(key)
            note(what, code, number)

    def trace(frame, event, arg):
        code = frame.f_code
        if file_of(code) is None:
            return None
        if event == "call":
            if not code.co_name.startswith("<"):
                once("F", code, code.co_firstlineno)
        elif event == "line":
            once("L", code, frame.f_lineno)
        return trace

    def ended():
        if sys.gettrace() is not trace:
            tell("T", 0, "")

    # A program can take the place of who watches it. From 3.12 on, it cannot.
    atexit.register(ended)
    threading.settrace(trace)
    sys.settrace(trace)


def _riir_next():
    """The module of the same name that this one hides, if the machine has it."""
    here = os.path.dirname(os.path.abspath(__file__))
    sys.path[:] = [p for p in sys.path if os.path.abspath(p or ".") != here]
    del sys.modules["sitecustomize"]
    try:
        import sitecustomize  # noqa: F401
    except ImportError:
        sys.modules["sitecustomize"] = _riir_self


_riir_self = sys.modules["sitecustomize"]
_riir_next()
if os.environ.get("RIIR_COVER") and sys.version_info >= (3, 8):
    try:
        _riir_start(os.environ["RIIR_COVER"])
    except Exception:  # Not a reason for the program to stop.
        pass
