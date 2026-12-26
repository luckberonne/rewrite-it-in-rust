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
changed them. A value that it cannot show in full stops it with SIGABRT, so that it never passes for
a match.
"""

import argparse
import collections.abc
import enum
import importlib
import importlib.machinery
import importlib.util
import inspect
import json
import os
import signal
import sys

# Do not leave __pycache__ next to the original: the gate watches its files.
sys.dont_write_bytecode = True
MOST_ITEMS = 1_000_000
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
                   help="apply to the value before printing it: a builtin (str, list) or a method "
                        "without arguments (.to_dict). Repeatable")
    p.add_argument("--without", action="append", default=[], metavar="MODULE",
                   help="stop if this module is imported or read, or if a program starts: a port "
                        "must not call the original")
    return p.parse_args()


def text(data):
    return json.dumps(data, ensure_ascii=False)


class Printer:
    """Writes a value so that two different ones never look the same."""

    def __init__(self):
        self.out = []
        self.inside = []

    def line(self, depth, *parts):
        self.out.append("  " * depth + "".join(parts))

    def show(self, v, depth=0, before="", after=""):
        kind = type(v)
        if v is None or kind in (bool, int, float, complex, bytes):
            return self.line(depth, before, repr(v), after)
        if kind is str:
            return self.line(depth, before, text(v), after)
        if v is Ellipsis or v is NotImplemented:
            return self.line(depth, before, repr(v), after)
        if isinstance(v, enum.Enum):
            return self.line(depth, before, kind.__name__, ".", v.name, after)
        if isinstance(v, type) or inspect.isroutine(v) or inspect.ismodule(v):
            raise Wrong(f"it gives {kind.__name__} `{getattr(v, '__name__', '?')}`, which cannot be compared")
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
            return self.line(depth, before, "exception ", raised(v), after)
        if isinstance(v, tuple) and hasattr(kind, "_fields"):
            return self.block(depth, before, name + "(", ")" + after,
                              [(f"{f}=", x) for f, x in zip(kind._fields, v)])
        if isinstance(v, tuple):
            return self.block(depth, before, name + "(", ")" + after, [("", x) for x in v])
        if isinstance(v, (set, frozenset)):
            parts = []
            for x in v:
                one = Printer()
                one.inside = self.inside
                one.show(x, depth + 1, "", ",")
                parts.append(one.out)
            self.line(depth, before, name, "{")
            for part in sorted(parts):
                self.out.extend(part)
            return self.line(depth, "}", after)
        if isinstance(v, list) or type(v).__module__ == "collections" and kind.__name__ == "deque":
            return self.block(depth, before, name + "[", "]" + after, [("", x) for x in v])
        if isinstance(v, dict):
            self.line(depth, before, name, "{")
            # In the order of the dict: a program can see it.
            for k, x in v.items():
                if type(k) in (str, int, bool, float, bytes, type(None)):
                    key = text(k) if type(k) is str else repr(k)
                    self.show(x, depth + 1, key + ": ", ",")
                else:
                    self.show(k, depth + 1, "key ", ":")
                    self.show(x, depth + 1, "", ",")
            return self.line(depth, "}", after)
        if isinstance(v, (str, bytes, int, float, complex, bytearray, memoryview)):
            # A subclass: the type is part of the answer.
            for base in (str, bytes, int, float, complex):
                if isinstance(v, base):
                    plain = base.__str__(v) if base is str else base.__repr__(v)
                    shown = text(plain) if base is str else plain
                    return self.line(depth, before, kind.__name__, "(", shown, ")", after)
            return self.line(depth, before, kind.__name__, "(", repr(bytes(v)), ")", after)
        if isinstance(v, collections.abc.Iterator):
            return self.iterator(v, depth, before, after)
        self.fields(v, kind, depth, before, after)

    def block(self, depth, before, opens, closes, items):
        self.line(depth, before, opens)
        for label, x in items:
            self.show(x, depth + 1, label, ",")
        self.line(depth, closes)

    def iterator(self, v, depth, before, after):
        # Every kind of iterator is one here: a generator cannot come out of Rust.
        self.line(depth, before, "iterator [")
        n = 0
        while True:
            try:
                x = next(v)
            except StopIteration:
                break
            except BaseException as e:
                self.line(depth + 1, "raises ", raised(e))
                break
            n += 1
            if n > MOST_ITEMS:
                raise Wrong(f"it gives an iterator with more than {MOST_ITEMS} items")
            self.show(x, depth + 1, "", ",")
        self.line(depth, "]", after)

    def fields(self, v, kind, depth, before, after):
        names = {n for n in getattr(v, "__dict__", {}) if not n.startswith("_")}
        for cls in kind.__mro__[:-1]:
            for n, member in vars(cls).items():
                if not n.startswith("_") and (isinstance(member, property) or inspect.isdatadescriptor(member)):
                    names.add(n)
        if not names:
            raise Wrong(f"it gives a `{kind.__name__}`, which has no public attribute to compare: "
                        "turn it into something plain with --then (str, list, .method)")
        self.line(depth, before, kind.__name__, " {")
        for n in sorted(names):
            try:
                x = getattr(v, n)
            except Exception as e:
                self.line(depth + 1, n, " raises ", raised(e), ",")
                continue
            self.show(x, depth + 1, n + " = ", ",")
        self.line(depth, "}", after)


def raised(e):
    try:
        said = text(str(e))
    except Exception:
        said = "<no message: str() fails>"
    return f"{type(e).__name__}: {said}"


def shown(v):
    printer = Printer()
    limit = sys.getrecursionlimit()
    sys.setrecursionlimit(max(limit, 20_000))
    try:
        printer.show(v)
    except RecursionError:
        raise Wrong("it gives a value nested too deep to print") from None
    finally:
        sys.setrecursionlimit(limit)
    return "\n".join(printer.out)


def load(path):
    """A library as Cargo leaves it: target/release/libfast_slug.so is the module `fast_slug`."""
    name = os.path.basename(path).split(".")[0]
    name = name[3:] if name.startswith("lib") and not path.endswith((".dll", ".pyd")) else name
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
        raise Wrong(f"cannot import `{module}`: {raised(e)}") from None
    for name in path.split("."):
        try:
            found = getattr(found, name)
        except AttributeError:
            raise Wrong(f"`{module}` has no `{path}`") from None
    return found


STARTS = ("subprocess.Popen", "os.system", "os.exec", "os.posix_spawn", "os.fork", "os.forkpty", "pty.spawn")


def keep_out(modules):
    """Stop as soon as one of these is imported or read, or a program starts, which could run it. An
    audit hook cannot be taken off, and stopping here cannot be caught."""
    if not modules:
        return
    files, folders = set(), []
    for module in modules:
        try:
            spec = importlib.util.find_spec(module)
        except (ImportError, ValueError):
            continue
        if spec is None:
            continue
        if spec.submodule_search_locations:
            folders += [os.path.join(os.path.realpath(p), "") for p in spec.submodule_search_locations]
        elif spec.origin:
            files.add(os.path.realpath(spec.origin))

    def hook(event, args):
        if event == "import":
            if any(args[0] == m or args[0].startswith(m + ".") for m in modules):
                stop(f"`{args[0]}` was imported: this side runs the original")
        elif event == "open":
            if isinstance(args[0], (str, bytes)):
                path = os.path.realpath(os.fsdecode(args[0]))
                if path in files or path.startswith(tuple(folders)):
                    stop(f"`{path}` was read: this side runs the original")
        elif event in STARTS:
            stop(f"a program was started ({event}): it could run the original")

    sys.addaudithook(hook)


def then(value, steps):
    import builtins

    for step in steps:
        if step.startswith("."):
            value = getattr(value, step[1:])()
        elif callable(getattr(builtins, step, None)):
            value = getattr(builtins, step)(value)
        else:
            raise Wrong(f"--then {step}: neither a builtin nor a `.method`")
    return value


def call(function, args, kwargs, steps):
    # Most calls get one text, which cannot change, and it can be long.
    plain = all(type(x) in (str, bytes, int, float, bool, type(None)) for x in [*args, *kwargs.values()])
    before = None if plain else shown([args, kwargs])
    try:
        lines = ["returns " + shown(then(function(*args, **kwargs), steps))]
    except Wrong:
        raise
    except BaseException as e:
        lines = ["raises " + raised(e)]
    after = None if plain else shown([args, kwargs])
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
    sys.stdout.flush()
    print(f"riir_call.py: {why}", file=sys.stderr, flush=True)
    try:
        import resource

        resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    except (ImportError, OSError, ValueError):
        pass
    signal.signal(signal.SIGABRT, signal.SIG_DFL)
    os.abort()


def main():
    o = options()
    # The folder of the project, not the one of this file.
    sys.path[0] = os.getcwd()
    if hasattr(sys, "set_int_max_str_digits"):
        sys.set_int_max_str_digits(0)
    sys.stdout.reconfigure(encoding="utf-8", errors="backslashreplace", newline="\n")
    try:
        keep_out(o.without)
        function = find(o.module, o.function)
        for args, kwargs in calls(o):
            print(call(function, args, kwargs, o.then), flush=True)
    except NotACall as e:
        print(f"riir_call.py: {e}", file=sys.stderr)
        sys.exit(2)
    except Wrong as e:
        stop(e)


if __name__ == "__main__":
    main()
