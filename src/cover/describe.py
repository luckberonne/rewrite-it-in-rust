# Which lines of a source of Python can run, by function. `cargo riir coverage` runs this by itself,
# with the interpreter that ran the original: python -I -S describe.py LIST, where LIST has a path in
# each line. It prints a JSON object in a line for each.
import ast
import dis
import json
import sys
import warnings


def describe(path):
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
        first = statements(ast.parse(source, path))
        walk(compile(source, path, "exec", dont_inherit=True), "", None)
    except (SyntaxError, ValueError, OSError, RecursionError) as e:
        problem = "%s: %s" % (type(e).__name__, e)
    for f in functions:
        f["lines"] = sorted(f["lines"])
    return {
        "path": path,
        "lines": sorted(all_lines),
        "first": {number: start for number, start in first.items() if number != start},
        "functions": functions,
        "problem": problem,
    }


# The program gave its own.
warnings.simplefilter("ignore")
with open(sys.argv[1], encoding="utf-8", errors="surrogateescape") as listed:
    for name in listed.read().split("\n"):
        if name:
            print(json.dumps(describe(name)))
