import sys
from collections import OrderedDict

USAGE = "usage: tool.py [--upper] [--top N] [--sort key|count] FILE"


def parse(argv):
    upper, top, order, path = False, 0, "key", None
    i = 0
    while i < len(argv):
        a = argv[i]
        if a == "--upper":
            upper = True
        elif a == "--top":
            i += 1
            if i >= len(argv) or not argv[i].isdigit():
                raise ValueError("bad count")
            top = int(argv[i])
        elif a == "--sort":
            i += 1
            if i >= len(argv) or argv[i] not in ("key", "count"):
                raise ValueError("bad sort")
            order = argv[i]
        elif a.startswith("-"):
            raise ValueError("unknown option: " + a)
        else:
            path = a
        i += 1
    if path is None:
        raise ValueError("no file")
    return upper, top, order, path


def count(text, upper):
    seen = OrderedDict()
    for word in text.split():
        word = word.strip(".,;:!?").lower()
        if not word:
            continue
        if upper:
            word = word.upper()
        seen[word] = seen.get(word, 0) + 1
    return seen


def main(argv):
    if not argv:
        print(USAGE)
        return 2
    try:
        upper, top, order, path = parse(argv)
        with open(path, encoding="utf-8", errors="replace") as handle:
            text = handle.read()
    except ValueError as e:
        sys.stderr.write("tool: %s\n" % e)
        return 2
    except OSError:
        sys.stderr.write("tool: cannot read %s\n" % path)
        return 1
    seen = count(text, upper)
    keys = sorted(seen)
    if order == "count":
        keys = sorted(seen, key=lambda k: (-seen[k], k))
    if top:
        keys = keys[:top]
    for k in keys:
        print("%-12s %d" % (k, seen[k]))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
