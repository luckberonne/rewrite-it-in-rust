#!/usr/bin/env python3
"""Call one function of a Python module and print what it gives, to compare two modules.

Written by `cargo riir driver python`. Commit it, and use it for both sides in riir.toml:

    [diff]
    old = "python3 drivers/riir_call.py slug"
    new = "python3 drivers/riir_call.py target/release/libfast_slug.so --without slug"

    [[diff.case]]
    name = "slugify"
    stdin = "corpus/a.txt"
    args = "slugify --kwargs '{\"sep\": \"_\"}'"

The input comes on stdin and is the first argument, as text. It prints the value with its type (1 is
not 1.0, a tuple is not a list), or the exception with its message, and the arguments if the call
changed them. An object is its class name and its public attributes; private ones, the cause of an
exception and the kind of an iterator are not shown. A value of a kind that it does not know stops
it with SIGABRT, so that it never passes for a match.
"""

import argparse
import array
import builtins
import collections
import collections.abc
import datetime
import decimal
import enum
import fractions
import functools
import importlib
import importlib.machinery
import importlib.util
import inspect
import json
import os
import pathlib
import sys
import types
import uuid

# Do not leave __pycache__ next to the original: the gate watches its files.
sys.dont_write_bytecode = True
MOST_LINES = 5_000_000
# A class made by a `class` statement or by Rust, and not one inside the interpreter.
HEAP_TYPE = 1 << 9
# Their repr says all there is.
ATOMS = (bool, int, float, complex, bytes, bytearray, range, slice, decimal.Decimal, fractions.Fraction,
         datetime.datetime, datetime.date, datetime.time, datetime.timedelta, datetime.timezone,
         uuid.UUID, pathlib.PurePosixPath, pathlib.PureWindowsPath, pathlib.PosixPath, pathlib.WindowsPath)
METHODS = (functools.partialmethod, functools.singledispatchmethod)
PLAIN = {str, list, tuple, dict, set, frozenset, BaseException, Exception, enum.Enum, *ATOMS}
LIBRARIES = (".so", ".dylib", ".dll", ".pyd")


class Wrong(Exception):
    """The setup is wrong, or the value cannot be compared: neither is an answer."""


class NotACall(Exception):
    """The input is not one that the function can be called with."""


def options():
    p = argparse.ArgumentParser(description="Call a function of a module with the input on stdin.")
    p.add_argument("module", help="module to import, from the current folder or PYTHONPATH, or a library "
                                  "that Cargo built (target/release/libfast_slug.so)")
    p.add_argument("function", help="its name in the module; `Class.method` works")
    how = p.add_mutually_exclusive_group()
    how.add_argument("--bytes", action="store_true", help="the input is bytes, not text")
    how.add_argument("--lines", action="store_true", help="one call for each line of the input")
    how.add_argument("--json", action="store_true",
                     help='the input is JSON: a list of arguments, or {"args": [], "kwargs": {}}')
    how.add_argument("--no-input", action="store_true", help="do not read stdin")
    p.add_argument("--args", default="[]", help="JSON list of arguments, after the input")
    p.add_argument("--kwargs", default="{}", help="JSON object of named arguments")
    p.add_argument("--then", action="append", default=[], metavar="WHAT",
                   help="apply to the value before printing it: str, repr, list, dict, int, len... or a "
                        "method without arguments (.to_dict). Repeatable")
    p.add_argument("--attributes", action="store_true",
                   help="show an object that has items or a length by its attributes alone")
    p.add_argument("--without", action="append", default=[], metavar="MODULE",
                   help="stop if this module is imported or read, or if a program starts: a port "
                        "must not call the original")
    return p.parse_args()


def text(data):
    return json.dumps(data, ensure_ascii=False)


def attributes(v, kind, skip=()):
    """The public attributes of an object and of its class, methods apart: a Rust class has getters
    where one in Python has a __dict__, a property or a constant."""
    names = {n for n in getattr(v, "__dict__", {}) if not n.startswith("_")}
    for cls in kind.__mro__:
        if cls is object or cls in PLAIN or cls.__module__ == "enum":
            continue
        for n, member in vars(cls).items():
            if n.startswith("_") or isinstance(member, (staticmethod, classmethod)):
                continue
            # A method. One that computes an attribute, such as a cached property, cannot be called.
            if callable(member) and hasattr(member, "__get__") or isinstance(member, METHODS):
                continue
            # The members of an enum made in Rust are constants of its class.
            if isinstance(member, kind):
                continue
            # A class written inside this one, and not one that it names (`dtype = int`).
            if isinstance(member, type) and member.__qualname__ == f"{cls.__qualname__}.{n}":
                continue
            names.add(n)
    return sorted(names - set(skip))


class Printer:
    """Writes a value so that two different ones do not look the same. What it does not know how to
    show in full is `Wrong`."""

    def __init__(self, partial=False):
        self.out = []
        self.inside = []
        self.partial = partial

    def line(self, depth, *parts):
        if len(self.out) >= MOST_LINES:
            raise Wrong(f"the value takes more than {MOST_LINES} lines: choose a part of it with --then")
        self.out.append("  " * depth + "".join(parts))

    def show(self, v, depth=0, before="", after=""):
        kind = type(v)
        if kind is str:
            return self.line(depth, before, text(v), after)
        if v is None or v is Ellipsis or v is NotImplemented or kind in ATOMS:
            return self.line(depth, before, repr(v), after)
        if isinstance(v, type):
            return self.line(depth, before, "class ", v.__name__, after)
        if inspect.isroutine(v) or inspect.ismodule(v):
            raise Wrong(f"it gives a {kind.__name__}, `{getattr(v, '__name__', '?')}`, which cannot be compared")
        if any(v is one for one in self.inside):
            level = next(i for i, one in enumerate(self.inside) if v is one)
            return self.line(depth, before, f"<the value {len(self.inside) - level} level(s) up>", after)
        self.inside.append(v)
        try:
            self.container(v, kind, depth, before, after)
        finally:
            self.inside.pop()

    def container(self, v, kind, depth, before, after):
        name = "" if kind in (list, tuple, dict) else kind.__name__ + " "
        if isinstance(v, BaseException):
            return self.exception(v, depth, before + "exception ", after)
        if isinstance(v, enum.Enum):
            self.show(v.value, depth, f"{before}{kind.__name__}.{v.name} = ", after)
            return self.each(v, attributes(v, kind, {"name", "value", *kind.__members__}), depth + 1)
        fields = getattr(kind, "_fields", ()) if isinstance(v, tuple) else ()
        if isinstance(v, collections.abc.Iterator):
            return self.iterator(v, depth, before, after)
        if isinstance(v, (tuple, list, collections.deque)):
            opens, closes = "()" if isinstance(v, tuple) else "[]"
            self.line(depth, before, name, opens)
            for n, x in enumerate(v):
                self.show(x, depth + 1, f"{fields[n]}=" if n < len(fields) else "", ",")
            self.more(v, kind, depth, fields)
            return self.line(depth, closes, after)
        if isinstance(v, (set, frozenset)):
            parts = []
            for x in v:
                one = Printer(self.partial)
                one.inside = self.inside
                one.show(x, depth + 1, "", ",")
                parts.append(one.out)
            self.line(depth, before, name, "{")
            for part in sorted(parts):
                self.out.extend(part)
            self.more(v, kind, depth)
            return self.line(depth, "}", after)
        if isinstance(v, dict):
            self.line(depth, before, name, "{")
            # In the order of the dict: a program can see it.
            for k, x in v.items():
                if type(k) is str or k is None or type(k) in ATOMS:
                    self.show(x, depth + 1, (text(k) if type(k) is str else repr(k)) + ": ", ",")
                else:
                    self.show(k, depth + 1, "key ", ":")
                    self.show(x, depth + 1, "", ",")
            self.more(v, kind, depth)
            return self.line(depth, "}", after)
        if isinstance(v, array.array):
            self.line(depth, before, name, repr(v.typecode), " [")
            for x in v:
                self.show(x, depth + 1, "", ",")
            return self.line(depth, "]", after)
        if isinstance(v, memoryview):
            return self.line(depth, before, name, repr(v.format), " ", repr(v.shape), " ", repr(v.tobytes()), after)
        for base in (str, *ATOMS):
            if isinstance(v, base):
                # A subclass: the type is part of the answer.
                plain = text(base.__str__(v)) if base is str else base.__repr__(v)
                if not attributes(v, kind):
                    return self.line(depth, before, name, "(", plain, ")", after)
                self.line(depth, before, name, "(", plain)
                self.more(v, kind, depth)
                return self.line(depth, ")", after)
        self.fields(v, kind, depth, before, after)

    def more(self, v, kind, depth, skip=()):
        """What a subclass of a known type adds to it."""
        if kind not in PLAIN:
            self.each(v, attributes(v, kind, skip), depth + 1)

    def each(self, v, names, depth):
        for n in names:
            try:
                x = getattr(v, n)
            except Exception as e:
                self.exception(e, depth, n + " raises ", ",")
                continue
            self.show(x, depth, n + " = ", ",")

    def exception(self, e, depth, before, after=""):
        kind = type(e)
        try:
            said = text(str(e))
        except Exception:
            said = "<no message: str() fails>"
        # What `except` catches it by.
        base = next(c for c in kind.__mro__ if getattr(builtins, c.__name__, None) is c)
        caught = "" if base is kind else f" (a {base.__name__})"
        self.line(depth, before, kind.__name__, caught, ": ", said, after)
        if e.args not in ((), (str(e),)) or len(e.args) == 1 and type(e.args[0]) is not str:
            self.show(e.args, depth + 1, "args = ", ",")
        # The interpreter fills these in for its own errors.
        skip = {"args"}
        if isinstance(e, (AttributeError, NameError, ImportError)):
            skip |= {"name", "path", "msg", "name_from", "obj"}
        names = [n for n in attributes(e, kind, skip) if getattr(e, n, None) is not None]
        self.each(e, names, depth + 1)
        if getattr(e, "__notes__", None):
            self.show(e.__notes__, depth + 1, "notes = ", ",")

    def iterator(self, v, depth, before, after):
        # Every kind of iterator is one here: a generator cannot come out of Rust.
        self.line(depth, before, "iterator [")
        while True:
            try:
                x = next(v)
            except StopIteration:
                break
            except BaseException as e:
                self.exception(e, depth + 1, "raises ")
                break
            self.show(x, depth + 1, "", ",")
        # Those of a generator or a map are about the interpreter.
        if type(v).__flags__ & HEAP_TYPE:
            self.each(v, attributes(v, type(v)), depth + 1)
        self.line(depth, "]", after)

    def fields(self, v, kind, depth, before, after):
        names = attributes(v, kind)
        if not names:
            raise Wrong(f"it gives a `{kind.__name__}`, which has no public attribute to compare: "
                        "turn it into something plain with --then (str, int, list, .method)")
        holds = [m for m in ("__iter__", "__len__", "__getitem__") if hasattr(kind, m)]
        if (holds or not kind.__flags__ & HEAP_TYPE) and kind is not types.SimpleNamespace and not self.partial:
            raise Wrong(f"it gives a `{kind.__name__}`, which may hold more than its attributes "
                        f"({', '.join(names[:5])}): add --then (list, .method), or --attributes if they say it all")
        self.line(depth, before, kind.__name__, " {")
        self.each(v, names, depth + 1)
        self.line(depth, "}", after)


def written(write, partial=False):
    printer = Printer(partial)
    limit = sys.getrecursionlimit()
    sys.setrecursionlimit(max(limit, 20_000))
    try:
        write(printer)
    except Wrong:
        raise
    except RecursionError:
        raise Wrong("it gives a value nested too deep to print") from None
    except Exception as e:
        raise Wrong(f"cannot show the value: {type(e).__name__}: {e}") from None
    finally:
        sys.setrecursionlimit(limit)
    return "\n".join(printer.out)


def load(path):
    """A library as Cargo leaves it: target/release/libfast_slug.so is the module `fast_slug`."""
    name = os.path.basename(path).split(".")[0]
    name = name[3:] if name.startswith("lib") and not path.endswith((".dll", ".pyd")) else name
    # Under a name of its own, since it can be called like the original.
    name = "_riir_port." + name
    loader = importlib.machinery.ExtensionFileLoader(name, os.path.abspath(path))
    spec = importlib.util.spec_from_file_location(name, os.path.abspath(path), loader=loader)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    loader.exec_module(module)
    return module


def find(module, path):
    try:
        found = load(module) if module.endswith(LIBRARIES) else importlib.import_module(module)
    except BaseException as e:
        raise Wrong(f"cannot import `{module}`: {type(e).__name__}: {e}") from None
    for name in path.split("."):
        try:
            found = getattr(found, name)
        except AttributeError:
            raise Wrong(f"`{module}` has no `{path}`") from None
    if not callable(found):
        raise Wrong(f"`{path}` of `{module}` is not a function")
    return found


STARTS = ("subprocess.Popen", "os.system", "os.exec", "os.posix_spawn", "os.fork", "os.forkpty", "pty.spawn")


def keep_out(modules):
    """Stop as soon as one of these is imported, read or run, or a program starts, which could run it.
    An audit hook cannot be taken off, and stopping here cannot be caught. Returns a last look."""
    if not modules:
        return lambda: None
    files, folders = set(), []
    for module in modules:
        try:
            spec = importlib.util.find_spec(module)
        except (ImportError, ValueError):
            spec = None
        if spec is None:
            raise Wrong(f"--without {module}: there is no such module here, so nothing can be kept out")
        if spec.submodule_search_locations:
            folders += [os.path.join(os.path.realpath(p), "") for p in spec.submodule_search_locations]
        elif spec.origin:
            files.add(os.path.realpath(spec.origin))
            if spec.cached:
                files.add(os.path.realpath(spec.cached))
    folders = tuple(folders)

    def named(name):
        return any(name == m or name.startswith(m + ".") for m in modules)

    def its_file(path):
        path = os.path.realpath(os.fsdecode(path))
        return path in files or path.startswith(folders)

    def look():
        for name in list(sys.modules):
            if named(name):
                stop(f"`{name}` was imported: this side runs the original")
            if name.startswith("multiprocessing.popen_"):
                stop("a process was started (multiprocessing): it could run the original")

    def hook(event, args):
        if event == "import":
            if named(args[0]):
                stop(f"`{args[0]}` was imported: this side runs the original")
            if args[0].startswith("multiprocessing.popen_"):
                stop("a process was started (multiprocessing): it could run the original")
        elif event == "open":
            if isinstance(args[0], (str, bytes)) and its_file(args[0]):
                stop(f"`{os.fsdecode(args[0])}` was read: this side runs the original")
        elif event == "exec":
            if its_file(getattr(args[0], "co_filename", "")):
                stop(f"`{args[0].co_filename}` was run: this side runs the original")
        elif event in STARTS:
            stop(f"a program was started ({event}): it could run the original")

    for name in sys.modules:
        if named(name):
            raise Wrong(f"--without {name}: its own package imports it, so a port in there cannot be told apart")
    # Another interpreter would not have the hook, and starting one is no event.
    for name in ("_interpreters", "_xxsubinterpreters"):
        try:
            importlib.import_module(name).create = lambda *a, **k: stop(
                "another interpreter was started: it could run the original")
        except ImportError:
            pass
    sys.addaudithook(hook)
    return look


THEN = {f.__name__: f for f in (str, repr, int, float, bool, bytes, list, tuple, dict, set, sorted, len, vars)}


def then(value, steps):
    for step in steps:
        try:
            value = getattr(value, step[1:])() if step.startswith(".") else THEN[step](value)
        except KeyError:
            raise Wrong(f"--then {step}: neither a `.method` nor one of {', '.join(THEN)}") from None
        except Exception as e:
            raise Wrong(f"--then {step} fails on a `{type(value).__name__}`: {type(e).__name__}: {e}") from None
    return value


def call(function, args, kwargs, o):
    # Most calls get one text, which cannot change, and it can be long.
    plain = all(type(x) in (str, bytes, int, float, bool, type(None)) for x in [*args, *kwargs.values()])
    given = lambda: None if plain else written(lambda p: p.show([args, kwargs]))
    before = given()
    try:
        value = function(*args, **kwargs)
    except BaseException as e:
        lines = [written(lambda p: p.exception(e, 0, "raises "))]
    else:
        value = then(value, o.then)
        lines = [written(lambda p: p.show(value, 0, "returns "), o.attributes)]
    after = given()
    if after != before:
        lines.append("and changed its arguments to " + after)
    return "\n".join(lines)


def calls(o):
    """The arguments of each call."""
    try:
        more, kwargs = json.loads(o.args), json.loads(o.kwargs)
    except ValueError as e:
        raise Wrong(f"--args and --kwargs are JSON: {e}") from None
    if type(more) is not list or type(kwargs) is not dict:
        raise Wrong("--args is a JSON list, and --kwargs a JSON object")
    if o.no_input:
        return [(more, kwargs)]
    data = sys.stdin.buffer.read()
    if o.bytes:
        return [([data, *more], kwargs)]
    if o.json:
        try:
            given = json.loads(data)
        except (ValueError, RecursionError) as e:
            raise NotACall(f"the input is not JSON: {e}") from None
        if type(given) is list:
            given = {"args": given}
        if (type(given) is not dict or not set(given) <= {"args", "kwargs"}
                or type(given.get("args", [])) is not list or type(given.get("kwargs", {})) is not dict):
            raise NotACall('the input is neither a list nor {"args": [], "kwargs": {}}')
        return [([*given.get("args", []), *more], {**kwargs, **given.get("kwargs", {})})]
    # A str with lone surrogates would be another test: that of the conversion to Rust.
    data = data.decode("utf-8", "replace")
    if o.lines:
        import copy

        lines = data.split("\n")
        if lines[-1] == "":
            lines.pop()
        return [([line, *copy.deepcopy(more)], copy.deepcopy(kwargs)) for line in lines]
    return [([data, *more], kwargs)]


def stop(why):
    """Not an answer, and two of these must not pass for a match: a crash never does."""
    # From any thread and with any stdout the library left: nothing here can be caught.
    try:
        os.write(2, f"riir_call.py: {why}\n".encode("utf-8", "backslashreplace"))
        import resource

        resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    except BaseException:
        pass
    finally:
        os.abort()


def main():
    o = options()
    # The folder of the project, not the one of this file.
    sys.path[0] = os.getcwd()
    if hasattr(sys, "set_int_max_str_digits"):
        sys.set_int_max_str_digits(0)
    sys.stdout.reconfigure(encoding="utf-8", errors="backslashreplace", newline="\n")
    try:
        look = keep_out(o.without)
        function = find(o.module, o.function)
        for args, kwargs in calls(o):
            print(call(function, args, kwargs, o), flush=True)
            look()
    except NotACall as e:
        print(f"riir_call.py: {e}", file=sys.stderr)
        sys.exit(2)
    except Wrong as e:
        stop(e)


if __name__ == "__main__":
    main()
