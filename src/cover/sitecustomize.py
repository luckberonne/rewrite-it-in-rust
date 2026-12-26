# Python imports a module of this name before the program, from a folder that `cargo riir coverage`
# puts in PYTHONPATH. It notes in $RIIR_COVER which lines of the original ran. The program does not
# change: only its time does.
import os
import sys


def _riir_start(folder):
    write, realpath = os.write, os.path.realpath
    with open(os.path.join(folder, "roots"), encoding="utf-8") as f:
        roots = f.read().split("\n")
    notes = os.path.join(folder, "py-%d" % os.getpid())
    # Each line is written when it runs for the first time: a program that is killed keeps them. A
    # process made by a fork goes on in the same file.
    out = os.open(notes, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600)
    os.set_inheritable(out, False)
    files = {}

    def inside(path):
        return any(path == r or path.startswith(r + os.sep) for r in roots)

    def find(name):
        if name.startswith("<"):
            return None
        path = realpath(name)
        if not inside(path):
            return None
        describe(path)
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
            try:
                write(out, ("%s\t%d\t%s\n" % (what, number, path)).encode("utf-8", "surrogateescape"))
            except OSError:
                pass  # The program closed it.

    def describe(path):
        """Which lines a file has that can run, by function."""
        import json
        import zlib

        raw = path.encode("utf-8", "surrogateescape")
        where = os.path.join(folder, "about-%08x-%d.json" % (zlib.crc32(raw), len(raw)))
        try:
            about = os.open(where, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        except FileExistsError:
            return
        import ast
        import dis
        import warnings

        # Nothing runs there: they are how a call starts.
        still = {"RESUME", "MAKE_CELL", "COPY_FREE_VARS", "RETURN_GENERATOR", "GEN_START", "CACHE", "NOP"}
        functions = []

        def lines_of(code):
            line, found = None, set()
            starts = dict(dis.findlinestarts(code))
            for at in dis.get_instructions(code):
                line = starts.get(at.offset, line)
                if line and at.opname not in still:
                    if not (at.opname == "POP_TOP" and line == code.co_firstlineno and at.offset < 8):
                        found.add(line)
            return found

        def statements(tree):
            """The first line of the statement each line is in: a table of 900 lines is one."""
            first = {}
            # A parent comes before what it has inside.
            for node in ast.walk(tree):
                if hasattr(node, "pattern") and hasattr(node, "guard"):
                    start = node.pattern.lineno
                elif isinstance(node, (ast.stmt, ast.ExceptHandler)):
                    start = start_of(node)
                else:
                    continue
                body = getattr(node, "body", None)
                end = max(start, start_of(body[0]) - 1) if body else node.end_lineno
                text = isinstance(node, ast.Expr) and isinstance(node.value, ast.Constant)
                for number in range(start, end + 1):
                    first[number] = 0 if text else start
            return first

        def start_of(node):
            return min([node.lineno] + [d.lineno for d in getattr(node, "decorator_list", ())])

        def walk(code, prefix, owner):
            own = {first.get(number, number) for number in lines_of(code)} - {0}
            function = code.co_flags & 1 and not code.co_name.startswith("<")
            if function:
                owner = {"line": code.co_firstlineno, "name": prefix + code.co_name, "lines": set()}
                functions.append(owner)
            if owner is not None:
                owner["lines"] |= own
            all_lines.update(own)
            if not code.co_name.startswith("<"):
                prefix += code.co_name + "."
            for inner in code.co_consts:
                # What 3.14 makes of the annotations of a class is no function of anybody's.
                if hasattr(inner, "co_code") and inner.co_name != "__annotate__":
                    walk(inner, prefix, owner)

        all_lines, first, problem = set(), {}, None
        try:
            with open(path, "rb") as f:
                source = f.read()
            with warnings.catch_warnings():
                # The program gives its own.
                warnings.simplefilter("ignore")
                first = statements(ast.parse(source, path))
                walk(compile(source, path, "exec", dont_inherit=True), "", None)
        except (SyntaxError, ValueError, OSError, RecursionError) as e:
            problem = "%s: %s" % (type(e).__name__, e)
        for f in functions:
            f["lines"] = sorted(f["lines"])
        about_it = {
            "path": path,
            "lines": sorted(all_lines),
            "first": {number: start for number, start in first.items() if number != start},
            "functions": functions,
            "problem": problem,
        }
        with open(about, "w", encoding="utf-8", errors="replace") as f:
            json.dump(about_it, f)

    try:
        with open(os.path.join(folder, "files"), encoding="utf-8") as f:
            for path in f.read().split("\n"):
                if path:
                    describe(path)
    except OSError:
        pass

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
